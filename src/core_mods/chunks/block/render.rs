use std::{array, fs::{self}, io::ErrorKind, mem::{self, MaybeUninit}, num::NonZeroU32, ops::Range, path::PathBuf, sync::Arc};

use bevy_ecs::{resource::Resource, schedule::SystemSet, system::{Commands, Res, ResMut}, world::{FromWorld, World}};
use bytemuck::{Pod, Zeroable};
use glam::{BVec2, U16Vec4, Vec3, Vec4};
use hashbrown::{HashMap, hash_map::Entry};
use image::{DynamicImage, ImageResult, imageops::FilterType};
use neoprismatic_proc_macro::Deref;

use crate::{axis::{AxisRotation, IAxis, IAxisFlags, UAxisFlags}, backend::{ecs::render::{MainDevice, MainQueue}, identifier::{IdString, NamespacedString, NamespacedStringRef}, modloader::{ecs::SharedLoadedModEntries, entry::ModEntry}, settings::SettingsAccess}, core_mods::{MOD_ID_CHUNKS, chunks}, eq_float::EqFloat};

/// Builds block assets.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReloadBlockAssets {
    /// Reads block textures from all currently loaded mods and adds them into [`BlockTextureBindGroup`] and [`BlockTextureLookup`].
    ReadTextures,
    /// Reads block models from all currently loaded mods and adds them into [`BlockQuadBindGroup`] and [`SharedBlockModelLookup`].
    ReadModels,
}

#[derive(Clone, Debug)]
pub struct BlockRenderData {
    /// Index pointing to a block model within [`BlockModelLookup`].
    pub block_model_index: Option<u32>,
}

/// Shared access to the [`BlockQuadStore`].
#[derive(Resource, Clone, Default, Debug, Deref)]
pub struct SharedBlockQuadStore(pub Arc<BlockQuadStore>);

#[derive(Clone, Debug, Deref)]
pub struct BlockQuadStore(pub Vec<BlockModelQuad>);

impl BlockQuadStore {
    /// Returns the index of the quad to use for the given face of a full block.
    pub const fn full_block_index(face: IAxis) -> usize {
        face.index_yxz()
    }
}

impl Default for BlockQuadStore {
    fn default() -> Self {
        Self(BlockModelQuad::FULL_BLOCK_QUADS.into())
    }
}

/// Shared access to the [`BlockModelLookup`].
#[derive(Resource, Clone, Default, Debug, Deref)]
pub struct SharedBlockModelLookup(pub Arc<BlockModelLookup>);

#[derive(Clone, Debug)]
pub struct BlockModelLookup {
    pub alias: HashMap<NamespacedString, usize>,
    pub entries: Vec<BlockModel>,
}

impl BlockModelLookup {
    /// Path tied to the generic/fallback block model.
    /// 
    /// Consider instead using [`BlockModelLookup::get_generic`].
    pub const GENERIC_PATH: NamespacedStringRef<'static> = NamespacedStringRef::try_new_const(chunks::MOD_ID_CHUNKS, "generic").unwrap();
    /// Index tied to the generic/fallback block model.
    /// 
    /// Consider instead using [`BlockModelLookup::get_generic`].
    pub const GENERIC_INDEX: usize = 0;

    /// Returns the block model associated with the given id.
    pub fn lookup(&self, path: &NamespacedString) -> Option<&BlockModel> {
        self.entries.get(*self.alias.get(path)?)
    }

    /// Returns the generic/fallback block model.
    pub fn get_generic() -> BlockModel {
        BlockModel::full_block_simple(BlockModelLayer::OpaqueNoBackface, BlockModelPartTextureDetails::default())
    }
}

impl Default for BlockModelLookup {
    fn default() -> Self {
        let mut alias = HashMap::with_capacity(1);
        unsafe { alias.insert_unique_unchecked(Self::GENERIC_PATH.into(), Self::GENERIC_INDEX) };

        Self { 
            alias, 
            entries: vec![Self::get_generic()], 
        }
    }
}

