use bevy::prelude::*;
use medimg_core::{Error, Volume};

use crate::{
    Scan, View,
    board::{row, section},
    canvas::Canvas,
};

pub fn controls(view: &mut View, keys: &ButtonInput<KeyCode>) {
    if keys.just_pressed(KeyCode::KeyM) {
        view.mask = !view.mask;
    }
    if keys.just_pressed(KeyCode::KeyF) {
        view.smooth = !view.smooth;
        view.mask = true;
    }
    for (key, delta) in [(KeyCode::BracketLeft, -50), (KeyCode::BracketRight, 50)] {
        if keys.just_pressed(key) {
            view.threshold = (view.threshold + delta).clamp(-4000, 6000);
            view.mask = true;
        }
    }
}

/// The displayed intensities always come from the original scan. Only the
/// input to segmentation changes when toggling the filter.
#[derive(Default, Resource)]
pub struct Analysis {
    filtered: Option<Volume<f32>>,
    mask: Option<Mask>,
}

pub struct Mask {
    key: (i32, bool),
    pub labels: Volume<u8>,
    count: usize,
    pub model: Option<crate::model::Model>,
}

impl Analysis {
    pub fn select(&mut self, scan: &Scan, view: &View) -> Result<Option<&mut Mask>, Error> {
        if view.mode == crate::Mode::Volume || (!view.mask && view.mode != crate::Mode::Surface) {
            return Ok(None);
        }
        let key = (view.threshold, view.smooth);
        if self.mask.as_ref().is_none_or(|m| m.key != key) {
            let source = if view.smooth {
                match self.filtered {
                    Some(ref v) => v,
                    None => self.filtered.insert(scan.volume.smooth()?),
                }
            } else {
                &scan.volume
            };
            let labels = source.threshold(view.threshold as f32)?;
            self.mask = Some(Mask {
                key,
                count: labels.foreground_count(),
                labels,
                model: None,
            });
        }
        Ok(self.mask.as_mut())
    }
}

impl Mask {
    pub fn report(&self, c: &mut Canvas, side: Rect) {
        let (threshold, smooth) = self.key;
        let source = if smooth { "SMOOTH" } else { "RAW" };
        section(
            c,
            side,
            362.,
            &format!("MASK   /   {source} >= {threshold}"),
        );
        let ml = self.count as f64 * self.labels.geometry().voxel_mm3() / 1000.;
        row(c, side, 387., "Voxels", self.count.to_string());
        row(c, side, 411., "Count volume", format!("{ml:.3} mL"));
    }
}
