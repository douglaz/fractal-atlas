use std::collections::{HashMap, HashSet};

use atlas_core::topology::{SPHERE_MIN_CHORD, TORUS_MIN_DISTANCE, TorusPoint, torus_delta};
use atlas_core::{
    AtlasError, BiomeId, Family, GlobeTerrain, L1_COUNT, Level3MapInfo, PeriodicTerrain,
    PeriodicTerrainInfo, RouteStop, Scale, TerrainRequest, VisualDna, World, canonical_route,
    generate_level2_routes, generate_level3_map, point_in_polygon, render_fractal_terrain,
};

fn all_landmarks(world: &World) -> Vec<VisualDna> {
    let mut result = Vec::new();
    for land in world.lands() {
        result.push(land.dna);
        for district in world.districts(land.r_idx).unwrap() {
            result.push(district.dna);
            for zone in world.zones(land.r_idx, district.d_idx).unwrap() {
                result.push(zone.dna);
                let scene = world
                    .objects(land.r_idx, district.d_idx, zone.b_idx)
                    .unwrap();
                result.extend(scene.iter().map(|object| object.dna));
            }
        }
    }
    result
}

#[test]
fn world_seed_changes_layout_and_visual_dna_at_every_level() {
    let home = World::new("home");
    let secret = World::new("secret");
    assert_ne!(home.viewport(), secret.viewport());

    let aligned = home.lands().iter().zip(secret.lands());
    assert!(aligned.clone().all(|(a, b)| a.position != b.position));
    assert!(aligned.filter(|(a, b)| a.biome != b.biome).count() > L1_COUNT / 2);
    let orbit_families = |world: &World| {
        world
            .lands()
            .iter()
            .map(|land| land.dna.family)
            .collect::<HashSet<_>>()
    };
    assert_ne!(orbit_families(&home), orbit_families(&secret));

    let home_dna = all_landmarks(&home);
    let secret_dna = all_landmarks(&secret);
    assert_eq!(home_dna.len(), L1_COUNT * (1 + 16 + 16 * 16 + 16 * 16 * 16));
    let home_set: HashSet<_> = home_dna.iter().collect();
    assert!(secret_dna.iter().all(|dna| !home_set.contains(dna)));
    assert_eq!(home_dna, all_landmarks(&World::new(" home ")));

    let sample_globe = |world: &World| {
        let terrain = GlobeTerrain::new(world.viewport());
        [
            terrain.surface([0.0, 0.0, 1.0]),
            terrain.surface([0.0, 1.0, 0.0]),
        ]
    };
    assert_ne!(sample_globe(&home), sample_globe(&secret));
}

fn assert_families(items: impl IntoIterator<Item = VisualDna>, scale: Scale) {
    let mut groups = HashMap::<_, Vec<VisualDna>>::new();
    for dna in items {
        assert!(Family::for_biome(scale, dna.biome).contains(&dna.family));
        groups.entry(dna.family).or_default().push(dna);
    }
    assert_eq!(groups.len(), 8);
    for group in groups.values() {
        let [a, b] = group.as_slice() else {
            panic!("expected exactly two cousins, got {group:?}");
        };
        assert_eq!(a.biome, b.biome);
        assert_ne!(a.archetype, b.archetype);
        assert_ne!(a.palette_slot, b.palette_slot);
        assert_ne!(a.detail, b.detail);
        let difference = a.primary.hue.abs_diff(b.primary.hue);
        assert!(difference.min(360 - difference) >= 164);
        assert!(a.primary.lightness.abs_diff(b.primary.lightness) >= 16);
    }
}

#[test]
fn siblings_are_balanced_distinct_and_ecologically_valid() {
    for seed in ["planet-mandelbrot", "home", "secret", "glaciär", "ember"] {
        let world = World::new(seed);
        let lands = world.lands();
        assert_eq!(lands.len(), 16);
        assert_families(lands.iter().map(|land| land.dna), Scale::Orbit);
        let biome_counts =
            BiomeId::ALL.map(|biome| lands.iter().filter(|land| land.biome == biome).count());
        assert!(biome_counts.iter().all(|&count| count == 2 || count == 4));
        assert_eq!(biome_counts.iter().filter(|&&count| count == 4).count(), 2);
        for land in lands {
            let biome = land.biome;
            let ecological = |dna: VisualDna| {
                assert_eq!(dna.biome, biome);
                dna
            };
            assert_families(
                world
                    .districts(land.r_idx)
                    .unwrap()
                    .into_iter()
                    .map(|d| ecological(d.dna)),
                Scale::Regional,
            );
            assert_families(
                world
                    .zones(land.r_idx, 3)
                    .unwrap()
                    .into_iter()
                    .map(|z| ecological(z.dna)),
                Scale::Parachute,
            );
            assert_families(
                world
                    .objects(land.r_idx, 3, 10)
                    .unwrap()
                    .into_iter()
                    .map(|o| ecological(o.dna)),
                Scale::Ground,
            );
        }
    }
}