#[derive(Clone, Debug)]
pub struct BlockModel {
    /// Parts to draw for this model.
    /// 
    /// Faces must be ordered as follows to render correctly;
    /// ```
    /// [
    ///     +Y, -Y, // Up,    Down
    ///     +X, -X, // East,  West
    ///     +Z, -Z, // South, North
    ///     Unaligned, // Faces not aligned on any of the 6 axes.
    /// ]
    /// ```
    pub parts: Vec<BlockModelPart>,
    /// Indices at which to advance to the next face (exclusive).
    /// 
    /// Ordered the same as [`parts`](Self::parts), though `Unaligned` faces dont have an 
    /// end index and will instead just use the length of `parts`.
    pub face_end_indices: [u16; 6],
}

impl BlockModel {
    /// Returns the block model for a full block with the given texture + uv coords on all sides.
    pub fn full_block_simple(layer: BlockModelLayer, texture_details: BlockModelPartTextureDetails) -> Self {
        Self {
            parts: Vec::from_fn(BlockModelQuad::FULL_BLOCK_QUADS.len(), |i| BlockModelPart {
                layer,
                quad_index: i as u32,
                texture_details,
            }),
            face_end_indices: array::from_fn(|i| (i + 1) as u16),
        }
    }
    
    /// Returns the start and end indices of parts to render for the given face.
    pub fn get_part_indices(&self, face: usize) -> Range<usize> {
        Range {
            start: if face == 0 { 0 } else { self.face_end_indices[face - 1] } as usize, 
            end: if face == 6 { self.parts.len() as u16 } else { self.face_end_indices[face] } as usize
        }
    }
}

#[derive(Clone, Debug)]
pub struct BlockModelPart {
    /// What layer to draw this part on.
    pub layer: BlockModelLayer,
    /// Index pointing to the quad used for this part within [`BlockQuadStore`].
    pub quad_index: u32,
    /// Details relating to the texture we'll draw on this part.
    pub texture_details: BlockModelPartTextureDetails
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BlockModelPartTextureDetails {
    /// Index pointing to the texture used for this part within [`BlockTextureBindGroup`]. 
    pub index: u32,
    /// Unrotated subsection within the texture [`texture_index`](Self::texture_index) points to.
    /// 
    /// This is converted to a floating point number when shading so that `0` is `0.0` and `u16::MAX` is `1.0`.
    pub subsection: U16Vec4,
    /// Rotation to apply to [`subsection`](Self::subsection) during rendering.
    pub rotation: AxisRotation,
    /// Axes to flip for [`subsection`](Self::subsection) during rendering.
    pub flipped_axes: BVec2,
}

impl BlockModelPartTextureDetails {
    /// Subsection to use the full texture.
    pub const SUBSECTION_FULL: U16Vec4 = U16Vec4::new(0, 0, u16::MAX, u16::MAX);

    /// Returns a set of texture details with everything default except the index.
    pub const fn index_only(index: u32) -> Self {
        Self {
            index,
            subsection: Self::SUBSECTION_FULL,
            rotation: AxisRotation::R0,
            flipped_axes: BVec2::FALSE,
        }
    }
}

impl Default for BlockModelPartTextureDetails {
    fn default() -> Self {
        Self::index_only(BlockTextureBindGroup::GENERIC_INDEX as u32)
    }
}

/// Dictates which layer models are drawn to.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
pub enum BlockModelLayer {
    /// No transparency, transparent pixels will be ignored.
    #[default]
    Opaque = 0,
    OpaqueNoBackface = 1,
    /// Binary transparency, transparent pixels are discarded while drawing.
    Cutout = 2,
    CutoutNoBackface = 3,
    /// Full transparency, transparent pixels are blended with pixels behind them.
    Transparent = 4,
    TransparentNoBackface = 5,
}

impl BlockModelLayer {
    /// Returns true if this layer renders it's backface.
    pub fn has_backface(self) -> bool {
        matches!(self, Self::Opaque | Self::Cutout | Self::Transparent)
    }
}

impl TryFrom<usize> for BlockModelLayer {
    type Error = ();

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Opaque),
            1 => Ok(Self::OpaqueNoBackface),
            2 => Ok(Self::Cutout),
            3 => Ok(Self::CutoutNoBackface),
            4 => Ok(Self::Transparent),
            5 => Ok(Self::TransparentNoBackface),
            _ => Err(())
        }
    }
}

