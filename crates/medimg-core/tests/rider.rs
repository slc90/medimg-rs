use medimg_core::{ElementType, Geometry, Plane, WindowLevel, parse_mha, read_mha};
use std::path::Path;

#[test]
#[ignore = "需要本地数据集"]
fn dicom_reference_values_and_three_views() -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../datasets/local/ct.mha");
    let file = std::fs::read(path).map_err(|e| format!("ct.mha: {e}; 见 datasets/README.md"))?;
    let image = parse_mha(&file)?;
    assert_eq!(image.element_type, ElementType::Short);
    let v = image.volume;
    let g = v.geometry();
    assert_eq!(v.dims(), [512, 512, 49]);
    assert_eq!(g.spacing(), [0.519531, 0.519531, 5.]);
    assert_eq!(g.origin(), [-133.699997, -133., -210.]);
    assert_eq!(g.axes(), [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);

    // This specific fixture has a 274-byte header. verify_ct.py independently
    // checks the entire payload against GDCM's reconstruction of the DICOMs.
    assert_eq!(file.len(), 274 + 2 * 512 * 512 * 49);
    let (reference, _) = file[274..].as_chunks::<2>();
    assert_eq!(v.data().len(), reference.len());
    for (i, (&sample, &bytes)) in v.data().iter().zip(reference).enumerate() {
        assert_eq!(sample, f32::from(i16::from_le_bytes(bytes)), "offset {i}");
    }

    // From the source DICOM series, checked independently with SimpleITK/GDCM.
    let points = [
        ([100, 200, 13], -832., [-81.746897, -29.0938, -145.]),
        ([256, 256, 24], 50., [-0.700061, -0.000064, -90.]),
        ([31, 303, 36], 2102., [-117.594536, 24.417893, -30.]),
    ];
    for (p, value, mm) in points {
        assert_eq!(v.get(p), Some(&value));
        for (a, b) in g.physical(p.map(|i| i as f64)).into_iter().zip(mm) {
            assert!((a - b).abs() < 1e-6); // reference rounded to six decimal places in mm
        }
        let [x, y, z] = p;
        for (plane, layer, pixel) in [
            (Plane::Axial, z, [x, y]),
            (Plane::Coronal, y, [x, 48 - z]),
            (Plane::Sagittal, x, [y, 48 - z]),
        ] {
            assert_eq!(plane.pick(pixel, layer, v.dims()), Some(p));
            assert_eq!(plane.slice(&v, layer)?[pixel[1] * 512 + pixel[0]], value);
        }
    }
    let center = *v.get([256, 256, 24]).unwrap();
    assert_eq!(WindowLevel::new(-650., 1500.)?.gray(center), 247);
    assert_eq!(WindowLevel::new(50., 400.)?.gray(center), 128);
    Ok(())
}

#[test]
#[ignore = "需要本地数据集"]
fn mask_and_interpolation_match_simpleitk() -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../datasets/local/ct.mha");
    let v = read_mha(path)
        .map_err(|e| format!("ct.mha: {e}; 见 datasets/README.md"))?
        .volume;
    let mask = v.threshold(300.)?;
    assert_eq!(mask.foreground_count(), 230_299);
    assert!((mask.mask_mm3() - 310_802.848_083).abs() < 1e-6); // rounded to 6 decimals
    // SimpleITK operating on the original DICOM series; quarter indices and
    // their weighted integer sums here are represented exactly in binary.
    for (p, expected) in [
        ([100.25, 200.5, 13.75], -838.46875),
        ([256.5, 256.5, 24.5], 2.625),
        ([31.25, 303.5, 36.75], 1755.34375),
    ] {
        let target = Geometry::aligned(v.geometry().physical(p), [1.; 3])?;
        let actual = v.resample_linear([1; 3], target, -1024.)?;
        assert_eq!(f64::from(actual.data()[0]), expected);
    }
    Ok(())
}
