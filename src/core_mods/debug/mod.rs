use std::f32::consts::FRAC_PI_2;

use bevy_app::{App as BevyApp, Update};
use bevy_ecs::{component::Component, schedule::IntoScheduleConfigs, system::{Populated, Res}};
use bevy_time::Time;
use glam::{DVec2, EulerRot, Quat, Vec2, Vec3Swizzles};
use winit::keyboard::KeyCode;

use crate::{backend::{ecs::input::{ButtonInput, CursorInput}, identifier::IdStr, modloader::{LoadingMod, ModLoaderContext, SemVer, entry::HardcodedModEntry}, transform::Transform}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_DEBUG, SOURCE}};

pub const DEBUG_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_DEBUG).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Debug",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("\
        Adds debugging utilities to the game.\n\
        \n\
        This mod is intended to provide some debugging tools and act as a flag for other mods to enable debugging features, as such it generally should be in the release version of any modpack.\
    "),
    icon: ICON,
    dependencies: &[],
    location: MOD_ID_DEBUG,
};

pub fn on_load(_context: &ModLoaderContext, _loading_mod: &LoadingMod, bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    println!("[on_load] {MOD_ID_DEBUG} loaded.");
    bevy_app
        .add_systems(Update, (
            rotate_debug_rotation_controller,
            move_debug_movement_controller
        ).chain());
    
    // bevy_app.add_systems(Update, |time: Res<Time>, mut index: bevy_ecs::system::Local<usize>, mut frames: bevy_ecs::system::Local<Vec<u128>>| { 
    //     if frames.is_empty() {
    //         frames.resize(1000, 0);
    //     }

    //     let micros = time.delta().as_micros();
    //     frames[*index] = micros; 
    //     *index = (*index + 1) % 1000;
    //     println!("{} FPS", if let Some(fps) = 1_000_000_000_u128.checked_div(frames.iter().sum::<u128>()) { fps.to_string() } else { "inf".to_string() }); 
    // });

    Ok(())
}

/// Movement controller that allows movement on all 3 axes using WASD+QE.
#[derive(Component, Debug)]
pub struct DebugMovementController {
    pub speed: f32,
}

impl Default for DebugMovementController {
    fn default() -> Self {
        Self { 
            speed: 20., 
        }
    }
}

/// Rotation controller that allows pitch/yaw rotation via the mouse.
#[derive(Component, Debug)]
pub struct DebugRotationController {
    pub sensitivity_multiplier: f32,
}

impl Default for DebugRotationController {
    fn default() -> Self {
        Self { 
            sensitivity_multiplier: 1., 
        }
    }
}

pub fn move_debug_movement_controller(
    transforms: Populated<(&mut Transform, &DebugMovementController)>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
) {
    let reset = keyboard_input.get_frame_state(&KeyCode::KeyR).was_pressed();
    let x = keyboard_input.get_frame_state(&KeyCode::KeyA).axis(keyboard_input.get_frame_state(&KeyCode::KeyD)) as f32;
    let z = keyboard_input.get_frame_state(&KeyCode::KeyW).axis(keyboard_input.get_frame_state(&KeyCode::KeyS)) as f32;
    let y = keyboard_input.get_frame_state(&KeyCode::KeyQ).axis(keyboard_input.get_frame_state(&KeyCode::KeyE)) as f32;

    if !reset && x == 0. && y == 0. && z == 0. {
        return;
    }

    transforms.into_iter().for_each(|(mut transform, debug_movement_controller)| {
        if reset {
            transform.translation = transform.translation.map(|x| (x / 32.).floor() * 32.);
            println!("Reset to {}", transform.translation);
            return;
        }
        
        let offset = (
            transform.left().with_y(0.).normalize() * x + 
            transform.down().with_xz(Vec2::ZERO).normalize() * y + 
            transform.forward().with_y(0.).normalize() * z
        ) * debug_movement_controller.speed * time.delta_secs();
        transform.translation += offset;
    });
}

pub fn rotate_debug_rotation_controller(
    transforms: Populated<(&mut Transform, &DebugRotationController)>,
    cursor_input: Res<CursorInput>,
) {
    let cursor_delta = cursor_input.get_physical_delta();
    if cursor_delta.abs_diff_eq(DVec2::ZERO, f64::EPSILON) {
        return;
    }

    transforms.into_iter().for_each(|(mut transform, debug_rotation_controller)| {
        const PITCH_MAX: f32 = FRAC_PI_2 - 0.01;
        
        let scaled_cursor_delta = cursor_delta.as_vec2() * (-debug_rotation_controller.sensitivity_multiplier * 0.005);

        let (yaw, pitch, roll) = transform.rotation.to_euler(EulerRot::YXZ);
        transform.rotation = Quat::from_euler(
            EulerRot::YXZ, 
            yaw + scaled_cursor_delta.x, 
            (pitch + scaled_cursor_delta.y).clamp(-PITCH_MAX, PITCH_MAX), 
            roll,
        );
    });
}