#[test]
fn spherical_lands_are_normalized_and_separated() {
    for seed in ["planet-mandelbrot", "home", "secret", "glaciär", "ember"] {
        let world = World::new(seed);
        for (i, land) in world.lands().iter().enumerate() {
            let square_norm = land.position.iter().map(|value| value * value).sum::<f64>();
            assert!((square_norm - 1.0).abs() < 1e-12);
            for other in &world.lands()[i + 1..] {
                let chord_sq = land
                    .position
                    .iter()
                    .zip(other.position)
                    .map(|(a, b)| (a - b).powi(2))
                    .sum::<f64>();
                assert!(chord_sq >= SPHERE_MIN_CHORD.powi(2), "{seed}: {chord_sq}");
            }
        }
    }
}

fn assert_torus_sites(points: &[TorusPoint]) {
    assert_eq!(points.len(), 16);
    let mut quarter_counts = [0; 16];
    for (i, &[u, v]) in points.iter().enumerate() {
        assert!((0.0..1.0).contains(&u) && (0.0..1.0).contains(&v));
        quarter_counts[(4.0 * u) as usize + 4 * (4.0 * v) as usize] += 1;
        for &other in &points[i + 1..] {
            let [du, dv] = torus_delta([u, v], other);
            assert!(du.hypot(dv) >= TORUS_MIN_DISTANCE - 1e-7);
        }
    }
    assert!(quarter_counts.contains(&0));
    assert!(quarter_counts.iter().any(|&count| count > 1));
}

#[test]
fn lower_levels_use_separated_toroidal_sites_and_shortest_routes() {
    for seed in ["home", "secret", "glaciär", "ember"] {
        let world = World::new(seed);
        for land in &world.lands()[..4] {
            let r = land.r_idx;
            let districts = world.districts(r).unwrap();
            assert_torus_sites(&districts.iter().map(|d| d.position).collect::<Vec<_>>());

            let zones = generate_level3_map(Level3MapInfo {
                universe_salt: world.salt(),
                r_idx: r,
                d_idx: 3,
                biome: land.biome,
            });
            assert_torus_sites(
                &zones
                    .zones
                    .iter()
                    .map(|z| [f64::from(z.cx), f64::from(z.cy)])
                    .collect::<Vec<_>>(),
            );
            let objects = world.objects(r, 3, 5).unwrap();
            assert_torus_sites(&objects.iter().map(|o| o.position).collect::<Vec<_>>());

            let routes = generate_level2_routes(world.salt(), r, &districts);
            assert!(routes.len() >= 15);
            assert!(
                routes
                    .iter()
                    .any(|edge| !(0.0..1.0).contains(&edge.x1) || !(0.0..1.0).contains(&edge.y1))
            );
            assert!(
                routes.iter().all(
                    |edge| (edge.x1 - edge.x0).abs() <= 0.5 && (edge.y1 - edge.y0).abs() <= 0.5
                )
            );
        }
    }
}

