//! Types and functions responsible for actually running the game's skeleton.

use std::{path::PathBuf, sync::{Arc, atomic::{AtomicBool, Ordering}}};

use bevy_app::{App as BevyApp, FixedPostUpdate, PluginsState, PostUpdate, SubApp as BevySubApp, TaskPoolOptions, TaskPoolPlugin, TaskPoolThreadAssignmentPolicy};
use bevy_ecs::{change_detection::DetectChanges, schedule::{IntoScheduleConfigs, Schedule, ScheduleBuildSettings, ScheduleLabel, Schedules, SystemCondition, common_conditions::{not, resource_exists}}, system::Res, world::{Mut, World as BevyWorld}};
use bevy_tasks::{IoTaskPool, Task};
use bevy_time::TimePlugin;
use glam::DVec2;
use hashbrown::HashMap;
use parking_lot::Mutex;
use winit::{application::ApplicationHandler, event::{KeyEvent, MouseButton, WindowEvent}, event_loop::ActiveEventLoop, keyboard::{KeyCode, PhysicalKey}, window::{Fullscreen, Window, WindowAttributes, WindowId}};

use crate::backend::{ecs::{entity::{DespawnedCounterparts, SyncEntityCounterpartsSystem, sync_entity_counterparts}, extract::{Extract, Extracted, ExtractionWorld, run_schedule_in_render_world_with_extract}, input::{ButtonInput, CursorInput, InputTickSystems}, render::{ForceMainSurfaceReconfigure, InitializeAssets, LastMainSurfaceConfiguration, MainAdapter, MainDevice, MainQueue, MainSurface, MainSurfaceConfiguration, MainSurfaceConfigurationMutex, MainSurfaceLost, MainSurfaceTexture, MainSurfaceTextureManager, MainWindow, ReloadAssets, Render, RenderAppLabel, RenderSystems}}, modloader::{ModLoadError, ModLoader, ecs::ModLoadingCompleted, entry::ModLookupKey}, prismatic::ModLoaderTaskState::{EnabledReadMissing, EnabledReadPartiallyFailed, UnloadingModsFailed}, settings::{Settings, SettingsAccess, SettingsExtractSystem, extract_settings}, transform::{TransformSystems, apply_translation_attachments, compute_transform_affines}};

/// The actual game itself.
pub struct Prismatic {
    pub main_window_state: WindowState,
    pub bevy_app: Option<BevyApp>,

    pub(super) modloader: *mut ModLoader,
    pub(super) game_state: GameState,
    
    pub root_dir: PathBuf,
}

#[derive(Default, Debug)]
pub enum GameState {
    #[default]
    Initializing,
    AwaitingModLoader(ModLoaderTaskState),
    Menu,
}

#[derive(Debug)]
pub enum ModLoaderTaskState {
    Indexing(Task<anyhow::Result<()>>),
    IndexingFailed(anyhow::Error),
    EnabledRead(Task<anyhow::Result<(Vec<ModLookupKey>, Vec<toml::de::Error>)>>),
    EnabledReadPartiallyFailed(Vec<ModLookupKey>, Vec<toml::de::Error>),
    EnabledReadFailed(anyhow::Error),
    EnabledReadMissing(Vec<ModLookupKey>),
    LoadingModsFailed(ModLoadError),
    UnloadingMods { 
        task: Task<anyhow::Result<()>>,
        load_on_finished: bool, 
    },
    UnloadingModsFailed(anyhow::Error),
}

impl ModLoaderTaskState {
    /// Runs `ModLoader::index_mods` on the IO task pool.
    /// 
    /// # Safety
    /// 
    /// Holds dereferenced mutable access to `modloader` until the returned task is complete.
    pub unsafe fn begin_indexing(modloader: *mut ModLoader) -> Self {
        let modloader = unsafe { &mut *modloader };
        
        Self::Indexing(IoTaskPool::get().spawn(async move { 
            modloader.index_mods()
        }))
    }

