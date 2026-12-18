use crate::{Error, Volume};

/// On an LPS grid, rows go A -> P in axial views and S -> I in the other two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plane {
    Axial,
    Coronal,
    Sagittal,
}

impl Plane {
    pub const ALL: [Self; 3] = [Self::Axial, Self::Coronal, Self::Sagittal];

    /// Horizontal, vertical and layer axes in storage order.
    pub fn axes(self) -> [usize; 3] {
        match self {
            Self::Axial => [0, 1, 2],
            Self::Coronal => [0, 2, 1],
            Self::Sagittal => [1, 2, 0],
        }
    }

    pub fn size(self, dims: [usize; 3]) -> [usize; 2] {
        let [x, y, _] = self.axes();
        [dims[x], dims[y]]
    }

    fn row(self, y: f64, dims: [usize; 3]) -> f64 {
        if self == Self::Axial {
            y
        } else {
            dims[2] as f64 - 1. - y
        }
    }

    /// In pixel-centre coordinates: the first sample is at (0, 0), not (0.5, 0.5).
    pub fn project(self, p: [f64; 3], dims: [usize; 3]) -> [f64; 2] {
        let [x, y, _] = self.axes();
        [p[x], self.row(p[y], dims)]
    }

    pub fn pick(self, pixel: [usize; 2], layer: usize, dims: [usize; 3]) -> Option<[usize; 3]> {
        let [x, y, k] = self.axes();
        if pixel[0] >= dims[x] || pixel[1] >= dims[y] || layer >= dims[k] {
            return None;
        }
        let mut p = [0; 3];
        p[x] = pixel[0];
        p[y] = self.row(pixel[1] as f64, dims) as usize;
        p[k] = layer;
        Some(p)
    }

    pub fn slice<T: Copy>(self, volume: &Volume<T>, layer: usize) -> Result<Vec<T>, Error> {
        let dims = volume.dims();
        let [x, y, k] = self.axes();
        if layer >= dims[k] {
            return Err(Error::Layer {
                layer,
                count: dims[k],
            });
        }
        let stride = [1, dims[0], dims[0] * dims[1]];
        let mut out = Vec::with_capacity(dims[x] * dims[y]);
        for v in 0..dims[y] {
            let base = layer * stride[k] + self.row(v as f64, dims) as usize * stride[y];
            out.extend((0..dims[x]).map(|u| volume.data()[base + u * stride[x]]));
        }
        Ok(out)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowLevel {
    center: f32,
    width: f32,
}

impl WindowLevel {
    pub fn new(center: f32, width: f32) -> Result<Self, Error> {
        if !center.is_finite() || !width.is_finite() || width <= 0. {
            return Err(Error::InvalidWindow);
        }
        Ok(Self { center, width })
    }

    pub fn center(self) -> f32 {
        self.center
    }
    pub fn width(self) -> f32 {
        self.width
    }

    /// Linear-exact window with saturation and rounding to the nearest grey level.
    pub fn gray(self, value: f32) -> u8 {
        let t = (value - self.center) / self.width + 0.5;
        (t.clamp(0., 1.) * 255.).round() as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Geometry;

    #[test]
    fn same_sample_on_three_distinct_planes() -> Result<(), Error> {
        let g = Geometry::aligned([0.; 3], [1., 2., 4.])?;
        let dims = [3, 2, 2];
        let v = Volume::new(dims, g, (0..12).collect())?;
        let cases = [
            (Plane::Axial, 1, [2, 0], vec![6, 7, 8, 9, 10, 11]),
            (Plane::Coronal, 0, [2, 0], vec![6, 7, 8, 0, 1, 2]),
            (Plane::Sagittal, 2, [0, 0], vec![8, 11, 2, 5]),
        ];
        for (plane, layer, pixel, values) in cases {
            assert_eq!(plane.slice(&v, layer)?, values);
            assert_eq!(plane.pick(pixel, layer, dims), Some([2, 0, 1]));
            assert_eq!(plane.project([2., 0., 1.], dims), pixel.map(|i| i as f64));
        }
        Ok(())
    }

    #[test]
    fn reordering_rotates_values_and_moves_origin() -> Result<(), Error> {
        let g = Geometry::new(
            [10., 20., 30.],
            [2., 3., 5.],
            [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]],
        )?;
        let v = Volume::new([3, 2, 1], g, (0..6).collect())?.into_lps()?;
        assert_eq!(v.data(), &[3, 0, 4, 1, 5, 2]);
        assert_eq!(v.dims(), [2, 3, 1]);
        assert_eq!(
            v.geometry(),
            Geometry::aligned([7., 20., 30.], [3., 2., 5.])?
        );
        Ok(())
    }

    #[test]
    fn display_changes_not_samples() -> Result<(), Error> {
        let w = WindowLevel::new(-200., 400.)?;
        assert_eq!(
            [-401., -400., -200., 0., 1.].map(|v| w.gray(v)),
            [0, 0, 128, 255, 255]
        );
        let v = crate::phantom(3)?;
        let marker = [17, 60, 20];
        assert_eq!(v.get(marker), Some(&0.));
        assert_eq!(v.get([127, 60, 20]), Some(&-900.));
        assert_eq!(v.geometry().physical([17., 60., 20.]), [-55., 0., 0.]);
        assert_eq!(
            WindowLevel::new(0., 400.)?.gray(v.data()[v.offset(marker).unwrap()]),
            128
        );
        Ok(())
    }
}
