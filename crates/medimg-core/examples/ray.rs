use medimg_core::{RayCaster, Transfer, phantom};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let v = phantom(3)?;
    // Look from anterior to posterior. Pixel (85,53) crosses the rim of the bright spot.
    let axes = [[1., 0., 0.], [0., 0., -1.], [0., 1., 0.]];
    let transfer = Transfer {
        cutoff: 100.,
        width: 820.,
        density: 1.,
    };
    let ray = RayCaster::new(&v, axes, 145., 145, 2., transfer)?;
    let trace = ray.trace([85, 53])?;
    println!("   sample index xyz        value    opacity   weight     accumulated linear RGBA");
    for s in trace.iter().filter(|s| s.weight > 0.) {
        println!(
            "{:.2?}  {:>8.2}    {:.5}   {:.5}    {:.4?}",
            s.index, s.value, s.opacity, s.weight, s.accumulated
        );
    }
    if let Some(s) = trace.iter().max_by(|a, b| a.weight.total_cmp(&b.weight)) {
        println!(
            "Largest opacity contribution: {:.5} at {:.3?} mm",
            s.weight,
            v.geometry().physical(s.index.map(f64::from))
        );
        for (p, value, w) in v.contributors(s) {
            println!("{p:?}: {value:.1} x {w:.5}");
        }
    }
    Ok(())
}
