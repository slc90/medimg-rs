//! Physical points are in millimetres. Integer indices address voxel centres.

mod mha;
mod phantom;
mod process;
mod ray;
mod slice;
mod surface;
mod volume;

pub use mha::{ElementType, Mha, MhaError, parse_mha, read_mha};
pub use phantom::{RADIUS_MM, phantom};
pub use ray::{RayCaster, RayError, RayGrid, Sample, Transfer};
pub use slice::{Plane, WindowLevel};
pub use surface::{Surface, marching_cubes};
pub use volume::{Error, Geometry, Volume};
