//! Ecs types used in/tied to the rendering sub-app.

use std::sync::Arc;

use bevy_app::AppLabel;
use bevy_ecs::{resource::Resource, schedule::{ScheduleLabel, SystemSet}, system::{Commands, Res, SystemState}, world::World};
use neoprismatic_proc_macro::{Deref, DerefMut};
use parking_lot::Mutex;
use wgpu::{Adapter, CurrentSurfaceTexture, Device, Queue, Surface, SurfaceConfiguration, SurfaceTexture} ;
use winit::window::Window;

/// [`AppLabel`] used for the rendering sub-app.
#[derive(AppLabel, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct RenderAppLabel;

/// Schedule run the first time assets are loaded, after [`ModLoadingCompleted`](crate::backend::modloader::ecs::ModLoadingCompleted).
/// 
/// This will be called on the main world, then the render world.<br>
/// When this is run on the render world, all system params normally exclusive to [`Extract`](crate::backend::ecs::extract::Extract) will be available.
#[derive(ScheduleLabel, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct InitializeAssets;

/// Schedule run every time assets are reloaded (excluding initialization, see [`InitializeAssets`]).
/// 
/// This will be called on the main world, then the render world.
/// When this is run on the render world, all system params normally exclusive to [`Extract`](crate::backend::ecs::extract::Extract) will be available.
#[derive(ScheduleLabel, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct ReloadAssets;

/// Schedule run every frame in the render sub-app.
#[derive(ScheduleLabel, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Render;

/// System set used to split [`Render`] into multiple stages.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RenderSystems {
    /// Applies commands enqueued during [`Extract`](crate::backend::ecs::extract::Extract).
    ApplyExtractCommands,
    Prepare,
    Draw,
    Present,
    Cleanup,
}

/// Main [`Window`] used to render the game/collect input.
#[derive(Resource, Debug, Deref)]
#[component(immutable)]
pub struct MainWindow(pub Arc<Window>);

/// [`Adapter`] used by the [main window](MainWindow).
#[derive(Resource, Debug, Deref)]
#[component(immutable)]
pub struct MainAdapter(pub Adapter);

/// [`Device`] used by the [main window](MainWindow).
#[derive(Resource, Debug, Deref)]
#[component(immutable)]
pub struct MainDevice(pub Device);

/// [`Queue`] used by the [main window](MainWindow).
#[derive(Resource, Debug, Deref)]
#[component(immutable)]
pub struct MainQueue(pub Queue);

/// [`Surface`] used by the [main window](MainWindow).
#[derive(Resource, Debug, Deref)]
#[component(immutable)]
pub struct MainSurface(pub Arc<Surface<'static>>);

/// [`SurfaceTexture`] created from [`MainSurface`].
/// 
/// By default [`MainSurfaceTextureManager`] will handle creating and presenting this every frame though this behaviour can be disabled or intercepted.
#[derive(Resource, Debug, Deref, DerefMut)]
pub struct MainSurfaceTexture(pub SurfaceTexture);

/// Marker resource that forces the game to reconfigure the [main surface](MainSurface) if present at the start of a frame.
/// 
/// Automatically removed when handled.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct ForceMainSurfaceReconfigure;

/// Marker resource to indicate the [main surface](MainSurface) is lost.
/// 
/// Automatically removed when handled.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct MainSurfaceLost;

/// Resource used to control the default behaviour for creating and presenting [`MainSurfaceTexture`].
#[derive(Resource, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub enum MainSurfaceTextureManager {
    /// Surface manager will not do anything.
    Disabled,
    /// Creates [`MainSurfaceTexture`] at the start of every frame, if it doesn't already exist.
    CreateOnly,
    /// Presents [`MainSurfaceTexture`] at the end of every frame, if it exists.
    PresentOnly,
    /// Runs the effects of [`CreateOnly`](Self::CreateOnly) and [`PresentOnly`](Self::PresentOnly).
    #[default]
    CreateAndPresent,
}

impl MainSurfaceTextureManager {
    /// Creates [`MainSurfaceTexture`], should skip running if the resource already exists.
    pub fn create(mut commands: Commands, surface: Res<MainSurface>) {
        match surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture) => commands.insert_resource(MainSurfaceTexture(texture)),
            CurrentSurfaceTexture::Suboptimal(texture) => {
                commands.insert_resource(MainSurfaceTexture(texture));
                commands.insert_resource(ForceMainSurfaceReconfigure);
            },
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => {}, // Skip frame.
            CurrentSurfaceTexture::Outdated => commands.insert_resource(ForceMainSurfaceReconfigure),
            CurrentSurfaceTexture::Lost => commands.insert_resource(MainSurfaceLost),
            // TODO: handle this
            CurrentSurfaceTexture::Validation => eprintln!("[MainSurfaceTextureManager] Encountered validation error whilst trying attempting `get_current_texture` on `MainSurface`"),
        }
    }

    /// Presents [`MainSurfaceTexture`], should skip running if the resource doesnt exist.
    pub fn present(world: &mut World, queue: &mut SystemState<Res<MainQueue>>) {
        let maybe_surface_texture = world.remove_resource::<MainSurfaceTexture>();
        let Some(surface_texture) = maybe_surface_texture else {
            return;
        };
        match queue.get(world) {
            Ok(queue) => queue.present(surface_texture.0),
            Err(err) => {
                eprintln!("[MainSurfaceTextureManager] Failed to present `MainSurfaceTexture` due to error {err}");
            },
        }
    }
}

/// [`SurfaceConfiguration`] used by [`MainSurface`], shared directly with the backend.
/// 
/// Mutating this value will not automatically cause the game to reconfigure the surface, you will need to insert [`ForceMainSurfaceReconfigure`] to apply changes.
#[derive(Resource, Debug, Deref)]
#[component(immutable)]
pub struct MainSurfaceConfigurationMutex(pub Arc<Mutex<SurfaceConfiguration>>);

/// [`SurfaceConfiguration`] used by [`MainSurface`], updated whenever the main surface is reconfigured.
#[derive(Resource, Debug, Deref)]
#[component(immutable)]
pub struct MainSurfaceConfiguration(pub SurfaceConfiguration);

impl MainSurfaceConfiguration {
    /// System run condition that checks whether the [main surface](MainSurface)'s format changed since last frame.
    pub fn format_changed(current: Res<Self>, last: Res<LastMainSurfaceConfiguration>) -> bool {
        current.format != last.format
    }
    
    /// System run condition that checks whether the [main surface](MainSurface)'s dimensions changed since last frame.
    pub fn dimensions_changed(current: Res<Self>, last: Res<LastMainSurfaceConfiguration>) -> bool {
        current.width != last.width || current.height != last.height
    }
}

/// [`SurfaceConfiguration`] from before the last time [`MainSurface`] was reconfigured.
#[derive(Resource, Debug, Deref)]
#[component(immutable)]
pub struct LastMainSurfaceConfiguration(pub SurfaceConfiguration);
