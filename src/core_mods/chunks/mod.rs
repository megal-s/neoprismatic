use std::{fmt, iter::Map, mem, num::NonZeroU8, ops::{Deref, DerefMut}, vec};

use bevy_app::App as BevyApp;
use bevy_ecs::{component::Component, schedule::{IntoScheduleConfigs, SystemCondition, common_conditions::{not, resource_exists}}, world::World};
use glam::{IVec3, UVec3};
use hashbrown::{HashMap, HashSet};
use neoprismatic_proc_macro::{Deref, DerefMut};

use crate::{backend::{ecs::{entity::SyncEntityCounterpartsSystem, extract::Extract, render::{InitializeAssets, MainSurfaceConfiguration, ReloadAssets, Render, RenderAppLabel, RenderSystems}}, identifier::IdStr, modloader::{LoadingMod, ModLoaderContext, SemVer, ecs::ModLoadingCompleted, entry::HardcodedModEntry}, transform::ComputeAffineTransformOnChange}, bitvec::{BitVec, RunLengthBitVec, RunLengthBitVecSplitIntoIter}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_CHUNKS, SOURCE, camera::{CORE_CAMERA_DETAILS, Camera, MainCamera, UpdateAspectRatioOnSurfaceChange}, chunks::{block::{BlockBase, BlockBaseEntity, BlockEntry, BlockModelTarget, render::{BlockModelLookup, BlockQuadBindGroup, BlockRenderData, BlockTextureBindGroup, BlockTextureLookup, ReloadBlockAssets, SharedBlockModelLookup, SharedBlockQuadStore, read_block_models, read_mod_block_textures}}, level::{LevelEntityLookup, LevelId, LevelOwned, render::recreate_level_depth_textures, replicate_level_ids, replicate_level_owned}, position::{BlockPosition, ChunkBlockIndex, ChunkPosition, ContainedBlockPosition}, render::{ChunkBindGroupLayouts, ChunkIndexBuffer, ChunkRenderPipelines, build::{ChunkMesh, ChunkMeshBuilder, ChunkMeshingContext, replicate_chunk_meshing_components}, debug::{ChunkGridDisplay, ChunkGridDisplayEnabled, draw_chunk_grid_display, update_chunk_grid_display_positions}, draw_chunk_meshes, extract_finished_chunk_meshes, update_chunk_bind_groups}}, debug::{DebugMovementController, DebugRotationController}}, num_traits::One};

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
    // bevy_app.sub_app_mut(RenderAppLabel).init_resource::<ChunkGridDisplayEnabled>();
    bevy_app.add_systems(ModLoadingCompleted, |world: &mut World| {
        let level_id = LevelId::new();

        world
            .spawn((
                LevelOwned::from(level_id),
                DebugMovementController {
                    speed: 50.,
                },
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
        
        let generic_base_entity = world.spawn((
            BlockBase,
            BlockModelTarget(BlockModelLookup::GENERIC_PATH.into()),
        )).id();
        let air_base_entity = world.spawn((
            BlockBase,
        )).id();

        let mut chunk_grid = ChunkGrid::default();
        
        const SIZE: i32 = 4;
        for x in -SIZE..SIZE {
            for y in -(SIZE * 2)..=0 {
                for z in -SIZE..SIZE {
                    let entry = match x == -SIZE || x == SIZE - 1 || y == -SIZE * 2 || y == 0 || z == -SIZE || z == SIZE - 1 {
                        true => BlockEntry::new_with_base(BlockBaseEntity(air_base_entity)),
                        false => BlockEntry::new_with_base(BlockBaseEntity(generic_base_entity)),
                    };

                    chunk_grid.insert_chunk(IVec3::new(x, y, z).into(), Chunk::filled(entry));
                }
            }
        }

        let mut builder = ChunkMeshBuilder::default();
        {
            let model_lookup = world.resource::<SharedBlockModelLookup>().clone();
            let quad_store = world.resource::<SharedBlockQuadStore>().clone();
            
            let mut query = world.query::<&BlockModelTarget>();
            let chunk_render_data = chunk_grid.chunks.iter().map(|(pos, chunk)| {
                (
                    pos,
                    chunk.get_contents().mapped(|entry| {
                        BlockRenderData {
                            block_model_index: query.get(world, entry.base_entity.0).ok().and_then(|t| model_lookup.alias.get(&t.0)).map(|i| *i as u32),
                        }
                    }),
                )
            }).collect::<HashMap<_, _>>();
    
            for position in chunk_grid.chunks.keys() {
                let mut chunks = [const { None }; _];
                for x in 0..3 {
                    for y in 0..3 {
                        for z in 0..3 {
                            chunks[x + y * 3 + z * 9] = chunk_render_data.get(&(*position + IVec3::new(x as i32 - 1, y as i32 - 1, z as i32 - 1))).cloned();
                        }
                    }
                }
    
                let ml = model_lookup.clone();
                let qs = quad_store.clone();
                builder.insert(*position, async move { ChunkMesh::build(ChunkMeshingContext {
                    chunks,
                    model_lookup: ml,
                    quad_store: qs,
                }) });
            }
        }

        world
            .spawn((
                level_id,
                chunk_grid,
                builder,
            ));
    });
    Ok(())
}

/// Grid of [`Chunk`]s. 
/// 
/// Its recommended you pair this with [`ChunkMeshBuilder`] to actually create chunk meshes.
/// 
/// Should be placed on an entity with a [`LevelId`] component.
#[derive(Component, Default, Debug)]
pub struct ChunkGrid {
    chunks: HashMap<ChunkPosition, Chunk>,
    mutated_chunks: HashSet<ChunkPosition>,
}

impl ChunkGrid {
    /// Inserts a [`Chunk`] at the given position and returns the previous chunk at this position.
    pub fn insert_chunk(&mut self, position: ChunkPosition, chunk: Chunk) -> Option<Chunk> {
        self.mutated_chunks.insert(position);
        self.chunks.insert(position, chunk)
    }

    /// Removes the [`Chunk`] at the given position and returns it.
    pub fn remove_chunk(&mut self, position: &ChunkPosition) -> Option<Chunk> {
        if let Some(removed_chunk) = self.chunks.remove(position) {
            self.mutated_chunks.insert(*position);
            return Some(removed_chunk);
        }
        None
    }

    /// Returns the [`Chunk`] at the given position.
    pub fn get_chunk(&self, position: &ChunkPosition) -> Option<&Chunk> {
        self.chunks.get(position)
    }

    /// Returns mutable access to the [`Chunk`] at the given position.
    pub fn get_chunk_mut(&mut self, position: ChunkPosition) -> Option<ChunkMut<'_>> {
        Some(ChunkMut { 
            mutated_chunks: &mut self.mutated_chunks, 
            position, 
            chunk: self.chunks.get_mut(&position)?, 
        })
    }

    // TODO: 
    /// Returns the block entry at the given position.
    pub fn get_block(&self, block_position: BlockPosition) -> Result<&BlockEntry, ChunkAccessError> {
        let chunk_position: ChunkPosition = block_position.into();
        let Some(chunk) = self.chunks.get(&chunk_position) else {
            return Err(ChunkAccessError::NotLoaded(chunk_position));
        };
        let palette_index = chunk.get_block(block_position.into());
        match chunk.get_palette_entry(palette_index) {
            Some(entry) => Ok(entry),
            None => Err(ChunkAccessError::MissingPaletteEntry(block_position, palette_index)),
        }
    }

    /// Sets the block at the given position.
    pub fn set_block(&mut self, block_position: BlockPosition, entry: BlockEntry) -> Result<(), ChunkModificationError> {
        let chunk_position: ChunkPosition = block_position.into();
        let Some(chunk) = self.chunks.get_mut(&chunk_position) else {
            return Err(ChunkModificationError::NotLoaded(chunk_position));
        };
        self.mutated_chunks.insert(chunk_position);

        let palette_index = match chunk.get_or_push_palette_entry(entry) {
            Ok((_, index)) => index,
            Err(index) => index,
        };
        chunk.grow_max_palette_size_to_fit();
        chunk.set_block(block_position.into(), palette_index);

        Ok(())
    }
}

