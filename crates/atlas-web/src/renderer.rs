use atlas_core::topology::{SPHERE_MIN_CHORD, torus_delta};
use atlas_core::{BiomeId, GlobeTerrain, RouteStop, VisualDna, World};
use web_sys::{CanvasRenderingContext2d, Document, HtmlCanvasElement};

use crate::camera::{Camera, Frame, Quaternion, TorusTransform};
use crate::globe::rasterize;
use crate::icons::IconAtlas;
use crate::tile::{MapPath, Tile, TileInfo, canvas, polygon_path, write_pixels};

struct GlobeImage {
    orientation: Quaternion,
    size: u32,
    canvas: HtmlCanvasElement,
}

#[derive(Default)]
pub struct MapRenderer {
    icons: IconAtlas,
    globe: Option<GlobeImage>,
    tile: Option<Tile>,
    markers: Vec<Marker>,
    zone_transform: Option<TorusTransform>,
}

pub struct RenderView<'a> {
    pub document: &'a Document,
    pub ctx: &'a CanvasRenderingContext2d,
    pub world: &'a World,
    pub path: Option<MapPath>,
    pub hover_idx: Option<u8>,
    pub show_labels: bool,
    pub stops: &'a [RouteStop],
    pub frame: Frame,
    pub camera: Camera,
    pub moving: bool,
    pub pixel_scale: [f64; 2],
}

#[derive(Clone, Copy)]
struct Marker {
    index: u8,
    dna: VisualDna,
    point: [f64; 2],
    size: f64,
    opacity: f64,
    stop: Option<usize>,
}

impl Marker {
    fn bounds(self) -> (f64, f64, f64, f64) {
        let [x, y] = self.point;
        (
            x - self.size * 0.5,
            y - self.size * 0.5,
            self.size,
            self.size,
        )
    }

    fn contains(self, point: [f64; 2]) -> bool {
        let (x, y, w, h) = self.bounds();
        (x..=x + w).contains(&point[0]) && (y..=y + h).contains(&point[1])
    }
}

impl MapRenderer {
    pub fn set_icon_load_callback(&mut self, callback: js_sys::Function) {
        self.icons.set_on_load(callback);
    }

    pub fn change_world(&mut self) {
        self.icons.clear();
        self.globe = None;
        self.tile = None;
    }

    pub fn render(&mut self, view: RenderView<'_>) {
        let ctx = view.ctx;
        let [sx, sy] = view.pixel_scale;
        ctx.save();
        let _ = ctx.set_transform(sx, 0.0, 0.0, sy, 0.0, 0.0);
        ctx.clear_rect(0.0, 0.0, view.frame.width, view.frame.height);
        self.markers.clear();
        self.zone_transform = None;

        match view.camera {
            Camera::Globe(orientation) => self.draw_globe(&view, orientation),
            Camera::Torus(camera) => self.draw_torus(&view, view.frame.torus(camera)),
        }
        draw_markers(&mut self.icons, &self.markers, &view);
        ctx.restore();
    }

    pub fn hit_test(&self, point: [f64; 2]) -> Option<u8> {
        if let Some(marker) = self.markers.iter().rev().find(|m| m.contains(point)) {
            return Some(marker.index);
        }
        // The entire L3 cell is selectable. The closest wrapped site defines its polygon.
        let position = self.zone_transform?.unproject(point);
        self.tile
            .as_ref()?
            .sites
            .iter()
            .min_by(|a, b| {
                let distance = |site: &crate::tile::Site| {
                    let [du, dv] = torus_delta(position, site.position);
                    du * du + dv * dv
                };
                distance(a).total_cmp(&distance(b))
            })
            .map(|site| site.index)
    }

