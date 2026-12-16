use atlas_core::prng::Sha256Rng;
use atlas_core::topology::TorusPoint;
use atlas_core::{
    BiomeId, ContourSegment, Level3MapGeom, Level3MapInfo, PeriodicTerrain, PeriodicTerrainInfo,
    PlacedLand, RouteEdge, TerrainRequest, VisualDna, World, generate_level2_routes,
    generate_level3_map, render_fractal_terrain,
};
use wasm_bindgen::{Clamped, JsCast, JsValue};
use web_sys::{CanvasPattern, CanvasRenderingContext2d, Document, HtmlCanvasElement, ImageData};

use crate::camera::TorusTransform;
use crate::scenery::{
    biome_bg, biome_footprint_colors, biome_voronoi_fills, draw_regional_scenery,
    draw_voronoi_zone_theme,
};

pub const TILE_SIZE: f64 = 640.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MapPath {
    Region(u8),
    District(u8, u8),
    Scene(u8, u8, u8),
}

impl MapPath {
    fn land(self) -> u8 {
        match self {
            Self::Region(r) | Self::District(r, _) | Self::Scene(r, _, _) => r,
        }
    }

    fn seed(self, world: &World) -> String {
        let salt = world.salt();
        match self {
            Self::Region(r) => format!("{salt}|R{r:02}"),
            Self::District(r, d) => format!("{salt}|R{r:02}|D{d:02}"),
            Self::Scene(r, d, b) => format!("{salt}|R{r:02}|D{d:02}|B{b:02}"),
        }
    }
}

pub struct Site {
    pub index: u8,
    pub dna: VisualDna,
    pub position: TorusPoint,
}

pub struct Tile {
    pub path: MapPath,
    pub sites: Vec<Site>,
    pub zones: Option<Level3MapGeom>,
    pattern: CanvasPattern,
}

pub struct TileInfo<'a> {
    pub document: &'a Document,
    pub ctx: &'a CanvasRenderingContext2d,
    pub world: &'a World,
    pub path: MapPath,
}

impl Tile {
    pub fn new(info: TileInfo<'_>) -> Option<Self> {
        let TileInfo {
            document,
            ctx,
            world,
            path,
        } = info;
        let land = world.land(path.land()).ok()?;
        let (canvas, ground) = canvas(document, TILE_SIZE as u32)?;
        let mut zones = None;
        let sites = match path {
            MapPath::Region(r) => {
                let districts = world.districts(r).ok()?;
                let routes = generate_level2_routes(world.salt(), r, &districts);
                draw_terrain(TileTerrainInfo {
                    document,
                    ctx: &ground,
                    world,
                    land,
                    scene: None,
                });
                periodic_copies(&ground, || {
                    draw_regional_scenery(&ground, land.biome, &path.seed(world));
                    draw_routes(&ground, &routes, land.biome);
                });
                districts
                    .into_iter()
                    .map(|district| Site {
                        index: district.d_idx,
                        dna: district.dna,
                        position: district.position,
                    })
                    .collect()
            }
            MapPath::District(r, d) => {
                let geometry = generate_level3_map(Level3MapInfo {
                    universe_salt: world.salt(),
                    r_idx: r,
                    d_idx: d,
                    biome: land.biome,
                });
                let sites: Vec<_> = world
                    .zones(r, d)
                    .ok()?
                    .into_iter()
                    .zip(&geometry.zones)
                    .map(|(zone, geom)| Site {
                        index: zone.b_idx,
                        dna: zone.dna,
                        position: [f64::from(geom.cx), f64::from(geom.cy)],
                    })
                    .collect();
                draw_district(&ground, &geometry, &sites, land.biome);
                zones = Some(geometry);
                sites
            }
            MapPath::Scene(r, d, b) => {
                draw_terrain(TileTerrainInfo {
                    document,
                    ctx: &ground,
                    world,
                    land,
                    scene: Some([d, b]),
                });
                periodic_copies(&ground, || {
                    draw_scene_features(&ground, land.biome, &path.seed(world));
                    draw_regional_scenery(&ground, land.biome, &path.seed(world));
                });
                world
                    .objects(r, d, b)
                    .ok()?
                    .into_iter()
                    .map(|object| Site {
                        index: object.o_idx,
                        dna: object.dna,
                        position: object.position,
                    })
                    .collect()
            }
        };
        let pattern = ctx
            .create_pattern_with_html_canvas_element(&canvas, "repeat")
            .ok()??;
        Some(Self {
            path,
            sites,
            zones,
            pattern,
        })
    }

