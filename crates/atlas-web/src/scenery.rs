use atlas_core::prng::Sha256Rng;
use atlas_core::{BiomeId, Family, NeighborhoodFamily, VisualDna};
use web_sys::CanvasRenderingContext2d;

use crate::tile::TILE_SIZE;

fn unit_random(rng: &mut Sha256Rng) -> f64 {
    f64::from(rng.next_u32()) / 4_294_967_296.0
}

pub fn draw_regional_scenery(ctx: &CanvasRenderingContext2d, biome: BiomeId, seed: &str) {
    let mut rng = Sha256Rng::from_domain_seed("fractal-atlas:v2:l2scenery", seed);
    ctx.save();
    for _ in 0..42 {
        let x = unit_random(&mut rng) * TILE_SIZE;
        let y = unit_random(&mut rng) * TILE_SIZE;
        match biome {
            BiomeId::Ocean => {
                ctx.set_stroke_style_str("rgba(186, 230, 253, 0.25)");
                ctx.set_line_width(1.2);
                ctx.begin_path();
                ctx.move_to(x - 7.0, y);
                ctx.quadratic_curve_to(x, y - 3.5, x + 7.0, y);
                ctx.stroke();
            }
            BiomeId::Coast => {
                ctx.set_fill_style_str("rgba(254, 243, 199, 0.30)");
                ctx.begin_path();
                let _ = ctx.arc(x, y, 2.2, 0.0, std::f64::consts::TAU);
                ctx.fill();
            }
            BiomeId::Polar => {
                ctx.set_fill_style_str("rgba(255, 255, 255, 0.55)");
                ctx.begin_path();
                ctx.move_to(x, y - 5.0);
                ctx.line_to(x - 3.5, y + 3.0);
                ctx.line_to(x + 3.5, y + 3.0);
                ctx.close_path();
                ctx.fill();
            }
            BiomeId::Desert => {
                ctx.set_stroke_style_str("rgba(146, 64, 14, 0.28)");
                ctx.set_line_width(1.5);
                ctx.begin_path();
                ctx.move_to(x - 8.0, y);
                ctx.quadratic_curve_to(x, y - 4.0, x + 8.0, y);
                ctx.stroke();
            }
            BiomeId::Volcanic => {
                ctx.set_fill_style_str("rgba(251, 146, 60, 0.45)");
                ctx.begin_path();
                let _ = ctx.arc(x, y, 2.0, 0.0, std::f64::consts::TAU);
                ctx.fill();
            }
            BiomeId::Forest => {
                ctx.set_fill_style_str("rgba(22, 101, 52, 0.45)");
                ctx.begin_path();
                let _ = ctx.arc(x, y, 4.0, 0.0, std::f64::consts::TAU);
                ctx.fill();
            }
        }
    }
    ctx.restore();
}