/// Mutable access to a [`Chunk`].
/// 
/// This will mark the held chunk as changed if mutably dereferenced.
#[derive(Debug)]
pub struct ChunkMut<'a> {
    mutated_chunks: &'a mut HashSet<ChunkPosition>,
    position: ChunkPosition,

    chunk: &'a mut Chunk,
}

#[derive(thiserror::Error, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChunkModificationError {
    #[error("chunk at {0} not loaded")]
    NotLoaded(ChunkPosition),
}

#[derive(thiserror::Error, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChunkAccessError {
    #[error("chunk at {0} not loaded")]
    NotLoaded(ChunkPosition),
    #[error("chunk at {chunk_pos} returned missing palette index {1} for block {0}", chunk_pos = ChunkPosition::from(*.0))]
    MissingPaletteEntry(BlockPosition, BlockPaletteIndex),
}

impl<'a> ChunkMut<'a> {
    /// Returns the held [`Chunk`] reference.
    /// 
    /// Will mark chunk as mutated.
    pub fn into_inner(self) -> &'a mut Chunk {
        self.mutated_chunks.insert(self.position);
        self.chunk
    }
}

impl<'a> Deref for ChunkMut<'a> {
    type Target = Chunk;

    fn deref(&self) -> &Self::Target {
        self.chunk
    }
}

