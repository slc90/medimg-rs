use medimg_core::{ElementType, Plane, WindowLevel, read_mha};
use std::path::Path;

#[test]
#[ignore = "需要本地数据集"]
fn dicom_reference_points_in_three_views() -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../datasets/local/ct.mha");
    let image = read_mha(path).map_err(|e| format!("ct.mha: {e}; 见 datasets/README.md"))?;
    assert_eq!(image.element_type, ElementType::Short);
    let v = image.volume;
    let g = v.geometry();
    assert_eq!(v.dims(), [512, 512, 49]);
    assert_eq!(g.spacing(), [0.519531, 0.519531, 5.]);
    assert_eq!(g.origin(), [-133.699997, -133., -210.]);
    assert_eq!(g.axes(), [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]);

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
