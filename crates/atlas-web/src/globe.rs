use atlas_core::GlobeTerrain;

use crate::camera::Quaternion;

pub fn rasterize(terrain: &GlobeTerrain, orientation: Quaternion, size: u32) -> Vec<u8> {
    let n = size as usize;
    let mut surface = vec![None; n * n];
    let mut rgba = vec![0; n * n * 4];
    let inverse = orientation.inverse();
    let coordinate = |pixel| (f64::from(pixel) + 0.5) * 2.0 / f64::from(size) - 1.0;
    for py in 0..size {
        let y = -coordinate(py);
        for px in 0..size {
            let x = coordinate(px);
            let xy_sq = x * x + y * y;
            if xy_sq >= 1.0 {
                continue;
            }
            let z = (1.0 - xy_sq).sqrt();
            let world = inverse.rotate([x, y, z]);
            let (rgb, elevation) = terrain.surface(world);

            // Equal small-circle bands on all three axes give the globe a moving reference.
            let graticule = world.into_iter().fold(0.0_f64, |alpha, axis| {
                let distance = (axis - (axis * 2.0).round() * 0.5).abs();
                let ink = 1.0 - (distance * f64::from(size) * 0.58).clamp(0.0, 1.0);
                alpha.max(ink)
            });
            let index = py as usize * n + px as usize;
            surface[index] = Some((rgb, elevation, z, graticule));
        }
    }

    for (index, sample) in surface.iter().enumerate() {
        let Some((rgb, elevation, z, graticule)) = *sample else {
            continue;
        };
        let neighbor = |dx: isize, dy: isize| {
            let x = (index % n).saturating_add_signed(dx).min(n - 1);
            let y = (index / n).saturating_add_signed(dy).min(n - 1);
            surface[y * n + x].map_or(elevation, |sample| sample.1)
        };
        let dx = neighbor(1, 0) - neighbor(-1, 0);
        let dy = neighbor(0, 1) - neighbor(0, -1);
        let x = coordinate((index % n) as u32);
        let y = -coordinate((index / n) as u32);
        let light = (-0.38 * x + 0.48 * y + 0.79 * z).max(0.0);
        let shade = (0.35 + 0.34 * light + 0.30 * (dx + dy)).clamp(0.24, 0.76);
        let rim = 0.29 * (1.0 - z).powi(4);
        let ink = 0.065 * graticule * z.sqrt();
        for (channel, air) in [106.0, 186.0, 233.0].into_iter().enumerate() {
            let lit = (f64::from(rgb[channel]) * shade).clamp(0.0, 255.0);
            rgba[index * 4 + channel] = (lit + (air - lit) * (rim + ink)) as u8;
        }
        rgba[index * 4 + 3] = (z * z * f64::from(size) * 0.5).min(1.0).mul_add(255.0, 0.0) as u8;
    }
    rgba
}