bitflags::bitflags! {
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug)]
    pub struct BlockModelLayerFlags: u8 {
        const OPAQUE = 1;
        const OPAQUE_NO_BACKFACE = 1 << 1;
        const CUTOUT = 1 << 2;
        const CUTOUT_NO_BACKFACE = 1 << 3;
        const TRANSPARENT = 1 << 4;
        const TRANSPARENT_NO_BACKFACE = 1 << 5;
    }
}

impl From<BlockModelLayer> for BlockModelLayerFlags {
    fn from(value: BlockModelLayer) -> Self {
        match value {
            BlockModelLayer::Opaque => Self::OPAQUE,
            BlockModelLayer::OpaqueNoBackface => Self::OPAQUE_NO_BACKFACE,
            BlockModelLayer::Cutout => Self::CUTOUT,
            BlockModelLayer::CutoutNoBackface => Self::CUTOUT_NO_BACKFACE,
            BlockModelLayer::Transparent => Self::TRANSPARENT,
            BlockModelLayer::TransparentNoBackface => Self::TRANSPARENT_NO_BACKFACE,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlockModelQuad {
    /// What axes we can greedy mesh on for this quad.
    pub greedy_mesh_axes: UAxisFlags,
    /// Vertices of this quad.
    pub vertices: [EqFloat<Vec3>; 4],
    /// Normal of this quad.
    pub normal: EqFloat<Vec3>,
}

impl BlockModelQuad {
    /// All quads needed for a full block.
    /// 
    /// Ordered by facing direction, matching the direction order of [`IAxis::yxz`]. 
    pub const FULL_BLOCK_QUADS: [Self; 6] = Self::unwrap_all(Self::from_cube(Vec3::ZERO, Vec3::ONE, IAxisFlags::all()));

    /// Returns the quads for a cube at `origin` with the given `dimensions`.
    /// 
    /// Will not return quads for faces not present in `faces`.
    pub const fn from_cube(origin: Vec3, dimensions: Vec3, faces: IAxisFlags) -> [Option<Self>; 6] {
        const FACE_ORDER: [IAxis; 6] = IAxis::yxz();
        
        let min = origin;
        let max = Vec3::new(
            origin.x + dimensions.x, 
            origin.y + dimensions.y, 
            origin.z + dimensions.z, 
        );

        [
            if !faces.contains(FACE_ORDER[0].to_flag()) { None } else { Some(Self {
                greedy_mesh_axes: UAxisFlags::all().difference(UAxisFlags::Y),
                vertices: [
                    EqFloat(Vec3::new(min.x, max.y, min.z)),
                    EqFloat(Vec3::new(max.x, max.y, min.z)),
                    EqFloat(Vec3::new(max.x, max.y, max.z)),
                    EqFloat(Vec3::new(min.x, max.y, max.z)),
                ],
                normal: EqFloat(FACE_ORDER[0].to_vec3()),
            }) },
            if !faces.contains(FACE_ORDER[1].to_flag()) { None } else { Some(Self {
                greedy_mesh_axes: UAxisFlags::all().difference(UAxisFlags::Y),
                vertices: [
                    EqFloat(Vec3::new(min.x, min.y, min.z)),
                    EqFloat(Vec3::new(max.x, min.y, min.z)),
                    EqFloat(Vec3::new(max.x, min.y, max.z)),
                    EqFloat(Vec3::new(min.x, min.y, max.z)),
                ],
                normal: EqFloat(FACE_ORDER[1].to_vec3()),
            }) },
            if !faces.contains(FACE_ORDER[2].to_flag()) { None } else { Some(Self {
                greedy_mesh_axes: UAxisFlags::all().difference(UAxisFlags::X),
                vertices: [
                    EqFloat(Vec3::new(max.x, min.y, min.z)),
                    EqFloat(Vec3::new(max.x, min.y, max.z)),
                    EqFloat(Vec3::new(max.x, max.y, max.z)),
                    EqFloat(Vec3::new(max.x, max.y, min.z)),
                ],
                normal: EqFloat(FACE_ORDER[2].to_vec3()),
            }) },
            if !faces.contains(FACE_ORDER[3].to_flag()) { None } else { Some(Self {
                greedy_mesh_axes: UAxisFlags::all().difference(UAxisFlags::X),
                vertices: [
                    EqFloat(Vec3::new(min.x, min.y, min.z)),
                    EqFloat(Vec3::new(min.x, min.y, max.z)),
                    EqFloat(Vec3::new(min.x, max.y, max.z)),
                    EqFloat(Vec3::new(min.x, max.y, min.z)),
                ],
                normal: EqFloat(FACE_ORDER[3].to_vec3()),
            }) },
            if !faces.contains(FACE_ORDER[4].to_flag()) { None } else { Some(Self {
                greedy_mesh_axes: UAxisFlags::all().difference(UAxisFlags::Z),
                vertices: [
                    EqFloat(Vec3::new(min.x, min.y, max.z)),
                    EqFloat(Vec3::new(min.x, max.y, max.z)),
                    EqFloat(Vec3::new(max.x, max.y, max.z)),
                    EqFloat(Vec3::new(max.x, min.y, max.z)),
                ],
                normal: EqFloat(FACE_ORDER[4].to_vec3()),
            }) },
            if !faces.contains(FACE_ORDER[5].to_flag()) { None } else { Some(Self {
                greedy_mesh_axes: UAxisFlags::all().difference(UAxisFlags::Z),
                vertices: [
                    EqFloat(Vec3::new(min.x, min.y, min.z)),
                    EqFloat(Vec3::new(min.x, max.y, min.z)),
                    EqFloat(Vec3::new(max.x, max.y, min.z)),
                    EqFloat(Vec3::new(max.x, min.y, min.z)),
                ],
                normal: EqFloat(FACE_ORDER[5].to_vec3()),
            }) },
        ]
    }

    /// Maps a `[Option<Self>; N]` to `[Self; N]` by calling `Option::unwrap` on each value.
    const fn unwrap_all<const N: usize>(wrapped: [Option<Self>; N]) -> [Self; N] {
        let mut unwrapped = [MaybeUninit::uninit(); N];
        let mut i = 0;
        while i < N {
            unwrapped[i] = MaybeUninit::new(wrapped[i].unwrap());
            i += 1;
        }
        // Probably safe
        unsafe { (&unwrapped as *const [MaybeUninit<_>; N] as *const [Self; N]).read() }
    }
}

/// [`BlockModelQuad`] for use on the gpu.
#[repr(C, align(16))]
#[derive(Pod, Zeroable, Clone, Copy, PartialEq, Debug)]
pub struct GpuBlockModelQuad {
    /// Vertices of this quad.
    /// 
    /// Vec4.w is used here in place of explicit padding.
    pub vertices: [Vec4; 4],
    /// Normal of this quad.
    pub normal: Vec3,
    pub _padding: [u8; 16 - size_of::<Vec3>()],
}

impl From<BlockModelQuad> for GpuBlockModelQuad {
    fn from(value: BlockModelQuad) -> Self {
        Self {
            vertices: value.vertices.map(|v| v.extend(0.)),
            normal: value.normal.0,
            _padding: Default::default(),
        }
    }
}

#[derive(Resource, Debug)]
pub struct BlockQuadBindGroup {
    pub layout: wgpu::BindGroupLayout,
    pub buffer: wgpu::Buffer,
    pub bind_group: wgpu::BindGroup,
}

impl FromWorld for BlockQuadBindGroup {
    fn from_world(world: &mut World) -> Self {
        let main_device = world.resource::<MainDevice>();

        let layout = main_device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("BlockQuadBindGroup::layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer { 
                    ty: wgpu::BufferBindingType::Storage { read_only: true }, 
                    has_dynamic_offset: false, 
                    min_binding_size: None, 
                },
                count: None,
            }],
        });

