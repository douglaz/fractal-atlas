use crate::prng::Sha256Rng;

const FRAC_BITS: u32 = 56;
const ONE: i128 = 1_i128 << FRAC_BITS;

pub use crate::world::L1_COUNT;

/// World-seeded coefficients for the sphere and periodic terrain embeddings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewportWarp {
    re_center: i128,
    im_center: i128,
    re_x: i128,
    re_y: i128,
    im_x: i128,
    im_y: i128,
    z0r: i128,
    z0i: i128,
}

impl ViewportWarp {
    pub(crate) fn from_salt(salt: &str) -> Self {
        let mut rng = Sha256Rng::from_domain_seed("fractal-atlas:v2:viewport", salt);
        let mut signed =
            |max: usize| (rng.next_usize(max * 2 + 1) as i128 - max as i128) * ONE / 1000;
        let re_center = -650 * ONE / 1000 + signed(290);
        let im_center = signed(260);
        let re_y = signed(1050);
        let im_x = -re_y + signed(260);
        let re_x = 2800 * ONE / 1000 + signed(460);
        let im_y = 2220 * ONE / 1000 + signed(340);
        let z0r = signed(380);
        let z0i = signed(380);
        let flip = if rng.next_usize(2) == 0 { 1 } else { -1 };
        Self {
            re_center,
            im_center,
            re_x: re_x * flip,
            re_y,
            im_x: im_x * flip,
            im_y,
            z0r,
            z0i,
        }
    }

    pub(crate) fn visual(self) -> VisualViewport {
        let to_f64 = |n: i128| n as f64 / ONE as f64;
        VisualViewport {
            center: [to_f64(self.re_center), to_f64(self.im_center)],
            x_axis: [to_f64(self.re_x), to_f64(self.im_x)],
            y_axis: [to_f64(self.re_y), to_f64(self.im_y)],
            orbit_start: (to_f64(self.z0r), to_f64(self.z0i)),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct VisualViewport {
    center: [f64; 2],
    x_axis: [f64; 2],
    y_axis: [f64; 2],
    pub orbit_start: (f64, f64),
}

impl VisualViewport {
    pub(crate) fn point(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.center[0] + x * self.x_axis[0] + y * self.y_axis[0],
            self.center[1] + x * self.x_axis[1] + y * self.y_axis[1],
        )
    }
}
