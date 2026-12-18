mod board;
mod canvas;
mod gpu;
mod model;
mod rays;
mod segment;

use bevy::{
    input::mouse::MouseWheel,
    prelude::*,
    window::{PrimaryWindow, WindowResizeConstraints, WindowResolution},
};
use bevy_brp_runtime::BrpRuntimePlugin;
use board::{Board, draw_slice, header, profile, row, section};
use canvas::{Canvas, Overlay};
use medimg_core::{Plane, Volume, WindowLevel, phantom, read_mha};

#[derive(Resource)]
struct Scan {
    volume: Volume<f32>,
    description: String,
    initial: WindowLevel,
    threshold: i32,
    rays: rays::Settings,
}

impl Scan {
    fn load(path: Option<std::ffi::OsString>) -> Result<Self, Box<dyn std::error::Error>> {
        let rays = rays::Settings::new(path.is_none());
        let (volume, description, initial, threshold) = if let Some(path) = path {
            let image = read_mha(path)?;
            (
                image.volume.into_lps()?,
                format!("METAIMAGE   /   {}", image.element_type),
                WindowLevel::new(-650., 1500.)?,
                300,
            )
        } else {
            (
                phantom(3)?,
                "PHANTOM   /   R 45 mm".into(),
                WindowLevel::new(0., 1900.)?,
                150,
            )
        };
        if volume.data().iter().any(|v| !v.is_finite()) {
            return Err("non-finite sample in volume".into());
        }
        Ok(Self {
            volume,
            description,
            initial,
            threshold,
            rays,
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Profile,
    Surface,
}

#[derive(Resource, Clone, Copy, PartialEq)]
struct View {
    point: [usize; 3],
    window: WindowLevel,
    threshold: i32,
    mask: bool,
    smooth: bool,
    mode: Mode,
    orbit: model::Orbit,
}

impl View {
    fn new(scan: &Scan) -> Self {
        Self {
            point: scan.volume.dims().map(|n| n / 2),
            window: scan.initial,
            threshold: scan.threshold,
            mask: false,
            smooth: false,
            mode: Mode::Profile,
            orbit: model::Orbit {
                yaw: 0.48,
                pitch: 0.23,
                zoom: 0.87,
            },
        }
    }
}

fn main() -> AppExit {
    let mut args = std::env::args_os().skip(1).peekable();
    let compare = args.next_if(|s| s == "--compare").is_some();
    let path = args.next();
    let help = path.as_ref().is_some_and(|s| s == "--help" || s == "-h");
    if help || args.next().is_some() {
        eprintln!("medimg-viewer [--compare] [volume.mha]\nOmit the file for a synthetic sphere.");
        return if help {
            AppExit::Success
        } else {
            AppExit::error()
        };
    }
    let scan = match Scan::load(path) {
        Ok(scan) => scan,
        Err(error) => {
            eprintln!("Cannot open volume: {error}");
            return AppExit::error();
        }
    };
    if compare {
        return match rays::compare(&scan) {
            Ok(()) => AppExit::Success,
            Err(e) => {
                eprintln!("Comparison failed: {e}");
                AppExit::error()
            }
        };
    }
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "medimg-viewer  /  Spatial lab".into(),
                resolution: WindowResolution::new(1280, 840).with_scale_factor_override(1.),
                resize_constraints: WindowResizeConstraints {
                    min_width: 980.,
                    min_height: 740.,
                    ..default()
                },
                ..default()
            }),
            ..default()
        }))
        .add_plugins(BrpRuntimePlugin::with_ports(15712, 15713))
        .insert_resource(View::new(&scan))
        .insert_resource(scan)
        .init_resource::<segment::Analysis>()
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Camera2d);
        })
        .add_systems(Update, (input, draw).chain())
        .run()
}

