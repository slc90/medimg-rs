use bevy::{prelude::*, sprite::Anchor};
use medimg_core::{Plane, Volume};

use crate::{Scan, View, canvas::*};

pub struct Board {
    pub panels: [Rect; 4],
    pub side: Rect,
}

impl Board {
    pub fn new(size: Vec2) -> Self {
        let side = Rect::from_corners(vec2(size.x - 316., 54.), size - vec2(14., 14.));
        let cell = vec2((side.min.x - 34.) * 0.5, (side.height() - 10.) * 0.5).floor();
        let panels = std::array::from_fn(|i| {
            let min = vec2(14., 54.) + vec2((i % 2) as f32, (i / 2) as f32) * (cell + 10.);
            Rect::from_corners(min, min + cell)
        });
        Self { panels, side }
    }

    pub fn film(&self, plane: Plane, v: &Volume<f32>) -> Rect {
        let cell = self.panels[plane as usize];
        let [i, j, _] = plane.axes();
        let s = v.geometry().spacing();
        let dims = v.dims();
        let mm = |a: usize| (dims[a] as f64 * s[a]) as f32;
        let physical = vec2(mm(i), mm(j));
        let scale = ((cell.size() - vec2(60., 74.)) / physical).min_element();
        Rect::from_center_size(cell.center() + vec2(0., 13.), physical * scale)
    }
}

pub fn frame(c: &mut Canvas, cell: Rect, title: &str, status: &str, color: Ink) {
    c.fill(cell, FILM);
    c.fill(
        Rect::from_corners(cell.min, vec2(cell.max.x, cell.min.y + 30.)),
        PANEL,
    );
    c.fill(
        Rect::from_corners(cell.min, cell.min + vec2(3., 30.)),
        color,
    );
    c.left(cell.min + vec2(14., 15.), 14., color, title);
    c.label(
        vec2(cell.max.x - 12., cell.min.y + 15.),
        Anchor::CENTER_RIGHT,
        13.,
        DIM,
        status,
    );
}

pub fn section(c: &mut Canvas, side: Rect, top: f32, title: &str) {
    let p = side.min + vec2(18., top);
    c.line(p + vec2(0., -20.), p + vec2(side.width() - 36., -20.), LINE);
    c.left(p, 13., MINT, title);
}

pub fn row(c: &mut Canvas, side: Rect, y: f32, name: &str, value: impl Into<String>) {
    c.left(side.min + vec2(18., y), 14., DIM, name);
    c.label(
        vec2(side.max.x - 18., side.min.y + y),
        Anchor::CENTER_RIGHT,
        14.,
        TEXT,
        value,
    );
}

pub fn header(c: &mut Canvas, board: &Board, scan: &Scan, view: &View) {
    c.left(vec2(15., 27.), 22., TEXT, "medimg");
    c.left(vec2(110., 28.), 14., MINT, "/   SPATIAL LAB");
    c.left(vec2(300., 28.), 14., DIM, scan.description.clone());
    let side = board.side;
    c.label(
        vec2(side.max.x, 27.),
        Anchor::CENTER_RIGHT,
        13.,
        GOLD,
        "PROTOTYPE     /     LPS   mm",
    );
    c.fill(side, PANEL);
    let v = &scan.volume;
    let [nx, ny, nz] = v.dims();
    let [sx, sy, sz] = v.geometry().spacing();
    let [i, j, k] = view.point;
    let [x, y, z] = v.geometry().physical(view.point.map(|a| a as f64));
    let offset = i + nx * (j + k * ny);
    let value = v.data()[offset];
    c.left(side.min + vec2(18., 24.), 13., MINT, "LINKED VOXEL");
    c.left(side.min + vec2(16., 61.), 30., TEXT, format!("{value:.1}"));
    c.label(
        vec2(side.max.x - 18., side.min.y + 62.),
        Anchor::CENTER_RIGHT,
        15.,
        GOLD,
        format!("GRAY {:03}", view.window.gray(value)),
    );
    row(c, side, 100., "Index", format!("{i}   {j}   {k}"));
    row(c, side, 125., "mm", format!("{x:.2}  {y:.2}  {z:.2}"));
    row(c, side, 150., "Offset", offset.to_string());
    section(c, side, 198., "GRID  /  DISPLAY");
    row(c, side, 227., "Size", format!("{nx} x {ny} x {nz}"));
    row(c, side, 252., "Step", format!("{sx:.3}  {sy:.3}  {sz:.3}"));
    row(
        c,
        side,
        277.,
        "Width / level",
        format!("{:.0} / {:.0}", view.window.width(), view.window.center()),
    );
    let bar = Rect::from_corners(
        side.min + vec2(18., 298.),
        side.min + vec2(side.width() - 18., 308.),
    );
    c.image(bar, |uv| {
        let b = (uv.x * 255.).round() as u8;
        [b, b, b, 255]
    });
    let x = bar.min.x + view.window.gray(value) as f32 / 255. * bar.width();
    c.fill(
        Rect::from_center_size(vec2(x, bar.center().y), vec2(3., 18.)),
        GOLD,
    );
}