        let buffer = main_device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("BlockQuadBindGroup::buffer"),
            size: (size_of::<GpuBlockModelQuad>() * BlockModelQuad::FULL_BLOCK_QUADS.len()) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });

        let bind_group = main_device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("BlockQuadBindGroup::bind_group"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: None,
                }),
            }],
        });

        Self {
            layout,
            buffer,
            bind_group,
        }
    }
}

/// Resource used to lookup block textures. 
/// 
/// Indexes returned can be used to get the corresponding texture from [`BlockTextureBindGroup::textures`].
#[derive(Resource, Clone, Debug, Deref)]
pub struct BlockTextureLookup(HashMap<NamespacedString, usize>);

impl BlockTextureLookup {
    /// Path tied to texture used as a fallback in the case a texture isn't found.
    /// 
    /// Consider using [`BlockTextureBindGroup::GENERIC_INDEX`] instead.
    pub const GENERIC_PATH: NamespacedStringRef<'static> = NamespacedStringRef::try_new_const(MOD_ID_CHUNKS, "generic").unwrap();
}

impl Default for BlockTextureLookup {
    fn default() -> Self {
        let mut map = HashMap::with_capacity(1);
        unsafe { map.insert_unique_unchecked(Self::GENERIC_PATH.into(), BlockTextureBindGroup::GENERIC_INDEX) };
        Self(map)
    }
}

