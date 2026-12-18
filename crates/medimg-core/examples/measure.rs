use medimg_core::{Error, Geometry, RADIUS_MM, phantom};

fn main() -> Result<(), Error> {
    let ideal = 4. * std::f64::consts::PI * RADIUS_MM.powi(3) / 3.;
    println!("R={RADIUS_MM} mm, analytic volume {ideal:.2} mm^3");
    println!("dz    centres <=R   volume(mm^3)   error     volume if <R");
    for dz in [1, 2, 3, 5, 6] {
        let mask = phantom(dz)?.threshold(150.)?;
        let volume = mask.mask_mm3();
        // Independently enumerate lattice points strictly inside the sphere.
        let mut inner = 0usize;
        for z in (-60i32..=60).step_by(dz) {
            for y in -45..=45 {
                for x in -45..=45 {
                    if x * x + y * y + z * z < 45 * 45 {
                        inner += 1;
                    }
                }
            }
        }
        println!(
            "{dz:2}   {:>12}   {volume:12.0}   {:+6.2}%   {:>12}",
            mask.foreground_count(),
            (volume / ideal - 1.) * 100.,
            inner * dz
        );
    }
    let source = phantom(3)?;
    let grid = Geometry::aligned(source.geometry().origin(), [1.; 3])?;
    let dims = [145, 121, 121]; // first and last centres unchanged
    let linear = source.resample_linear(dims, grid, -900.)?.threshold(150.)?;
    let nearest = source.threshold(150.)?.resample_nearest(dims, grid, 0)?;
    let filtered = source.smooth()?.threshold(150.)?;
    println!("3 -> 1 mm, linear then >=150: {} mm^3", linear.mask_mm3());
    println!("3 -> 1 mm, >=150 then nearest: {} mm^3", nearest.mask_mm3());
    println!("3 mm, smooth then >=150: {} mm^3", filtered.mask_mm3());
    Ok(())
}
