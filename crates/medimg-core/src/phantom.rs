use crate::{Error, Geometry, Volume};
use glam::DVec3;

pub const RADIUS_MM: f64 = 45.;

/// Same physical sphere at several slice spacings. The off-centre spots expose flips.
pub fn phantom(layer_mm: usize) -> Result<Volume<f32>, Error> {
    let geometry = Geometry::aligned([-72., -60., -60.], [1., 1., layer_mm as f64])?;
    let dims = [145, 121, 1 + 120 / layer_mm];
    let mut data = Vec::with_capacity(dims.iter().product());
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let p = DVec3::from(geometry.physical([x, y, z].map(|i| i as f64)));
                let inside = |centre: [f64; 3], r: f64| p.distance_squared(centre.into()) <= r * r;
                let value = if inside([13., -9., 7.], 16.) {
                    920.
                } else if inside([-20., 8., -4.], 10.) {
                    610.
                } else if inside([0.; 3], RADIUS_MM) {
                    220.
                } else if inside([-55., 0., 0.], 5.) {
                    0. // visible on the right side of the patient, outside the >= 150 mask
                } else {
                    -900.
                };
                data.push(value);
            }
        }
    }
    Volume::new(dims, geometry, data)
}
