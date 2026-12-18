use crate::{Error, Geometry, Volume, volume::count};

impl Volume<f32> {
    /// One separable [1, 2, 1] / 4 pass per axis. Replicate the ends.
    /// The radius is one *sample* per axis, not one millimetre.
    pub fn smooth(&self) -> Result<Self, Error> {
        let [nx, ny, nz] = self.dims();
        let mut src = self.data().to_vec();
        let mut dst = vec![0.; src.len()];
        for (n, stride) in [(nx, 1), (ny, nx), (nz, nx * ny)] {
            for (i, out) in dst.iter_mut().enumerate() {
                let x = (i / stride) % n;
                let a = if x == 0 { i } else { i - stride };
                let b = if x + 1 == n { i } else { i + stride };
                *out = src[a] * 0.25 + src[i] * 0.5 + src[b] * 0.25;
            }
            std::mem::swap(&mut src, &mut dst);
        }
        Self::new(self.dims(), self.geometry(), src)
    }

    /// Inclusive lower boundary; values are measured before windowing.
    pub fn threshold(&self, low: f32) -> Result<Volume<u8>, Error> {
        if !low.is_finite() {
            return Err(Error::InvalidThreshold);
        }
        let data = self.data().iter().map(|&v| u8::from(v >= low)).collect();
        Volume::new(self.dims(), self.geometry(), data)
    }

    pub fn resample_linear(
        &self,
        dims: [usize; 3],
        target: Geometry,
        outside: f32,
    ) -> Result<Self, Error> {
        self.resample(dims, target, outside, |p| self.linear(p))
    }

    /// Trilinear sample at a continuous source index. Extend the last half-cell
    /// by holding the edge value, not by mixing in the outside fill value.
    pub(crate) fn linear(&self, index: [f64; 3]) -> f32 {
        let (lo, hi, [u, v, w]) = self.stencil(index);
        let [nx, ny, _] = self.dims();
        let row = |y, z| {
            let base = nx * (y + ny * z);
            mix(self.data()[base + lo[0]], self.data()[base + hi[0]], u)
        };
        let layer = |z| mix(row(lo[1], z), row(hi[1], z), v);
        mix(layer(lo[2]), layer(hi[2]), w)
    }

    pub(crate) fn stencil(&self, index: [f64; 3]) -> ([usize; 3], [usize; 3], [f32; 3]) {
        // Only narrow the fractional weights. Rounding the index itself to f32
        // can erase a fraction or even move the last centre past the array.
        let last = self.dims().map(|n| n - 1);
        let p: [f64; 3] = std::array::from_fn(|i| index[i].clamp(0., last[i] as f64));
        let lo = std::array::from_fn(|i| (p[i] as usize).min(last[i]));
        let hi = std::array::from_fn(|i| (lo[i] + 1).min(last[i]));
        (lo, hi, p.map(|x| x.fract() as f32))
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    (1. - t) * a + t * b
}

impl Volume<u8> {
    /// Count every nonzero label as foreground.
    pub fn foreground_count(&self) -> usize {
        self.data().iter().filter(|&&v| v != 0).count()
    }

    pub fn mask_mm3(&self) -> f64 {
        self.foreground_count() as f64 * self.geometry().voxel_mm3()
    }
}

impl<T: Copy> Volume<T> {
    /// Keep label identities. An exact tie selects the larger index.
    pub fn resample_nearest(
        &self,
        dims: [usize; 3],
        target: Geometry,
        outside: T,
    ) -> Result<Self, Error> {
        let [nx, ny, _] = self.dims();
        self.resample(dims, target, outside, |p| {
            // Adding 0.5 first turns the predecessor of 0.5 into 1.0.
            let [x, y, z] = p.map(|v| v.max(0.).round() as usize);
            self.data()[x + nx * (y + ny * z)]
        })
    }

    fn resample(
        &self,
        dims: [usize; 3],
        target: Geometry,
        outside: T,
        sample: impl Fn([f64; 3]) -> T,
    ) -> Result<Self, Error> {
        let mut data = Vec::new();
        data.try_reserve_exact(count(dims)?)
            .map_err(|_| Error::InvalidSize(dims))?;
        let [nx, ny, nz] = dims;
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    // Pull: output centre -> physical point -> source index.
                    let point = target.physical([x, y, z].map(|a| a as f64));
                    let p = self.geometry().continuous(point);
                    let inside =
                        (0..3).all(|a| (-0.5..self.dims()[a] as f64 - 0.5).contains(&p[a]));
                    data.push(if inside { sample(p) } else { outside });
                }
            }
        }
        Self::new(dims, target, data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replicated_edges_and_inclusive_mask() -> Result<(), Error> {
        let g = Geometry::aligned([0.; 3], [0.5, 2., 3.])?;
        let v = Volume::new([3, 1, 1], g, vec![4., 0., 8.])?;
        let filtered = v.smooth()?;
        assert_eq!(filtered.data(), [3., 3., 6.]);
        let mask = v.threshold(4.)?;
        assert_eq!(mask.data(), [1, 0, 1]);
        assert_eq!(mask.mask_mm3(), 6.);
        assert_eq!(mask.geometry(), g);
        Ok(())
    }

    #[test]
    fn pull_from_a_rotated_ramp() -> Result<(), Error> {
        let g = Geometry::new(
            [10., 20., 30.],
            [2., 4., 6.],
            [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]],
        )?;
        // f(i,j,k) = 4i + 20j + 100k. First two target centres map to
        // (0.25, 0.5, 0.75) and (0.25, 0, 0.75); the third is at j=-0.5.
        let v = Volume::new([2; 3], g, vec![0., 4., 20., 24., 100., 104., 120., 124.])?;
        let target = Geometry::aligned([8., 20.5, 34.5], [2., 1., 1.])?;
        let out = v.resample_linear([4, 1, 1], target, -5.)?;
        assert_eq!(out.geometry(), target);
        assert_eq!(out.data(), [86., 76., 76., -5.]);
        Ok(())
    }

    #[test]
    fn samples_just_inside_a_cell_do_not_snap_to_the_next_index() -> Result<(), Error> {
        let g = Geometry::aligned([0.; 3], [1.; 3])?;
        let labels = Volume::new([1; 3], g, vec![23u8])?;
        let inside = Geometry::aligned([0.5_f64.next_down(), 0., 0.], [1.; 3])?;
        assert_eq!(labels.resample_nearest([1; 3], inside, 0)?.data(), [23]);

        let ramp = Volume::new([3, 1, 1], g, vec![0., 0., 1.])?;
        let fraction = 2_f64.powi(-25); // exact on its own, lost in (1 + fraction) as f32
        let target = Geometry::aligned([1. + fraction, 0., 0.], [1.; 3])?;
        assert_eq!(
            ramp.resample_linear([1; 3], target, -1.)?.data(),
            [fraction as f32]
        );
        Ok(())
    }

    #[test]
    fn label_ties_and_half_cell_support() -> Result<(), Error> {
        let g = Geometry::aligned([0.; 3], [2.; 3])?;
        let labels = Volume::new([2, 1, 1], g, vec![3u8, 7])?;
        let target = Geometry::aligned([-2., 0., 0.], [1.; 3])?;
        let out = labels.resample_nearest([6, 1, 1], target, 0)?;
        assert_eq!(out.data(), [0, 3, 3, 7, 7, 0]);
        Ok(())
    }
}