    fn draw_globe(&mut self, view: &RenderView<'_>, orientation: Quaternion) {
        let Frame { width, height } = view.frame;
        let [cx, cy] = view.frame.center();
        let radius = view.frame.globe_radius();
        let size = if view.moving {
            144
        } else {
            (radius * 1.65) as u32
        }
        .clamp(128, 420);
        let ctx = view.ctx;
        ctx.set_fill_style_str("#071222");
        ctx.fill_rect(0.0, 0.0, width, height);
        if self
            .globe
            .as_ref()
            .is_none_or(|image| image.orientation != orientation || image.size != size)
            && let Some((canvas, raster)) = canvas(view.document, size)
        {
            let rgba = rasterize(&GlobeTerrain::new(view.world.viewport()), orientation, size);
            if write_pixels(&raster, &rgba, size).is_ok() {
                self.globe = Some(GlobeImage {
                    orientation,
                    size,
                    canvas,
                });
            }
        }
        if let Some(image) = &self.globe {
            ctx.save();
            ctx.set_shadow_color("rgba(100, 185, 241, 0.46)");
            ctx.set_shadow_blur(18.0);
            let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(
                &image.canvas,
                cx - radius,
                cy - radius,
                2.0 * radius,
                2.0 * radius,
            );
            ctx.restore();
        }

        let icon_size = (radius * 0.32).clamp(44.0, 56.0);
        let mut visible: Vec<_> = view
            .world
            .lands()
            .iter()
            .filter_map(|land| {
                let camera_point = orientation.rotate(land.position);
                let depth = camera_point[2];
                if depth <= 0.05 {
                    return None;
                }
                let t = ((depth - 0.05) / 0.28).clamp(0.0, 1.0);
                let fade = t * t * (3.0 - 2.0 * t);
                // The projected separation is at least the chord times the mean depth.
                // Fit each icon's diagonal inside that spacing, even at the limb.
                let spaced_size =
                    radius * SPHERE_MIN_CHORD * depth * std::f64::consts::FRAC_1_SQRT_2;
                Some((
                    depth,
                    Marker {
                        index: land.r_idx,
                        dna: land.dna,
                        point: view.frame.globe_project(camera_point),
                        size: icon_size.min(spaced_size),
                        opacity: fade,
                        stop: view.stops.iter().position(|stop| stop.r_idx == land.r_idx),
                    },
                ))
            })
            .collect();
        visible.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.markers
            .extend(visible.into_iter().map(|(_, marker)| marker));
    }

    fn draw_torus(&mut self, view: &RenderView<'_>, transform: TorusTransform) {
        let Some(path) = view.path else { return };
        if self.tile.as_ref().is_none_or(|tile| tile.path != path) {
            self.tile = Tile::new(TileInfo {
                document: view.document,
                ctx: view.ctx,
                world: view.world,
                path,
            });
        }
        let Some(tile) = &self.tile else { return };
        tile.draw(view.ctx, transform);
        if let Some(geometry) = &tile.zones {
            self.zone_transform = Some(transform);
            for zone in &geometry.zones {
                let hovered = view.hover_idx == Some(zone.b_idx);
                let marked = stop_index(view.stops, path, zone.b_idx).is_some();
                if hovered || marked {
                    draw_zone_outline(view.ctx, transform, &zone.polygon, hovered);
                }
            }
        }

        let nominal: f64 = match path {
            MapPath::Region(_) => 46.0,
            MapPath::District(_, _) => 39.0,
            MapPath::Scene(_, _, _) => 55.0,
        };
        let size = nominal.min((transform.scale * 0.118).max(25.0));
        for site in &tile.sites {
            let stop = stop_index(view.stops, path, site.index);
            for [du, dv] in PERIODIC_IMAGES {
                let point = transform.project([site.position[0] + du, site.position[1] + dv]);
                if point[0] < -size
                    || point[0] > view.frame.width + size
                    || point[1] < -size
                    || point[1] > view.frame.height + size
                {
                    continue;
                }
                self.markers.push(Marker {
                    index: site.index,
                    dna: site.dna,
                    point,
                    size,
                    opacity: 1.0,
                    stop,
                });
            }
        }
    }
}

const PERIODIC_IMAGES: [[f64; 2]; 9] = [
    [-1.0, -1.0],
    [0.0, -1.0],
    [1.0, -1.0],
    [-1.0, 0.0],
    [0.0, 0.0],
    [1.0, 0.0],
    [-1.0, 1.0],
    [0.0, 1.0],
    [1.0, 1.0],
];

fn stop_index(stops: &[RouteStop], path: MapPath, index: u8) -> Option<usize> {
    stops.iter().position(|stop| match path {
        MapPath::Region(r) => (stop.r_idx, stop.d_idx) == (r, index),
        MapPath::District(r, d) => (stop.r_idx, stop.d_idx, stop.b_idx) == (r, d, index),
        MapPath::Scene(r, d, b) => {
            (stop.r_idx, stop.d_idx, stop.b_idx, stop.o_idx) == (r, d, b, index)
        }
    })
}

