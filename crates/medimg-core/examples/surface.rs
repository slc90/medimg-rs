use medimg_core::{Volume, marching_cubes, phantom, read_mha};

fn measure(mask: Volume<u8>) {
    let surface = marching_cubes(&mask);
    println!(
        "spacing {:?} mm   XYZ {:?} mm   {} triangles",
        mask.geometry().spacing(),
        surface.dimensions_mm(),
        surface.triangles.len()
    );
    println!(
        "  mask {:.3} mL   mesh {:.3} mL   area {:.2} mm^2",
        mask.mask_mm3() / 1000.,
        surface.volume_mm3() / 1000.,
        surface.area_mm2()
    );
    let segments: [usize; 3] =
        std::array::from_fn(|a| surface.slice_segments(a, mask.dims()[a] / 2).len());
    println!("  central sections (X, Y, Z): {segments:?} segments");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = std::env::args_os().nth(1) {
        measure(read_mha(path)?.volume.into_lps()?.threshold(300.)?);
    } else {
        for dz in [1, 3, 5, 6] {
            measure(phantom(dz)?.threshold(150.)?);
        }
    }
    Ok(())
}
