//! The fourth panel uses a fixed lattice so a pixel means the same thing on
//! both devices. The screen merely scales this image with nearest sampling.
use bevy::{
    prelude::*,
    render::renderer::{RenderDevice, RenderQueue},
    sprite::Anchor,
};
use medimg_core::{RayError, Volume};

use crate::{
    View,
    board::{frame, row, section},
    canvas::*,
    gpu::Gpu,
    model::{Orbit, viewport},
    rays::{SHADER, SIDE, Settings, params},
};

#[derive(Clone, Copy, PartialEq)]
pub struct Inspection {
    pub settings: Settings,
    pub gpu: bool,
    pub probe: Option<Probe>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Probe {
    pixel: [u32; 2],
    count: usize,
    step: Option<usize>,
    value: f32,
    weight: f32,
    accumulated_alpha: f32,
    rgba: [f32; 4],
}

impl Inspection {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            gpu: true,
            probe: None,
        }
    }

    pub fn report(self, c: &mut Canvas, side: Rect, volume: &Volume<f32>, orbit: Orbit) {
        let tf = self.settings.transfer;
        section(c, side, 362., "TRANSFER   /   RAW INTENSITY");
        let ramp = Rect::from_corners(
            side.min + vec2(18., 381.),
            side.min + vec2(side.width() - 18., 391.),
        );
        c.image(ramp, |uv| {
            let (rgb, sigma) = tf.classify(tf.cutoff + uv.x * tf.width);
            let alpha = 1. - (-sigma * 10.).exp();
            display((Vec3::from(rgb) * alpha).extend(alpha).to_array())
        });
        row(
            c,
            side,
            410.,
            "Cut / density",
            format!("{:.0}  /  {:.2}x", tf.cutoff, tf.density),
        );
        if let Some(probe) = self.probe
            && let Some(selected) = probe.step
            && let Ok(trace) = self
                .settings
                .caster(volume, orbit, SIDE)
                .and_then(|r| r.trace(probe.pixel))
        {
            crate::weights::plot(c, side, &trace, selected);
        }
    }
}

pub fn controls(
    view: &mut View,
    keys: &ButtonInput<KeyCode>,
    volume: &Volume<f32>,
    cell: Rect,
    cursor: Option<Vec2>,
) -> Result<(), RayError> {
    let state = &mut view.inspection;
    if keys.just_pressed(KeyCode::KeyG) {
        state.gpu = !state.gpu;
    }
    let before = state.settings;
    let tf = &mut state.settings.transfer;
    for (k, delta) in [(KeyCode::ArrowLeft, -25.), (KeyCode::ArrowRight, 25.)] {
        if keys.just_pressed(k) {
            tf.cutoff = (tf.cutoff + delta).clamp(-4000., 6000.);
        }
    }
    for (k, factor) in [(KeyCode::ArrowUp, 1.25), (KeyCode::ArrowDown, 0.8)] {
        if keys.just_pressed(k) {
            tf.density = (tf.density * factor).clamp(0.02, 16.);
        }
    }
    if keys.just_pressed(KeyCode::Space) {
        let step = &mut state.settings.step;
        *step = if *step >= 4. { 0.5 } else { *step * 2. };
    }
    let mut requested = None;
    if keys.just_pressed(KeyCode::KeyT) {
        let rect = viewport(cell);
        let pos = cursor
            .filter(|p| rect.contains(*p))
            .unwrap_or(rect.center());
        let uv = (pos - rect.min) / rect.size();
        let pixel = (uv * SIDE as f32)
            .as_uvec2()
            .min(UVec2::splat(SIDE - 1))
            .to_array();
        requested = Some((pixel, None));
    } else if let Some(probe) = state.probe {
        if before != state.settings {
            requested = Some((probe.pixel, None));
        }
        if let Some(i) = probe.step {
            if keys.just_pressed(KeyCode::Comma) {
                requested = Some((probe.pixel, Some(i.saturating_sub(1))));
            }
            if keys.just_pressed(KeyCode::Period) {
                requested = Some((probe.pixel, Some((i + 1).min(probe.count - 1))));
            }
        }
    }
    let Some((pixel, selected)) = requested else {
        return Ok(());
    };
    let trace = state
        .settings
        .caster(volume, view.orbit, SIDE)?
        .trace(pixel)?;
    let rgba = trace.last().map_or([0.; 4], |s| s.accumulated);
    let best = trace
        .iter()
        .enumerate()
        .filter(|(_, s)| s.weight > 0.)
        .max_by(|a, b| a.1.weight.total_cmp(&b.1.weight))
        .map(|(i, _)| i);
    let step = selected.filter(|&i| i < trace.len()).or(best);
    let mut probe = Probe {
        pixel,
        count: trace.len(),
        step,
        value: 0.,
        weight: 0.,
        accumulated_alpha: 0.,
        rgba,
    };
    println!(
        "\nRay {pixel:?} / {SIDE}, {} intervals, CPU linear RGBA {rgba:.6?}",
        trace.len()
    );
    if let Some(i) = step {
        let s = trace[i];
        probe.value = s.value;
        probe.weight = s.weight;
        probe.accumulated_alpha = s.accumulated[3];
        let mm = volume.geometry().physical(s.index.map(f64::from));
        println!(
            "  step {}: index {:.3?}, mm {mm:.3?}, length {:.3} mm",
            i + 1,
            s.index,
            s.length_mm
        );
        println!(
            "  {:.3} -> linear RGB {:.4?}, opacity {:.6}, weight {:.6}, accumulated {:.5?}",
            s.value, s.color, s.opacity, s.weight, s.accumulated
        );
        let sources = volume.contributors(&s);
        for (index, raw, w) in &sources {
            println!("    {index:?}  {raw} x {w:.6}");
        }
        if let Some((point, _, _)) = sources.iter().max_by(|a, b| a.2.total_cmp(&b.2)) {
            view.point = *point;
        }
    }
    state.probe = Some(probe);
    Ok(())
}