fn draw_zone_outline(
    ctx: &CanvasRenderingContext2d,
    transform: TorusTransform,
    poly: &[[f32; 2]],
    hovered: bool,
) {
    ctx.save();
    ctx.set_fill_style_str("rgba(251, 191, 36, 0.21)");
    ctx.set_stroke_style_str("#fbbf24");
    ctx.set_line_width(2.2);
    for [du, dv] in PERIODIC_IMAGES {
        polygon_path(ctx, poly, |[u, v]| transform.project([u + du, v + dv]));
        if hovered {
            ctx.fill();
        }
        ctx.stroke();
    }
    ctx.restore();
}

struct MedallionInfo<'a> {
    point: [f64; 2],
    radius: f64,
    ring: &'a str,
    highlight: bool,
}

fn draw_markers(icons: &mut IconAtlas, markers: &[Marker], view: &RenderView<'_>) {
    let ctx = view.ctx;
    let scene = matches!(view.path, Some(MapPath::Scene(..)));
    let district = matches!(view.path, Some(MapPath::District(..)));
    for marker in markers {
        let [x, y] = marker.point;
        let size = marker.size;
        let highlighted = view.hover_idx == Some(marker.index) || marker.stop.is_some();
        ctx.save();
        ctx.set_global_alpha(marker.opacity);
        if scene && !highlighted {
            ctx.begin_path();
            let _ = ctx.ellipse(
                x,
                y + size * 0.32,
                size * 0.37,
                size * 0.12,
                0.0,
                0.0,
                std::f64::consts::TAU,
            );
            ctx.set_fill_style_str("rgba(9, 13, 22, 0.34)");
            ctx.fill();
        } else if highlighted || district {
            draw_medallion(
                ctx,
                MedallionInfo {
                    point: marker.point,
                    radius: size * 0.49,
                    ring: biome_ring_color(marker.dna.biome),
                    highlight: highlighted,
                },
            );
        }
        if let Some(img) = icons.get_or_load(marker.dna) {
            let (left, top, w, h) = marker.bounds();
            let _ = ctx.draw_image_with_html_image_element_and_dw_and_dh(img, left, top, w, h);
        }
        if let Some(idx) = marker.stop {
            draw_pin_badge(
                ctx,
                x + size * 0.37,
                y - size * 0.37,
                &format!("#{}", idx + 1),
            );
        }
        ctx.restore();
    }
    if view.show_labels || view.hover_idx.is_some() {
        let boxes: Vec<_> = markers.iter().map(|marker| marker.bounds()).collect();
        let mut labels: Vec<_> = markers
            .iter()
            .filter(|marker| {
                marker.opacity > 0.25
                    && (view.show_labels || view.hover_idx == Some(marker.index))
                    && marker.point[0] >= 0.0
                    && marker.point[0] <= view.frame.width
                    && marker.point[1] >= 0.0
                    && marker.point[1] <= view.frame.height
            })
            .collect();
        labels.sort_by_key(|marker| view.hover_idx == Some(marker.index));
        let mut placed = Vec::new();
        for marker in labels {
            ctx.save();
            ctx.set_global_alpha(marker.opacity);
            draw_label_smart(
                ctx,
                LabelPlacementInfo {
                    x: marker.point[0],
                    y: marker.point[1],
                    radius_offset: marker.size * 0.52,
                    text: marker.dna.family.label(),
                    highlight: view.hover_idx == Some(marker.index),
                    cw: view.frame.width,
                    ch: view.frame.height,
                },
                &boxes,
                &mut placed,
            );
            ctx.restore();
        }
    }
}
fn draw_medallion(ctx: &CanvasRenderingContext2d, info: MedallionInfo<'_>) {
    let MedallionInfo {
        point: [x, y],
        radius: r,
        ring,
        highlight,
    } = info;
    ctx.save();
    ctx.begin_path();
    let _ = ctx.arc(x, y, r, 0.0, std::f64::consts::TAU);
    ctx.set_fill_style_str(if highlight {
        "rgba(251, 191, 36, 0.36)"
    } else {
        "rgba(9, 15, 28, 0.74)"
    });
    ctx.fill();
    ctx.set_line_width(if highlight { 2.6 } else { 1.5 });
    ctx.set_stroke_style_str(if highlight { "#fbbf24" } else { ring });
    ctx.stroke();
    ctx.restore();
}

struct LabelPlacementInfo<'a> {
    x: f64,
    y: f64,
    radius_offset: f64,
    text: &'a str,
    highlight: bool,
    cw: f64,
    ch: f64,
}