impl<'a> DerefMut for ChunkMut<'a> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.mutated_chunks.insert(self.position);
        self.chunk
    }
}

/// 3D volume of blocks that manages block states.
#[derive(Debug)]
pub struct Chunk {
    /// Contents of this chunk.
    contents: ChunkContents<BlockEntry>,
}

impl Chunk {
    pub fn filled(block: BlockEntry) -> Self {
        // Safe as we're filling the chunk entirely with this block and chunks always have LENGTH_CU blocks.
        unsafe { block.add_state_ref(LENGTH_CU as u64) };

        let contents = ChunkContents::filled(block);
        Self {
            contents,
        }
    }
    
    /// Returns a reference the contents of this chunk.
    pub fn get_contents(&self) -> &ChunkContents<BlockEntry> {
        &self.contents
    }

    /// Returns a mutable reference to the contents of this chunk.
    /// 
    /// # Safety
    /// 
    /// If setting/replacing any blocks with block states you must update their reference counts.
    pub unsafe fn get_contents_mut(&mut self) -> &mut ChunkContents<BlockEntry> {
        &mut self.contents
    }

    /// Returns the palette entry associated with the given block palette index, if any.
    pub fn get_palette_entry(&self, index: BlockPaletteIndex) -> Option<&BlockEntry> {
        self.contents.get_palette_entry(index)
    }

    /// Returns mutable access to the palette entry associated with the given block palette index, if any.
    pub fn get_palette_entry_mut(&mut self, index: BlockPaletteIndex) -> Option<&mut BlockEntry> {
        self.contents.get_palette_entry_mut(index)
    }

    /// Pushes a new entry into the palette and returns it's index.
    /// 
    /// If the returned index is greater than [`Chunk::get_max_palette_size`] you must call either 
    /// [`Chunk::grow_max_palette_size_to_fit`] or [`Chunk::grow_max_palette_size`] with a value greater than the returned index.
    pub fn push_palette_entry(&mut self, block: BlockEntry) -> BlockPaletteIndex {
        self.contents.push_palette_entry(block)
    }

    // TODO: currently always inserts a new entry, either change to check if entries match, or remove and just use push_palette_entry
    /// Gets the position of the given block in the palette or inserts a new entry.
    /// 
    /// Returns `Ok` with the index and given entry if a matching existing entry was found and `Err` with the inserted index otherwise.
    /// 
    /// If the returned index is greater than [`Chunk::get_max_palette_size`] you must call either 
    /// [`Chunk::grow_max_palette_size_to_fit`] or [`Chunk::grow_max_palette_size`] with a value greater than the returned index.
    pub fn get_or_push_palette_entry(&mut self, block: BlockEntry) -> Result<(BlockEntry, BlockPaletteIndex), BlockPaletteIndex> {
        Err(self.push_palette_entry(block))
    }

