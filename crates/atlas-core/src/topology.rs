use std::f64::consts::TAU;

use crate::prng::Sha256Rng;

pub type SpherePoint = [f64; 3];
pub type TorusPoint = [f64; 2];

pub const SPHERE_MIN_CHORD: f64 = 0.51;
pub const TORUS_MIN_DISTANCE: f64 = 0.13;

/// Displacement from one site to the closest periodic image of the other.
pub fn torus_delta(from: TorusPoint, to: TorusPoint) -> TorusPoint {
    std::array::from_fn(|axis| {
        let delta = to[axis] - from[axis];
        delta - delta.round()
    })
}

pub(crate) fn torus_distance_sq(a: TorusPoint, b: TorusPoint) -> f64 {
    squared_length(torus_delta(a, b))
}

pub(crate) fn squared_length<const N: usize>(point: [f64; N]) -> f64 {
    point
        .into_iter()
        .map(|component| component * component)
        .sum()
}

pub(crate) fn unit_random(rng: &mut Sha256Rng) -> f64 {
    f64::from(rng.next_u32()) / 4_294_967_296.0
}

pub(crate) fn sphere_random(rng: &mut Sha256Rng) -> SpherePoint {
    let z = 2.0 * unit_random(rng) - 1.0;
    let (sin, cos) = (TAU * unit_random(rng)).sin_cos();
    let radius = (1.0 - z * z).sqrt();
    [radius * cos, radius * sin, z]
}

pub(crate) fn sphere_sites(rng: &mut Sha256Rng, count: usize) -> Vec<SpherePoint> {
    let mut sites = Vec::with_capacity(count);
    for _ in 0..count {
        let separation = |point: SpherePoint| {
            sites
                .iter()
                .map(|&other: &SpherePoint| {
                    squared_length(std::array::from_fn::<_, 3, _>(|axis| {
                        point[axis] - other[axis]
                    }))
                })
                .fold(4.0, f64::min)
        };
        // Before the 16th site, the excluded caps cover at most 15 × 0.51² / 4 of the sphere.
        let point = best_candidate(96, || {
            let point = sphere_random(rng);
            let distance = separation(point);
            (distance >= SPHERE_MIN_CHORD.powi(2)).then_some((point, distance))
        });
        sites.push(point);
    }
    sites
}

pub(crate) fn torus_sites(rng: &mut Sha256Rng, count: usize) -> Vec<TorusPoint> {
    let features: [TorusPoint; 3] = std::array::from_fn(|_| [unit_random(rng), unit_random(rng)]);
    let mut sites = Vec::with_capacity(count);
    for _ in 0..count {
        // Feature neighborhoods get a modest preference without weakening the exclusion radius.
        // At 16 sites the excluded discs cannot cover the full torus.
        let point = best_candidate(20, || {
            let point = [unit_random(rng), unit_random(rng)];
            let distance = sites
                .iter()
                .map(|&other| torus_distance_sq(other, point))
                .fold(0.5, f64::min);
            if distance < TORUS_MIN_DISTANCE.powi(2) {
                return None;
            }
            let feature_distance = features
                .iter()
                .map(|&feature| torus_distance_sq(feature, point))
                .fold(0.5, f64::min);
            let cluster_weight = 1.0 + 1.1 * (1.0 - feature_distance / 0.09).max(0.0);
            Some((point, distance.min(0.09) * cluster_weight))
        });
        sites.push(point);
    }
    sites
}

fn best_candidate<T>(pool: usize, mut candidate: impl FnMut() -> Option<(T, f64)>) -> T {
    let mut best = None;
    for _ in 0..pool {
        if let Some((point, score)) = candidate()
            && best.as_ref().is_none_or(|&(_, other)| score > other)
        {
            best = Some((point, score));
        }
    }
    // A small random pool can miss the free area. Keep sampling in that case.
    best.or_else(|| std::iter::from_fn(|| Some(candidate())).flatten().next())
        .expect("an uncovered part of the domain remains; qed")
        .0
}