/// Renders rich clipped aerial artwork inside each Level 3 Voronoi cell so every
/// zone is visually unmistakable even without reading its label.
pub fn draw_voronoi_zone_theme(ctx: &CanvasRenderingContext2d, dna: VisualDna, center: [f64; 2]) {
    let Family::Parachute(family) = dna.family else {
        return;
    };
    let [cx, cy] = center;
    let FamilyTheme { width, height, ink } = match dna.biome {
        BiomeId::Ocean => FamilyTheme {
            width: 45.0,
            height: 31.0,
            ink: "#7dd3c7",
        },
        BiomeId::Coast => FamilyTheme {
            width: 43.0,
            height: 26.0,
            ink: "#d3ad79",
        },
        BiomeId::Polar => FamilyTheme {
            width: 38.0,
            height: 27.0,
            ink: "#eef8f7",
        },
        BiomeId::Desert => FamilyTheme {
            width: 43.0,
            height: 28.0,
            ink: "#fce0a7",
        },
        BiomeId::Volcanic => FamilyTheme {
            width: 40.0,
            height: 30.0,
            ink: "#f5a67c",
        },
        BiomeId::Forest => FamilyTheme {
            width: 35.0,
            height: 29.0,
            ink: "#c5dc91",
        },
    };
    let mut rng =
        Sha256Rng::from_domain_seed("fractal-atlas:v2:aerial", &dna.ground_seed.to_string());
    ctx.save();
    let _ = ctx.translate(cx, cy);
    let _ = ctx.rotate(f64::from(dna.tilt).to_radians() * 2.0);
    ctx.set_global_alpha(0.47);
    ctx.set_stroke_style_str(ink);
    ctx.set_fill_style_str(ink);
    ctx.set_line_width(2.4);
    match family {
        NeighborhoodFamily::Galleon
        | NeighborhoodFamily::Submarine
        | NeighborhoodFamily::SubHangar
        | NeighborhoodFamily::Sailboat
        | NeighborhoodFamily::Catamaran
        | NeighborhoodFamily::Boathouse
        | NeighborhoodFamily::WoodPier
        | NeighborhoodFamily::MarketStall
        | NeighborhoodFamily::Drydock
        | NeighborhoodFamily::Boardwalk
        | NeighborhoodFamily::Chalet
        | NeighborhoodFamily::Snowcat
        | NeighborhoodFamily::Icebreaker
        | NeighborhoodFamily::SaunaDeck
        | NeighborhoodFamily::CampTent
        | NeighborhoodFamily::BedouinTent
        | NeighborhoodFamily::Pueblo
        | NeighborhoodFamily::WindTower
        | NeighborhoodFamily::BazaarStall
        | NeighborhoodFamily::ForgeAnvil
        | NeighborhoodFamily::DarkTower
        | NeighborhoodFamily::ChainBridge
        | NeighborhoodFamily::SmelterKiln
        | NeighborhoodFamily::LavaBridge
        | NeighborhoodFamily::Cottage
        | NeighborhoodFamily::Windmill
        | NeighborhoodFamily::Bridge
        | NeighborhoodFamily::Greenhouse => {
            for i in -2..=2 {
                let x = f64::from(i) * width * 0.44;
                let size = 8.0 + rng.next_usize(12) as f64;
                let gap = 9.0 + rng.next_usize(12) as f64;
                ctx.stroke_rect(x - size / 2.0, -height - gap, size, gap);
                ctx.stroke_rect(x - gap / 2.0, height, gap, size);
            }
            ctx.begin_path();
            ctx.move_to(-width - 10.0, -height + 5.0);
            ctx.quadratic_curve_to(-width / 2.0, height + 10.0, width + 15.0, height / 2.0);
            ctx.stroke();
        }
        NeighborhoodFamily::SeaDome
        | NeighborhoodFamily::DivingBell
        | NeighborhoodFamily::Igloo
        | NeighborhoodFamily::SundialPlaza
        | NeighborhoodFamily::KilnYard
        | NeighborhoodFamily::RuneCircle
        | NeighborhoodFamily::BrazierCourt
        | NeighborhoodFamily::CrystalSpire
        | NeighborhoodFamily::Gazebo
        | NeighborhoodFamily::Fountain => {
            for i in 1..=4 {
                let offset = f64::from(i) * 7.0;
                ctx.begin_path();
                let _ = ctx.ellipse(
                    0.0,
                    0.0,
                    width * 0.4 + offset,
                    height * 0.4 + offset,
                    0.0,
                    0.0,
                    std::f64::consts::TAU,
                );
                ctx.stroke();
            }
        }
        _ => {
            for i in 0..14 {
                let theta = f64::from(i) * std::f64::consts::TAU / 14.0;
                let spread = 0.74 + rng.next_usize(50) as f64 / 100.0;
                let radius = 3.0 + rng.next_usize(6) as f64;
                ctx.begin_path();
                let _ = ctx.arc(
                    theta.cos() * width * spread,
                    theta.sin() * height * spread,
                    radius,
                    0.0,
                    std::f64::consts::TAU,
                );
                ctx.fill();
            }
        }
    }
    ctx.restore();
}

struct FamilyTheme {
    width: f64,
    height: f64,
    ink: &'static str,
}

pub fn biome_bg(biome: BiomeId) -> &'static str {
    match biome {
        BiomeId::Ocean => "#083358",
        BiomeId::Coast => "#dbc798",
        BiomeId::Polar => "#d8e9f8",
        BiomeId::Desert => "#dca962",
        BiomeId::Volcanic => "#302b28",
        BiomeId::Forest => "#56874e",
    }
}

pub fn biome_voronoi_fills(biome: BiomeId) -> [&'static str; 4] {
    match biome {
        BiomeId::Ocean => ["#0c4a6e", "#075985", "#0e7490", "#155e75"],
        BiomeId::Coast => ["#e6d3a3", "#d8c493", "#7cb376", "#38a3b8"],
        BiomeId::Polar => ["#e0f2fe", "#dbeafe", "#cbd5e1", "#bae6fd"],
        BiomeId::Desert => ["#e4b872", "#d9a65d", "#cfa058", "#eac98b"],
        BiomeId::Volcanic => ["#3f3a36", "#332e2b", "#4a433e", "#292524"],
        BiomeId::Forest => ["#659b59", "#78ad65", "#5a8e51", "#8bb874"],
    }
}

pub fn biome_footprint_colors(biome: BiomeId) -> [&'static str; 6] {
    match biome {
        BiomeId::Ocean => [
            "#fb7185", "#38bdf8", "#a855f7", "#34d399", "#f59e0b", "#94a3b8",
        ],
        BiomeId::Coast => [
            "#c2410c", "#2563eb", "#0d9488", "#d97706", "#f8fafc", "#166534",
        ],
        BiomeId::Polar => [
            "#f8fafc", "#93c5fd", "#dc2626", "#f97316", "#64748b", "#e0f2fe",
        ],
        BiomeId::Desert => [
            "#b45309", "#9a3412", "#d97706", "#dc2626", "#fef3c7", "#15803d",
        ],
        BiomeId::Volcanic => [
            "#1c1917", "#57534e", "#a855f7", "#ea580c", "#7f1d1d", "#94a3b8",
        ],
        BiomeId::Forest => [
            "#c2410c", "#1d4ed8", "#b45309", "#0f766e", "#166534", "#9f1239",
        ],
    }
}