    /// Runs `ModLoader::read_enabled_toml` on the IO task pool.
    /// 
    /// # Safety
    /// 
    /// Holds dereferenced mutable access to `modloader` until the returned task is complete.
    pub unsafe fn begin_enabled_read(modloader: *mut ModLoader) -> Self {
        let modloader = unsafe { &mut *modloader };
        Self::EnabledRead(IoTaskPool::get().spawn(async move { 
            modloader.read_enabled_toml()
        }))
    }
}

#[derive(Default, Debug)]
pub struct WindowState {
    pub window: Option<Arc<Window>>,
    pub gpu_state: Option<GpuState>,
    pub focused: bool,
    pub input_tracker: InputTracker,
}

#[derive(Debug)]
pub struct GpuState {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,

    pub surface: Arc<wgpu::Surface<'static>>,
    pub surface_config: Arc<Mutex<wgpu::SurfaceConfiguration>>,
    pub force_reconfig_next_frame: bool,

    pub required_features: wgpu::Features,
    pub device_lost: Arc<AtomicBool>,
}

impl GpuState {
    pub const MAIN_GPU_STATE_FEATURES: wgpu::Features = 
        wgpu::Features::INDIRECT_FIRST_INSTANCE
        .union(wgpu::Features::TEXTURE_BINDING_ARRAY)
        .union(wgpu::Features::PARTIALLY_BOUND_BINDING_ARRAY)
        .union(wgpu::Features::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING);

    pub fn new(window: Arc<Window>, required_features: wgpu::Features) -> anyhow::Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });

        let surface = instance.create_surface(window.clone())?;
        futures_lite::future::block_on(Self::new_2(window, instance, surface, required_features))
    }

    pub async fn new_2(window: Arc<Window>, instance: wgpu::Instance, surface: wgpu::Surface<'static>, required_features: wgpu::Features) -> anyhow::Result<Self> {
        let adapter = wgpu::util::initialize_adapter_from_env_or_default(&instance, Some(&surface)).await?;

        let adapter_limits = adapter.limits();
        let (device, queue) = adapter.request_device(&wgpu::wgt::DeviceDescriptor {
            label: None,
            required_features,
            required_limits: wgpu::Limits {
                max_bind_groups: adapter_limits.max_bind_groups,
                max_buffer_size: adapter_limits.max_buffer_size,
                max_storage_buffer_binding_size: adapter_limits.max_storage_buffer_binding_size,
                min_uniform_buffer_offset_alignment: adapter_limits.min_uniform_buffer_offset_alignment,
                min_storage_buffer_offset_alignment: adapter_limits.min_storage_buffer_offset_alignment,
                max_binding_array_elements_per_shader_stage: adapter_limits.max_binding_array_elements_per_shader_stage,
                ..wgpu::Limits::defaults()
            },
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::default(),
            trace: wgpu::Trace::Off,
        }).await?;

        let device_lost = Arc::new(AtomicBool::new(false));
        let device_lost_callback_flag = device_lost.clone();
        device.set_device_lost_callback(move |reason, message| {
            eprintln!("[GpuState] Device lost {reason:?}: {message}");
            device_lost_callback_flag.store(true, Ordering::SeqCst);
        });

        let surface_capabilities = surface.get_capabilities(&adapter);
        let surface_format = surface_capabilities.formats
            .iter()
            .find(|f| matches!(f, wgpu::TextureFormat::R16Float))
            .copied()
            .or(surface_capabilities.formats.first().copied())
            .ok_or(anyhow::anyhow!("No compatible texture format found for window surface"))?;
        let surface_present_mode = surface_capabilities.present_modes
            .iter()
            .find(|p| matches!(p, wgpu::PresentMode::AutoNoVsync))
            .copied()
            .or(surface_capabilities.present_modes.first().copied())
            .ok_or(anyhow::anyhow!("No compatible present mode found for window surface"))?;

        let window_size = window.inner_size();
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: window_size.width,
            height: window_size.height,
            present_mode: surface_present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode: surface_capabilities.alpha_modes[0],
            view_formats: vec![],
        };
        surface.configure(&device, &surface_config);

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            surface: Arc::new(surface),
            surface_config: Arc::new(Mutex::new(surface_config)),
            force_reconfig_next_frame: false,

            required_features,
            device_lost,
        })
    }

    /// Attempts to fix a lost surface.
    pub fn fix_lost_surface(mut self, window: Arc<Window>) -> anyhow::Result<Self> {
        if self.device_lost.load(Ordering::SeqCst) {
            let Ok(new_surface) = self.instance.create_surface(window.clone()) else {
                return Self::new(window, self.required_features);
            };
            if self.adapter.is_surface_supported(&new_surface) {
                self.surface = Arc::new(new_surface);
                self.surface.configure(&self.device, &self.surface_config.lock());
                return Ok(self)
            }
            return futures_lite::future::block_on(Self::new_2(window, self.instance, new_surface, self.required_features));
        }

        let Ok(new_surface) = self.instance.create_surface(window.clone()) else {
            return Self::new(window, self.required_features);
        };
        futures_lite::future::block_on(Self::new_2(window, self.instance, new_surface, self.required_features))
    }
}

