use medimg_core::{Error, Geometry, Volume};

fn main() -> Result<(), Error> {
    let g = Geometry::new(
        [10., 20., 30.],
        [2., 3., 5.],
        [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]],
    )?;
    let v = Volume::new([3, 2, 2], g, (100..112).collect())?;
    println!("index     offset  value  physical (mm)");
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..3 {
                let p = [x, y, z];
                if let (Some(i), Some(value)) = (v.offset(p), v.get(p)) {
                    let mm = g.physical(p.map(|i| i as f64));
                    println!("{p:?}   {i:>3}    {value}   {mm:?}");
                }
            }
        }
    }
    Ok(())
}
