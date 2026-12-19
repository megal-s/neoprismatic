use std::{marker::PhantomData, num::NonZeroU64, ops::Deref};

use bevy_app::{App as BevyApp, Update};
use bevy_ecs::{change_detection::{DetectChanges, DetectChangesMut}, component::Component, entity::Entity, lifecycle::RemovedComponents, query::{Changed, Or}, resource::Resource, schedule::{IntoScheduleConfigs, SystemSet, common_conditions::resource_changed}, system::{Query, Res, ResMut}, world::{FromWorld, Mut, Ref, World}};
use glam::{Mat4, camera::rh};
use hashbrown::HashMap;
use wgpu::util::DeviceExt;

use crate::{backend::{ecs::{entity::{MainWorldEntity, RenderWorldReplicated, SyncEntityCounterpartsSystem}, extract::{Extract, ExtractedMut}, render::{LastMainSurfaceConfiguration, MainDevice, MainQueue, MainSurfaceConfiguration, Render, RenderAppLabel, RenderSystems}}, identifier::IdStr, modloader::{LoadingMod, ModLoaderContext, SemVer, entry::HardcodedModEntry}, transform::AffineTransform }, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_CAMERA, SOURCE}, replicate_components};

pub const CORE_CAMERA_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_CAMERA).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: Camera",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds cameras to the game."),
    icon: ICON,
    dependencies: &[],
    location: MOD_ID_CAMERA,
};

pub fn on_load(_context: &ModLoaderContext, _loading_mod: &LoadingMod, bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    bevy_app
        .add_systems(Update, UpdateAspectRatioOnSurfaceChange::<LastMainSurfaceConfiguration, MainSurfaceConfiguration>::update_changed_aspect_ratios)
        .sub_app_mut(RenderAppLabel)
            .init_resource::<CameraBindGroup>()
            .add_systems(Extract, (
                extract_camera_view_projections.in_set(CameraExtractSystem),
                replicate_main_cameras.after(SyncEntityCounterpartsSystem),
            ))
            .configure_sets(Render, CameraSystems::UpdateAspectRatios.in_set(RenderSystems::Prepare))
            .add_systems(Render, update_camera_bind_group.run_if(resource_changed::<CameraBindGroup>).in_set(CameraSystems::UpdateAspectRatios));
    
    Ok(())
}

#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CameraSystems {
    /// Updates the aspect ratio cameras with [`UpdateAspectRatioOnSurfaceChange`] to match their target surface.
    UpdateAspectRatios,
}

/// Extracts the previous frame's camera's from the main world.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct CameraExtractSystem;

/// Marker component that indicates an entity should have it's [`Camera`]'s aspect ratio updated when its target surface changes.
/// 
/// You will need to add [`UpdateAspectRatioOnSurfaceChange::update_changed_aspect_ratios`] or [`UpdateAspectRatioOnSurfaceChange::update_changed_aspect_ratios_without_last`] if `New` and `Old` are not [`MainSurfaceConfiguration`] and [`LastMainSurfaceConfiguration`].
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[require(Camera)]
pub struct UpdateAspectRatioOnSurfaceChange<Old, New>(PhantomData<Old>, PhantomData<New>)
where 
    New: Resource + Deref<Target = wgpu::SurfaceConfiguration>;

// TODO: this also needs to run on initial insert.
impl<Old, New> UpdateAspectRatioOnSurfaceChange<Old, New>
where 
    Old: Resource + Deref<Target = wgpu::SurfaceConfiguration>,
    New: Resource + Deref<Target = wgpu::SurfaceConfiguration>, {
    /// Updates all camera aspect ratios that have a [`UpdateAspectRatioOnSurfaceChange`] with matching generics whenever the width or height of `New` change.
    pub fn update_changed_aspect_ratios(
        new: Res<New>, 
        old: Res<Old>,
        cameras: Query<(Mut<Camera>, Ref<Self>)>,
    ) {
        let aspect_ratio = new.width as f32 / new.height as f32;
        cameras.into_iter().for_each(|(mut camera, update)| {
            if (new.is_changed() && (new.width != old.width || new.height != old.height)) 
            || camera.is_added() || update.is_added() {
                camera.aspect_ratio = aspect_ratio;
            }
        });
    }
    // fn check_dimensions_changed(old: &Old, new: &New) -> bool {  }
}

