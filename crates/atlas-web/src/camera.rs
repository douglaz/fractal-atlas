use std::f64::consts::TAU;

use atlas_core::topology::{SpherePoint, TorusPoint};
use js_sys::Math;

#[derive(Clone, Copy, PartialEq)]
pub struct Quaternion {
    vector: SpherePoint,
    scalar: f64,
}

impl Quaternion {
    fn random() -> Self {
        // Shoemake's uniform unit quaternion, including the roll about the view axis.
        let u = Math::random();
        let (a, b) = (TAU * Math::random()).sin_cos();
        let (c, d) = (TAU * Math::random()).sin_cos();
        let near = (1.0 - u).sqrt();
        let far = u.sqrt();
        Self {
            vector: [near * a, near * b, far * c],
            scalar: far * d,
        }
    }

    fn between(from: SpherePoint, to: SpherePoint) -> Self {
        Self {
            vector: cross(from, to),
            scalar: 1.0 + dot(from, to),
        }
        .normalized()
    }

    fn normalized(self) -> Self {
        let norm = (dot(self.vector, self.vector) + self.scalar * self.scalar).sqrt();
        Self {
            vector: self.vector.map(|v| v / norm),
            scalar: self.scalar / norm,
        }
    }

    fn then(self, next: Self) -> Self {
        let mixed = cross(next.vector, self.vector);
        Self {
            vector: std::array::from_fn(|i| {
                next.scalar * self.vector[i] + self.scalar * next.vector[i] + mixed[i]
            }),
            scalar: next.scalar * self.scalar - dot(next.vector, self.vector),
        }
        .normalized()
    }

    pub fn rotate(self, point: SpherePoint) -> SpherePoint {
        let t = cross(self.vector, point).map(|p| 2.0 * p);
        let turn = cross(self.vector, t);
        std::array::from_fn(|i| point[i] + self.scalar * t[i] + turn[i])
    }

    pub fn inverse(self) -> Self {
        Self {
            vector: self.vector.map(|p| -p),
            scalar: self.scalar,
        }
    }
}

fn dot(a: SpherePoint, b: SpherePoint) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: SpherePoint, b: SpherePoint) -> SpherePoint {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[derive(Clone, Copy)]
pub struct TorusCamera {
    pub position: TorusPoint,
    pub angle: f64,
}

impl TorusCamera {
    fn random() -> Self {
        Self {
            position: [Math::random(), Math::random()],
            angle: TAU * Math::random(),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Camera {
    Globe(Quaternion),
    Torus(TorusCamera),
}

impl Camera {
    pub fn parachute(level: u8) -> Self {
        if level == 1 {
            Self::Globe(Quaternion::random())
        } else {
            Self::Torus(TorusCamera::random())
        }
    }

    pub fn drag(&mut self, frame: Frame, from: [f64; 2], to: [f64; 2]) {
        match self {
            Self::Globe(orientation) => {
                *orientation = orientation.then(Quaternion::between(
                    frame.trackball(from),
                    frame.trackball(to),
                ));
            }
            Self::Torus(camera) => {
                let transform = frame.torus(*camera);
                let from = transform.unproject(from);
                let to = transform.unproject(to);
                for axis in 0..2 {
                    camera.position[axis] =
                        (camera.position[axis] + from[axis] - to[axis]).rem_euclid(1.0);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Frame {
    pub width: f64,
    pub height: f64,
}

impl Frame {
    pub fn center(self) -> [f64; 2] {
        [self.width * 0.5, self.height * 0.5]
    }

    pub fn globe_radius(self) -> f64 {
        self.width.min(self.height) * 0.455
    }

    pub fn trackball(self, [px, py]: [f64; 2]) -> SpherePoint {
        let [cx, cy] = self.center();
        let r = self.globe_radius().max(1.0);
        let x = (px - cx) / r;
        let y = (cy - py) / r;
        let planar_sq = x * x + y * y;
        // The hyperbolic continuation keeps dragging responsive outside the disc.
        let z = if planar_sq <= 0.5 {
            (1.0 - planar_sq).sqrt()
        } else {
            0.5 / planar_sq.sqrt()
        };
        let norm = (planar_sq + z * z).sqrt();
        [x / norm, y / norm, z / norm]
    }

    pub fn globe_project(self, [x, y, _]: SpherePoint) -> [f64; 2] {
        let [cx, cy] = self.center();
        let radius = self.globe_radius();
        [cx + radius * x, cy - radius * y]
    }

    pub fn torus(self, camera: TorusCamera) -> TorusTransform {
        let (sin, cos) = camera.angle.sin_cos();
        TorusTransform {
            center: self.center(),
            position: camera.position,
            angle: camera.angle,
            scale: self.width.hypot(self.height) * 0.76,
            sin,
            cos,
        }
    }
}

#[derive(Clone, Copy)]
pub struct TorusTransform {
    pub center: [f64; 2],
    pub position: TorusPoint,
    pub angle: f64,
    pub scale: f64,
    sin: f64,
    cos: f64,
}

impl TorusTransform {
    pub fn project(self, [u, v]: TorusPoint) -> [f64; 2] {
        let x = (u - self.position[0]) * self.scale;
        let y = (v - self.position[1]) * self.scale;
        [
            self.center[0] + self.cos * x - self.sin * y,
            self.center[1] + self.sin * x + self.cos * y,
        ]
    }

    pub fn unproject(self, [px, py]: [f64; 2]) -> TorusPoint {
        let x = (px - self.center[0]) / self.scale;
        let y = (py - self.center[1]) / self.scale;
        [
            self.position[0] + self.cos * x + self.sin * y,
            self.position[1] - self.sin * x + self.cos * y,
        ]
    }
}
