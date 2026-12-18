//! Orthographic emission/absorption in linear RGB. Distances are millimetres;
//! the intensity is sampled before (not after) the nonlinear transfer function.
use crate::Volume;
use glam::{DMat3, DVec3, Mat3, Vec3, Vec4, vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transfer {
    pub cutoff: f32,
    pub width: f32,
    pub density: f32,
}

impl Transfer {
    /// A deliberately simple teaching palette, not a tissue classifier.
    /// Return linear colour and extinction per millimetre.
    pub fn classify(self, value: f32) -> ([f32; 3], f32) {
        let t = ((value - self.cutoff) / self.width).clamp(0., 1.);
        let cool = vec3(0.04, 0.40, 0.64);
        let warm = vec3(1., 0.22, 0.05);
        let ivory = vec3(1., 0.88, 0.66);
        let color = cool
            .lerp(warm, ((t - 0.16) / 0.44).clamp(0., 1.))
            .lerp(ivory, ((t - 0.65) / 0.35).clamp(0., 1.));
        let sigma = self.density * t * (0.032 + 0.42 * t * t);
        (color.to_array(), sigma)
    }
}

/// The first two vectors advance one screen pixel, the third one millimetre.
/// All three are expressed in *continuous voxel indices*.
#[derive(Clone, Copy, Debug)]
pub struct RayGrid {
    pub right: [f32; 3],
    pub down: [f32; 3],
    pub forward: [f32; 3],
    pub side: u32,
    pub step_mm: f32,
    pub transfer: Transfer,
}

#[derive(Debug, thiserror::Error)]
pub enum RayError {
    #[error(
        "expected an orthonormal camera and finite positive span, width and step; density must be nonnegative"
    )]
    Parameters,
    #[error("prototype limit: 1..=4096 pixels per side, at most 8192 steps through the diagonal")]
    Budget,
    #[error("pixel {0:?} outside the image")]
    Pixel([u32; 2]),
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub index: [f32; 3],
    pub length_mm: f32,
    pub value: f32,
    pub color: [f32; 3],
    pub opacity: f32,
    /// Remaining transmittance times this sample's opacity.
    pub weight: f32,
    pub accumulated: [f32; 4],
}

pub struct RayCaster<'a> {
    volume: &'a Volume<f32>,
    grid: RayGrid,
}

impl<'a> RayCaster<'a> {
    /// `basis` is [screen right, screen down, viewing direction] in physical space.
    /// The image centre lies on the line through the volume centre.
    pub fn new(
        volume: &'a Volume<f32>,
        basis: [[f32; 3]; 3],
        span_mm: f32,
        side: u32,
        step_mm: f32,
        transfer: Transfer,
    ) -> Result<Self, RayError> {
        let basis = Mat3::from_cols_array_2d(&basis);
        if ![span_mm, step_mm, transfer.width]
            .into_iter()
            .all(|x| x.is_finite() && x > 0.)
            || !transfer.cutoff.is_finite()
            || !transfer.density.is_finite()
            || transfer.density < 0.
            || !basis.is_finite()
            || !(basis.transpose() * basis).abs_diff_eq(Mat3::IDENTITY, 1e-5)
        {
            return Err(RayError::Parameters);
        }
        let geom = volume.geometry();
        let spacing = DVec3::from_array(geom.spacing());
        let size = DVec3::from_array(volume.dims().map(|x| x as f64)) * spacing;
        if !(1..=4096).contains(&side) || size.length() / step_mm as f64 > 8192. {
            return Err(RayError::Budget);
        }
        // A displacement has no origin. Convert once instead of in every sample.
        let inverse = DMat3::from_cols_array_2d(&geom.axes()).inverse();
        let index = |d: Vec3| (inverse * d.as_dvec3() / spacing).as_vec3();
        let pixel_mm = span_mm / side as f32;
        let [right, down, forward] = [
            index(basis.x_axis * pixel_mm),
            index(basis.y_axis * pixel_mm),
            index(basis.z_axis),
        ];
        if ![right, down, forward]
            .into_iter()
            .all(|d| d.is_finite() && d != Vec3::ZERO)
            || !(right * side as f32).is_finite()
            || !(down * side as f32).is_finite()
        {
            return Err(RayError::Parameters);
        }
        Ok(Self {
            volume,
            grid: RayGrid {
                right: right.to_array(),
                down: down.to_array(),
                forward: forward.to_array(),
                side,
                step_mm,
                transfer,
            },
        })
    }