impl<Old, New> UpdateAspectRatioOnSurfaceChange<Old, New>
where 
    Old: Send + Sync + 'static,
    New: Resource + Deref<Target = wgpu::SurfaceConfiguration>, {
    /// Updates all camera aspect ratios that have a [`UpdateAspectRatioOnSurfaceChange`] with matching generics whenever `New` changes.
    /// 
    /// If possible its preferred you use [`UpdateAspectRatioOnSurfaceChange::update_changed_aspect_ratios`] as it will only update when the aspect ratio actually changes, rather than whenever the surface resource updates.
    pub fn update_changed_aspect_ratios_without_last(
        new: Res<New>, 
        cameras: Query<(Mut<Camera>, Ref<Self>)>,
    ) {
        let aspect_ratio = new.width as f32 / new.height as f32;
        cameras.into_iter().for_each(|(mut camera, update)| {
            if new.is_changed() || camera.is_added() || update.is_added() {
                camera.aspect_ratio = aspect_ratio;
            }
        });
    }
}

impl UpdateAspectRatioOnSurfaceChange<LastMainSurfaceConfiguration, MainSurfaceConfiguration> {
    pub fn new_main_surface() -> Self {
        Self::default()
    }
}

impl<Old, New> Default for UpdateAspectRatioOnSurfaceChange<Old, New> 
where 
    New: Resource + Deref<Target = wgpu::SurfaceConfiguration> {
    fn default() -> Self {
        Self(Default::default(), Default::default())
    }
}

/// Component used to indicate a camera should be used for the main display.
#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[require(RenderWorldReplicated, Camera)]
pub struct MainCamera {
    /// Priority of this camera, lower is prioritized.
    /// 
    /// Defaults to `100`.
    pub priority: u32,
}

impl MainCamera {
    /// Common value to be used for cameras with low priority.
    pub const LOW_PRIORITY: u32 = 150;

    /// Common value to be used for cameras with standard priority.
    pub const DEFAULT_PRIORITY: u32 = 100;
    
    /// Common value to be used for cameras with high priority.
    pub const HIGH_PRIORITY: u32 = 50;

    /// Common value to be used for the player's camera.
    pub const PLAYER_PRIORITY: u32 = 40;
}

impl Default for MainCamera {
    fn default() -> Self {
        Self { priority: Self::DEFAULT_PRIORITY }
    }
}

replicate_components! {
    /// Replicates [`MainCamera`] components to the render world.
    (clone_on_changed) pub fn replicate_main_cameras(component: MainCamera)
}

/// 3D perspective camera component.
/// 
/// [`Camera`]s use [`AffineTransform`] for their position, if you're using [`Transform`](crate::backend::transform::Transform) for your camera's position, 
/// consider using [`ComputeAffineTransformOnChange`](crate::backend::transform::ComputeAffineTransformOnChange) which will update the affine transform to match [`Transform`](crate::backend::transform::Transform) every time it changes.
#[derive(Component, Clone, Debug)]
#[require(AffineTransform)]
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

#[derive(Resource, Debug)]
pub struct CameraBindGroup {
    /// Lookup of camera entities to view projections & buffer indexes.
    pub lookup: HashMap<MainWorldEntity, (Mat4, Option<usize>)>,

    /// Alignment of each entry within the buffer.
    pub alignment: wgpu::BufferAddress,
    /// Buffer holding all camera view projections.
    pub buffer: wgpu::Buffer,
    /// Layout used for the bind group.
    pub layout: wgpu::BindGroupLayout,
    pub bind_group: wgpu::BindGroup,
}

impl CameraBindGroup {
    /// How many entries we should grow the buffer by if it's too small.
    pub const SIZE_INCREMENT: wgpu::BufferAddress = 8;

    /// Buffer usages used for the bind group's buffer.
    pub const BUFFER_USAGES: wgpu::BufferUsages = wgpu::BufferUsages::UNIFORM.union(wgpu::BufferUsages::COPY_DST);

    /// Returns the buffer offset the camera associated with the given main world entity.
    pub fn get_offset(&self, main_world_entity: &MainWorldEntity) -> Option<wgpu::BufferAddress> {
        Some(self.lookup.get(main_world_entity)?.1? as wgpu::BufferAddress * self.alignment)
    }
}