fn input(
    scan: Res<Scan>,
    mut view: ResMut<View>,
    window: Single<&Window, With<PrimaryWindow>>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut wheel: MessageReader<MouseWheel>,
    mut last_cursor: Local<Option<Vec2>>,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
    let mut next = *view;
    if keys.just_pressed(KeyCode::KeyR) {
        next = View::new(&scan);
    }
    segment::controls(&mut next, &keys);
    if keys.just_pressed(KeyCode::Digit4) {
        next.mode = Mode::Profile;
    }
    if keys.just_pressed(KeyCode::Digit5) {
        next.mode = Mode::Surface;
    }
    for (key, center, width) in [
        (KeyCode::Digit1, -650., 1500.),
        (KeyCode::Digit2, 50., 400.),
        (KeyCode::Digit3, 400., 1800.),
    ] {
        if keys.just_pressed(key) {
            next.window = WindowLevel::new(center, width)?;
        }
    }
    let cursor = window.cursor_position();
    let motion = cursor.zip(*last_cursor).map_or(Vec2::ZERO, |(a, b)| a - b);
    *last_cursor = cursor;
    if buttons.pressed(MouseButton::Right) && !buttons.just_pressed(MouseButton::Right) {
        let center = (next.window.center() - motion.y * 3.).clamp(-4000., 6000.);
        let width = (next.window.width() + motion.x * 5.).clamp(1., 10000.);
        next.window = WindowLevel::new(center, width)?;
    }
    let scroll = wheel
        .read()
        .filter(|e| e.y != 0.)
        .map(|e| e.y.signum() as isize)
        .sum::<isize>();
    if let Some(cursor) = cursor {
        let layout = Board::new(window.size());
        if next.mode != Mode::Profile && layout.panels[3].contains(cursor) {
            let delta =
                if buttons.pressed(MouseButton::Left) && !buttons.just_pressed(MouseButton::Left) {
                    motion
                } else {
                    Vec2::ZERO
                };
            next.orbit.adjust(delta, scroll);
        }
        let dims = scan.volume.dims();
        for plane in Plane::ALL {
            if !layout.panels[plane as usize].contains(cursor) {
                continue;
            }
            let [a, b, k] = plane.axes();
            next.point[k] = next.point[k].saturating_add_signed(scroll).min(dims[k] - 1);
            let film = layout.film(plane, &scan.volume);
            if (buttons.pressed(MouseButton::Left) || buttons.just_pressed(MouseButton::Left))
                && film.contains(cursor)
            {
                let uv = (cursor - film.min) / film.size();
                let pixel = [
                    (uv.x * dims[a] as f32) as usize,
                    (uv.y * dims[b] as f32) as usize,
                ];
                if let Some(p) = plane.pick(pixel, next.point[k], dims) {
                    next.point = p;
                }
            }
        }
    }
    view.set_if_neq(next);
    Ok(())
}

fn draw(
    mut commands: Commands,
    scan: Res<Scan>,
    view: Res<View>,
    mut analysis: ResMut<segment::Analysis>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut last_size: Local<Vec2>,
    mut images: ResMut<Assets<Image>>,
    previous: Query<Entity, With<Overlay>>,
) -> Result {
    let size = window.size();
    if size.x < 940. || size.y < 700. || (!view.is_changed() && *last_size == size) {
        return Ok(());
    }
    *last_size = size;
    let layout = Board::new(size);
    let mut c = Canvas::new(size);
    header(&mut c, &layout, &scan, &view);
    let mut mask = analysis.select(&scan, &view)?;
    if view.mode == Mode::Surface
        && let Some(m) = mask.as_deref_mut()
    {
        let model = m.model.get_or_insert_with(|| model::Model::new(&m.labels));
        model.update_cuts(view.point);
        model.show(&mut c, layout.panels[3], &view, &m.labels);
    }
    for plane in Plane::ALL {
        draw_slice(&mut c, &layout, &scan, &view, plane, mask.as_deref())?;
    }
    if view.mode == Mode::Profile {
        profile(&mut c, layout.panels[3], &scan, &view);
    }
    if let Some(mask) = mask {
        mask.report(&mut c, layout.side);
    } else {
        section(&mut c, layout.side, 362., "MASK   /   OFF");
        row(
            &mut c,
            layout.side,
            387.,
            "Threshold",
            format!(">= {}", view.threshold),
        );
    }
    section(&mut c, layout.side, 456., "CONTROLS");
    for (i, (name, key)) in [
        ("Link voxel", "Click / drag"),
        ("Change slice", "Wheel"),
        ("Width / level", "Right drag"),
        ("Presets / reset", "1  2  3  /  R"),
        ("Mask / filter", "M  /  F"),
        ("Threshold", "[  ]"),
        ("Profile / mesh", "4  /  5"),
        ("Rotate / zoom", "Drag / wheel"),
    ]
    .into_iter()
    .enumerate()
    {
        row(&mut c, layout.side, 482. + i as f32 * 22., name, key);
    }
    for entity in &previous {
        commands.entity(entity).despawn();
    }
    c.show(&mut commands, &mut images);
    Ok(())
}