    pub fn draw(&self, ctx: &CanvasRenderingContext2d, transform: TorusTransform) {
        ctx.save();
        let [cx, cy] = transform.center;
        let [u, v] = transform.position;
        let scale = transform.scale / TILE_SIZE;
        let _ = ctx.translate(cx, cy);
        let _ = ctx.rotate(transform.angle);
        let _ = ctx.scale(scale, scale);
        let _ = ctx.translate(-TILE_SIZE * u, -TILE_SIZE * v);
        ctx.set_fill_style_canvas_pattern(&self.pattern);
        // The camera is in the unit tile, and the viewport diagonal is < 2 periods.
        ctx.fill_rect(-TILE_SIZE, -TILE_SIZE, 3.0 * TILE_SIZE, 3.0 * TILE_SIZE);
        ctx.restore();
    }
}

pub fn canvas(
    document: &Document,
    size: u32,
) -> Option<(HtmlCanvasElement, CanvasRenderingContext2d)> {
    let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
    canvas.set_width(size);
    canvas.set_height(size);
    let ctx = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    Some((canvas, ctx))
}

pub fn write_pixels(ctx: &CanvasRenderingContext2d, rgba: &[u8], size: u32) -> Result<(), JsValue> {
    let image = ImageData::new_with_u8_clamped_array_and_sh(Clamped(rgba), size, size)?;
    ctx.put_image_data(&image, 0.0, 0.0)
}

fn periodic_copies(ctx: &CanvasRenderingContext2d, mut draw: impl FnMut()) {
    for dy in [-1.0, 0.0, 1.0] {
        for dx in [-1.0, 0.0, 1.0] {
            ctx.save();
            let _ = ctx.translate(dx * TILE_SIZE, dy * TILE_SIZE);
            draw();
            ctx.restore();
        }
    }
}

struct TileTerrainInfo<'a> {
    document: &'a Document,
    ctx: &'a CanvasRenderingContext2d,
    world: &'a World,
    land: &'a PlacedLand,
    scene: Option<[u8; 2]>,
}

fn draw_terrain(info: TileTerrainInfo<'_>) {
    let TileTerrainInfo {
        document,
        ctx,
        world,
        land,
        scene,
    } = info;
    let size = 320;
    let buffer = render_fractal_terrain(TerrainRequest {
        width: size,
        height: size,
        terrain: PeriodicTerrain::new(PeriodicTerrainInfo { world, land, scene }),
    });
    ctx.set_fill_style_str(biome_bg(land.biome));
    ctx.fill_rect(0.0, 0.0, TILE_SIZE, TILE_SIZE);
    if let Some((raster, raster_ctx)) = canvas(document, size)
        && write_pixels(&raster_ctx, &buffer.rgba, size).is_ok()
    {
        // Scale through a repeating pattern so subpixel resampling also wraps.
        if let Ok(Some(pattern)) = ctx.create_pattern_with_html_canvas_element(&raster, "repeat") {
            ctx.save();
            let scale = TILE_SIZE / f64::from(size);
            let _ = ctx.scale(scale, scale);
            ctx.set_fill_style_canvas_pattern(&pattern);
            ctx.fill_rect(0.0, 0.0, f64::from(size), f64::from(size));
            ctx.restore();
        }
    }
    draw_contours(
        ctx,
        &buffer.contours,
        matches!(land.biome, BiomeId::Ocean | BiomeId::Coast),
    );
}

fn draw_contours(ctx: &CanvasRenderingContext2d, contours: &[ContourSegment], water: bool) {
    for (major, width, wet, dry) in [
        (
            false,
            0.75,
            "rgba(186, 230, 253, 0.23)",
            "rgba(15, 23, 42, 0.22)",
        ),
        (
            true,
            1.25,
            "rgba(224, 242, 254, 0.43)",
            "rgba(15, 23, 42, 0.38)",
        ),
    ] {
        ctx.set_stroke_style_str(if water { wet } else { dry });
        ctx.set_line_width(width);
        ctx.set_line_cap("round");
        ctx.begin_path();
        periodic_copies(ctx, || {
            for seg in contours.iter().filter(|s| s.is_major == major) {
                ctx.move_to(f64::from(seg.x0) * TILE_SIZE, f64::from(seg.y0) * TILE_SIZE);
                ctx.line_to(f64::from(seg.x1) * TILE_SIZE, f64::from(seg.y1) * TILE_SIZE);
            }
        });
        ctx.stroke();
    }
}