    /// Maximum number of palette entries this can currently support.
    pub fn get_max_palette_size(&self) -> usize {
        self.contents.get_max_palette_size()
    }

    /// Will grow the number of bits used for palette entries to support at least the given number.
    pub fn grow_max_palette_size(&mut self, size: usize) {
        self.contents.grow_max_palette_size(size);
    }

    /// Will grow the number of bits used for palette entries to support at least the current number of palette entries held.
    pub fn grow_max_palette_size_to_fit(&mut self) {
        self.contents.grow_max_palette_size_to_fit();
    }

    /// Returns the [palette index](BlockPaletteIndex) of the block at `position`.
    pub fn get_block(&self, position: ContainedBlockPosition) -> BlockPaletteIndex {
        self.get_block_at(position.into())
    }

    /// Returns the [palette index](BlockPaletteIndex) of the block at `block index`.
    pub fn get_block_at(&self, block_index: ChunkBlockIndex) -> BlockPaletteIndex {
        self.contents.get_block_at(block_index)
    }

    /// Returns the [palette index strips](BlockPaletteIndexStrip) of the blocks between `from` and `to` (inclusive).
    pub fn get_blocks(&self, from: ContainedBlockPosition, to: ContainedBlockPosition) -> Vec<BlockPaletteIndexStrip> {
        self.contents.get_blocks(from, to)
    }

    /// Returns the [palette index strips](BlockPaletteIndexStrip) of all blocks.
    #[doc(alias = "get_all_blocks")]
    pub fn get_blocks_all(&self) -> Vec<BlockPaletteIndexStrip> {
        self.contents.get_blocks_all()
    }

    /// Sets the block at `position` to the given palette index.
    /// 
    /// Will fail if `palette_index` does not point to an entry within this chunk's block palette.
    pub fn set_block(&mut self, position: ContainedBlockPosition, palette_index: BlockPaletteIndex) {
        self.set_block_at(position.into(), palette_index);
    }

    /// Sets the block at `block_index` to the given palette index.
    /// 
    /// Will fail if `palette_index` does not point to an entry within this chunk's block palette.
    pub fn set_block_at(&mut self, block_index: ChunkBlockIndex, palette_index: BlockPaletteIndex) {
        let Some(set_entry) = self.contents.get_palette_entry(palette_index) else {
            return;
        };
        // Safe as we're adding exactly one of this entry to this chunk.
        unsafe { set_entry.add_state_ref(1) };

        let replaced_index = self.contents.set_block_at(block_index, palette_index);
        if let Some(replaced_entry) = self.contents.get_palette_entry(replaced_index) {
            // Safe as we've removed exactly one of this entry from this chunk.
            unsafe { replaced_entry.sub_state_ref(1) };
        }
    }

    /// Sets the blocks between `from` and `to` (inclusive) to the given palette index.
    /// 
    /// Will fail if `palette_index` does not point to an entry within this chunk's block palette.
    #[doc(alias = "fill_blocks")]
    pub fn set_blocks(&mut self, from: ContainedBlockPosition, to: ContainedBlockPosition, palette_index: BlockPaletteIndex) {
        let Some(set_entry) = self.contents.get_palette_entry(palette_index) else {
            return;
        };
        // Safe as we're adding this this amount of blocks to the chunk.
        unsafe { set_entry.add_state_ref((to.get() - from.get() + 1).element_product() as u64) };
        self.contents.set_blocks(from, to, palette_index)
            .filter_map(|strip| Some((strip.strip_length, self.contents.get_palette_entry(strip.palette_index)?)))
            .for_each(|(count, entry)| {
                // Safe as we've just removed `count` instances of this entry from the chunk.
                unsafe { entry.sub_state_ref(count) };
            });
    }