/// Tracks inputs so that they can be later handled/processed.
#[derive(Clone, Default, Debug)]
pub struct InputTracker {
    pub cursor_hovered: bool,
    pub last_cursor_position: DVec2,
    pub cursor_position: DVec2,

    pub keyboard: HashMap<KeyCode, InputTrackerButtonState>,
    pub mouse: HashMap<MouseButton, InputTrackerButtonState>,
}

impl InputTracker {
    /// Advances all states to what they should be on the next frame.
    pub fn advance_next_frame(&mut self) {
        self.keyboard.values_mut().for_each(|s| *s = s.advance_next_frame());
        self.mouse.values_mut().for_each(|s| *s = s.advance_next_frame());
        self.last_cursor_position = self.cursor_position;
    }
}

/// State of a button within an [`InputTracker`].
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum InputTrackerButtonState {
    /// Button is not held, and was not pressed or released since last frame.
    #[default]
    None,
    /// Button was pressed on a previous frame and has yet to be released.
    Held,
    /// Button was pressed this frame.
    Pressed,
    /// Button was released on this frame and was not pressed again.
    Released,
    /// Button was pressed and released this frame.
    PressedAndReleased,
}

impl InputTrackerButtonState {
    /// True if this button currently pressed/held.
    pub fn is_pressed(self) -> bool {
        matches!(self, Self::Pressed | Self::Held)
    }

    /// True if this button was pressed since last frame.
    pub fn was_pressed(self) -> bool {
        matches!(self, Self::Pressed | Self::PressedAndReleased)
    }

    /// True if this button was released since last frame.
    pub fn was_released(self) -> bool {
        matches!(self, Self::Released | Self::PressedAndReleased)
    }

    /// Advances this state to what it should be on the next frame.
    pub fn advance_next_frame(self) -> Self {
        match self {
            InputTrackerButtonState::Held | InputTrackerButtonState::Pressed => Self::Held,
            InputTrackerButtonState::None | InputTrackerButtonState::Released | InputTrackerButtonState::PressedAndReleased => Self::None,
        }
    }

    /// Updates this state to track the most recent button input.
    pub fn update(self, pressed: bool) -> Self {
        match (self, pressed) {
            (Self::None | Self::Held | Self::Released | Self::PressedAndReleased, true) => Self::Pressed,
            (Self::Held, false) => Self::Released,
            (Self::Pressed, false) => Self::PressedAndReleased,
            _ => self,
        }
    }
}

impl ApplicationHandler<()> for Prismatic {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if !matches!(self.game_state, GameState::Initializing) {
            eprintln!("[Prismatic] Unexpected resume event recieved");
            return;
        }

        let settings = Settings::read(&self.root_dir);

        if self.main_window_state.window.is_none() {
            let mut window_attributes = WindowAttributes::default().with_title("Prismatic");
            if settings.render.fullscreen {
                window_attributes = window_attributes.with_fullscreen(Some( 
                    match event_loop.primary_monitor().or_else(|| event_loop.available_monitors().next()) {
                        Some(monitor_handle) => match monitor_handle.video_modes().next() {
                            Some(video_mode_handle) => Fullscreen::Exclusive(video_mode_handle),
                            None => Fullscreen::Borderless(Some(monitor_handle)),
                        },
                        None => Fullscreen::Borderless(None),
                    }
                ))
            }
            let window = Arc::new(event_loop.create_window(window_attributes).expect("[Prismatic] Failed to create main window"));
            self.main_window_state.window = Some(window.clone());
            // TODO: consider allowing users to specify additional features via run args or else some sorta settings menu (settings menu would be preferred since its more user friendly).
            self.main_window_state.gpu_state = Some(GpuState::new(window, GpuState::MAIN_GPU_STATE_FEATURES).expect("[Prismatic] Failed to create gpu state for main window"));
        };