fn route_path(ctx: &CanvasRenderingContext2d, edge: &RouteEdge) {
    let p = |v| f64::from(v) * TILE_SIZE;
    ctx.move_to(p(edge.x0), p(edge.y0));
    ctx.quadratic_curve_to(p(edge.cx), p(edge.cy), p(edge.x1), p(edge.y1));
}

fn draw_routes(ctx: &CanvasRenderingContext2d, routes: &[RouteEdge], biome: BiomeId) {
    ctx.set_line_cap("round");
    for edge in routes {
        ctx.begin_path();
        route_path(ctx, edge);
        if biome == BiomeId::Ocean {
            let dash = js_sys::Array::of2(&JsValue::from_f64(3.0), &JsValue::from_f64(5.0));
            let _ = ctx.set_line_dash(&dash);
            ctx.set_stroke_style_str("rgba(186, 230, 253, 0.58)");
            ctx.set_line_width(1.8);
            ctx.stroke();
        } else {
            ctx.set_stroke_style_str("rgba(15, 23, 42, 0.55)");
            ctx.set_line_width(if edge.primary { 5.2 } else { 3.6 });
            ctx.stroke();
            ctx.set_stroke_style_str(if edge.primary { "#fde68a" } else { "#f8fafc" });
            ctx.set_line_width(if edge.primary { 2.8 } else { 1.8 });
            ctx.stroke();
        }
    }
}

pub fn polygon_path(
    ctx: &CanvasRenderingContext2d,
    points: &[[f32; 2]],
    project: impl Fn(TorusPoint) -> [f64; 2],
) {
    ctx.begin_path();
    if let Some((&first, rest)) = points.split_first() {
        let [x, y] = project(first.map(f64::from));
        ctx.move_to(x, y);
        for &point in rest {
            let [x, y] = project(point.map(f64::from));
            ctx.line_to(x, y);
        }
        ctx.close_path();
    }
}

fn draw_district(
    ctx: &CanvasRenderingContext2d,
    geom: &Level3MapGeom,
    sites: &[Site],
    biome: BiomeId,
) {
    ctx.set_fill_style_str(biome_bg(biome));
    ctx.fill_rect(0.0, 0.0, TILE_SIZE, TILE_SIZE);
    let fills = biome_voronoi_fills(biome);
    let colors = biome_footprint_colors(biome);
    periodic_copies(ctx, || {
        for (z, site) in geom.zones.iter().zip(sites) {
            ctx.save();
            polygon_path(ctx, &z.polygon, |point| point.map(|p| p * TILE_SIZE));
            let fill = site.dna.palette_slot * 2 + site.dna.contour % 2;
            ctx.set_fill_style_str(fills[usize::from(fill)]);
            ctx.fill();
            ctx.clip();
            draw_voronoi_zone_theme(
                ctx,
                site.dna,
                [f64::from(z.cx) * TILE_SIZE, f64::from(z.cy) * TILE_SIZE],
            );
            for fp in &z.footprints {
                let [x, y, w, h] = [fp.x, fp.y, fp.w, fp.h].map(|p| f64::from(p) * TILE_SIZE);
                ctx.save();
                let _ = ctx.translate(x, y);
                let _ = ctx.rotate(f64::from(fp.angle));
                ctx.set_fill_style_str("rgba(9, 13, 22, 0.22)");
                ctx.fill_rect(-w * 0.5 + 2.0, -h * 0.5 + 2.0, w, h);
                ctx.set_fill_style_str(colors[usize::from(fp.color_idx)]);
                ctx.fill_rect(-w * 0.5, -h * 0.5, w, h);
                ctx.restore();
            }
            ctx.restore();
        }
    });
    draw_waterway(ctx, &geom.waterway, biome);
    periodic_copies(ctx, || draw_roads(ctx, &geom.roads, biome));
}