    pub fn grid(&self) -> RayGrid {
        self.grid
    }

    /// Premultiplied linear RGBA, row major. Only the inspected ray records steps.
    pub fn render(&self) -> Vec<[f32; 4]> {
        let side = self.grid.side as usize;
        let mut out = vec![[0.; 4]; side * side];
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(16);
        let chunk = side.div_ceil(workers) * side;
        std::thread::scope(|s| {
            for (i, rows) in out.chunks_mut(chunk).enumerate() {
                s.spawn(move || {
                    for (j, p) in rows.iter_mut().enumerate() {
                        let k = i * chunk + j;
                        *p = self.march([(k % side) as u32, (k / side) as u32], |_| {});
                    }
                });
            }
        });
        out
    }

    pub fn trace(&self, pixel: [u32; 2]) -> Result<Vec<Sample>, RayError> {
        if pixel.iter().any(|&p| p >= self.grid.side) {
            return Err(RayError::Pixel(pixel));
        }
        let mut result = vec![];
        self.march(pixel, |step| result.push(step));
        Ok(result)
    }

    fn march(&self, pixel: [u32; 2], mut record: impl FnMut(Sample)) -> [f32; 4] {
        let g = self.grid;
        let [x, y] = pixel.map(|i| i as f32 + 0.5 - 0.5 * g.side as f32);
        let start = Vec3::from(g.right) * x + Vec3::from(g.down) * y;
        let dir = Vec3::from(g.forward);
        let half = Vec3::from_array(self.volume.dims().map(|n| n as f32 * 0.5));
        // Clip the whole line against voxel *faces*, not first/last centres.
        let mut near = -f32::MAX;
        let mut far = f32::MAX;
        for a in 0..3 {
            if dir[a] == 0. {
                if start[a] < -half[a] || start[a] >= half[a] {
                    return [0.; 4];
                }
            } else {
                let lo = (-half[a] - start[a]) / dir[a];
                let hi = (half[a] - start[a]) / dir[a];
                near = near.max(lo.min(hi));
                far = far.min(lo.max(hi));
            }
        }
        if far <= near {
            return [0.; 4];
        }
        let length = far - near;
        let mut rgba = Vec4::ZERO;
        for i in 0..((length / g.step_mm).ceil() as u32).min(8192) {
            let t = i as f32 * g.step_mm;
            let ds = (length - t).min(g.step_mm);
            if ds <= 0. {
                break;
            }
            let index = (start + dir * (near + t + 0.5 * ds) + (half - 0.5)).to_array();
            let value = self.volume.linear(index.map(f64::from));
            let (color, sigma) = g.transfer.classify(value);
            let opacity = 1. - (-sigma * ds).exp();
            let weight = (1. - rgba.w) * opacity;
            rgba += Vec3::from(color).extend(1.) * weight;
            record(Sample {
                index,
                length_mm: ds,
                value,
                color,
                opacity,
                weight,
                accumulated: rgba.to_array(),
            });
            if rgba.w >= 0.99999 {
                break;
            }
        }
        rgba.to_array()
    }
}

impl Volume<f32> {
    /// Original voxel index, raw value and interpolation weight at a ray step.
    pub fn contributors(&self, sample: &Sample) -> Vec<([usize; 3], f32, f32)> {
        let (lo, hi, t) = self.stencil(sample.index.map(f64::from));
        let mut result = vec![];
        for bits in 0..8 {
            let mut weight = 1.;
            let p = std::array::from_fn(|a| {
                if bits & (1 << a) == 0 {
                    weight *= 1. - t[a];
                    lo[a]
                } else {
                    weight *= t[a];
                    hi[a]
                }
            });
            if weight > 0.
                && let Some(&value) = self.get(p)
            {
                result.push((p, value, weight));
            }
        }
        result
    }
}
