use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::catalog::BiomeId;
use crate::mandelbrot::{ViewportWarp, VisualViewport};
use crate::prng::Sha256Rng;
use crate::topology::{
    SpherePoint, TORUS_MIN_DISTANCE, TorusPoint, squared_length, torus_distance_sq, torus_sites,
    unit_random,
};
use crate::world::{L3_COUNT, PlacedDistrict, PlacedLand, World};

#[derive(Debug, Clone, Copy)]
pub struct TerrainRequest {
    pub width: u32,
    pub height: u32,
    pub terrain: PeriodicTerrain,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContourSegment {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub level: u8,
    pub is_major: bool,
}

#[derive(Debug, Clone)]
pub struct TerrainBuffer {
    pub width: u32,
    pub height: u32,
    /// Premultiplied-free RGBA8 pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
    /// Extracted Marching Squares topographic/bathymetry contour segments.
    pub contours: Vec<ContourSegment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteEdge {
    pub x0: f32,
    pub y0: f32,
    pub cx: f32,
    pub cy: f32,
    pub x1: f32,
    pub y1: f32,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Footprint {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub angle: f32,
    pub color_idx: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoronoiZoneGeom {
    pub b_idx: u8,
    /// Voronoi site and emblem position in the unit tile.
    pub cx: f32,
    pub cy: f32,
    /// Convex vertices in the site's local lift. They can extend past the unit tile.
    pub polygon: Vec<[f32; 2]>,
    /// Procedural micro-features (buildings, reef heads, tents, ice blocks) inside this polygon.
    pub footprints: Vec<Footprint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Level3MapGeom {
    pub zones: Vec<VoronoiZoneGeom>,
    /// Shared Voronoi boundary segments rendered as OSM streets / nautical lanes / trails.
    pub roads: Vec<RouteEdge>,
    /// Optional winding river, channel, or lava stream crossing the district.
    pub waterway: Vec<[f32; 2]>,
}

/// Fast deterministic 2D value noise for coastal micro-detail.
fn hash2d(ix: i32, iy: i32) -> f64 {
    let mut n = (ix.wrapping_mul(374_761_393)).wrapping_add(iy.wrapping_mul(668_265_263)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    f64::from(n ^ (n >> 16)) / f64::from(u32::MAX)
}

fn value_noise(x: f64, y: f64) -> f64 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - f64::from(ix);
    let fy = y - f64::from(iy);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let a = hash2d(ix, iy);
    let b = hash2d(ix + 1, iy);
    let c = hash2d(ix, iy + 1);
    let d = hash2d(ix + 1, iy + 1);

    let top = a + (b - a) * ux;
    let bot = c + (d - c) * ux;
    top + (bot - top) * uy
}

fn fbm(x: f64, y: f64) -> f64 {
    let mut amp = 0.55;
    let mut freq = 1.0;
    let mut sum = 0.0;
    for _ in 0..3 {
        sum += amp * (value_noise(x * freq, y * freq) - 0.5);
        freq *= 2.07;
        amp *= 0.48;
    }
    sum
}

/// Evaluates smooth Mandelbrot + orbit-trap elevation in `[0.0, 1.0]`.
/// Returns `(inside, elevation)`.
fn eval_elevation(cr: f64, ci: f64, max_iter: u32, perturb: (f64, f64)) -> (bool, f64) {
    let mut zr = perturb.0;
    let mut zi = perturb.1;
    let mut zr2 = zr * zr;
    let mut zi2 = zi * zi;
    let mut min_trap = 1e9_f64;

    for iter in 0..max_iter {
        if zr2 + zi2 > 16.0 {
            let mag = (zr2 + zi2).sqrt().max(1.0001);
            let smooth = f64::from(iter) + 1.0 - mag.log2().max(1e-6).log2();
            let base = (smooth / (f64::from(max_iter) * 0.56))
                .clamp(0.0, 1.0)
                .powf(0.56);
            let micro = fbm(cr * 11.0, ci * 11.0) * 0.06;
            return (false, (base + micro).clamp(0.0, 1.0));
        }
        zi = 2.0 * zr * zi + ci;
        zr = zr2 - zi2 + cr;
        zr2 = zr * zr;
        zi2 = zi * zi;

        let radial = (zr2 + zi2).sqrt();
        let trap = (zr - 0.15)
            .abs()
            .min((zi + 0.10).abs())
            .min((radial - 0.55).abs());
        if trap < min_trap {
            min_trap = trap;
        }
    }

    let base = (1.0 - min_trap * 2.1).clamp(0.0, 1.0);
    let micro = fbm(cr * 14.0, ci * 14.0) * 0.10;
    (true, (base + micro).clamp(0.0, 1.0))
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f64) -> [u8; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        (f64::from(a[0]) + (f64::from(b[0]) - f64::from(a[0])) * k) as u8,
        (f64::from(a[1]) + (f64::from(b[1]) - f64::from(a[1])) * k) as u8,
        (f64::from(a[2]) + (f64::from(b[2]) - f64::from(a[2])) * k) as u8,
    ]
}

fn ramp_color(inside: bool, elev: f64, biome: Option<BiomeId>) -> [u8; 3] {
    match biome {
        None => {
            // Level 1 World Globe (OSM Outdoors + OpenSeaMap bathymetry)
            if inside {
                if elev < 0.28 {
                    lerp_rgb([64, 134, 78], [108, 166, 94], elev / 0.28)
                } else if elev < 0.58 {
                    lerp_rgb([108, 166, 94], [184, 186, 114], (elev - 0.28) / 0.30)
                } else if elev < 0.80 {
                    lerp_rgb([184, 186, 114], [164, 132, 102], (elev - 0.58) / 0.22)
                } else {
                    lerp_rgb([164, 132, 102], [242, 246, 250], (elev - 0.80) / 0.20)
                }
            } else if elev < 0.34 {
                lerp_rgb([12, 42, 82], [24, 92, 148], elev / 0.34)
            } else if elev < 0.58 {
                lerp_rgb([24, 92, 148], [52, 162, 194], (elev - 0.34) / 0.24)
            } else if elev < 0.68 {
                lerp_rgb([52, 162, 194], [136, 214, 214], (elev - 0.58) / 0.10)
            } else if elev < 0.77 {
                lerp_rgb([234, 216, 168], [188, 194, 128], (elev - 0.68) / 0.09)
            } else {
                lerp_rgb([108, 166, 94], [64, 134, 78], (elev - 0.77) / 0.23)
            }
        }
        Some(BiomeId::Ocean) => {
            if elev < 0.35 {
                lerp_rgb([8, 32, 68], [14, 74, 126], elev / 0.35)
            } else if elev < 0.72 {
                lerp_rgb([14, 74, 126], [24, 144, 182], (elev - 0.35) / 0.37)
            } else {
                lerp_rgb([24, 144, 182], [116, 216, 218], (elev - 0.72) / 0.28)
            }
        }
        Some(BiomeId::Coast) => {
            if elev < 0.42 {
                lerp_rgb([18, 108, 152], [68, 192, 204], elev / 0.42)
            } else if elev < 0.60 {
                lerp_rgb([238, 220, 168], [218, 196, 136], (elev - 0.42) / 0.18)
            } else {
                lerp_rgb([96, 162, 92], [58, 124, 72], (elev - 0.60) / 0.40)
            }
        }
        Some(BiomeId::Polar) => {
            if elev < 0.30 {
                lerp_rgb([26, 76, 122], [86, 154, 198], elev / 0.30)
            } else if elev < 0.68 {
                lerp_rgb([168, 208, 236], [226, 240, 250], (elev - 0.30) / 0.38)
            } else {
                lerp_rgb([226, 240, 250], [248, 252, 255], (elev - 0.68) / 0.32)
            }
        }
        Some(BiomeId::Desert) => {
            if elev < 0.30 {
                lerp_rgb([156, 98, 52], [198, 142, 78], elev / 0.30)
            } else if elev < 0.72 {
                lerp_rgb([198, 142, 78], [234, 194, 128], (elev - 0.30) / 0.42)
            } else {
                lerp_rgb([234, 194, 128], [248, 232, 186], (elev - 0.72) / 0.28)
            }
        }
        Some(BiomeId::Volcanic) => {
            if elev < 0.35 {
                lerp_rgb([30, 27, 26], [62, 56, 52], elev / 0.35)
            } else if elev < 0.74 {
                lerp_rgb([62, 56, 52], [104, 76, 62], (elev - 0.35) / 0.39)
            } else {
                lerp_rgb([188, 66, 18], [250, 156, 42], (elev - 0.74) / 0.26)
            }
        }
        Some(BiomeId::Forest) => {
            if elev < 0.30 {
                lerp_rgb([66, 128, 74], [116, 168, 96], elev / 0.30)
            } else if elev < 0.72 {
                lerp_rgb([116, 168, 96], [178, 196, 122], (elev - 0.30) / 0.42)
            } else {
                lerp_rgb([178, 196, 122], [218, 206, 162], (elev - 0.72) / 0.28)
            }
        }
    }
}

/// Renders hillshaded fractal terrain RGBA pixels + Marching Squares contour polylines.
pub struct GlobeTerrain(VisualViewport);

impl GlobeTerrain {
    pub fn new(viewport: ViewportWarp) -> Self {
        Self(viewport.visual())
    }

    fn sample(&self, [x, y, z]: SpherePoint) -> (bool, f64) {
        let (cr, ci) = self.0.point(
            0.54 * x + 0.19 * z + 0.16 * y * z,
            0.55 * y - 0.23 * z + 0.18 * x * z,
        );
        eval_elevation(
            cr,
            ci,
            42,
            (
                self.0.orbit_start.0 + 0.25 * z,
                self.0.orbit_start.1 - 0.18 * x,
            ),
        )
    }

    pub(crate) fn elevation(&self, point: SpherePoint) -> f64 {
        self.sample(point).1
    }

    pub(crate) fn scores(&self, point: SpherePoint) -> (f64, f64) {
        let mut sum = 0.0;
        let mut low = 1.0_f64;
        let mut high = 0.0_f64;
        for axis in 0..3 {
            for offset in [-0.08, 0.0, 0.08] {
                let mut nearby = point;
                nearby[axis] += offset;
                let norm = squared_length(nearby).sqrt();
                let (inside, height) = self.sample(nearby.map(|component| component / norm));
                sum += height + if inside { 1.0 } else { 0.0 };
                low = low.min(height);
                high = high.max(height);
            }
        }
        (sum, high - low)
    }

    pub fn surface(&self, point: SpherePoint) -> ([u8; 3], f64) {
        let (inside, elevation) = self.sample(point);
        (ramp_color(inside, elevation, None), elevation)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PeriodicTerrain {
    viewport: VisualViewport,
    anchor: [f64; 2],
    phase: TorusPoint,
    biome: BiomeId,
}

pub struct PeriodicTerrainInfo<'a> {
    pub world: &'a World,
    pub land: &'a PlacedLand,
    /// The district and zone indices for L4. L2 uses the land alone.
    pub scene: Option<[u8; 2]>,
}

impl PeriodicTerrain {
    pub fn new(info: PeriodicTerrainInfo<'_>) -> Self {
        let PeriodicTerrainInfo { world, land, scene } = info;
        let mut path = vec![land.r_idx];
        path.extend(scene.into_iter().flatten());
        let mut rng = Sha256Rng::from_domain_seed(
            "fractal-atlas:v2:periodic-terrain",
            &format!("{}|{}", world.salt(), hex::encode(path)),
        );
        let [x, y, z] = land.position;
        Self {
            viewport: world.viewport().visual(),
            anchor: [x * 0.13 + z * 0.06, y * 0.13 - z * 0.06],
            phase: [unit_random(&mut rng), unit_random(&mut rng)],
            biome: land.biome,
        }
    }

    /// Torus embedding through both unit circles, including for derivative samples.
    pub fn sample(self, [u, v]: TorusPoint) -> (bool, f64) {
        let (su, cu) = (TAU * (u.rem_euclid(1.0) + self.phase[0])).sin_cos();
        let (sv, cv) = (TAU * (v.rem_euclid(1.0) + self.phase[1])).sin_cos();
        let (cr, ci) = self.viewport.point(
            self.anchor[0] + 0.17 * cu + 0.13 * sv + 0.08 * su * cv,
            self.anchor[1] + 0.17 * cv - 0.13 * su + 0.08 * cu * sv,
        );
        let (inside, height) = eval_elevation(cr, ci, 65, self.viewport.orbit_start);
        let texture = 0.06 * fbm(20.0 * cu + 10.0 * sv, 20.0 * cv - 10.0 * su);
        (inside, (height + texture).clamp(0.0, 1.0))
    }
}

pub fn render_fractal_terrain(req: TerrainRequest) -> TerrainBuffer {
    let w = req.width.max(16) as usize;
    let h = req.height.max(16) as usize;
    let mut elev_field = vec![0.0_f32; w * h];
    let mut inside_field = vec![false; w * h];

    for py in 0..h {
        for px in 0..w {
            let (inside, elev) = req
                .terrain
                .sample([(px as f64 + 0.5) / w as f64, (py as f64 + 0.5) / h as f64]);
            let idx = py * w + px;
            elev_field[idx] = elev as f32;
            inside_field[idx] = inside;
        }
    }

    // Directional hillshading (NW sun: azimuth 315 deg, altitude 45 deg).
    const SUN_X: f32 = -0.50;
    const SUN_Y: f32 = -0.50;
    const SUN_Z: f32 = 0.707;
    const RELIEF: f32 = 3.2;

    let mut rgba = vec![255_u8; w * h * 4];
    for py in 0..h {
        let y0 = (py + h - 1) % h;
        let y1 = (py + 1) % h;
        for px in 0..w {
            let x0 = (px + w - 1) % w;
            let x1 = (px + 1) % w;

            let idx = py * w + px;
            let dz_dx = (elev_field[py * w + x1] - elev_field[py * w + x0]) * RELIEF;
            let dz_dy = (elev_field[y1 * w + px] - elev_field[y0 * w + px]) * RELIEF;

            let nx = -dz_dx;
            let ny = -dz_dy;
            let nz = 1.0_f32;
            let inv_len = (nx * nx + ny * ny + nz * nz).sqrt().recip();
            let dot = (nx * SUN_X + ny * SUN_Y + nz * SUN_Z) * inv_len;
            // Subtle cartographic contrast centered around 1.0
            let shade = (0.76 + dot * 0.42).clamp(0.68, 1.18);

            let base = ramp_color(
                inside_field[idx],
                f64::from(elev_field[idx]),
                Some(req.terrain.biome),
            );
            let out = idx * 4;
            rgba[out] = (f32::from(base[0]) * shade).clamp(0.0, 255.0) as u8;
            rgba[out + 1] = (f32::from(base[1]) * shade).clamp(0.0, 255.0) as u8;
            rgba[out + 2] = (f32::from(base[2]) * shade).clamp(0.0, 255.0) as u8;
            rgba[out + 3] = 255;
        }
    }

    // Duplicate the first row and column at the far boundaries so contours join.
    let cw = w.min(96);
    let ch = h.min(96);
    let mut grid = Vec::with_capacity((cw + 1) * (ch + 1));
    for gy in 0..=ch {
        for gx in 0..=cw {
            let (_, height) = req
                .terrain
                .sample([(gx % cw) as f64 / cw as f64, (gy % ch) as f64 / ch as f64]);
            grid.push(height as f32);
        }
    }
    let contours = extract_contours(&grid, cw + 1, ch + 1);

    TerrainBuffer {
        width: w as u32,
        height: h as u32,
        rgba,
        contours,
    }
}

/// Marching Squares contour extractor returning normalized `[0, 1]` segments.
pub fn extract_contours(grid: &[f32], gw: usize, gh: usize) -> Vec<ContourSegment> {
    const THRESHOLDS: [f32; 7] = [0.22, 0.34, 0.46, 0.58, 0.68, 0.78, 0.88];

    let mut segments = Vec::new();
    let inv_w = 1.0 / (gw.saturating_sub(1).max(1) as f32);
    let inv_h = 1.0 / (gh.saturating_sub(1).max(1) as f32);

    for (lvl_idx, &iso) in THRESHOLDS.iter().enumerate() {
        let is_major = lvl_idx == 2 || lvl_idx == 4;
        for y in 0..gh.saturating_sub(1) {
            for x in 0..gw.saturating_sub(1) {
                let v0 = grid[y * gw + x];
                let v1 = grid[y * gw + x + 1];
                let v2 = grid[(y + 1) * gw + x + 1];
                let v3 = grid[(y + 1) * gw + x];

                let mask = u8::from(v0 >= iso)
                    | (u8::from(v1 >= iso) << 1)
                    | (u8::from(v2 >= iso) << 2)
                    | (u8::from(v3 >= iso) << 3);
                if mask == 0 || mask == 15 {
                    continue;
                }

                let interp = |va: f32, vb: f32| -> f32 {
                    let denom = vb - va;
                    if denom.abs() < 1e-6 {
                        0.5
                    } else {
                        ((iso - va) / denom).clamp(0.0, 1.0)
                    }
                };

                let fx = x as f32;
                let fy = y as f32;
                let top = [(fx + interp(v0, v1)) * inv_w, fy * inv_h];
                let right = [(fx + 1.0) * inv_w, (fy + interp(v1, v2)) * inv_h];
                let bottom = [(fx + interp(v3, v2)) * inv_w, (fy + 1.0) * inv_h];
                let left = [fx * inv_w, (fy + interp(v0, v3)) * inv_h];

                let mut push_seg = |a: [f32; 2], b: [f32; 2]| {
                    segments.push(ContourSegment {
                        x0: a[0],
                        y0: a[1],
                        x1: b[0],
                        y1: b[1],
                        level: lvl_idx as u8,
                        is_major,
                    });
                };

                match mask {
                    1 | 14 => push_seg(left, top),
                    2 | 13 => push_seg(top, right),
                    3 | 12 => push_seg(left, right),
                    4 | 11 => push_seg(right, bottom),
                    5 => {
                        push_seg(left, top);
                        push_seg(right, bottom);
                    }
                    6 | 9 => push_seg(top, bottom),
                    7 | 8 => push_seg(left, bottom),
                    10 => {
                        push_seg(top, right);
                        push_seg(left, bottom);
                    }
                    _ => {}
                }
            }
        }
    }
    segments
}

/// Builds a clean OSM-style regional road/shipping graph between the 16 Level 2 districts.
pub fn generate_level2_routes(
    universe_salt: &str,
    r_idx: u8,
    districts: &[PlacedDistrict],
) -> Vec<RouteEdge> {
    let mut rng = Sha256Rng::from_domain_seed(
        "fractal-atlas:v2:l2routes",
        &format!("{}|R{r_idx:02}", World::normalize_salt(universe_salt)),
    );
    let mut edges = Vec::new();
    for (i, a) in districts.iter().enumerate() {
        for b in &districts[i + 1..] {
            let distance = torus_distance_sq(a.position, b.position);
            // The relative neighborhood graph is connected and favors local routes.
            let primary = !districts.iter().any(|c| {
                torus_distance_sq(a.position, c.position) < distance
                    && torus_distance_sq(b.position, c.position) < distance
            });
            if !primary && (distance > 0.26_f64.powi(2) || rng.next_usize(3) != 0) {
                continue;
            }

            let [ax, ay] = a.position;
            let [dx, dy] = crate::topology::torus_delta(a.position, b.position);
            let bend = (unit_random(&mut rng) - 0.5) * 0.32;
            edges.push(RouteEdge {
                x0: ax as f32,
                y0: ay as f32,
                cx: (ax + dx * 0.5 - dy * bend) as f32,
                cy: (ay + dy * 0.5 + dx * bend) as f32,
                x1: (ax + dx) as f32,
                y1: (ay + dy) as f32,
                primary,
            });
        }
    }
    edges
}

/// Clips a convex polygon against the half-plane `dot(p - origin, normal) <= 0`.
fn clip_half_plane(poly: &[TorusPoint], offset: TorusPoint) -> Vec<TorusPoint> {
    let Some(&last) = poly.last() else {
        return Vec::new();
    };
    let limit = squared_length(offset) * 0.5;
    let signed_distance = |p: TorusPoint| p[0] * offset[0] + p[1] * offset[1] - limit;
    let mut out = Vec::with_capacity(poly.len() + 1);
    let mut prev = last;
    let mut prev_d = signed_distance(prev);
    for &curr in poly {
        let curr_d = signed_distance(curr);
        if (prev_d <= 0.0) != (curr_d <= 0.0) {
            let t = prev_d / (prev_d - curr_d);
            out.push(std::array::from_fn(|axis| {
                prev[axis] + (curr[axis] - prev[axis]) * t
            }));
        }
        if curr_d <= 0.0 {
            out.push(curr);
        }
        prev = curr;
        prev_d = curr_d;
    }
    out
}

fn periodic_cell(sites: &[TorusPoint], i: usize) -> Vec<TorusPoint> {
    // Work in the lift centered at this site. Its own four axial images
    // already bound the cell to this square.
    let [u, v] = sites[i];
    let mut poly = vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
    for (j, &[x, y]) in sites.iter().enumerate() {
        if i == j {
            continue;
        }
        for dv in [-1.0, 0.0, 1.0] {
            for du in [-1.0, 0.0, 1.0] {
                let offset = [x - u + du, y - v + dv];
                poly = clip_half_plane(&poly, offset);
            }
        }
    }
    poly
}

fn polygon_centroid(poly: &[TorusPoint]) -> TorusPoint {
    let mut area_twice = 0.0;
    let mut moment = [0.0, 0.0];
    for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        let cross = a[0] * b[1] - a[1] * b[0];
        area_twice += cross;
        moment[0] += (a[0] + b[0]) * cross;
        moment[1] += (a[1] + b[1]) * cross;
    }
    moment.map(|component| component / (3.0 * area_twice))
}

/// Generates periodic Voronoi zones, street borders, and waterways for L3.
pub fn generate_level3_map(info: Level3MapInfo<'_>) -> Level3MapGeom {
    let Level3MapInfo {
        universe_salt,
        r_idx,
        d_idx,
        biome,
    } = info;
    let salt = World::normalize_salt(universe_salt);
    let mut rng = Sha256Rng::from_domain_seed(
        "fractal-atlas:v2:l3voronoi",
        &format!("{salt}|R{r_idx:02}|D{d_idx:02}"),
    );
    let mut sites = torus_sites(&mut rng, L3_COUNT);
    // One partial Lloyd step evens out extreme cells while keeping organic variation.
    let shifts: Vec<_> = (0..sites.len())
        .map(|i| polygon_centroid(&periodic_cell(&sites, i)))
        .collect();
    for (i, shift) in shifts.into_iter().enumerate() {
        let proposal =
            std::array::from_fn(|axis| (sites[i][axis] + 0.45 * shift[axis]).rem_euclid(1.0));
        if sites.iter().enumerate().all(|(j, &other)| {
            i == j || torus_distance_sq(other, proposal) >= TORUS_MIN_DISTANCE.powi(2)
        }) {
            sites[i] = proposal;
        }
    }

    let mut zones = Vec::with_capacity(L3_COUNT);
    let mut roads = Vec::new();
    for (i, &[u, v]) in sites.iter().enumerate() {
        let poly: Vec<_> = periodic_cell(&sites, i)
            .into_iter()
            .map(|[x, y]| [(x + u) as f32, (y + v) as f32])
            .collect();
        let [cx, cy] = [u as f32, v as f32];
        for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            // Adjacent cells traverse the shared edge in opposite directions.
            if (if dx.abs() >= dy.abs() { dx } else { dy }) > 1e-6 {
                roads.push(RouteEdge {
                    x0: a[0],
                    y0: a[1],
                    cx: (a[0] + b[0]) * 0.5,
                    cy: (a[1] + b[1]) * 0.5,
                    x1: b[0],
                    y1: b[1],
                    primary: dx.hypot(dy) > 0.18,
                });
            }
        }

        let footprints = (0..(3 + rng.next_usize(4)))
            .filter_map(|_| {
                let x = cx + ((unit_random(&mut rng) - 0.5) * 0.15) as f32;
                let y = cy + ((unit_random(&mut rng) - 0.5) * 0.14) as f32;
                point_in_polygon(x, y, &poly).then(|| Footprint {
                    x,
                    y,
                    w: (0.014 + unit_random(&mut rng) * 0.025) as f32,
                    h: (0.012 + unit_random(&mut rng) * 0.022) as f32,
                    angle: (unit_random(&mut rng) * TAU) as f32,
                    color_idx: rng.next_usize(6) as u8,
                })
            })
            .collect();
        zones.push(VoronoiZoneGeom {
            b_idx: i as u8,
            cx,
            cy,
            polygon: poly,
            footprints,
        });
    }

    let has_waterway = matches!(
        biome,
        BiomeId::Forest | BiomeId::Coast | BiomeId::Ocean | BiomeId::Volcanic
    ) || rng.next_usize(2) == 0;
    let waterway = if has_waterway {
        let base = unit_random(&mut rng);
        let phase = TAU * unit_random(&mut rng);
        (0..=64)
            .map(|step| {
                let t = f64::from(step) / 64.0;
                let angle = TAU * t.rem_euclid(1.0) + phase;
                [
                    t as f32,
                    (base + 0.15 * angle.sin() + 0.045 * (3.0 * angle).cos()) as f32,
                ]
            })
            .collect()
    } else {
        Vec::new()
    };

    Level3MapGeom {
        zones,
        roads,
        waterway,
    }
}

pub struct Level3MapInfo<'a> {
    pub universe_salt: &'a str,
    pub r_idx: u8,
    pub d_idx: u8,
    pub biome: BiomeId,
}

/// Ray-casting point-in-polygon check for exact Level 3 Voronoi zone hit-testing.
pub fn point_in_polygon(x: f32, y: f32, poly: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        let intersects =
            ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi + 1e-12) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}