impl FromWorld for CameraBindGroup {
    fn from_world(world: &mut World) -> Self {
        let main_device = world.resource::<MainDevice>();
        
        let layout = main_device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("CameraBindGroup::layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { 
                    ty: wgpu::BufferBindingType::Uniform, 
                    has_dynamic_offset: true, 
                    min_binding_size: None, 
                },
                count: None,
            }],
        });

        let main_device_limits = main_device.limits();
        let alignment = (size_of::<Mat4>() as wgpu::BufferAddress).max(main_device_limits.min_uniform_buffer_offset_alignment as wgpu::BufferAddress);
        let size = (8 * alignment).min(main_device_limits.max_uniform_buffer_binding_size);
        let buffer = main_device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("CameraBindGroup::buffer"),
            size,
            usage: Self::BUFFER_USAGES,
            mapped_at_creation: false,
        });

        let bind_group = main_device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("CameraBindGroup::bind_group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: NonZeroU64::new(size),
                }),
            }],
        });

        Self {
            lookup: HashMap::new(),
            alignment,
            buffer,
            layout,
            bind_group,
        }
    }
}

/// Extracts [`Camera`]'s and builds view projections from the main world.
#[expect(clippy::type_complexity)]
pub fn extract_camera_view_projections(
    mut camera_bind_group: ResMut<CameraBindGroup>,
    ExtractedMut((
        main_world_cameras,
        mut removed_main_world_cameras,
    )): ExtractedMut<(
        Query<(Entity, &Camera, &AffineTransform), Or<(Changed<Camera>, Changed<AffineTransform>)>>,
        RemovedComponents<Camera>,
    )>,
) {
    removed_main_world_cameras.read().for_each(|main_world_entity| { camera_bind_group.lookup.remove(&MainWorldEntity(main_world_entity)); });
    main_world_cameras.into_iter().for_each(|(main_world_entity, camera, transform)| {
        let proj = rh::proj::directx::perspective(camera.fov_y_radians, camera.aspect_ratio, camera.z_near, camera.z_far);
        let view = Mat4::from(transform.inverse());
        camera_bind_group.lookup.insert(MainWorldEntity(main_world_entity), (
            proj * view, 
            None,
        ));
    });
}

/// Writes the contents of [`CameraBindGroup::lookup`] to [`CameraBindGroup::buffer`] and updates the bind group if neccessary.
pub fn update_camera_bind_group(
    mut camera_bind_group: ResMut<CameraBindGroup>,
    main_device: Res<MainDevice>,
    main_queue: Res<MainQueue>,
) {
    if camera_bind_group.lookup.is_empty() {
        return;
    }
    let camera_bind_group = camera_bind_group.bypass_change_detection();

    let main_device_limits = main_device.limits();
    let alignment = (size_of::<Mat4>() as wgpu::BufferAddress).max(main_device_limits.min_uniform_buffer_offset_alignment as wgpu::BufferAddress);
    camera_bind_group.alignment = alignment;
    if camera_bind_group.buffer.size() >= (alignment * camera_bind_group.lookup.len() as wgpu::BufferAddress).min(main_device_limits.max_uniform_buffer_binding_size) {
        let max_index = camera_bind_group.buffer.size() / alignment;
        let mut bytes = vec![0; (max_index * alignment) as usize];
        camera_bind_group.lookup.values_mut().enumerate().for_each(|(i, (view_proj, buffer_index))| {
            if i > max_index as usize {
                *buffer_index = None;
                return;
            }
            *buffer_index = Some(i);
            let first_index = i * alignment as usize;
            bytes[first_index..(first_index + size_of::<Mat4>())].copy_from_slice(bytemuck::bytes_of(view_proj));
        });
        main_queue.write_buffer(&camera_bind_group.buffer, 0, &bytes);
        return;
    }
    
    let new_buffer_size = (alignment * (camera_bind_group.lookup.len() as wgpu::BufferAddress).next_multiple_of(CameraBindGroup::SIZE_INCREMENT)).min(main_device_limits.max_uniform_buffer_binding_size);
    let max_index = new_buffer_size / alignment;
    let mut bytes = vec![0; new_buffer_size as usize];
    camera_bind_group.lookup.values_mut().enumerate().for_each(|(i, (view_proj, buffer_index))| {
        if i > max_index as usize {
            *buffer_index = None;
            return;
        }
        *buffer_index = Some(i);
        let first_index = i * alignment as usize;
        bytes[first_index..(first_index + size_of::<Mat4>())].copy_from_slice(bytemuck::bytes_of(view_proj));
    });
    camera_bind_group.buffer = main_device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("CameraBindGroup::buffer"),
        contents: &bytes,
        usage: CameraBindGroup::BUFFER_USAGES,
    });

    camera_bind_group.bind_group = main_device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("CameraBindGroup::bind_group"),
        layout: &camera_bind_group.layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &camera_bind_group.buffer,
                offset: 0,
                size: NonZeroU64::new(new_buffer_size),
            }),
        }],
    });
}