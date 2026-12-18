//! Physical points are in millimetres. Integer indices address voxel centres.

mod phantom;
mod slice;
mod volume;

pub use phantom::{RADIUS_MM, phantom};
pub use slice::{Plane, WindowLevel};
pub use volume::{Error, Geometry, Volume};
