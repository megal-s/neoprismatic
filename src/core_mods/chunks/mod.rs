use std::{mem, num::NonZeroU8};

use bevy_app::App as BevyApp;
use bevy_ecs::{schedule::{IntoScheduleConfigs, SystemCondition, common_conditions::{not, resource_added, resource_exists}}, world::World};
use bevy_tasks::AsyncComputeTaskPool;
use glam::UVec3;
use neoprismatic_proc_macro::{Deref, DerefMut};

use crate::{backend::{ecs::{entity::SyncEntityCounterpartsSystem, extract::Extract, render::{InitializeAssets, MainSurfaceConfiguration, ReloadAssets, Render, RenderAppLabel, RenderSystems}}, identifier::IdStr, modloader::{LoadingMod, ModLoaderContext, SemVer, ecs::ModLoadingCompleted, entry::HardcodedModEntry}, transform::ComputeAffineTransformOnChange}, bitvec::{BitVec, RunLengthBitVec}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_CHUNKS, SOURCE, camera::{CORE_CAMERA_DETAILS, Camera, MainCamera, UpdateAspectRatioOnSurfaceChange}, chunks::{block::{BlockEntry, render::{BlockQuadBindGroup, BlockRenderData, BlockTextureBindGroup, BlockTextureLookup, ReloadBlockAssets, SharedBlockModelLookup, SharedBlockQuadStore, read_block_models, read_mod_block_textures}}, level::{LevelEntityLookup, LevelId, LevelOwned, render::recreate_level_depth_textures, replicate_level_ids, replicate_level_owned}, position::{ChunkBlockIndex, ContainedBlockPosition}, render::{ChunkBindGroupLayouts, ChunkIndexBuffer, ChunkRenderPipelines, build::{ChunkMesh, ChunkMeshBuilder, replicate_chunk_meshing_components}, debug::{ChunkGridDisplay, ChunkGridDisplayEnabled, draw_chunk_grid_display, update_chunk_grid_display_positions}, draw_chunk_meshes, extract_finished_chunk_meshes, update_chunk_bind_groups}}, debug::{CORE_DEBUG_DETAILS, DebugMovementController, DebugRotationController}}, num_traits::One};

pub mod block;
pub mod level;
pub mod position;
pub mod render;

pub const CORE_CHUNKS_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_CHUNKS).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: Chunks",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds chunk & block functionality to the game."),
    icon: ICON,
    dependencies: &[
        // Required to render chunks.
        CORE_CAMERA_DETAILS.as_hardcoded_dependency(true),
    ],
    location: MOD_ID_CHUNKS,
};

/// Length of a chunk / 1D size.
pub const LENGTH: usize = 32;
/// Squared [length](LENGTH) of a chunk / 2D size.
pub const LENGTH_SQ: usize = LENGTH * LENGTH;
/// Cubed [length](LENGTH) of a chunk / 3D size.
pub const LENGTH_CU: usize = LENGTH * LENGTH * LENGTH;
/// Number of bits needed to represent the [full size](LENGTH_CU) of a chunk.
pub const LENGTH_CU_BITS: NonZeroU8 = NonZeroU8::new((usize::BITS - LENGTH_CU.leading_zeros()) as u8).unwrap();

/// [length](LENGTH) of a chunk + 2.
pub const PADDED_LENGTH: usize = LENGTH + 2;
/// Squared [padded length](PADDED_LENGTH).
pub const PADDED_LENGTH_SQ: usize = PADDED_LENGTH * PADDED_LENGTH;