    /// Sets all blocks to the given palette index.
    /// 
    /// Will fail if `palette_index` does not point to an entry within this chunk's block palette.
    #[doc(alias = "set_all_blocks", alias = "fill_blocks_all", alias = "fill_all_blocks")]
    pub fn set_blocks_all(&mut self, palette_index: BlockPaletteIndex) {
        let Some(set_entry) = self.contents.get_palette_entry(palette_index) else {
            return;
        };
        // Safe as we're setting all blocks in the chunk.
        unsafe { set_entry.add_state_ref(LENGTH_CU as u64) };
        self.contents.set_blocks_all(palette_index)
            .filter_map(|strip| Some((strip.strip_length, self.contents.get_palette_entry(strip.palette_index)?)))
            .for_each(|(count, entry)| {
                // Safe as we've just removed `count` instances of this entry from the chunk.
                unsafe { entry.sub_state_ref(count) };
            });
    }
}

impl Drop for Chunk {
    fn drop(&mut self) {
        // We need to sub the number of uses of each block from their state's reference count.
        let mut palette_entry_counts = vec![0; self.contents.palette.len()];
        self.contents.volume.iter_split().for_each(|(run_length, palette_index)| {
            if palette_index as usize >= palette_entry_counts.len() {
                return;
            }
            palette_entry_counts[palette_index as usize] += run_length;
        });
        palette_entry_counts.into_iter().enumerate().for_each(|(palette_index, count)| {
            let palette_entry = &self.contents.palette[palette_index];
            // Safe as we're removing the exact number of entries that were in this chunk.
            unsafe { palette_entry.sub_state_ref(count) };
        });
    }
}