        match self.bevy_app.as_mut() {
            Some(bevy_app) => {
                if let Some(render_app) = bevy_app.get_sub_app_mut(RenderAppLabel) {
                    render_app.insert_resource(SettingsAccess(settings.clone()));
                }
                bevy_app.insert_resource(settings);
            },
            None => {
                let mut bevy_app = initialize_bevy_app();
                bevy_app
                    .insert_resource(settings.clone())
                    .sub_app_mut(RenderAppLabel)
                        .insert_resource(SettingsAccess(settings));
                self.bevy_app = Some(bevy_app);
                share_window_to_bevy_app(self.bevy_app.as_mut(), &self.main_window_state, true);
            },
        }

        if self.bevy_app.is_none() {
        };
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, _cause: winit::event::StartCause) {
        let Some(bevy_app) = self.bevy_app.as_mut() else {
            return;
        };

        let bevy_plugins_state = bevy_app.plugins_state();
        match bevy_plugins_state {
            PluginsState::Cleaned => {},
            PluginsState::Ready => {
                bevy_app.finish();
                bevy_app.cleanup();
                if matches!(self.game_state, GameState::Initializing) {
                    self.game_state = GameState::AwaitingModLoader(unsafe { ModLoaderTaskState::begin_indexing(self.modloader) });
                }
            },
            PluginsState::Adding | PluginsState::Finished => bevy_tasks::tick_global_task_pools_on_main_thread(),
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        // TODO: give mods a way of reading raw events.
        match event {
            // WindowEvent::ActivationTokenDone { serial, token } => todo!(),
            WindowEvent::Resized(physical_size) => {
                let Some(main_gpu_state) = self.main_window_state.gpu_state.as_mut() else {
                    return;
                };

                main_gpu_state.force_reconfig_next_frame = true;
                let mut surface_configuration = main_gpu_state.surface_config.lock();
                surface_configuration.height = physical_size.height.max(1);
                surface_configuration.width = physical_size.width.max(1);
            },
            // WindowEvent::Moved(physical_position) => todo!(),
            WindowEvent::CloseRequested => event_loop.exit(),
            // WindowEvent::Destroyed => todo!(),
            // WindowEvent::DroppedFile(path_buf) => todo!(),
            // WindowEvent::HoveredFile(path_buf) => todo!(),
            // WindowEvent::HoveredFileCancelled => todo!(),
            WindowEvent::Focused(focus) => {
                self.main_window_state.focused = focus;
            },
            WindowEvent::KeyboardInput { 
                event: KeyEvent {
                    physical_key: PhysicalKey::Code(key_code),
                    state,
                    repeat: false,
                    ..
                },
                ..
            } => {
                let button_state= self.main_window_state.input_tracker.keyboard.entry(key_code).or_default();
                *button_state = button_state.update(state.is_pressed())
            },
            // WindowEvent::ModifiersChanged(modifiers) => todo!(),
            // WindowEvent::Ime(ime) => todo!(),
            WindowEvent::CursorMoved { position, .. } => self.main_window_state.input_tracker.cursor_position = DVec2::new(position.x, position.y),
            WindowEvent::CursorEntered { .. } => self.main_window_state.input_tracker.cursor_hovered = true,
            WindowEvent::CursorLeft { .. } => self.main_window_state.input_tracker.cursor_hovered = false,
            // WindowEvent::MouseWheel { device_id, delta, phase } => todo!(),
            WindowEvent::MouseInput { state, button, .. } => {
                let button_state= self.main_window_state.input_tracker.mouse.entry(button).or_default();
                *button_state = button_state.update(state.is_pressed())
            },
            // WindowEvent::PinchGesture { device_id, delta, phase } => todo!(),
            // WindowEvent::PanGesture { device_id, delta, phase } => todo!(),
            // WindowEvent::DoubleTapGesture { device_id } => todo!(),
            // WindowEvent::RotationGesture { device_id, delta, phase } => todo!(),
            // WindowEvent::TouchpadPressure { device_id, pressure, stage } => todo!(),
            // WindowEvent::AxisMotion { device_id, axis, value } => todo!(),
            // WindowEvent::Touch(touch) => todo!(),
            // WindowEvent::ScaleFactorChanged { scale_factor, inner_size_writer } => todo!(),
            // WindowEvent::ThemeChanged(theme) => todo!(),
            // WindowEvent::Occluded(_) => todo!(),
            // WindowEvent::RedrawRequested => todo!(),
            _ => {},
        }
    }

    // TODO: move rendering/logic to RedrawRequested or something and implement frame limits so we dont use the ENTIRE cpu when we barely need any.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if event_loop.exiting() {
            return;
        }

        match &mut self.game_state {
            GameState::Initializing => {},
            GameState::AwaitingModLoader(mod_loader_task_state) => {
                match mod_loader_task_state {
                    ModLoaderTaskState::Indexing(task) if task.is_finished() => {
                        self.game_state = GameState::AwaitingModLoader(match futures_lite::future::block_on(task) {
                            Ok(_) => {
                                println!("[Prismatic] Finished indexing mods");
                                unsafe { ModLoaderTaskState::begin_enabled_read(self.modloader) }
                            },
                            Err(err) => {
                                eprintln!("[Prismatic] Failed to index mods due to error: {err:#?}");
                                ModLoaderTaskState::IndexingFailed(err)
                            },
                        });
                    },
                    ModLoaderTaskState::IndexingFailed(_err) => {
                        // TODO: show user error (have yet to make a ui system)
                        // CHOICES:
                        // View log, Try again, Continue without indexing, Quit
                    },
                    ModLoaderTaskState::EnabledRead(task) if task.is_finished() => {
                        // TODO: give user a warning if they have 2 mods loaded with the same id (not source id).
                        // Additionally, give them an "are you sure" prompt, though allow them to disable it for the rest of the session.
                        self.game_state = match futures_lite::future::block_on(task) {
                            Ok((missing, errors)) => {
                                match errors.is_empty() {
                                    true => match missing.is_empty() {
                                        true => {
                                            {
                                                let modloader = unsafe { &mut *self.modloader };
                                                println!("[Prismatic] Finished reading enabled mods; {} enabled, {} disabled", modloader.enabled_mods.len(), modloader.indexed_mods.len() - modloader.enabled_mods.len());
                                            }
                                            // GameState::Menu

                                            // TODO: This is temporary until we get ui or some other way of selecting & reloading mods.
                                            println!("[Prismatic] SKIPPING MENU (it doesnt exist); Loading mods");
                                            // This is blocking, so we'll need to render the progress bar or whatever we have after each mod load.
                                            // TODO: dont use an unwrap on this in future, just here bcause im lazy
                                            match unsafe { &mut *self.modloader }.load_mods(self.bevy_app.as_mut().unwrap()) {
                                                Ok(_) => {
                                                    println!("[Prismatic] Successfully loaded {} mods", unsafe { &mut *self.modloader }.loaded_mods.len());
                                                    GameState::Menu
                                                },
                                                Err(err) => {
                                                    eprintln!("[Prismatic] Failed to load mods due to error: {err:#?}");
                                                    GameState::AwaitingModLoader(ModLoaderTaskState::LoadingModsFailed(err))
                                                },
                                            }
                                        },
                                        false => {
                                            println!("[Prismatic] Finished reading enabled mods; {} missing/outdated", missing.len());
                                            GameState::AwaitingModLoader(EnabledReadMissing(missing))
                                        },
                                    },
                                    false => {
                                        eprintln!("[Prismatic] Partially failed to read enabled mods due to invalid toml; {} missing/outdated", missing.len());
                                        GameState::AwaitingModLoader(EnabledReadPartiallyFailed(missing, errors))
                                    },
                                }
                            },
                            Err(err) => {
                                eprintln!("[Prismatic] Failed to read enabled mods due to error: {err:#?}");
                                GameState::AwaitingModLoader(ModLoaderTaskState::EnabledReadFailed(err))
                            },
                        };
                    },
                    ModLoaderTaskState::EnabledReadPartiallyFailed(_missing, _err) => {
                        // TODO: show user error (have yet to make a ui system)
                        // CHOICES:
                        // View log, Try again, Continue with specific mods disabled, Continue with all mods disabled, Quit
                    },
                    ModLoaderTaskState::EnabledReadFailed(_err) => {
                        // TODO: show user error (have yet to make a ui system)
                        // CHOICES:
                        // View log, Try again, Continue with all mods disabled, Quit
                    },
                    ModLoaderTaskState::EnabledReadMissing(_missing) => {
                        // TODO: show user error (have yet to make a ui system)
                        // CHOICES:
                        // View log, Try again, Continue with specific mods disabled, Continue with all mods disabled, Try install, Try update, Quit
                    },
                    ModLoaderTaskState::LoadingModsFailed(_err) => {
                        // TODO: show user error (have yet to make a ui system)
                        // CHOICES:
                        // View log, Try again, Return to mods screen with specific mods disabled, Return to mods screen with all mods disabled, Return to mods screen without disabling any mods, Quit
                    },
                    ModLoaderTaskState::UnloadingMods { task, load_on_finished } if task.is_finished() => {
                        self.game_state = match futures_lite::future::block_on(task) {
                            Ok(_) => {
                                println!("[Prismatic] Finished unloading mods");
                                // TODO: improve+test this to make sure there arent any issues with recreating the bevy app.
                                println!("[Prismatic] Removing bevy app");
                                if let Some(bevy_app) = &mut self.bevy_app {
                                    for sub_app in bevy_app.sub_apps_mut().iter_mut() {
                                        sub_app.world_mut().clear_all();
                                    }
                                }
                                
                                println!("[Prismatic] Creating new bevy app");
                                self.bevy_app = Some(initialize_bevy_app());
                                share_window_to_bevy_app(self.bevy_app.as_mut(), &self.main_window_state, true);
                                
                                GameState::Menu
                            },
                            Err(err) => {
                                eprintln!("[Prismatic] Failed to unload mods due to error {err:#?}");
                                GameState::AwaitingModLoader(UnloadingModsFailed(err))
                            },
                        }
                    },
                    ModLoaderTaskState::UnloadingModsFailed(_err) => {
                        // TODO: show user error (have yet to make a ui system)
                        // CHOICES:
                        // View log, Restart, Quit
                        // There's a chance this could be recoverable, but we'll assume its not for now.
                    },
                    _ => {},
                }
            },
            GameState::Menu => {},
        }

        if let Some(bevy_app) = self.bevy_app.as_mut() && bevy_app.plugins_state() == PluginsState::Cleaned {
            let mut main_surface_lost = false;
            let mut force_main_surface_reconfigure = false;
            if let Some(render_app) = bevy_app.get_sub_app_mut(RenderAppLabel) {
                let world = render_app.world_mut();
                main_surface_lost |= world.remove_resource::<MainSurfaceLost>().is_some();
                force_main_surface_reconfigure |= world.remove_resource::<ForceMainSurfaceReconfigure>().is_some();
            }
            if main_surface_lost && let Some(window) = self.main_window_state.window.clone() && let Some(main_gpu_state) = self.main_window_state.gpu_state.take() {
                self.main_window_state.gpu_state = Some(main_gpu_state.fix_lost_surface(window).expect("[Prismatic] Failed to recover gpu state from lost surface for main window"));
                share_window_to_bevy_app(Some(bevy_app), &self.main_window_state, false);
            }
            else if let Some(main_gpu_state) = self.main_window_state.gpu_state.as_mut() && (main_gpu_state.force_reconfig_next_frame || force_main_surface_reconfigure) {
                let surface_config = main_gpu_state.surface_config.lock().clone();
                main_gpu_state.surface.configure(&main_gpu_state.device, &surface_config);
                
                // Insert surface config into main world so that we can use it to update our camera aspect ratios.
                let maybe_last_surface_config = bevy_app.world_mut().remove_resource::<MainSurfaceConfiguration>();
                bevy_app.insert_resource(MainSurfaceConfiguration(surface_config.clone()));
                if let Some(last_surface_config) = maybe_last_surface_config {
                    bevy_app.insert_resource(LastMainSurfaceConfiguration(last_surface_config.0));
                }
                
                if let Some(render_app) = bevy_app.get_sub_app_mut(RenderAppLabel) {
                    let maybe_last_render_surface_config = render_app.world_mut().remove_resource::<MainSurfaceConfiguration>();
                    render_app.insert_resource(MainSurfaceConfiguration(surface_config));
                    if let Some(last_surface_config) = maybe_last_render_surface_config {
                        render_app.insert_resource(LastMainSurfaceConfiguration(last_surface_config.0));
                    }
                }
            }
        
            bevy_app.world_mut().resource_mut::<CursorInput>().update(
                self.main_window_state.input_tracker.cursor_hovered, 
                self.main_window_state.input_tracker.last_cursor_position, 
                self.main_window_state.input_tracker.cursor_position, 
                self.main_window_state.window.as_ref().map(|window| window.inner_size()),
                self.main_window_state.window.as_ref().map(|window| window.scale_factor()),
            );
            bevy_app.world_mut().resource_mut::<ButtonInput<KeyCode>>().update(self.main_window_state.input_tracker.keyboard.clone());
            bevy_app.world_mut().resource_mut::<ButtonInput<MouseButton>>().update(self.main_window_state.input_tracker.mouse.clone());

            bevy_app.update();

            self.main_window_state.input_tracker.advance_next_frame();
        };

        if let Some(main_window) = self.main_window_state.window.as_ref() {
            main_window.request_redraw();
        }
    }
}