#[derive(Default, Resource)]
pub struct Renderer {
    gpu: Option<Result<Gpu, String>>,
    key: Option<(Orbit, Settings, bool)>,
    image: Vec<[f32; 4]>,
    backend: &'static str,
}

impl Renderer {
    fn update(
        &mut self,
        v: &Volume<f32>,
        view: &View,
        device: &RenderDevice,
        queue: &RenderQueue,
    ) -> Result<(), RayError> {
        let state = view.inspection;
        let key = (view.orbit, state.settings, state.gpu);
        if self.key == Some(key) {
            return Ok(());
        }
        let caster = state.settings.caster(v, view.orbit, SIDE)?;
        if state.gpu {
            let gpu = self.gpu.get_or_insert_with(|| {
                let g = Gpu::new(
                    device.wgpu_device().clone(),
                    wgpu::Queue::clone(queue),
                    v.data(),
                    SHADER,
                );
                if let Err(e) = &g {
                    eprintln!("GPU unavailable, using CPU: {e}");
                }
                g
            });
            if let Ok(g) = gpu {
                match g.render(&params(v, caster.grid()), SIDE) {
                    Ok(pixels) => {
                        self.key = Some(key);
                        self.backend = "GPU";
                        self.image = pixels;
                        return Ok(());
                    }
                    Err(e) => {
                        eprintln!("GPU failed, using CPU: {e}");
                        *gpu = Err(e);
                    }
                }
            }
        }
        self.backend = if state.gpu { "CPU FALLBACK" } else { "CPU" };
        self.image = caster.render();
        self.key = Some(key);
        Ok(())
    }

    pub fn show(
        &mut self,
        c: &mut Canvas,
        cell: Rect,
        v: &Volume<f32>,
        view: &View,
        device: &RenderDevice,
        queue: &RenderQueue,
    ) {
        if let Err(e) = self.update(v, view, device, queue) {
            frame(c, cell, "04   VOLUME", "NO IMAGE", PINK);
            c.left(
                cell.min + vec2(15., 80.),
                13.,
                PINK,
                "Check grid and step size (Space)",
            );
            eprintln!("Volume: {e}");
            return;
        }
        let state = view.inspection;
        frame(
            c,
            cell,
            "04   VOLUME",
            &format!("{}  /  {:.1} mm", self.backend, state.settings.step),
            GOLD,
        );
        let rect = viewport(cell);
        let offset = |[x, y]: [u32; 2]| (y * SIDE + x) as usize;
        c.image(rect, |uv| {
            display(self.image[offset((uv * SIDE as f32).as_uvec2().to_array())])
        });
        view.orbit.compass(c, cell);
        let info = if let Some(p) = state.probe {
            let centre =
                rect.min + (UVec2::from(p.pixel).as_vec2() + 0.5) / SIDE as f32 * rect.size();
            for d in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
                for shift in [d.perp(), -d.perp()] {
                    c.line(centre + d * 3. + shift, centre + d * 9. + shift, FILM);
                }
                c.line(centre + d * 3., centre + d * 9., GOLD);
            }
            let actual = self.image[offset(p.pixel)];
            let diff = (Vec4::from(actual) - Vec4::from(p.rgba))
                .abs()
                .max_element();
            let coords = format!("{}  {}   /   err {:.2e}", p.pixel[0], p.pixel[1], diff);
            c.label(
                vec2(cell.max.x - 12., cell.min.y + 46.),
                Anchor::CENTER_RIGHT,
                12.,
                TEXT,
                coords,
            );
            if let Some(i) = p.step {
                format!(
                    "{}/{}   {:.1}   w {:.4}   A {:.3}",
                    i + 1,
                    p.count,
                    p.value,
                    p.weight,
                    p.accumulated_alpha
                )
            } else {
                "No contribution on this ray".to_string()
            }
        } else {
            "Hover + T   /   inspect a ray".to_string()
        };
        c.label(
            vec2(cell.center().x, cell.max.y - 17.),
            Anchor::CENTER,
            13.,
            GOLD,
            info,
        );
    }
}

/// Composite over the film in linear light, then encode once for the sRGB canvas.
fn display([r, g, b, a]: [f32; 4]) -> Ink {
    let encode = |v: f32, bg: u8| {
        // All three background channels are in the linear toe of sRGB.
        let x = v + (1. - a) * bg as f32 / (255. * 12.92);
        let y = if x <= 0.0031308 {
            12.92 * x
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        };
        (255. * y).round() as u8
    };
    [
        encode(r, FILM[0]),
        encode(g, FILM[1]),
        encode(b, FILM[2]),
        255,
    ]
}
