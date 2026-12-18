use medimg_core::{Error, RADIUS_MM, Volume, marching_cubes, phantom, read_mha};
use std::path::Path;

/// The mask alone predicts the crossings: each foreground/background pair
/// in a slice contributes a midpoint. Two contour segments must meet there.
fn check_sections(mask: &Volume<u8>) {
    let mesh = marching_cubes(mask);
    let dims = mask.dims();
    for k in 0..3 {
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        let layer = dims[k] / 2;
        let mut expected = vec![];
        let mut p = [0; 3];
        p[k] = layer;
        for y in 0..dims[j] {
            for x in 0..dims[i] {
                p[i] = x;
                p[j] = y;
                if mask.get(p) == Some(&0) {
                    continue;
                }
                for axis in [i, j] {
                    for d in [-1, 1] {
                        let mut q = p;
                        q[axis] = q[axis].wrapping_add_signed(d);
                        if mask.get(q).is_none_or(|&v| v == 0) {
                            let mut midpoint = p.map(|v| 2 * v as isize);
                            midpoint[axis] += d;
                            expected.extend([midpoint; 2]);
                        }
                    }
                }
            }
        }
        let mut actual: Vec<_> = mesh
            .slice_segments(k, layer)
            .into_iter()
            .flatten()
            .map(|q| q.map(|v| (v * 2.) as isize))
            .collect();
        expected.sort_unstable();
        actual.sort_unstable();
        assert!(!expected.is_empty());
        assert_eq!(actual.len(), expected.len(), "axis {k}");
        for (a, b) in actual.into_iter().zip(expected) {
            assert_eq!(a, b, "axis {k}");
        }
    }
}

#[test]
fn thick_slices_still_reconstruct_a_sphere() -> Result<(), Error> {
    for dz in [1, 3, 5, 6] {
        let mask = phantom(dz)?.threshold(150.)?;
        let size = marching_cubes(&mask).dimensions_mm().unwrap();
        // The centre lies on all three axes. Midpoints bracket each extreme
        // to half a grid step, hence at most one full step on the diameter.
        for (width, step) in size.into_iter().zip(mask.geometry().spacing()) {
            assert!((width - 2. * RADIUS_MM).abs() <= step);
        }
        if dz == 3 {
            assert_eq!(size, [91., 91., 93.]);
            check_sections(&mask);
        }
    }
    Ok(())
}

#[test]
#[ignore = "需要本地数据集"]
fn rider_sections_match_independent_mask_edges() -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../datasets/local/ct.mha");
    let v = read_mha(path)
        .map_err(|e| format!("ct.mha: {e}; 见 datasets/README.md"))?
        .volume;
    check_sections(&v.threshold(300.)?);
    Ok(())
}
