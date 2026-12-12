//! Core game settings.

use std::{fs, io::ErrorKind, path::Path};

use bevy_ecs::{resource::Resource, schedule::SystemSet, system::{Commands, Res}};
use neoprismatic_proc_macro::Deref;
use serde::{Deserialize, Serialize};

use crate::backend::ecs::extract::Extracted;

/// Extracts the previous frame's [`Settings`] the main world if it has changed.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct SettingsExtractSystem;

/// Render world access to [`Settings`].
/// 
/// This resource will replicate [`Settings`] on extract
#[derive(Resource, Clone, PartialEq, Eq, Debug, Deref)]
#[component(immutable)]
pub struct SettingsAccess(pub(crate) Settings);

impl SettingsAccess {
    pub fn get(&self) -> &Settings {
        &self.0
    }
}

/// Extracts [`Settings`] from the main world and inserts [a clone of it](SettingsAccess) into the render world.
pub fn extract_settings(mut commands: Commands, main_world_settings: Extracted<Res<Settings>>) {
    commands.insert_resource(main_world_settings.render.clone());
}

/// Game settings.
/// 
/// If trying to access this from the render world, see [`SettingsAccess`].
#[derive(Resource, Serialize, Deserialize, Clone, PartialEq, Eq, Default, Debug)]
pub struct Settings {
    pub render: RenderSettings,
}

impl Settings {
    /// Reads the settings file or returns the default settings if none is found.
    pub(crate) fn read(root_dir: &Path) -> Self {
        match fs::read_to_string(root_dir.join("settings.toml")) {
            Ok(file) => match toml::from_str::<Self>(&file) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("[Prismatic] Failed to read settings due to parse error: {err}");
                    Settings::default()
                },
            },
            Err(err) => {
                if err.kind() != ErrorKind::NotFound {
                    eprintln!("[Prismatic] Failed to read settings due to file error: {err}");
                }
                Settings::default()
            },
        }
    }
}

#[derive(Resource, Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct RenderSettings {    
    // TODO: add borderless in future
    /// Whether the window should load in fullscreen.
    pub fullscreen: bool,
    /// Level of mipmapping to apply.
    pub mip_levels: u32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self { 
            fullscreen: false, 
            mip_levels: 5, 
        }
    }
}