#[test]
fn periodic_voronoi_cells_cover_the_torus() {
    for seed in ["home", "glaciär", "ember"] {
        let geometry = generate_level3_map(Level3MapInfo {
            universe_salt: seed,
            r_idx: 0,
            d_idx: 4,
            biome: BiomeId::Coast,
        });
        assert_eq!(geometry.zones.len(), 16);
        let mut areas = Vec::new();
        for zone in &geometry.zones {
            assert!(zone.polygon.len() >= 3);
            assert!(point_in_polygon(zone.cx, zone.cy, &zone.polygon));
            assert!(
                zone.footprints
                    .iter()
                    .all(|fp| point_in_polygon(fp.x, fp.y, &zone.polygon))
            );
            let twice_area = zone
                .polygon
                .iter()
                .zip(zone.polygon.iter().cycle().skip(1))
                .map(|(a, b)| f64::from(a[0]) * f64::from(b[1]) - f64::from(a[1]) * f64::from(b[0]))
                .sum::<f64>();
            assert!(twice_area > 0.02);
            areas.push(twice_area * 0.5);
        }
        areas.sort_by(f64::total_cmp);
        assert!(areas[15] > 1.35 * areas[0]);
        assert!((areas.iter().sum::<f64>() - 1.0).abs() < 1e-6);
        for i in 0..31 {
            for j in 0..29 {
                let x = (i as f32 + 0.31) / 31.0;
                let y = (j as f32 + 0.43) / 29.0;
                let coverage = geometry
                    .zones
                    .iter()
                    .filter(|z| {
                        let [du, dv] = torus_delta(
                            [f64::from(z.cx), f64::from(z.cy)],
                            [f64::from(x), f64::from(y)],
                        );
                        point_in_polygon(z.cx + du as f32, z.cy + dv as f32, &z.polygon)
                    })
                    .count();
                assert_eq!(coverage, 1, "{seed}: ({x}, {y})");
            }
        }
    }
}

#[test]
fn terrain_samples_and_contours_join_at_each_wrap() {
    let world = World::new("home");
    for scene in [None, Some([4, 6])] {
        let terrain = PeriodicTerrain::new(PeriodicTerrainInfo {
            world: &world,
            land: &world.lands()[0],
            scene,
        });
        for i in 0..=96 {
            let t = f64::from(i) / 96.0;
            assert_eq!(terrain.sample([0.0, t]), terrain.sample([1.0, t]));
            assert_eq!(terrain.sample([t, 0.0]), terrain.sample([t, 1.0]));
            for offset in [-1.0 / 1024.0, 1.0 / 1024.0] {
                assert_eq!(
                    terrain.sample([offset, t]),
                    terrain.sample([1.0 + offset, t])
                );
                assert_eq!(
                    terrain.sample([t, offset]),
                    terrain.sample([t, 1.0 + offset])
                );
            }
        }
        let buffer = render_fractal_terrain(TerrainRequest {
            width: 96,
            height: 96,
            terrain,
        });
        assert!(!buffer.contours.is_empty());
        for axis in 0..2 {
            let boundary = |edge: f32| {
                let mut hits = Vec::new();
                for segment in &buffer.contours {
                    for point in [[segment.x0, segment.y0], [segment.x1, segment.y1]] {
                        if (point[axis] - edge).abs() < 1e-6 {
                            hits.push((segment.level, point[1 - axis]));
                        }
                    }
                }
                hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
                hits
            };
            let at_zero = boundary(0.0);
            let at_one = boundary(1.0);
            assert_eq!(at_zero.len(), at_one.len());
            assert!(
                at_zero
                    .iter()
                    .zip(&at_one)
                    .all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 1e-6)
            );
        }
    }
}

#[test]
fn canonical_routes_normalize_and_validate_inputs() {
    let world = World::new(" cafe\u{301}|snow ");
    let default_stop = RouteStop {
        r_idx: 15,
        d_idx: 15,
        b_idx: 15,
        o_idx: 15,
    };
    assert_eq!(world.salt(), "café|snow");
    assert_eq!(world.lands(), World::new("café|snow").lands());
    assert_eq!(
        canonical_route(&world, &[default_stop]).unwrap(),
        "fractal-atlas:v2|u=636166c3a97c736e6f77|r=15.15.15.15"
    );
    assert!(matches!(
        canonical_route(&world, &[]),
        Err(AtlasError::EmptyRoute)
    ));
    let invalid = [
        RouteStop {
            r_idx: 16,
            ..default_stop
        },
        RouteStop {
            d_idx: 16,
            ..default_stop
        },
        RouteStop {
            b_idx: 16,
            ..default_stop
        },
        RouteStop {
            o_idx: 16,
            ..default_stop
        },
    ];
    for (i, stop) in invalid.into_iter().enumerate() {
        assert!(matches!(
            canonical_route(&world, &[stop]),
            Err(AtlasError::SlotOutOfRange { level, .. }) if level == ["L1", "L2", "L3", "L4"][i]
        ));
    }
}
