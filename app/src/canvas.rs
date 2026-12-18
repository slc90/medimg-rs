//! A single sRGB image for the experiment, with Bevy text on top.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    sprite::Anchor,
};

pub type Ink = [u8; 4];
pub const BASE: Ink = [10, 16, 24, 255];
pub const PANEL: Ink = [16, 25, 36, 255];
pub const FILM: Ink = [3, 6, 10, 255];
pub const LINE: Ink = [42, 58, 74, 255];
pub const TEXT: Ink = [226, 237, 247, 255];
pub const DIM: Ink = [145, 168, 187, 255];
pub const MINT: Ink = [87, 224, 192, 255];
pub const GOLD: Ink = [255, 190, 102, 255];
pub const BLUE: Ink = [113, 176, 255, 255];
pub const PINK: Ink = [251, 139, 157, 255];

#[derive(Component)]
pub struct Overlay;

pub struct Canvas {
    size: UVec2,
    pixels: Vec<Ink>,
    labels: Vec<(Vec2, Anchor, f32, Ink, String)>,
}

impl Canvas {
    pub fn new(size: Vec2) -> Self {
        let size = size.round().as_uvec2();
        Self {
            size,
            pixels: vec![BASE; (size.x * size.y) as usize],
            labels: vec![],
        }
    }

    pub fn fill(&mut self, rect: Rect, color: Ink) {
        let clip = |p: Vec2| p.round().as_uvec2().min(self.size);
        let a = clip(rect.min);
        let b = clip(rect.max);
        for y in a.y..b.y {
            let start = (y * self.size.x + a.x) as usize;
            self.pixels[start..start + (b.x - a.x) as usize].fill(color);
        }
    }

    pub fn image(&mut self, rect: Rect, mut sample: impl FnMut(Vec2) -> Ink) {
        let end = rect.max.ceil().as_uvec2().min(self.size);
        for y in rect.min.y.floor() as u32..end.y {
            for x in rect.min.x.floor() as u32..end.x {
                let uv = (vec2(x as f32, y as f32) + 0.5 - rect.min) / rect.size();
                if uv.min_element() >= 0. && uv.max_element() < 1. {
                    self.pixels[(y * self.size.x + x) as usize] = sample(uv);
                }
            }
        }
    }

    pub fn line(&mut self, a: Vec2, b: Vec2, color: Ink) {
        let n = (b - a).abs().max_element().ceil().max(1.) as usize;
        for i in 0..=n {
            // Keep a horizontal/vertical coordinate exact at a pixel boundary.
            let p = (a + (b - a) * (i as f32 / n as f32)).floor().as_ivec2();
            if p.min_element() >= 0 && p.as_uvec2().cmplt(self.size).all() {
                self.pixels[(p.y as u32 * self.size.x + p.x as u32) as usize] = color;
            }
        }
    }

    pub fn label(
        &mut self,
        p: Vec2,
        anchor: Anchor,
        size: f32,
        color: Ink,
        text: impl Into<String>,
    ) {
        self.labels.push((p, anchor, size, color, text.into()));
    }

    pub fn left(&mut self, p: Vec2, size: f32, color: Ink, text: impl Into<String>) {
        self.label(p, Anchor::CENTER_LEFT, size, color, text);
    }

    pub fn show(self, commands: &mut Commands, images: &mut Assets<Image>) {
        let image = Image::new(
            Extent3d {
                width: self.size.x,
                height: self.size.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            self.pixels.into_flattened(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        commands.spawn((Overlay, Sprite::from_image(images.add(image))));
        let center = self.size.as_vec2() * 0.5;
        for (p, anchor, size, [r, g, b, _], text) in self.labels {
            commands.spawn((
                Overlay,
                Text2d::new(text),
                TextFont {
                    font_size: FontSize::Px(size),
                    ..default()
                },
                TextColor(Color::srgb_u8(r, g, b)),
                anchor,
                Transform::from_xyz((p.x - center.x).round(), (center.y - p.y).round(), 1.),
            ));
        }
    }
}