fn draw_waterway(ctx: &CanvasRenderingContext2d, points: &[[f32; 2]], biome: BiomeId) {
    let Some(&[x, y]) = points.first() else {
        return;
    };
    ctx.save();
    ctx.set_line_join("round");
    ctx.set_stroke_style_str(match biome {
        BiomeId::Volcanic => "rgba(249, 115, 22, 0.72)",
        BiomeId::Ocean => "rgba(125, 211, 252, 0.38)",
        _ => "rgba(14, 165, 233, 0.72)",
    });
    ctx.set_line_width(if biome == BiomeId::Ocean { 9.0 } else { 12.0 });
    for dy in [-1.0, 0.0, 1.0] {
        ctx.begin_path();
        ctx.move_to(
            (f64::from(x) - 1.0) * TILE_SIZE,
            (f64::from(y) + dy) * TILE_SIZE,
        );
        for dx in [-1.0, 0.0, 1.0] {
            for &[x, y] in &points[1..] {
                ctx.line_to(
                    (f64::from(x) + dx) * TILE_SIZE,
                    (f64::from(y) + dy) * TILE_SIZE,
                );
            }
        }
        ctx.stroke();
    }
    ctx.restore();
}

fn draw_roads(ctx: &CanvasRenderingContext2d, roads: &[RouteEdge], biome: BiomeId) {
    ctx.save();
    ctx.set_line_cap("round");
    ctx.begin_path();
    for road in roads {
        route_path(ctx, road);
    }
    if biome == BiomeId::Ocean {
        let dash = js_sys::Array::of2(&JsValue::from_f64(4.0), &JsValue::from_f64(5.0));
        let _ = ctx.set_line_dash(&dash);
        ctx.set_stroke_style_str("rgba(186, 230, 253, 0.51)");
        ctx.set_line_width(1.8);
        ctx.stroke();
    } else {
        ctx.set_stroke_style_str("rgba(15, 23, 42, 0.60)");
        ctx.set_line_width(5.6);
        ctx.stroke();
        ctx.set_stroke_style_str(match biome {
            BiomeId::Polar => "#e2e8f0",
            BiomeId::Volcanic => "#a8a29e",
            BiomeId::Desert => "#fde68a",
            _ => "#f8fafc",
        });
        ctx.set_line_width(3.0);
        ctx.stroke();
    }
    ctx.restore();
}

fn draw_scene_features(ctx: &CanvasRenderingContext2d, biome: BiomeId, seed: &str) {
    let mut rng = Sha256Rng::from_domain_seed("fractal-atlas:v2:l4scene", seed);
    let (fill, stroke) = match biome {
        BiomeId::Ocean => ("rgba(14, 116, 144, 0.26)", "rgba(165, 243, 252, 0.28)"),
        BiomeId::Coast => ("rgba(253, 230, 138, 0.18)", "rgba(240, 249, 255, 0.48)"),
        BiomeId::Polar => ("rgba(255, 255, 255, 0.41)", "rgba(56, 189, 248, 0.36)"),
        BiomeId::Desert => ("rgba(180, 114, 48, 0.24)", "rgba(254, 243, 199, 0.30)"),
        BiomeId::Volcanic => ("rgba(24, 22, 20, 0.42)", "rgba(251, 146, 60, 0.43)"),
        BiomeId::Forest => ("rgba(134, 239, 172, 0.17)", "rgba(214, 198, 165, 0.36)"),
    };
    ctx.set_fill_style_str(fill);
    ctx.set_stroke_style_str(stroke);
    ctx.set_line_width(1.6);
    for _ in 0..28 {
        let x = rng.next_usize(4096) as f64 / 4096.0 * TILE_SIZE;
        let y = rng.next_usize(4096) as f64 / 4096.0 * TILE_SIZE;
        let radius = 10.0 + rng.next_usize(32) as f64;
        let angle = rng.next_usize(628) as f64 / 100.0;
        ctx.begin_path();
        let ratio = if biome == BiomeId::Ocean { 0.88 } else { 0.42 };
        let _ = ctx.ellipse(
            x,
            y,
            radius,
            radius * ratio,
            angle,
            0.0,
            std::f64::consts::TAU,
        );
        ctx.fill();
        ctx.stroke();
    }
}