fn draw_label_smart(
    ctx: &CanvasRenderingContext2d,
    info: LabelPlacementInfo<'_>,
    icon_boxes: &[(f64, f64, f64, f64)],
    placed: &mut Vec<(f64, f64, f64, f64)>,
) {
    let LabelPlacementInfo {
        x,
        y,
        radius_offset,
        text,
        highlight,
        cw,
        ch,
    } = info;
    ctx.save();
    ctx.set_font("600 10px ui-sans-serif, system-ui, sans-serif");
    ctx.set_text_align("center");
    ctx.set_text_baseline("middle");
    let tw = ctx
        .measure_text(text)
        .map(|m| m.width())
        .unwrap_or(text.len() as f64 * 6.0)
        + 10.0;
    let th = 16.0;

    let make_rect = |cx: f64, top: f64| -> (f64, f64, f64, f64) {
        let half = tw * 0.5;
        let px = cx.clamp(half + 4.0, (cw - half - 4.0).max(half + 4.0));
        let py = top.clamp(4.0, (ch - th - 4.0).max(4.0));
        (px - half, py, tw, th)
    };

    let below = y + radius_offset;
    let above = y - radius_offset - th;
    let side = radius_offset + tw * 0.5 + 4.0;
    let candidates = [
        make_rect(x, below),
        make_rect(x, above),
        make_rect(x + side, y - th * 0.5),
        make_rect(x - side, y - th * 0.5),
        make_rect(x, below + th + 2.0),
        make_rect(x, above - th - 2.0),
    ];

    let overlap_area = |a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)| -> f64 {
        let ox = (a.0 + a.2 + 2.0).min(b.0 + b.2 + 2.0) - a.0.max(b.0);
        let oy = (a.1 + a.3 + 2.0).min(b.1 + b.3 + 2.0) - a.1.max(b.1);
        if ox > 0.0 && oy > 0.0 { ox * oy } else { 0.0 }
    };

    let mut best_rect = candidates[0];
    if !highlight {
        let mut best_cost = f64::MAX;
        for cand in candidates {
            let label_cost: f64 = placed.iter().map(|&r| overlap_area(cand, r) * 3.0).sum();
            let icon_cost: f64 = icon_boxes.iter().map(|&r| overlap_area(cand, r)).sum();
            let cost = label_cost + icon_cost;
            if cost < best_cost {
                best_cost = cost;
                best_rect = cand;
                if cost == 0.0 {
                    break;
                }
            }
        }
    }
    placed.push(best_rect);

    ctx.set_fill_style_str(if highlight {
        "rgba(180, 83, 9, 0.96)"
    } else {
        "rgba(9, 13, 22, 0.88)"
    });
    ctx.fill_rect(best_rect.0, best_rect.1, best_rect.2, best_rect.3);
    ctx.set_stroke_style_str(if highlight {
        "#fbbf24"
    } else {
        "rgba(255, 255, 255, 0.18)"
    });
    ctx.set_line_width(1.0);
    ctx.stroke_rect(best_rect.0, best_rect.1, best_rect.2, best_rect.3);
    ctx.set_fill_style_str(if highlight { "#fffbeb" } else { "#f8fafc" });
    let _ = ctx.fill_text(
        text,
        best_rect.0 + best_rect.2 * 0.5,
        best_rect.1 + best_rect.3 * 0.5 + 0.5,
    );
    ctx.restore();
}

fn draw_pin_badge(ctx: &CanvasRenderingContext2d, x: f64, y: f64, label: &str) {
    ctx.save();
    ctx.begin_path();
    let _ = ctx.arc(x, y, 10.5, 0.0, std::f64::consts::TAU);
    ctx.set_fill_style_str("#f59e0b");
    ctx.fill();
    ctx.set_stroke_style_str("#fffbeb");
    ctx.set_line_width(1.8);
    ctx.stroke();
    ctx.set_fill_style_str("#0f172a");
    ctx.set_font("800 9.5px ui-sans-serif, system-ui, sans-serif");
    ctx.set_text_align("center");
    ctx.set_text_baseline("middle");
    let _ = ctx.fill_text(label, x, y + 0.5);
    ctx.restore();
}

fn biome_ring_color(biome: BiomeId) -> &'static str {
    match biome {
        BiomeId::Ocean => "#38bdf8",
        BiomeId::Coast => "#2dd4bf",
        BiomeId::Polar => "#bae6fd",
        BiomeId::Desert => "#f59e0b",
        BiomeId::Volcanic => "#f97316",
        BiomeId::Forest => "#4ade80",
    }
}