pub fn on_load(_context: &ModLoaderContext, _loading_mod: &LoadingMod, bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    // Reset next level id.
    level::NEXT_LEVEL_ID.store(0, std::sync::atomic::Ordering::SeqCst);
    
    bevy_app
        .init_resource::<SharedBlockQuadStore>()
        .init_resource::<SharedBlockModelLookup>()
        .init_resource::<LevelEntityLookup>()
        .sub_app_mut(RenderAppLabel)
            .init_resource::<ChunkIndexBuffer>()
            .init_resource::<ChunkBindGroupLayouts>()
            .init_resource::<BlockQuadBindGroup>()
            .init_resource::<BlockTextureLookup>()
            .init_resource::<BlockTextureBindGroup>()
            .init_resource::<LevelEntityLookup>()
            .add_systems(InitializeAssets, (
                read_mod_block_textures.in_set(ReloadBlockAssets::ReadTextures),
                read_block_models.in_set(ReloadBlockAssets::ReadModels).after(ReloadBlockAssets::ReadTextures),
                ChunkRenderPipelines::init.after(ReloadBlockAssets::ReadTextures),
            ))
            .add_systems(ReloadAssets, (
                read_mod_block_textures.in_set(ReloadBlockAssets::ReadTextures),
                read_block_models.in_set(ReloadBlockAssets::ReadModels).after(ReloadBlockAssets::ReadTextures),
                ChunkRenderPipelines::reinit
                    .after(ReloadBlockAssets::ReadTextures)
                    .run_if(BlockTextureBindGroup::layout_changed.or_else(MainSurfaceConfiguration::format_changed)),
                ChunkGridDisplay::reinit
                    .run_if(resource_exists::<ChunkGridDisplay>.and_then(MainSurfaceConfiguration::format_changed)),
            ))
            .add_systems(Render, (
                // TODO: put these into their own system sets
                (
                    recreate_level_depth_textures.run_if(MainSurfaceConfiguration::dimensions_changed),
                    update_chunk_bind_groups,
                    (
                        ChunkGridDisplay::init
                            .run_if(resource_exists::<ChunkGridDisplayEnabled>.and_then(not(resource_exists::<ChunkGridDisplay>))),
                        update_chunk_grid_display_positions
                            .run_if(resource_exists::<ChunkGridDisplayEnabled>.and_then(resource_exists::<ChunkGridDisplay>)),
                    ).chain(),
                ).in_set(RenderSystems::Prepare),
                
                (
                    draw_chunk_meshes,
                    draw_chunk_grid_display
                        .run_if(resource_exists::<ChunkGridDisplayEnabled>.and_then(resource_exists::<ChunkGridDisplay>)),
                ).chain().in_set(RenderSystems::Draw),
            ))
            .add_systems(Extract, (
                replicate_level_ids.after(SyncEntityCounterpartsSystem),
                replicate_level_owned.after(SyncEntityCounterpartsSystem),
                (
                    replicate_chunk_meshing_components.after(SyncEntityCounterpartsSystem),
                    // TODO: this should have a set.
                    // TODO: this should be after the above, rather than being chained here.
                    extract_finished_chunk_meshes,
                ).chain(),
            ));

    // Debug code, will remove later
    println!("Debug code loaded from crate::core_mods::chunks::on_load");
    bevy_app.sub_app_mut(RenderAppLabel).init_resource::<ChunkGridDisplayEnabled>();
    bevy_app.add_systems(ModLoadingCompleted, |world: &mut World| {
        let level_id = LevelId::new();

        world
            .spawn((
                LevelOwned::from(level_id),
                DebugMovementController::default(),
                DebugRotationController::default(),
                MainCamera {
                    priority: MainCamera::PLAYER_PRIORITY,
                },
                Camera {
                    fov_y_radians: 90_f32.to_radians(),
                    ..Default::default()
                },
                UpdateAspectRatioOnSurfaceChange::new_main_surface(),
                ComputeAffineTransformOnChange,
            ));

        let ml = world.resource::<SharedBlockModelLookup>().clone();
        let ql = world.resource::<SharedBlockQuadStore>().clone();
        let mut builder = ChunkMeshBuilder::default();
        builder.0.insert(glam::IVec3::new(0, 2, 0), Some(AsyncComputeTaskPool::get().spawn(async move { ChunkMesh::build(render::build::ChunkMeshingContext { 
            chunks: std::array::from_fn(|i| if i != 13 { None } else {
                let mut c = ChunkContents::filled(BlockRenderData { block_model_index: None });
                c.push_palette_entry(BlockRenderData { block_model_index: Some(0) });
                // c.set_block(ContainedBlockPosition::try_new(UVec3::new(0, 0, 0)).unwrap(), BlockPaletteIndex(1));
                
                // let mut set = |pos: UVec3| {
                //     println!("Setting {pos} with run 1");
                //     c.set_block(ContainedBlockPosition::try_new(pos).unwrap(), BlockPaletteIndex(1));
                //     println!("Current volumes {:?}", (0..c.volume.count()).into_iter().map(|i| c.volume.get_split(i)).collect::<Vec<_>>());
                // };

                // set(UVec3::new(0, 0, 0));
                // set(UVec3::new(1, 0, 0));
                // set(UVec3::new(0, 0, 1));
                // set(UVec3::new(1, 0, 1));
                // set(UVec3::new(0, 1, 0));
                // set(UVec3::new(1, 1, 0));
                // set(UVec3::new(0, 1, 1));
                // set(UVec3::new(1, 1, 1));

                c.fill_blocks(ContainedBlockPosition::try_new(UVec3::new(0, 0, 0)).unwrap(), ContainedBlockPosition::try_new(UVec3::new(31, 31, 15)).unwrap(), BlockPaletteIndex(1));
                Some(c)
            }), 
            model_lookup: ml, 
            quad_lookup: ql, 
        }) })));
        let ml = world.resource::<SharedBlockModelLookup>().clone();
        let ql = world.resource::<SharedBlockQuadStore>().clone();
        builder.0.insert(glam::IVec3::ZERO, Some(AsyncComputeTaskPool::get().spawn(async move { ChunkMesh::build(render::build::ChunkMeshingContext { 
            chunks: std::array::from_fn(|i| if i != 13 { None } else { Some(ChunkContents::filled(BlockRenderData { block_model_index: Some(0) })) }), 
            model_lookup: ml, 
            quad_lookup: ql, 
        }) })));
        let ml = world.resource::<SharedBlockModelLookup>().clone();
        let ql = world.resource::<SharedBlockQuadStore>().clone();
        builder.0.insert(glam::IVec3::new(2, 0, 0), Some(AsyncComputeTaskPool::get().spawn(async move { ChunkMesh::build(render::build::ChunkMeshingContext { 
            chunks: std::array::from_fn(|i| if i != 13 { None } else { Some(ChunkContents::filled(BlockRenderData { block_model_index: Some(0) })) }), 
            model_lookup: ml, 
            quad_lookup: ql, 
        }) })));
        let ml = world.resource::<SharedBlockModelLookup>().clone();
        let ql = world.resource::<SharedBlockQuadStore>().clone();
        builder.0.insert(glam::IVec3::new(0, 0, 2), Some(AsyncComputeTaskPool::get().spawn(async move { ChunkMesh::build(render::build::ChunkMeshingContext { 
            chunks: std::array::from_fn(|i| if i != 13 { None } else { Some(ChunkContents::filled(BlockRenderData { block_model_index: Some(0) })) }), 
            model_lookup: ml, 
            quad_lookup: ql, 
        }) })));
        let ml = world.resource::<SharedBlockModelLookup>().clone();
        let ql = world.resource::<SharedBlockQuadStore>().clone();
        builder.0.insert(glam::IVec3::new(2, 0, 2), Some(AsyncComputeTaskPool::get().spawn(async move { ChunkMesh::build(render::build::ChunkMeshingContext { 
            chunks: std::array::from_fn(|i| if i != 13 { None } else { 
                let mut c = ChunkContents::filled(BlockRenderData { block_model_index: Some(0) });
                c.push_palette_entry(BlockRenderData { block_model_index: None });
                c.volume.push_join(LENGTH_CU as u64 / 2, 1);
                c.volume.set_join(0, (LENGTH_CU - (LENGTH_CU / 2)) as u64, 0);
                c.volume_sums = c.volume.as_sum_lengths_sized(LENGTH_CU_BITS);
                Some(c)
            }), 
            model_lookup: ml, 
            quad_lookup: ql, 
        }) })));
        
        world
            .spawn((
                level_id,
                builder,
            ));
    });
    Ok(())
}

