use std::{marker::PhantomData, ops::Deref};

use bevy_app::{App as BevyApp, Update};
use bevy_ecs::{component::Component, query::With, resource::Resource, schedule::{IntoScheduleConfigs, SystemCondition, SystemSet, common_conditions::resource_changed}, system::{Query, Res, System}};

use crate::{backend::{ecs_render::{LastMainSurfaceConfiguration, MainSurfaceConfiguration}, identifier::IdStr, modloader::{ModLoaderContext, SemVer, entry::HardcodedModEntry}}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_CAMERA, SOURCE}};

pub const CORE_CAMERA_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_CAMERA).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: Camera",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds controllable and attachable cameras to the game."),
    icon: ICON,
    dependencies: &[],
    location: MOD_ID_CAMERA,
};

pub fn on_load(_context: &ModLoaderContext, bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    bevy_app
        .add_systems(Update, UpdateAspectRatioOnSurfaceChange::<LastMainSurfaceConfiguration, MainSurfaceConfiguration>::update_changed_aspect_ratios());
    
    println!("[{MOD_ID_CAMERA}] Loaded.");
    Ok(())
}

#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CameraSystems {
    /// Updates the aspect ratio cameras with [`UpdateAspectRatioOnSurfaceChange`] to match their target surface.
    UpdateAspectRatios,
}

/// Marker component that indicates an entity should have it's [`Camera`]'s aspect ratio updated when its target surface changes.
/// 
/// You will need to add [`UpdateAspectRatioOnSurfaceChange::update_changed_aspect_ratios`] or [`UpdateAspectRatioOnSurfaceChange::update_changed_aspect_ratios_without_last`] if `New`/`Old` are not their default values.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
#[require(Camera)]
pub struct UpdateAspectRatioOnSurfaceChange<Old = LastMainSurfaceConfiguration, New = MainSurfaceConfiguration>(PhantomData<Old>, PhantomData<New>)
where 
    New: Resource + Deref<Target = wgpu::SurfaceConfiguration>;

impl<Old, New> UpdateAspectRatioOnSurfaceChange<Old, New>
where 
    Old: Resource + Deref<Target = wgpu::SurfaceConfiguration>,
    New: Resource + Deref<Target = wgpu::SurfaceConfiguration>, {
    /// Returns a system that will update all camera aspect ratios targeting `Old` & `New` whenever the aspect ratio of the surface changes.
    pub fn update_changed_aspect_ratios() -> bevy_ecs::schedule::ScheduleConfigs<Box<dyn System<In = (), Out = ()> + 'static>> {
        Self::update_changed_aspect_ratios_internal.run_if(resource_changed::<New>.and_then(|old: Res<Old>, new: Res<New>| new.width != old.width || new.height != old.height)).in_set(CameraSystems::UpdateAspectRatios)
    }
}

impl<Old, New> UpdateAspectRatioOnSurfaceChange<Old, New>
where 
    Old: Send + Sync + 'static,
    New: Resource + Deref<Target = wgpu::SurfaceConfiguration>, {
    /// Returns a system that will update all camera aspect ratios targeting `Old` & `New` whenever the `New` resource changes.
    /// 
    /// If possible its preferred you use [`UpdateAspectRatioOnSurfaceChange::update_changed_aspect_ratios`] as it will only update when the aspect ratio actually changes, rather than whenever the surface resource updates.
    pub fn update_changed_aspect_ratios_without_last() -> bevy_ecs::schedule::ScheduleConfigs<Box<dyn System<In = (), Out = ()> + 'static>> {
        Self::update_changed_aspect_ratios_internal.run_if(resource_changed::<New>).in_set(CameraSystems::UpdateAspectRatios)
    }
    
    /// Internal only function that actually changes the aspect ratios.
    fn update_changed_aspect_ratios_internal(new: Res<New>, cameras: Query<&mut Camera, With<Self>>) {
        let aspect_ratio = new.width as f32 / new.height as f32;
        cameras.into_iter().for_each(|mut camera| camera.aspect_ratio = aspect_ratio);
    }
}

/// 3D perspective camera component.
#[derive(Component, Clone, Debug)]
pub struct Camera {
    /// The field of view on the y axis, in radians.
    pub fov_y_radians: f32,
    /// The aspect ratio of the camera's view.
    pub aspect_ratio: f32,
    /// Near plane clipping distance.
    pub z_near: f32,
    /// Far plane clipping distance.
    pub z_far: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { 
            fov_y_radians: 70f32.to_radians(), 
            aspect_ratio: 1., 
            z_near: 0.01, 
            z_far: 10000., 
        }
    }
}