//! Read the ray left to right. Bars are individual opacity contributions,
//! the line is their cumulative sum (hence the final pixel opacity).
use bevy::{prelude::*, sprite::Anchor};
use medimg_core::Sample;

use crate::{board::section, canvas::*};

pub fn compact(side: Rect) -> bool {
    side.height() < 800.
}

pub fn plot(c: &mut Canvas, side: Rect, ray: &[Sample], selected: usize) {
    let title_y = if compact(side) { 580. } else { 675. };
    let top = side.min + vec2(18., title_y + 21.);
    let size = vec2(side.width() - 36., (side.max.y - top.y - 34.).min(120.));
    let bottom = top + Vec2::Y * size.y;
    let peak = ray.iter().map(|s| s.weight).fold(0., f32::max);
    if peak <= 0. || size.y < 36. {
        return;
    }
    section(c, side, title_y, "RAY  /  FRONT TO BACK");
    let plot = Rect::from_corners(top, top + size);
    c.fill(plot, FILM);
    let dx = size.x / ray.len() as f32;
    let x = |i: usize| Vec2::X * (i as f32 + 0.5) * dx;
    for (i, s) in ray.iter().enumerate() {
        let origin = bottom + x(i);
        if s.weight > 0. {
            let height = size.y * s.weight / peak;
            c.line(origin, origin - height * Vec2::Y, MINT);
        }
    }
    let mut previous = bottom;
    for (i, s) in ray.iter().enumerate() {
        let p = bottom + x(i) - Vec2::Y * size.y * s.accumulated[3];
        c.line(previous, p, GOLD);
        previous = p;
    }
    c.line(
        top + x(selected),
        bottom + x(selected),
        [133, 144, 165, 255],
    );
    for (value, color) in [
        (ray[selected].weight / peak, TEXT),
        (ray[selected].accumulated[3], GOLD),
    ] {
        let point = bottom + x(selected) - Vec2::Y * size.y * value;
        c.fill(Rect::from_center_size(point, Vec2::splat(5.)), color);
    }
    c.left(
        bottom + vec2(0., 19.),
        12.,
        MINT,
        format!("w : 0..{peak:.4}"),
    );
    c.label(
        bottom + vec2(size.x, 19.),
        Anchor::CENTER_RIGHT,
        12.,
        GOLD,
        "alpha : 0..1",
    );
}