#[derive(Resource, Debug)]
pub struct BlockTextureBindGroup {
    /// Textures within the bind group.
    pub textures: Vec<(wgpu::Texture, wgpu::TextureView)>,
    /// Sampler used for all textures within [`textures`](Self::textures).
    pub sampler: wgpu::Sampler,
    
    /// Current mip count of all textures within the bind group.
    pub mip_count: u32,
    /// Number of textures that may be bound before we have to rebind [`bind_group`](Self::bind_group).
    pub max_bound_textures: u32,

    /// Layout used for the bind group. 
    pub layout: wgpu::BindGroupLayout,
    /// Whether the layout changed the last time textures were reloaded.
    pub layout_changed: bool,

    pub bind_group: wgpu::BindGroup,
}

impl BlockTextureBindGroup {
    /// Texture used as a fallback in the case a texture isn't found.
    pub const GENERIC_INDEX: usize = 0;
    /// Amount of textures to step the 
    pub const TEXTURE_COUNT_STEP: u32 = 2048;
}

impl BlockTextureBindGroup {
    /// System condition that returns [`BlockTextureBindGroup::layout_changed`].
    pub fn layout_changed(res: Res<Self>) -> bool {
        res.layout_changed
    }
    
    /// Reads a texture from the given bytes.
    pub fn read_texture(bytes: &[u8], mip_count: u32, device: &wgpu::Device, queue: &wgpu::Queue) -> ImageResult<(wgpu::Texture, wgpu::TextureView)> {
        let generic_texture = image::load_from_memory(bytes)?;

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Block Texture"),
            size: wgpu::Extent3d {
                width: generic_texture.width(),
                height: generic_texture.height(),
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });

        fn write_texture(texture: &wgpu::Texture, image: &DynamicImage, mip_level: u32, queue: &wgpu::Queue) {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                }, 
                &image.to_rgba8(), 
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(image.width() * 4),
                    rows_per_image: None,
                }, 
                wgpu::Extent3d {
                    width: image.width(),
                    height: image.height(),
                    depth_or_array_layers: 1,
                },
            );
        }

        write_texture(&texture, &generic_texture, 0, queue);
        for i in 1..mip_count {
            let scaled_generic_texture = generic_texture.resize_exact(generic_texture.width() / 2u32.pow(i), generic_texture.height() / 2u32.pow(i), FilterType::Lanczos3);
            write_texture(&texture, &scaled_generic_texture, i, queue);
        }

        let texture_view = texture.create_view(&wgpu::wgt::TextureViewDescriptor::default());
        Ok((texture, texture_view))
    }
}

impl FromWorld for BlockTextureBindGroup {
    fn from_world(world: &mut World) -> Self {
        let main_device = world.resource::<MainDevice>();
        let main_queue = world.resource::<MainQueue>();
        let mip_count = world.resource::<SettingsAccess>().render.mip_levels;

        let (texture, texture_view) = Self::read_texture(include_bytes!("generic.png"), mip_count, main_device, main_queue).unwrap();

        let sampler = main_device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("BlockTextureBindGroup::sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let layout = main_device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("BlockTextureBindGroup::layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { 
                        sample_type: wgpu::TextureSampleType::Float { filterable: false }, 
                        view_dimension: wgpu::TextureViewDimension::D2, 
                        multisampled: false, 
                    },
                    count: Some(NonZeroU32::new(Self::TEXTURE_COUNT_STEP).unwrap()),
                }
            ],
        });

        let bind_group = main_device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("BlockTextureBindGroup::bind_group"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureViewArray(&[&texture_view]),
                }
            ],
        });

        Self {
            textures: vec![(texture, texture_view)],
            sampler,
            mip_count,
            max_bound_textures: Self::TEXTURE_COUNT_STEP,
            layout,
            layout_changed: true,
            bind_group,
        }
    }
}