fn initialize_bevy_app() -> BevyApp {
    // TODO: consider replacing BevyApp::new with BevyApp::empty and manually setting things up.
    // Consider replacing bevy's main schedule
    let mut bevy_app = BevyApp::new();
    bevy_app
        .add_plugins((TimePlugin, TaskPoolPlugin { task_pool_options: TaskPoolOptions {
            io: TaskPoolThreadAssignmentPolicy {
                min_threads: 1,
                max_threads: 2,
                percent: 0.2, // 1/6 | 1/8 | 2/10 | 2/12
                on_thread_spawn: None,
                on_thread_destroy: None,
            },
            async_compute: TaskPoolThreadAssignmentPolicy {
                min_threads: 1,
                max_threads: usize::MAX,
                percent: 0.38, // 2/6 | 3/8 | 3/10 | 4/12
                on_thread_spawn: None,
                on_thread_destroy: None,
            },
            compute: TaskPoolThreadAssignmentPolicy {
                min_threads: 1,
                max_threads: usize::MAX,
                percent: 1.0, // 3/6 | 4/8 | 5/10 | 6/12
                on_thread_spawn: None,
                on_thread_destroy: None,
            },
            ..Default::default()
        }}))
        .add_schedule(Schedule::new(ModLoadingCompleted))
        .add_schedule(Schedule::new(InitializeAssets))
        .add_schedule(Schedule::new(ReloadAssets))
        .init_resource::<ExtractionWorld>()
        .init_resource::<CursorInput>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<DespawnedCounterparts>()
        .add_systems(PostUpdate, (
            apply_translation_attachments.in_set(TransformSystems::ApplyTranslationAttachements),
            compute_transform_affines.in_set(TransformSystems::ComputeAffineTransforms),
        ))
        .add_systems(FixedPostUpdate, (
            ButtonInput::<KeyCode>::advance_next_tick,
            ButtonInput::<MouseButton>::advance_next_tick,
        ).in_set(InputTickSystems::AdvanceButtonInput));
    // TODO: init other backend related resources here.

    let mut render_app = BevySubApp::new();
    let mut extract_schedule = Schedule::new(Extract);
    extract_schedule
        .set_apply_final_deferred(false)
        .set_build_settings(ScheduleBuildSettings {
            auto_insert_apply_deferred: false,
            ..Default::default()
        });
    render_app.update_schedule = Some(Render.intern());

    render_app.set_extract(move |main_world, render_world| {
        run_schedule_in_render_world_with_extract(main_world, render_world, Extract);
    });

    render_app
        .add_schedule(extract_schedule)
        .add_schedule(Schedule::new(ModLoadingCompleted))
        .add_schedule(Schedule::new(InitializeAssets))
        .add_schedule(Schedule::new(ReloadAssets))
        .add_schedule(Schedule::new(Render))
        .configure_sets(
            Render, 
            (
                RenderSystems::ApplyExtractCommands,
                RenderSystems::Prepare,
                RenderSystems::Draw,
                RenderSystems::Present,
                RenderSystems::Cleanup,
            ).chain(),
        )
        .init_resource::<MainSurfaceTextureManager>()
        .init_resource::<DespawnedCounterparts>()
        .add_systems(Extract, (
            sync_entity_counterparts.in_set(SyncEntityCounterpartsSystem),
            extract_settings.run_if(|res: Extracted<Res<Settings>>| res.is_changed()).in_set(SettingsExtractSystem),
        ))
        .add_systems(Render, (|world: &mut BevyWorld| {
            world.resource_scope(|world, mut schedules: Mut<Schedules>| {
                schedules
                    .get_mut(Extract)
                    .unwrap()
                    .apply_deferred(world);
            });
        }).in_set(RenderSystems::ApplyExtractCommands))
        .add_systems(Render, MainSurfaceTextureManager::create
            .run_if(
                (|tm: Res<MainSurfaceTextureManager>| matches!(*tm, MainSurfaceTextureManager::CreateOnly | MainSurfaceTextureManager::CreateAndPresent))
                .and_then(not(resource_exists::<MainSurfaceTexture>))
            )
            .in_set(RenderSystems::Prepare)
        )
        .add_systems(Render, MainSurfaceTextureManager::present
            .run_if(
                (|tm: Res<MainSurfaceTextureManager>| matches!(*tm, MainSurfaceTextureManager::PresentOnly | MainSurfaceTextureManager::CreateAndPresent))
                .and_then(resource_exists::<MainSurfaceTexture>)
            )
            .in_set(RenderSystems::Present)
        );

    bevy_app.insert_sub_app(RenderAppLabel, render_app);
    bevy_app
}