/// 3D volume of blocks.
#[derive(Debug)]
pub struct Chunk {
    /// Contents of this chunk.
    pub contents: ChunkContents<BlockEntry>,
}

/// Defines the contents of a chunk.
#[derive(Clone, Debug)]
pub struct ChunkContents<T> {
    /// Palette of blocks used within the chunk.
    pub palette: Vec<T>,
    /// Defines where in the chunk each palette entry is used.
    volume: RunLengthBitVec,
    /// Summed run lengths of `volume`.
    /// 
    /// This must be up to date with `volume` when calling logical [`RunLengthBitVec`] methods such as [`set_join_logical`](RunLengthBitVec::set_join_logical).
    volume_sums: BitVec,
}

impl<T> ChunkContents<T> {
    /// Creates a new set of chunk contents filled with the given block.
    pub fn filled(entry: T) -> Self {
        let mut volume = RunLengthBitVec::new_sized(LENGTH_CU_BITS, NonZeroU8::ONE, 1);
        volume.set_join(0, LENGTH_CU as u64, 0);
        let mut volume_sums = BitVec::new_sized(LENGTH_CU_BITS, 1);
        volume_sums.set(0, LENGTH_CU as u64);

        Self {
            palette: vec![entry],
            volume,
            volume_sums,
        }
    }
    
    /// Returns a reference to the held block volume.
    pub fn get_volume(&self) -> &RunLengthBitVec {
        &self.volume
    }