/// Defines the contents of a chunk.
/// 
/// If using specifically <code>ChunkContents<[BlockEntry]></code>, consider instead using [`Chunk`] as it will update block state reference counts.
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

    /// Returns a [`ChunkContents`] with the same [`volume`](Self::volume) and [`volume_sums`](Self::volume_sums) but with a mapped [`palette`](Self::palette).
    pub fn mapped<U, F: FnMut(&T) -> U>(&self, f: F) -> ChunkContents<U> {
        ChunkContents { 
            palette: self.palette.iter().map(f).collect(), 
            volume: self.volume.clone(), 
            volume_sums: self.volume_sums.clone(), 
        }
    }

    /// Returns a reference to the palette.
    pub fn get_palette(&self) -> &Vec<T> {
        &self.palette
    }
    
    /// Returns a reference to the held block volume.
    pub fn get_volume(&self) -> &RunLengthBitVec {
        &self.volume
    }

    /// Returns a reference to the held block volume's summed run lengths.
    pub fn get_volume_sums(&self) -> &BitVec {
        &self.volume_sums
    }

    /// Returns a mutable reference to the palette.
    pub fn get_palette_mut(&mut self) -> &mut Vec<T> {
        &mut self.palette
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

    /// Returns mutable access to the palette entry associated with the given block palette index, if any.
    pub fn get_palette_entry_mut(&mut self, index: BlockPaletteIndex) -> Option<&mut T> {
        self.palette.get_mut(index.0)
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
                let chunk_block_index = ChunkBlockIndex::from(UVec3::new(from.x, y, z));
                let (regular_index, remaining_run) = self.volume.get_remaining_with_index_logical(&self.volume_sums, chunk_block_index.get());
                
                // Get first strip.
                let strip_length = remaining_run.min(len as u64);
                strips.push(BlockPaletteIndexStrip { 
                    palette_index: (self.volume.get_value(regular_index) as usize).into(), 
                    strip_length, 
                    strip_index: Some(chunk_block_index),
                });

                // If we have any length remaining get adjacent strips.
                let mut remaining_len = len as u64 - strip_length;
                let mut regular_index = regular_index;
                let mut strip_index = chunk_block_index.get() + remaining_run;
                while remaining_len > 0 {
                    regular_index += 1;

                    let (run_length, palette_index) = self.volume.get_split(regular_index);
                    let strip_length = run_length.min(remaining_len);
                    strips.push(BlockPaletteIndexStrip {
                        palette_index: (palette_index as usize).into(),
                        strip_length,
                        // Safe as long as self::volume has a total length of LENGTH_CU, which it always should.
                        strip_index: Some(unsafe { ChunkBlockIndex::new(strip_index) }),
                    });

                    remaining_len -= strip_length;
                    strip_index += run_length;
                }
            }
        }
        strips
    }

    // TODO: consider replacing output with BlockPaletteIndexStripIter
    /// Returns the [palette index strips](BlockPaletteIndexStrip) of all blocks.
    #[doc(alias = "get_all_blocks")]
    pub fn get_blocks_all(&self) -> Vec<BlockPaletteIndexStrip> {
        let mut strips = Vec::with_capacity(self.volume.count());
        let mut sum = 0;
        for i in 0..self.volume.count() {
            let (run_length, palette_index) = self.volume.get_split(i);
            strips.push(BlockPaletteIndexStrip {
                palette_index: (palette_index as usize).into(),
                strip_length: run_length,
                // Safe as long as self::volume has a total length of LENGTH_CU, which it always should.
                strip_index: Some(unsafe { ChunkBlockIndex::new(sum) }),
            });
            sum += run_length;
        }
        strips
    }

    /// Pushes a new entry into the palette and returns it's index.
    /// 
    /// If the returned index is greater than [`ChunkContents::get_max_palette_size`] you must call either 
    /// [`ChunkContents::grow_max_palette_size_to_fit`] or [`ChunkContents::grow_max_palette_size`] with a value greater than the returned index.
    pub fn push_palette_entry(&mut self, value: T) -> BlockPaletteIndex {
        self.palette.push(value);
        BlockPaletteIndex(self.palette.len() - 1)
    }

    /// Gets the position of the given block in the palette or inserts a new entry.
    /// 
    /// Returns `Ok` with the index and given entry if a matching existing entry was found and `Err` with the inserted index otherwise.
    /// 
    /// If the returned index is greater than [`ChunkContents::get_max_palette_size`] you must call either 
    /// [`ChunkContents::grow_max_palette_size_to_fit`] or [`ChunkContents::grow_max_palette_size`] with a value greater than the returned index.
    pub fn get_or_push_palette_entry(&mut self, value: T) -> Result<(T, BlockPaletteIndex), BlockPaletteIndex> 
    where T: PartialEq, {
        if let Some(index) = self.palette.iter().position(|other| *other == value) {
            return Ok((value, BlockPaletteIndex(index)));
        }
        self.palette.push(value);
        Err(BlockPaletteIndex(self.palette.len() - 1))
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

    /// Maximum number of palette entries this can currently support.
    pub fn get_max_palette_size(&self) -> usize {
        1 << self.volume.entry_bits()
    }

    /// Will grow the number of bits used for palette entries to support at least the given number.
    pub fn grow_max_palette_size(&mut self, size: usize) {
        if size > 0
        && let Some(bits) = NonZeroU8::new((size - 1).bit_width() as u8) 
        && bits.get() > self.volume.entry_bits() {
            self.volume.resize_value_bits(bits);
        }
    }

    /// Will grow the number of bits used for palette entries to support at least the current number of palette entries held.
    pub fn grow_max_palette_size_to_fit(&mut self) {
        self.grow_max_palette_size(self.palette.len());
    }

    /// Sets the block at `position` to the given palette index.
    /// 
    /// Returns the block previously at `position`.
    pub fn set_block(&mut self, position: ContainedBlockPosition, palette_index: BlockPaletteIndex) -> BlockPaletteIndex {
        self.set_block_at(ChunkBlockIndex::from(position), palette_index)
    }

    /// Sets the block at `block_index` to the given palette index.
    /// 
    /// Returns the block previously at `position`.
    pub fn set_block_at(&mut self, block_index: ChunkBlockIndex, palette_index: BlockPaletteIndex) -> BlockPaletteIndex {
        let replaced = self.volume.replace_join_logical(&mut self.volume_sums, block_index.get(), 1, palette_index.0 as u64);
        debug_assert!(replaced.len() == 1);
        BlockPaletteIndex(replaced[0].1 as usize)
    }

    /// Sets the blocks between `from` and `to` (inclusive) to the given palette index.
    /// 
    /// Returns all blocks previously within the given range.
    #[doc(alias = "fill_blocks")]
    pub fn set_blocks(&mut self, from: ContainedBlockPosition, mut to: ContainedBlockPosition, palette_index: BlockPaletteIndex) -> BlockPaletteIndexStripIter {
        let len = Self::flatten_area(from, &mut to);
        if len == LENGTH_CU as u32 {
            // We're replacing the entire chunk, we should instead be calling `fill_blocks_all`.
            return self.set_blocks_all(palette_index);
        }

        let mut previous_entries = Vec::new();
        for y in from.y..=to.y {
            for z in from.z..=to.z {
                let chunk_block_index = ChunkBlockIndex::from(UVec3::new(from.x, y, z)).get();
                previous_entries.extend(self.volume.replace_join_logical(&mut self.volume_sums, chunk_block_index, len as u64, palette_index.0 as u64));
            }
        }
        BlockPaletteIndexStripIter::Partial(previous_entries.into_iter().map(|(run, index)| {
            BlockPaletteIndexStrip {
                palette_index: BlockPaletteIndex(index as usize),
                strip_length: run,
                strip_index: None,
            }
        }))
    }

    /// Sets all blocks to the given palette index.
    /// 
    /// Returns all blocks previously in the chunk.
    #[doc(alias = "set_all_blocks", alias = "fill_blocks_all", alias = "fill_all_blocks")]
    pub fn set_blocks_all(&mut self, palette_index: BlockPaletteIndex) -> BlockPaletteIndexStripIter {
        let volume_value_bits = self.volume.value_bits();
        let old_volume = mem::replace(&mut self.volume, RunLengthBitVec::new_sized(LENGTH_CU_BITS, volume_value_bits, 1));
        self.volume.set_join(0, LENGTH_CU as u64, palette_index.0 as u64);
        self.volume_sums = BitVec::new_sized(LENGTH_CU_BITS, 1);
        self.volume_sums.set(0, LENGTH_CU as u64);
        BlockPaletteIndexStripIter::Full(old_volume.into_iter_split().map(|(run, index)| {
            BlockPaletteIndexStrip {
                palette_index: BlockPaletteIndex(index as usize),
                strip_length: run,
                strip_index: None,
            }
        }))
    }

    /// Flattens an area down to a 1D length so that we may take advantage of the fact our data is run length encoded.
    pub fn flatten_area(from: ContainedBlockPosition, to: &mut ContainedBlockPosition) -> u32 {
        // Safe as we're setting values directly from another ContainedBlockPosition.
        let to = unsafe { to.get_mut() };

        let x_len = to.x - from.x + 1;
        if x_len != LENGTH as u32 {
            return x_len;
        }
        
        let z_len = to.z - from.z;
        to.z = from.z;
        if z_len != LENGTH as u32 - 1 {
            return x_len + z_len * LENGTH as u32;
        }
        
        let len = x_len + z_len * LENGTH as u32 + (to.y - from.y) * LENGTH_SQ as u32;
        to.y = from.y;
        len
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

impl fmt::Display for BlockPaletteIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Strip of [`BlockPaletteIndex`]'s directly next to eachother.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct BlockPaletteIndexStrip {
    /// The palette index this strip is comprised of.
    pub palette_index: BlockPaletteIndex,
    /// The length of this strip.
    pub strip_length: u64,
    /// The index at which this strip starts.
    pub strip_index: Option<ChunkBlockIndex>,
}

type SplitToStrip = fn((u64, u64)) -> BlockPaletteIndexStrip;

/// Iterator over a set of [`BlockPaletteIndexStrip`]s.
#[derive(Clone, Debug)]
pub enum BlockPaletteIndexStripIter {
    Full(Map<RunLengthBitVecSplitIntoIter, SplitToStrip>),
    Partial(Map<vec::IntoIter<(u64, u64)>, SplitToStrip>),
}

impl Iterator for BlockPaletteIndexStripIter {
    type Item = BlockPaletteIndexStrip;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            BlockPaletteIndexStripIter::Full(map) => map.next(),
            BlockPaletteIndexStripIter::Partial(map) => map.next(),
        }
    }
}