pub fn draw_slice(
    c: &mut Canvas,
    board: &Board,
    scan: &Scan,
    view: &View,
    plane: Plane,
    mask: Option<&crate::segment::Mask>,
) -> Result<(), medimg_core::Error> {
    let v = &scan.volume;
    let [title, left, right, top, bottom] = match plane {
        Plane::Axial => ["01   AXIAL", "R", "L", "A", "P"],
        Plane::Coronal => ["02   CORONAL", "R", "L", "S", "I"],
        Plane::Sagittal => ["03   SAGITTAL", "A", "P", "S", "I"],
    };
    let [a, b, layer] = plane.axes();
    let dims = v.dims();
    let (k, total) = (view.point[layer], dims[layer]);
    let cell = board.panels[plane as usize];
    let film = board.film(plane, v);
    let colors = [PINK, MINT, BLUE];
    frame(
        c,
        cell,
        title,
        &format!("{:03} / {total:03}", k + 1),
        colors[layer],
    );
    let pixels = plane.slice(v, k)?;
    let selected = mask
        .filter(|_| view.mask)
        .map(|m| plane.slice(&m.labels, k))
        .transpose()?;
    let size = vec2(dims[a] as f32, dims[b] as f32);
    c.image(film, |uv| {
        let p = (uv * size).as_uvec2();
        let index = p.x as usize + p.y as usize * dims[a];
        let level = view.window.gray(pixels[index]);
        if selected.as_ref().is_some_and(|m| m[index] != 0) {
            [level / 2 + 20, level / 2 + 120, level / 2 + 91, 255]
        } else {
            [level, level, level, 255]
        }
    });
    let screen = |point| {
        let xy = plane.project(point, dims);
        film.min + (Vec2::from_array(xy.map(|x| x as f32)) + 0.5) / size * film.size()
    };
    if view.mode == crate::Mode::Surface
        && let Some(model) = mask.and_then(|m| m.model.as_ref())
    {
        for &[a, b] in model.cut(layer) {
            c.line(screen(a), screen(b), GOLD);
        }
    }
    let mid = film.center();
    for (pos, text) in [
        (vec2(film.min.x - 15., mid.y), left),
        (vec2(film.max.x + 15., mid.y), right),
        (vec2(mid.x, film.min.y - 11.), top),
        (vec2(mid.x, film.max.y + 11.), bottom),
    ] {
        c.label(pos, Anchor::CENTER, 13., TEXT, text);
    }
    let p = screen(view.point.map(|v| v as f64));
    for (axis, dir) in [(a, Vec2::Y), (b, Vec2::X)] {
        for edge in [film.min, film.max] {
            let line = (edge - p) * dir;
            if line.length() > 6. {
                c.line(p + line.normalize() * 6., p + line, colors[axis]);
            }
        }
    }
    c.fill(Rect::from_center_size(p, Vec2::splat(3.)), GOLD);
    let length_mm = if dims[a] as f64 * v.geometry().spacing()[a] >= 200. {
        50.
    } else {
        20.
    };
    let span = length_mm / (dims[a] as f32 * v.geometry().spacing()[a] as f32) * film.width();
    if span <= film.width() * 0.45 {
        let start = vec2(cell.min.x + 14., cell.max.y - 14.);
        let end = start + Vec2::X * span;
        c.line(start, end, DIM);
        for p in [start, end] {
            c.line(p - Vec2::Y * 4., p + Vec2::Y * 4., DIM);
        }
        c.left(end + Vec2::X * 8., 12., DIM, format!("{length_mm} mm"));
    }
    Ok(())
}

/// Same row as the axial crosshair, before windowing.
pub fn profile(c: &mut Canvas, cell: Rect, scan: &Scan, view: &View) {
    frame(c, cell, "04   LINE PROFILE", "RAW   /   X", GOLD);
    let plot = Rect::from_corners(cell.min + vec2(34., 90.), cell.max - vec2(34., 69.));
    let [i, j, k] = view.point;
    let [nx, ny, _] = scan.volume.dims();
    let first = (j + k * ny) * nx;
    let values = &scan.volume.data()[first..first + nx];
    let low = values.iter().copied().fold(f32::INFINITY, f32::min);
    let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    for t in 0..=4 {
        let y = plot.min.y + t as f32 * plot.height() / 4.;
        c.line(vec2(plot.min.x, y), vec2(plot.max.x, y), LINE);
    }
    let sample = |n: usize| {
        let t = (values[n] - low) / (high - low).max(1.);
        plot.min + plot.size() * vec2((n as f32 + 0.5) / nx as f32, 1. - t)
    };
    for n in 1..nx {
        c.line(sample(n - 1), sample(n), MINT);
    }
    let p = sample(i);
    c.line(vec2(p.x, plot.min.y), vec2(p.x, plot.max.y), GOLD);
    c.fill(Rect::from_center_size(p, Vec2::splat(7.)), GOLD);
    c.left(
        plot.min - vec2(0., 28.),
        14.,
        DIM,
        format!("Range   {low:.0} .. {high:.0}"),
    );
    c.left(
        vec2(plot.min.x, plot.max.y + 33.),
        14.,
        GOLD,
        format!("x = {i}    sample = {:.1}", values[i]),
    );
}