// TODO: in future implement texture packs & read them here.
/// Reads all mod block textures and writes them to the gpu.
pub fn read_mod_block_textures(
    mut commands: Commands,
    mut block_texture_bind_group: ResMut<BlockTextureBindGroup>,
    loaded_mods: Res<SharedLoadedModEntries>, 
    settings: Res<SettingsAccess>,
    main_device: Res<MainDevice>,
    main_queue: Res<MainQueue>,
) {
    let mut texture_entries: HashMap<NamespacedString, (PathBuf, &ModEntry)> = HashMap::new();
    loaded_mods.entries.iter().for_each(|mod_entry: &ModEntry| {
        let assets_path = mod_entry.location.join("assets/");
        let assets_dir = match fs::read_dir(&assets_path) {
            Ok(dir) => dir,
            Err(err) => {
                if err.kind() != ErrorKind::NotFound {
                    eprintln!("[read_mod_block_textures] Failed to read assets at {} for mod {:?} due to error: {err:?}", assets_path.display(), mod_entry.lookup_key());
                }
                return;
            },
        };
        
        for maybe_assets_entry in assets_dir {
            let assets_entry = match maybe_assets_entry {
                Ok(entry) => entry,
                Err(err) => {
                    eprintln!("[read_mod_block_textures] Failed to read asset subdirectory at {} for mod {:?}, due to error: {err:?}", assets_path.display(), mod_entry.lookup_key());
                    continue;
                },
            };
            match assets_entry.file_type() {
                Ok(file_type) if !file_type.is_dir() => continue,
                Err(err) => {
                    eprintln!("[read_mod_block_textures] Failed to read asset subdirectory file type at {} for mod {:?}, due to error: {err:?}", assets_entry.path().display(), mod_entry.lookup_key());
                    continue;
                },
                _ => {}
            }
            let namespace = match IdString::try_new(assets_entry.file_name().to_string_lossy().into_owned()) {
                Ok(id_string) => id_string,
                Err(err) => {
                    eprintln!("[read_mod_block_textures] Asset subdirectory contains invalid namespace folder at {} for mod {:?}, due to error: {err:?}", assets_entry.path().display(), mod_entry.lookup_key());
                    continue;
                },
            };

            let textures_path = assets_entry.path().join("textures/");
            let block_textures_path = textures_path.join("block/");
            let block_textures_dir = match fs::read_dir(&block_textures_path) {
                Ok(dir) => dir,
                Err(err) => {
                    eprintln!("[read_mod_block_textures] Failed to read block textures at {} for mod {:?}, due to error: {err:?}", block_textures_path.display(), mod_entry.lookup_key());
                    continue;
                },
            };

            for maybe_block_textures_entry in block_textures_dir {
                let block_textures_entry = match maybe_block_textures_entry {
                    Ok(entry) => entry,
                    Err(err) => {
                        eprintln!("[read_mod_block_textures] Failed to read block texture within {} for mod {:?}, due to error: {err:?}", block_textures_path.display(), mod_entry.lookup_key());
                        continue;
                    },
                };

                let texture_path = match block_textures_entry.path().strip_prefix(&textures_path).map(|path| path.to_string_lossy().into_owned()) {
                    Ok(key) => key,
                    Err(err) => {
                        eprintln!("[read_mod_block_textures] Failed to read block texture at {} for mod {:?}, due to error: {err:?}", block_textures_entry.path().display(), mod_entry.lookup_key());
                        continue;
                    },
                };

                match texture_entries.entry(NamespacedString::new(namespace.clone(), texture_path)) {
                    Entry::Occupied(mut occupied_entry) => {
                        let occupied_entry_mod_entry = &occupied_entry.get().1;
                        if occupied_entry_mod_entry.mod_id == mod_entry.mod_id
                        && occupied_entry_mod_entry.source_id == mod_entry.source_id
                        && occupied_entry_mod_entry.mod_version < mod_entry.mod_version {
                            occupied_entry.insert((block_textures_entry.path(), mod_entry));
                        }
                    },
                    Entry::Vacant(vacant_entry) => { 
                        vacant_entry.insert((block_textures_entry.path(), mod_entry)); 
                    },
                }
            }
        }
    });

    let mip_count = settings.render.mip_levels;
    if mip_count != block_texture_bind_group.mip_count {
        block_texture_bind_group.mip_count = mip_count;
        block_texture_bind_group.textures = Vec::with_capacity(texture_entries.len() + 1);
        block_texture_bind_group.textures.push(BlockTextureBindGroup::read_texture(
            include_bytes!("generic.png"), 
            mip_count, 
            &main_device, 
            &main_queue,
        ).expect("Failed to create generic block texture"));
    }
    else {
        let existing_textures = mem::replace(&mut block_texture_bind_group.textures, Vec::with_capacity(texture_entries.len() + 1));
        match existing_textures.into_iter().take(1).next() {
            Some(generic_texture) => block_texture_bind_group.textures.push(generic_texture),
            None => block_texture_bind_group.textures.push(BlockTextureBindGroup::read_texture(
                include_bytes!("generic.png"), 
                mip_count, 
                &main_device, 
                &main_queue,
            ).expect("Failed to create generic block texture")),
        }
    }

    let mut lookup = HashMap::with_capacity(texture_entries.capacity());
    texture_entries.into_iter().for_each(|(namespaced_path, (path, mod_entry))| {
        let texture_bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) => {
                eprintln!("[read_mod_block_textures] Failed to read block texture at {} for mod {:?}, due to error: {err:?}", path.display(), mod_entry.lookup_key());
                return;
            },
        };
        
        // println!("[read_mod_block_textures] Loaded block texture {namespaced_path} for mod {:?}", mod_entry.lookup_key());
        let texture = match BlockTextureBindGroup::read_texture(&texture_bytes, mip_count, &main_device, &main_queue) {
            Ok(result) => result,
            Err(err) => {
                eprintln!("[read_mod_block_textures] Failed to parse block texture at {} for mod {:?}, due to error: {err:?}", path.display(), mod_entry.lookup_key());
                return;
            },
        };
        
        // Safe as all the keys we're using are from a hashmap.
        unsafe { lookup.insert_unique_unchecked(namespaced_path, block_texture_bind_group.textures.len()) };
        block_texture_bind_group.textures.push(texture);
    });
    
    // We must insert this after all our insert_unique_unchecked calls in case some mod registers a texture with the same id.
    if lookup.insert(BlockTextureLookup::GENERIC_PATH.into(), BlockTextureBindGroup::GENERIC_INDEX).is_some() {
        eprintln!("[read_mod_block_textures] Attempted to replace generic block texture, texture was ignored");
    }
    
    commands.insert_resource(BlockTextureLookup(lookup));

    block_texture_bind_group.layout_changed = block_texture_bind_group.textures.len() as u32 > block_texture_bind_group.max_bound_textures;
    if block_texture_bind_group.layout_changed {
        block_texture_bind_group.layout = main_device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("BlockTextureBindGroup::layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { 
                        sample_type: wgpu::TextureSampleType::Float { filterable: false }, 
                        view_dimension: wgpu::TextureViewDimension::D2, 
                        multisampled: false, 
                    },
                    count: Some(NonZeroU32::new((block_texture_bind_group.textures.len() as u32).next_multiple_of(BlockTextureBindGroup::TEXTURE_COUNT_STEP)).unwrap()),
                }
            ],
        });
    }

    block_texture_bind_group.bind_group = main_device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("BlockTextureBindGroup::bind_group"),
        layout: &block_texture_bind_group.layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Sampler(&block_texture_bind_group.sampler),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureViewArray(&block_texture_bind_group.textures.iter().map(|t| &t.1).collect::<Vec<_>>()),
            }
        ],
    });
}

#[expect(unused, reason = "havent actually written this function, waiting until we have a parse-able block model type")]
pub fn read_block_models(
    mut commands: Commands,
    block_texture_lookup: Res<BlockTextureLookup>,
    loaded_mods: Res<SharedLoadedModEntries>, 
    // main_device: Res<MainDevice>,
    // main_queue: Res<MainQueue>,
) {
    // TODO: actually read models
}