use glam::{DMat3, DVec3};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid grid size {0:?}: dimensions must be positive and fit in memory")]
    InvalidSize([usize; 3]),
    #[error("expected {expected} voxels, got {actual}")]
    Length { expected: usize, actual: usize },
    #[error("origin must be finite and spacing must be finite and positive")]
    InvalidGeometry,
    #[error("direction vectors must form an orthonormal basis")]
    InvalidAxes,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    origin: DVec3,
    spacing: DVec3,
    axes: DMat3,
}

impl Geometry {
    /// Each `axes[i]` is a column: the physical direction of increasing index i.
    pub fn new(origin: [f64; 3], spacing: [f64; 3], axes: [[f64; 3]; 3]) -> Result<Self, Error> {
        let origin = DVec3::from_array(origin);
        let spacing = DVec3::from_array(spacing);
        if !origin.is_finite() || !spacing.is_finite() || spacing.min_element() <= 0.0 {
            return Err(Error::InvalidGeometry);
        }
        let axes = DMat3::from_cols_array_2d(&axes);
        // Allow round-off from decimal headers; reflections are valid, shear is not.
        if !axes.is_finite() || !(axes.transpose() * axes).abs_diff_eq(DMat3::IDENTITY, 1e-5) {
            return Err(Error::InvalidAxes);
        }
        Ok(Self {
            origin,
            spacing,
            axes,
        })
    }

    pub fn aligned(origin: [f64; 3], spacing: [f64; 3]) -> Result<Self, Error> {
        Self::new(origin, spacing, DMat3::IDENTITY.to_cols_array_2d())
    }

    pub fn origin(self) -> [f64; 3] {
        self.origin.to_array()
    }

    pub fn spacing(self) -> [f64; 3] {
        self.spacing.to_array()
    }

    pub fn axes(self) -> [[f64; 3]; 3] {
        self.axes.to_cols_array_2d()
    }

    pub fn physical(self, index: [f64; 3]) -> [f64; 3] {
        (self.origin + self.axes * (self.spacing * DVec3::from_array(index))).to_array()
    }

    pub fn continuous(self, point: [f64; 3]) -> [f64; 3] {
        (self.axes.inverse() * (DVec3::from_array(point) - self.origin) / self.spacing).to_array()
    }

    pub fn voxel_mm3(self) -> f64 {
        self.spacing.element_product() * self.axes.determinant().abs()
    }
}

#[derive(Debug, Clone)]
pub struct Volume<T> {
    dims: [usize; 3],
    geometry: Geometry,
    data: Vec<T>,
}

impl<T> Volume<T> {
    pub fn new(dims: [usize; 3], geometry: Geometry, data: Vec<T>) -> Result<Self, Error> {
        let expected = count(dims)?;
        if data.len() != expected {
            return Err(Error::Length {
                expected,
                actual: data.len(),
            });
        }
        Ok(Self {
            dims,
            geometry,
            data,
        })
    }

    pub fn dims(&self) -> [usize; 3] {
        self.dims
    }

    pub fn geometry(&self) -> Geometry {
        self.geometry
    }

    pub fn data(&self) -> &[T] {
        &self.data
    }

    /// X varies fastest. Validate each axis, not just the final address.
    pub fn offset(&self, [x, y, z]: [usize; 3]) -> Option<usize> {
        let [nx, ny, nz] = self.dims;
        (x < nx && y < ny && z < nz).then(|| x + nx * (y + ny * z))
    }

    pub fn get(&self, index: [usize; 3]) -> Option<&T> {
        self.offset(index).map(|i| &self.data[i])
    }
}

pub(crate) fn count(dims: [usize; 3]) -> Result<usize, Error> {
    dims.into_iter()
        .try_fold(1usize, usize::checked_mul)
        .filter(|&n| n != 0)
        .ok_or(Error::InvalidSize(dims))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotated_steps_and_flat_offsets() -> Result<(), Error> {
        let g = Geometry::new(
            [10., 20., 30.],
            [2., 3., 5.],
            [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]],
        )?;
        let v = Volume::new([3, 2, 2], g, (100..112).collect())?;
        assert_eq!(g.physical([1., 0., 0.]), [10., 22., 30.]);
        assert_eq!(g.physical([0., 1., 0.]), [7., 20., 30.]);
        assert_eq!(g.physical([0., 0., 1.]), [10., 20., 35.]);
        assert_eq!(g.continuous([7., 23., 35.]), [1.5, 1., 1.]);
        assert_eq!(v.offset([1, 1, 1]), Some(10));
        assert_eq!(v.get([1, 1, 1]), Some(&110));
        assert_eq!(v.get([3, 0, 0]), None); // would alias [0, 1, 0]
        Ok(())
    }
}