    /// Returns a reference to the held block volume's summed run lengths.
    pub fn get_volume_sums(&self) -> &BitVec {
        &self.volume_sums
    }

    /// Returns a mutable reference to the held block volume.
    /// 
    /// # Safety
    /// 
    /// You must ensure [`volume_sums`](Self::volume_sums) is kept up to date with this before it is used for any logical [`RunLengthBitVec`] methods such as [`set_join_logical`](RunLengthBitVec::set_join_logical).
    pub unsafe fn get_volume_mut(&mut self) -> &mut RunLengthBitVec {
        &mut self.volume
    }

    /// Returns a mutable reference to the held block volume's summed run lengths.
    /// 
    /// # Safety
    /// 
    /// You must ensure this is up to date with [`volume`](Self::volume) before calling any logical [`RunLengthBitVec`] methods such as [`set_join_logical`](RunLengthBitVec::set_join_logical) using this.
    pub unsafe fn get_volume_sums_mut(&mut self) -> &mut BitVec {
        &mut self.volume_sums
    }

    /// Returns mutable references to all fields within the struct.
    /// 
    /// # Safety
    /// 
    /// You must ensure [`volume_sums`](Self::volume_sums) is kept up to date with [`volume`](Self::volume) before it is used for any logical [`RunLengthBitVec`] methods such as [`set_join_logical`](RunLengthBitVec::set_join_logical).
    pub unsafe fn access_mut(&mut self) -> ChunkContentsAccessMut<'_, T> {
        let Self {
            palette,
            volume,
            volume_sums,
        } = self;
        ChunkContentsAccessMut { 
            palette, 
            volume, 
            volume_sums, 
        }
    }

    /// Returns the palette entry associated with the given block palette index, if any.
    pub fn get_palette_entry(&self, index: BlockPaletteIndex) -> Option<&T> {
        self.palette.get(index.0)
    }

    /// Returns the [palette index](BlockPaletteIndex) of the block at `position`.
    pub fn get_block(&self, position: ContainedBlockPosition) -> BlockPaletteIndex {
        self.get_block_at(ChunkBlockIndex::from(position))
    }

    /// Returns the [palette index](BlockPaletteIndex) of the block at `block index`.
    pub fn get_block_at(&self, block_index: ChunkBlockIndex) -> BlockPaletteIndex {
        (self.volume.get_value_logical(&self.volume_sums, block_index.get()) as usize).into()
    }

    /// Returns the [palette index strips](BlockPaletteIndexStrip) of the blocks between `from` and `to` (inclusive).
    pub fn get_blocks(&self, from: ContainedBlockPosition, mut to: ContainedBlockPosition) -> Vec<BlockPaletteIndexStrip> {
        let len = Self::flatten_area(from, &mut to);
        if len == LENGTH_CU as u32 {
            // We're reading the entire chunk, we should instead be calling `get_blocks_all`.
            return self.get_blocks_all();
        }

        let mut strips = Vec::new();
        for y in from.y..=to.y {
            for z in from.z..=to.z {
                let chunk_block_index = ChunkBlockIndex::from(UVec3::new(from.x, y, z)).get();
                let (regular_index, remaining_run) = self.volume.get_remaining_with_index_logical(&self.volume_sums, chunk_block_index);
                
                // Get first strip.
                let strip_length = remaining_run.min(len as u64);
                strips.push(BlockPaletteIndexStrip { 
                    palette_index: (self.volume.get_value(regular_index) as usize).into(), 
                    strip_index: chunk_block_index,
                    strip_length, 
                });

                // If we have any length remaining get adjacent strips.
                let mut remaining_len = len as u64 - strip_length;
                let mut regular_index = regular_index;
                let mut strip_index = chunk_block_index + remaining_run;
                while remaining_len > 0 {
                    regular_index += 1;

                    let (run_length, palette_index) = self.volume.get_split(regular_index);
                    let strip_length = run_length.min(remaining_len);
                    strips.push(BlockPaletteIndexStrip {
                        palette_index: (palette_index as usize).into(),
                        strip_index,
                        strip_length,
                    });

                    remaining_len -= strip_length;
                    strip_index += run_length;
                }
            }
        }
        strips
    }

    /// Returns the [palette index strips](BlockPaletteIndexStrip) of all blocks.
    pub fn get_blocks_all(&self) -> Vec<BlockPaletteIndexStrip> {
        let mut strips = Vec::with_capacity(self.volume.count());
        let mut sum = 0;
        for i in 0..self.volume.count() {
            let (run_length, palette_index) = self.volume.get_split(i);
            strips.push(BlockPaletteIndexStrip {
                palette_index: (palette_index as usize).into(),
                strip_index: run_length,
                strip_length: sum,
            });
            sum += run_length;
        }
        strips
    }

    /// Pushes a new entry into the palette.
    pub fn push_palette_entry(&mut self, value: T) {
        self.palette.push(value);
    }

    /// Sets the value of the palette entry at the given block palette index, if not out of bounds.
    /// 
    /// Returns `Ok` with the previous value if in bounds, and `Err` with the given value if out of bounds.
    pub fn set_palette_entry(&mut self, index: BlockPaletteIndex, value: T) -> Result<T, T> {
        match self.palette.get_mut(index.0) {
            Some(existing) => Ok(mem::replace(existing, value)),
            None => Err(value),
        }
    }

    /// Sets the block at `position` to the given palette index.
    pub fn set_block(&mut self, position: ContainedBlockPosition, palette_index: BlockPaletteIndex) {
        self.set_block_at(ChunkBlockIndex::from(position), palette_index);
    }

    /// Sets the block at `block_index` to the given palette index.
    pub fn set_block_at(&mut self, block_index: ChunkBlockIndex, palette_index: BlockPaletteIndex) {
        self.volume.set_join_logical(&mut self.volume_sums, block_index.get(), 1, palette_index.0 as u64);    
    }

    /// Sets the blocks between `from` and `to` (inclusive) to the given palette index.
    pub fn fill_blocks(&mut self, from: ContainedBlockPosition, mut to: ContainedBlockPosition, palette_index: BlockPaletteIndex) {
        let len = Self::flatten_area(from, &mut to);
        if len == LENGTH_CU as u32 {
            // We're replacing the entire chunk, we should instead be calling `fill_blocks_all`.
            self.fill_blocks_all(palette_index);
            return;
        }

        for y in from.y..=to.y {
            for z in from.z..=to.z {
                let chunk_block_index = ChunkBlockIndex::from(UVec3::new(from.x, y, z)).get();
                self.volume.set_join_logical(&mut self.volume_sums, chunk_block_index, len as u64, palette_index.0 as u64);
            }
        }
    }

    /// Sets all blocks to the given palette index.
    pub fn fill_blocks_all(&mut self, palette_index: BlockPaletteIndex) {
        self.volume = RunLengthBitVec::new_sized(LENGTH_CU_BITS, self.volume.value_bits(), 1);
        self.volume.set_join(0, LENGTH_CU as u64, palette_index.0 as u64);
        self.volume_sums = BitVec::new_sized(LENGTH_CU_BITS, 1);
        self.volume_sums.set(0, LENGTH_CU as u64);
    }

    /// Flattens an area down to a 1D length so that we may take advantage of the fact our data is run length encoded.
    pub fn flatten_area(from: ContainedBlockPosition, to: &mut ContainedBlockPosition) -> u32 {
        // Safe as we only ever set vector components to 0.
        let to = unsafe { to.get_mut() };

        let x_len = to.x - from.x + 1;
        if x_len != LENGTH as u32 {
            return x_len;
        }
        
        to.z = 0;
        let z_len = to.z - from.z + 1;
        if z_len != LENGTH as u32 {
            return x_len + z_len * LENGTH as u32;
        }

        to.y = 0;
        x_len + z_len * LENGTH as u32 + (to.y - from.y + 1) * LENGTH_SQ as u32
    }
}

/// Mutable access into a [`ChunkContents`].
pub struct ChunkContentsAccessMut<'a, T> {
    pub palette: &'a mut Vec<T>,
    pub volume: &'a mut RunLengthBitVec,
    pub volume_sums: &'a mut BitVec,
}
/// Index of a block within [`ChunkContents::palette`].
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Debug, Deref, DerefMut)]
pub struct BlockPaletteIndex(pub usize);

impl From<usize> for BlockPaletteIndex {
    fn from(value: usize) -> Self {
        Self(value)
    }
}

impl From<BlockPaletteIndex> for usize {
    fn from(value: BlockPaletteIndex) -> Self {
        value.0
    }
}

/// Strip of [`BlockPaletteIndex`]'s directly next to eachother.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct BlockPaletteIndexStrip {
    /// The palette index this strip is comprised of.
    pub palette_index: BlockPaletteIndex,
    /// The index at which this strip starts.
    pub strip_index: u64,
    /// The length of this strip.
    pub strip_length: u64,
}