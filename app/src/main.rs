use bevy::prelude::*;
use bevy_brp_runtime::BrpRuntimePlugin;

fn main() -> AppExit {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "medimg-viewer".into(),
                resolution: (1280, 800).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(BrpRuntimePlugin::with_ports(15712, 15713))
        .run()
}
