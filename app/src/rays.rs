use medimg_core::{RayCaster, RayError, RayGrid, Transfer, Volume};

use crate::{Scan, gpu::Gpu, model::Orbit};

pub const SHADER: &str = include_str!("volume.wgsl");
pub const SIDE: u32 = 321;

#[derive(Clone, Copy, PartialEq)]
pub struct Settings {
    pub transfer: Transfer,
    pub step: f32,
}

impl Settings {
    pub fn new(phantom: bool) -> Self {
        let (cutoff, width, density) = if phantom {
            (100., 820., 1.)
        } else {
            (110., 720., 2.)
        };
        Self {
            transfer: Transfer {
                cutoff,
                width,
                density,
            },
            step: 1.,
        }
    }

    pub fn caster(
        self,
        volume: &Volume<f32>,
        orbit: Orbit,
        side: u32,
    ) -> Result<RayCaster<'_>, RayError> {
        RayCaster::new(
            volume,
            orbit.basis().to_cols_array_2d(),
            orbit.span_mm(volume),
            side,
            self.step,
            self.transfer,
        )
    }
}

pub fn params(v: &Volume<f32>, g: RayGrid) -> [[f32; 4]; 5] {
    let row = |[x, y, z]: [f32; 3], w| [x, y, z, w];
    [
        row(v.dims().map(|x| x as f32), g.side as f32),
        row(g.right, g.transfer.cutoff),
        row(g.down, g.transfer.width),
        row(g.forward, g.transfer.density),
        [g.step_mm, 0., 0., 0.],
    ]
}

/// Compare all four *linear* channels before quantisation and background blending.
pub fn compare(scan: &Scan) -> Result<(), Box<dyn std::error::Error>> {
    let v = &scan.volume;
    let gpu = Gpu::headless(v.data(), SHADER)?;
    println!(
        "{}  {:?}   premultiplied linear RGBA",
        scan.description,
        v.dims()
    );
    let mut worst = 0_f32;
    let pose = |yaw, pitch| Orbit {
        yaw,
        pitch,
        zoom: 1.,
    };
    // Include the exact initial viewport, not just small diagnostic images.
    for (side, orbit, step, delta) in [
        (SIDE, crate::View::new(scan).orbit, scan.rays.step, 0.),
        (97, pose(0., 0.), 1., 0.),
        (96, pose(0.48, 0.23), 0.5, 0.),
        (101, pose(-1.17, 0.71), 1.7, 75.),
    ] {
        let mut config = scan.rays;
        config.step = step;
        config.transfer.cutoff += delta;
        let caster = config.caster(v, orbit, side)?;
        let cpu = caster.render();
        let gpu_pixels = gpu.render(&params(v, caster.grid()), side)?;
        if cpu.len() != gpu_pixels.len() {
            return Err("output dimensions differ".into());
        }
        let mut max = 0_f32;
        let mut squared = 0_f64;
        let mut position = [0; 3];
        for (i, (a, b)) in cpu.iter().zip(&gpu_pixels).enumerate() {
            for c in 0..4 {
                let e = (a[c] - b[c]).abs();
                if !e.is_finite() {
                    return Err(format!("nonfinite at pixel {i}, channel {c}").into());
                }
                if e > max {
                    max = e;
                    position = [i as u32 % side, i as u32 / side, c as u32]
                }
                squared += f64::from(e).powi(2);
            }
        }
        let rms = (squared / (4 * cpu.len()) as f64).sqrt();
        let hits = cpu.iter().filter(|p| p[3] > 0.).count();
        if hits == 0 {
            return Err("no contributing rays: this preset gives no useful comparison".into());
        }
        println!(
            "{side}x{side}, step {step} mm: {hits} nonempty, max {max:.7} at {position:?}, RMS {rms:.8}"
        );
        worst = worst.max(max);
    }
    // A quarter of one 8-bit linear channel level. Not an sRGB or perceptual tolerance.
    if worst > 0.25 / 255. {
        return Err(format!("max error {worst} exceeds 0.25/255").into());
    }
    Ok(())
}