fn share_window_to_bevy_app(bevy_app: Option<&mut BevyApp>, main_window_state: &WindowState, reset_last_main_surface_config: bool) {
    let (Some(main_window), Some(main_gpu_state), Some(bevy_app)) = (main_window_state.window.clone(), main_window_state.gpu_state.as_ref(), bevy_app) else {
        return;
    };

    let main_surface_configuration = main_gpu_state.surface_config.lock().clone();
    
    if reset_last_main_surface_config {
        bevy_app.insert_resource(LastMainSurfaceConfiguration(main_surface_configuration.clone()));
    }

    bevy_app
        .insert_resource(MainWindow(main_window.clone()))
        .insert_resource(MainSurfaceConfiguration(main_surface_configuration.clone()))
        .insert_resource(MainSurfaceConfigurationMutex(main_gpu_state.surface_config.clone()));

    let Some(render_app) = bevy_app.get_sub_app_mut(RenderAppLabel) else {
        return;
    };
    
    if reset_last_main_surface_config {
        render_app.insert_resource(LastMainSurfaceConfiguration(main_surface_configuration.clone()));
    }

    render_app
        .insert_resource(MainWindow(main_window))
        .insert_resource(MainAdapter(main_gpu_state.adapter.clone()))
        .insert_resource(MainDevice(main_gpu_state.device.clone()))
        .insert_resource(MainQueue(main_gpu_state.queue.clone()))
        .insert_resource(MainSurface(main_gpu_state.surface.clone()))
        .insert_resource(MainSurfaceConfiguration(main_surface_configuration))
        .insert_resource(MainSurfaceConfigurationMutex(main_gpu_state.surface_config.clone()));
    
}