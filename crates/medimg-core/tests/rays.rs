use medimg_core::{Geometry, RayCaster, Transfer, Volume};

const PALETTE: Transfer = Transfer {
    cutoff: 0.,
    width: 8.,
    density: 1.,
};
const CAMERA: [[f32; 3]; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

// Allow f32 exponent and accumulation roundoff over <= 20 intervals.
fn close(actual: f32, expected: f64) {
    assert!(
        (f64::from(actual) - expected).abs() < 3e-6,
        "{actual} vs {expected}"
    );
}

#[test]
fn physical_thickness_includes_two_half_cells_and_the_partial_last_step() {
    let g = Geometry::aligned([30., 40., 50.], [2., 3., 5.]).unwrap();
    let v = Volume::new([1; 3], g, vec![8.]).unwrap();
    // Extinction at the highest intensity: 0.032+0.42 per mm, over exactly 5 mm.
    let alpha = 1. - (-0.452_f64 * 5.).exp();
    for step in [0.25, 1., 2., 8.] {
        let caster = RayCaster::new(&v, CAMERA, 9., 3, step, PALETTE).unwrap();
        let pixels = caster.render();
        assert_eq!(pixels[0], [0.; 4]);
        for (c, e) in pixels[4].into_iter().zip([1., 0.88, 0.66, 1.]) {
            close(c, alpha * e);
        }
        let trace = caster.trace([1, 1]).unwrap();
        assert_eq!(trace.iter().map(|s| s.length_mm).sum::<f32>(), 5.);
        if step == 2. {
            assert_eq!(trace[2].length_mm, 1.);
        }
    }
}

#[test]
fn reversing_the_ray_changes_colour_but_not_total_opacity() {
    let g = Geometry::aligned([0.; 3], [1.; 3]).unwrap();
    let v = Volume::new([1, 1, 2], g, vec![1., 8.]).unwrap();
    let cool = 1. - (-0.0048203125_f64).exp(); // t=1/8: (0.032+0.42/64)/8
    let hot = 1. - (-0.452_f64).exp();
    for reversed in [false, true] {
        let mut camera = CAMERA;
        if reversed {
            camera[2][2] = -1.;
        }
        let caster = RayCaster::new(&v, camera, 1., 1, 1., PALETTE).unwrap();
        let steps = caster.trace([0, 0]).unwrap();
        assert_eq!(steps[0].value, if reversed { 8. } else { 1. });
        let rgba = steps[1].accumulated;
        let red = if reversed {
            hot + (1. - hot) * cool * 0.04
        } else {
            cool * 0.04 + (1. - cool) * hot
        };
        close(rgba[0], red);
        close(rgba[3], cool + hot - cool * hot);
    }
}

#[test]
fn one_midpoint_receives_all_eight_voxels() {
    let g = Geometry::new(
        [7., 3., 2.],
        [2., 4., 6.],
        [[0., 0., 1.], [1., 0., 0.], [0., 1., 0.]],
    )
    .unwrap();
    let v = Volume::new([2; 3], g, (0..8).map(|v| v as f32).collect()).unwrap();
    let caster = RayCaster::new(&v, CAMERA, 1., 1, 4., PALETTE).unwrap();
    let trace = caster.trace([0, 0]).unwrap();
    assert_eq!(trace.len(), 1); // world Z follows the first index axis, length 4
    assert_eq!(trace[0].value, 3.5);
    let sources = v.contributors(&trace[0]);
    assert_eq!(sources.len(), 8);
    for (i, (_, value, weight)) in sources.into_iter().enumerate() {
        assert_eq!((value, weight), (i as f32, 0.125));
    }
}
