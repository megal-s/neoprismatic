use std::vec::IntoIter;

use async_channel::{Receiver, Sender};
use bevy_ecs::{component::Component, query::{Added, With}, system::{Commands, Res}};
use bevy_tasks::{AsyncComputeTaskPool, Task};
use bitflags::bitflags_match;
use glam::{U8Vec2, U8Vec3, USizeVec3, UVec3};
use hashbrown::{HashMap, HashSet, hash_map::Entry, hash_set::Drain};

use crate::{axis::{IAxis, IAxisFlags, UAxis, UAxisFlags}, backend::ecs::{entity::{RenderWorldCounterpart, RenderWorldReplicated}, render::MainDevice}, core_mods::{block::render::{BlockModelLayer, BlockModelLayerFlags, BlockModelLookup, BlockModelPartTextureDetails, BlockRenderData, SharedBlockModelLookup, SharedBlockQuadStore}, chunk::{ChunkContents, LENGTH, LENGTH_SQ, PADDED_LENGTH, position::{ChunkBlockIndex, ChunkPosition, ContainedBlockPosition}, render::{ChunkBindGroupLayouts, ChunkDrawData, GpuChunkQuad, LastFrameChunkMeshes}}}, replicate_components};

#[derive(Component, Debug)]
#[require(RenderWorldReplicated)]
pub struct ChunkMeshBuilder {
    removed: HashSet<ChunkPosition>,
    tasks: HashMap<ChunkPosition, Task<ChunkMesh>>,
    sender: Sender<ChunkPosition>,
    receiver: Receiver<ChunkPosition>,
}

impl ChunkMeshBuilder {
    /// Inserts a new chunk mesh task.
    pub fn insert(&mut self, position: ChunkPosition, future: impl Future<Output = ChunkMesh> + Send + 'static) {
        let sender = self.sender.clone();
        self.tasks.insert(position, AsyncComputeTaskPool::get().spawn(async move {
            let mesh = future.await;
            let _ = sender.send(position).await;
            mesh
        }));
        self.removed.remove(&position);
    }

    /// Marks a mesh as removed, cancelling the meshing task associated with it if one exists.
    pub fn remove(&mut self, position: ChunkPosition) {
        self.removed.insert(position);
        self.tasks.remove(&position);
    }

    /// Reads all removed chunk meshes.
    pub fn read_removed(&mut self) -> Drain<'_, ChunkPosition> {
        self.removed.drain()
    }

    /// Reads all finished chunk meshes.
    pub fn read_finished(&mut self) -> IntoIter<(ChunkPosition, ChunkMesh)> {
        let mut finished = Vec::new();
        while let Ok(position) = self.receiver.try_recv() {
            if let Entry::Occupied(entry) = self.tasks.entry(position) 
            && entry.get().is_finished() {
                finished.push((position, futures_lite::future::block_on(entry.remove())));
            }
        }
        finished.into_iter()
    }
}

impl Default for ChunkMeshBuilder {
    fn default() -> Self {
        let (sender, receiver) = async_channel::unbounded();
        Self { 
            removed: Default::default(),
            tasks: Default::default(), 
            sender, 
            receiver, 
        }
    }
}

replicate_components! {
    /// Creates chunk meshing components to the render world when a [`ChunkMeshBuilder`] is added. 
    pub fn replicate_chunk_meshing_components(
        main_world_query: Query<data: (), super_filter: With<ChunkMeshBuilder>, filter: Added<ChunkMeshBuilder>>,
        main_world_removed_components: RemovedComponents<ChunkMeshBuilder>,
        extra_render_world_params: (Res<ChunkBindGroupLayouts>, Res<MainDevice>),
        insert: |render_world_commands: &mut Commands, _, render_world_counterpart: RenderWorldCounterpart, _, (chunk_bind_group_layouts, main_device): &mut (Res<ChunkBindGroupLayouts>, Res<MainDevice>)| {
            if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(*render_world_counterpart.get()) {
                render_world_entity_commands
                    .insert_if_new(LastFrameChunkMeshes::default())
                    // TODO: this allocates a bunch of stuff on the gpu even if we dont actually insert it, see if we can do better.
                    .insert_if_new(ChunkDrawData::new(chunk_bind_group_layouts, main_device));
            }
        },
        remove: |render_world_commands: &mut Commands, _, render_world_counterpart: RenderWorldCounterpart, _| {
            if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(*render_world_counterpart.get()) {
                render_world_entity_commands
                    .remove::<LastFrameChunkMeshes>()
                    .remove::<ChunkDrawData>();
            }
        },
    )
}

pub struct ChunkMeshingContext {
    pub chunks: [Option<ChunkContents<BlockRenderData>>; 3*3*3],
    pub model_lookup: SharedBlockModelLookup,
    pub quad_store: SharedBlockQuadStore,
}

impl ChunkMeshingContext {
    /// Returns the [`BlockRenderData`] at the given indexes. 
    pub fn get_block_data(&self, chunk_index: usize, block_index: ChunkBlockIndex) -> Option<&BlockRenderData> {
        let contents = self.chunks.get(chunk_index)?.as_ref()?;
        contents.get_palette_entry(contents.get_block_at(block_index))
    }
}

#[derive(Clone, Default, Debug)]
pub struct ChunkMesh {
    pub quads: Vec<(BlockModelLayer, GpuChunkQuad)>,
    pub layer_end_indices: [usize; 5],
    pub layers: BlockModelLayerFlags,
}

impl ChunkMesh {
    pub fn build(context: ChunkMeshingContext) -> Self {
        let Some(primary_contents) = &context.chunks[13] else {
            eprintln!("[ChunkMesh] Tried to build mesh with missing target chunk");
            return Self::default();
        };

        let render_masks = Self::build_render_masks(&context);
        
        let mut quads = Vec::new();
        let mut horizontal_merged = [0; LENGTH_SQ];
        let mut vertical_merged = [0; LENGTH];

        for face in 0..2 {
            Self::mesh_y(
                &context,
                primary_contents, 
                face, 
                &mut horizontal_merged, 
                &mut vertical_merged, 
                &render_masks, 
                &mut quads,
            );
        }

        for face in 2..4 {
            Self::mesh_xz::<true>(
                &context,
                primary_contents, 
                face, 
                &mut horizontal_merged, 
                &render_masks, 
                &mut quads,
            );
        }

        for face in 4..6 {
            Self::mesh_xz::<false>(
                &context,
                primary_contents, 
                face, 
                &mut horizontal_merged, 
                &render_masks,
                &mut quads,
            );
        }

        // TODO: mesh unaligned faces

        // Quads must be sorted by layer for rendering.
        quads.sort_unstable_by_key(|(layer, _)| *layer);
        let mut layer_end_indices = [0; _];
        let mut last = 0;
        for (i, end_index) in layer_end_indices.iter_mut().enumerate() {
            last += quads[last..].partition_point(|(layer, _)| *layer < BlockModelLayer::try_from(i + 1).unwrap());
            *end_index = last;
        }

        let mut layers = BlockModelLayerFlags::empty();
        let mut last = 0;
        for (i, layer_end_index) in layer_end_indices.iter().enumerate() {
            if *layer_end_index <= last {
                continue;
            }
            last = *layer_end_index;
            layers |= BlockModelLayer::try_from(i).unwrap().into();
        }

        Self {
            quads,
            layer_end_indices,
            layers,
        }
    }

    pub fn mesh_y(
        context: &ChunkMeshingContext,
        contents: &ChunkContents<BlockRenderData>,
        
        face_index: usize,
        horizontal_merged: &mut [u32; LENGTH_SQ],
        vertical_merged: &mut [u32; LENGTH],
        render_masks: &[u32; LENGTH_SQ * 7],
        quads: &mut Vec<(BlockModelLayer, GpuChunkQuad)>,
    ) {
        // Offset needed to target this specific face's mask.
        let face_offset = face_index * LENGTH_SQ;
        for z in 0..LENGTH {
            let mask_curr_z = face_offset + z * LENGTH;
            let mask_next_z = face_offset + (z + 1) * LENGTH;
            for x in 0..LENGTH {
                let mut mask_curr_column = render_masks[x + mask_curr_z];
                if mask_curr_column == 0 {
                    // No faces, skip.
                    continue;
                }

                let mask_next_x_column = if x + 1 < LENGTH { render_masks[x + 1 + mask_curr_z] } else { 0 };
                let mask_next_z_column = if z + 1 < LENGTH { render_masks[x + mask_next_z] } else { 0 };

                let x_as_z = x * LENGTH;
                while mask_curr_column != 0 {
                    let y = mask_curr_column.trailing_zeros();
                    // Clear bit at y
                    mask_curr_column &= !(1 << y);

                    // Seperate index here so we can spit it out in an error if needed.
                    let block_index = ChunkBlockIndex::from(UVec3::new(x as u32, y, z as u32));
                    // Get model index 
                    let model_index = match contents.get_palette_entry(contents.get_block_at(block_index)) {
                        Some(BlockRenderData { block_model_index: Some(index), .. }) => *index,
                        // Guard against incorrect face masks.
                        Some(BlockRenderData { block_model_index: None, .. }) => {
                            eprintln!("Missing model index for meshed face ({face_index}) at chunk contents index {block_index:?}, skipping");
                            continue;
                        },
                        // Guard against incorrect palette.
                        None => {
                            eprintln!("Missing meshing data for meshed face ({face_index}) at chunk contents index {block_index:?}, skipping");
                            continue;
                        },
                    };
                    
                    let vertical_ref = &mut vertical_merged[y as usize];

                    let horizontal_next_index = y as usize + x_as_z + LENGTH;
                    let horizontal_next = if horizontal_next_index < LENGTH_SQ { horizontal_merged[horizontal_next_index] } else { 0 };
                    let horizontal_curr_ref = &mut horizontal_merged[y as usize + x_as_z];

                    if *vertical_ref == 0
                    && mask_next_z_column >> y & 1 == 1
                    && Some(model_index) == contents.get_palette_entry(contents.get_block_at(ChunkBlockIndex::from(UVec3::new(x as u32, y, (z + 1) as u32)))).and_then(|b| b.block_model_index) {
                        *horizontal_curr_ref += 1;
                        continue;
                    }

                    if mask_next_x_column >> y & 1 == 1
                    && *horizontal_curr_ref == horizontal_next
                    && Some(model_index) == contents.get_palette_entry(contents.get_block_at(ChunkBlockIndex::from(UVec3::new((x + 1) as u32, y, z as u32)))).and_then(|b| b.block_model_index) {
                        *horizontal_curr_ref = 0;
                        *vertical_ref += 1;
                        continue;
                    }

                    let quad_translation = U8Vec3::new(
                        (x as u32 - *vertical_ref) as u8, 
                        y as u8, 
                        (z as u32 - *horizontal_curr_ref) as u8,
                    );
                    let quad_size = U8Vec2::new(
                        *vertical_ref as u8, 
                        *horizontal_curr_ref as u8,
                    );

                    *vertical_ref = 0;
                    *horizontal_curr_ref = 0;

                    let model = match context.model_lookup.entries.get(model_index as usize) {
                        Some(model) => model,
                        None => {
                            eprintln!("Missing model for meshed face ({face_index}) at chunk contents index {block_index:?}, falling back to \"missing\" model");
                            &BlockModelLookup::get_generic()
                        },
                    };

                    let range = model.get_part_indices(face_index);
                    if range.is_empty() {
                        eprintln!("No faces found for meshed face ({face_index}) at chunk contents index {block_index:?}");
                        continue;
                    }

                    for (part, quad) in model.parts[range].iter().filter_map(|part| Some((part, context.quad_store.get(part.quad_index as usize)?))) {
                        Self::push_y_face(
                            part.quad_index,
                            part.texture_details,
                            quad_translation,
                            quad_size,
                            face_index as u8,
                            part.layer,
                            quad.greedy_mesh_axes,
                            quads,
                        );
                    }
                }
            }
        }
    }

    #[expect(clippy::too_many_arguments)]
    pub fn push_y_face(
        quad_index: u32,
        texture_details: BlockModelPartTextureDetails,
        translation: U8Vec3,
        size: U8Vec2,
        face: u8,
        layer: BlockModelLayer,
        greedy_mesh_axes: UAxisFlags,
        quads: &mut Vec<(BlockModelLayer, GpuChunkQuad)>,
    ) {
        bitflags_match!(greedy_mesh_axes & (UAxisFlags::X | UAxisFlags::Z), {
            UAxisFlags::X | UAxisFlags::Z => quads.push((layer, GpuChunkQuad { 
                quad_index, 
                texture_index: texture_details.index, 
                texture_subsection: texture_details.subsection,
                texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation, size, face),
            })),
            UAxisFlags::X => {
                for z in 0..=size.y {
                    quads.push((layer, GpuChunkQuad {
                        quad_index, 
                        texture_index: texture_details.index, 
                        texture_subsection: texture_details.subsection,
                        texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                        translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation.with_z(translation.z + z), size.with_y(0), face), 
                    }));
                }
            },
            UAxisFlags::Z => {
                for x in 0..=size.x {
                    quads.push((layer, GpuChunkQuad {
                        quad_index, 
                        texture_index: texture_details.index, 
                        texture_subsection: texture_details.subsection,
                        texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                        translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation.with_x(translation.x + x), size.with_x(0), face),
                    }));
                }
            },
            _ => {
                for x in 0..=size.x {
                    for z in 0..=size.y {
                        quads.push((layer, GpuChunkQuad { 
                            quad_index, 
                            texture_index: texture_details.index, 
                            texture_subsection: texture_details.subsection,
                            texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                            translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation + U8Vec3::new(x, 0, z), U8Vec2::ZERO, face), 
                        }));
                    }
                }
            },
        })
    }

    pub fn mesh_xz<const IS_X: bool>(
        context: &ChunkMeshingContext,
        contents: &ChunkContents<BlockRenderData>,
        
        face_index: usize,
        horizontal_merged: &mut [u32; LENGTH_SQ],
        render_masks: &[u32; LENGTH_SQ * 7],
        quads: &mut Vec<(BlockModelLayer, GpuChunkQuad)>,
    ) {
        fn swap_index<const IS_X: bool>(x: usize, y: usize, z: usize) -> ChunkBlockIndex {
            let (x, z) = match IS_X {
                true => (z, x),
                false => (x, z),
            };

            ChunkBlockIndex::from(UVec3::new(
                x as u32,
                y as u32,
                z as u32,
            ))
        }
        
        // Offset needed to target this specific face's mask.
        let face_offset = face_index * LENGTH_SQ;
        for z in 0..LENGTH {
            let mask_z = face_offset + z * LENGTH;
            for x in 0..LENGTH {
                let mut mask_curr_column = render_masks[x + mask_z];
                if mask_curr_column == 0 {
                    // No faces, skip.
                    continue;
                }

                let mask_next_column = if x + 1 < LENGTH { render_masks[x + 1 + mask_z] } else { 0 };
                while mask_curr_column != 0 {
                    let curr_y = mask_curr_column.trailing_zeros();

                    // Seperate index here so we can spit it out in an error if needed.
                    let block_index = swap_index::<IS_X>(x, curr_y as usize, z);
                    // Get model index 
                    let model_index = match contents.get_palette_entry(contents.get_block_at(block_index)) {
                        Some(BlockRenderData { block_model_index: Some(index), .. }) => *index,
                        // Guard against incorrect face masks.
                        Some(BlockRenderData { block_model_index: None, .. }) => {
                            eprintln!("Missing model index for meshed face ({face_index}) at chunk contents index {block_index:?}, skipping");
                            continue;
                        },
                        // Guard against incorrect palette.
                        None => {
                            eprintln!("Missing meshing data for meshed face ({face_index}) at chunk contents index {block_index:?}, skipping");
                            continue;
                        },
                    };

                    if mask_next_column >> curr_y & 1 == 1
                    && Some(model_index) == contents.get_palette_entry(contents.get_block_at(swap_index::<IS_X>(x + 1, curr_y as usize, z))).and_then(|data| data.block_model_index) {
                        horizontal_merged[curr_y as usize] += 1;
                        mask_curr_column &= !(1 << curr_y);
                        continue;
                    }

                    let mut vertical_size = 0;
                    for next_y in (curr_y as usize + 1)..LENGTH {
                        if mask_curr_column >> next_y & 1 == 0
                        || horizontal_merged[curr_y as usize] != horizontal_merged[next_y]
                        || Some(model_index) != contents.get_palette_entry(contents.get_block_at(swap_index::<IS_X>(x, next_y, z))).and_then(|data| data.block_model_index) {
                            break;
                        }
                        horizontal_merged[next_y] = 0;
                        vertical_size += 1;
                    }

                    mask_curr_column &= !((1u64 << (curr_y + vertical_size + 1)) - 1) as u32;
                    let horizontal_ref = &mut horizontal_merged[curr_y as usize];

                    let (quad_translation, quad_size) = match IS_X {
                        true => (
                            U8Vec3::new(
                                z as u8,
                                curr_y as u8,
                                (x as u32 - *horizontal_ref) as u8,
                            ),
                            U8Vec2::new(
                                vertical_size as u8,
                                *horizontal_ref as u8,
                            ),
                        ),
                        false => (
                            U8Vec3::new(
                                (x as u32 - *horizontal_ref) as u8,
                                curr_y as u8,
                                z as u8,
                            ),
                            U8Vec2::new(
                                vertical_size as u8,
                                *horizontal_ref as u8,
                            ),
                        ),
                    };

                    *horizontal_ref = 0;
                    let model = match context.model_lookup.entries.get(model_index as usize) {
                        Some(model) => model,
                        None => {
                            eprintln!("Missing model for meshed face ({face_index}) at chunk contents index {block_index:?}, falling back to \"missing\" model");
                            &BlockModelLookup::get_generic()
                        },
                    };

                    let range = model.get_part_indices(face_index);
                    if range.is_empty() {
                        eprintln!("No faces found for meshed face ({face_index}) at chunk contents index {block_index:?}");
                        continue;
                    }

                    for (part, quad) in model.parts[range].iter().filter_map(|part| Some((part, context.quad_store.get(part.quad_index as usize)?))) {
                        match IS_X {
                            true => Self::push_x_face(
                                part.quad_index,
                                part.texture_details,
                                quad_translation,
                                quad_size,
                                face_index as u8,
                                part.layer,
                                quad.greedy_mesh_axes,
                                quads,
                            ),
                            false => Self::push_z_face(
                                part.quad_index,
                                part.texture_details,
                                quad_translation,
                                quad_size,
                                face_index as u8,
                                part.layer,
                                quad.greedy_mesh_axes,
                                quads,
                            ),
                        }
                    }
                }
            }
        }
    }

    #[expect(clippy::too_many_arguments)]
    pub fn push_x_face(
        quad_index: u32,
        texture_details: BlockModelPartTextureDetails,
        translation: U8Vec3,
        size: U8Vec2,
        face: u8,
        layer: BlockModelLayer,
        greedy_mesh_axes: UAxisFlags,
        quads: &mut Vec<(BlockModelLayer, GpuChunkQuad)>,
    ) {
        bitflags_match!(greedy_mesh_axes & (UAxisFlags::Y | UAxisFlags::Z), {
            UAxisFlags::Y | UAxisFlags::Z => quads.push((layer, GpuChunkQuad { 
                quad_index, 
                texture_index: texture_details.index, 
                texture_subsection: texture_details.subsection,
                texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation, size, face),
            })),
            UAxisFlags::Y => {
                for z in 0..size.y {
                    quads.push((layer, GpuChunkQuad {
                        quad_index, 
                        texture_index: texture_details.index, 
                        texture_subsection: texture_details.subsection,
                        texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                        translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation.with_z(translation.z + z), size.with_y(0), face),
                    }));
                }
            },
            UAxisFlags::Z => {
                for y in 0..size.x {
                    quads.push((layer, GpuChunkQuad {
                        quad_index, 
                        texture_index: texture_details.index, 
                        texture_subsection: texture_details.subsection,
                        texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                        translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation.with_y(translation.y + y), size.with_x(0), face), 
                    }));
                }
            },
            _ => {
                for y in 0..=size.x {
                    for z in 0..=size.y {
                        quads.push((layer, GpuChunkQuad {
                            quad_index, 
                            texture_index: texture_details.index, 
                            texture_subsection: texture_details.subsection,
                            texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                            translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation + U8Vec3::new(0, y, z), U8Vec2::ZERO, face),
                        }));
                    }
                }
            },
        })
    }

    #[expect(clippy::too_many_arguments)]
    pub fn push_z_face(
        quad_index: u32,
        texture_details: BlockModelPartTextureDetails,
        translation: U8Vec3,
        size: U8Vec2,
        face: u8,
        layer: BlockModelLayer,
        greedy_mesh_axes: UAxisFlags,
        quads: &mut Vec<(BlockModelLayer, GpuChunkQuad)>,
    ) {
        bitflags_match!(greedy_mesh_axes & (UAxisFlags::X | UAxisFlags::Y), {
            UAxisFlags::X | UAxisFlags::Y => quads.push((layer, GpuChunkQuad {
                quad_index, 
                texture_index: texture_details.index, 
                texture_subsection: texture_details.subsection,
                texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation, size, face), 
            })),
            UAxisFlags::X => {
                for y in 0..=size.y {
                    quads.push((layer, GpuChunkQuad {
                        quad_index, 
                        texture_index: texture_details.index, 
                        texture_subsection: texture_details.subsection,
                        texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                        translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation.with_y(translation.y + y), size.with_x(0), face), 
                    }));
                }
            },
            UAxisFlags::Y => {
                for x in 0..=size.x {
                    quads.push((layer, GpuChunkQuad {
                        quad_index, 
                        texture_index: texture_details.index, 
                        texture_subsection: texture_details.subsection,
                        texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                        translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation.with_x(translation.x + x), size.with_y(0), face), 
                    }));
                }
            },
            _ => {
                for x in 0..=size.x {
                    for y in 0..=size.y {
                        quads.push((layer, GpuChunkQuad { 
                            quad_index, 
                            texture_index: texture_details.index, 
                            texture_subsection: texture_details.subsection,
                            texture_rotation: GpuChunkQuad::pack_texture_rotation(texture_details.rotation, texture_details.flipped_axes),
                            translation_dimensions: GpuChunkQuad::pack_translation_dimensions(translation + U8Vec3::new(x, y, 0), U8Vec2::ZERO, face), 
                        }));
                    }
                }
            },
        });
    }

    pub fn build_render_masks(context: &ChunkMeshingContext) -> [u32; LENGTH_SQ * 7] {
        /// Returns a chunk and contents index.
        fn cc_index(x: i32, chunk: usize, cont: u64) -> (usize, u64) {
            (
                (ChunkPosition::from_block_component(x) + 1) as usize * chunk,
                ContainedBlockPosition::from_block_component_wrapped(x) as u64 * cont,
            )
        }

        /// Returns the result of [`cc_index`] for the previous, current and next indexes.
        fn cc_indexes(x: i32, chunk: usize, cont: u64) -> [(usize, u64); 3] {
            [
                cc_index(x - 1, chunk, cont),
                cc_index(x, chunk, cont),
                cc_index(x + 1, chunk, cont),
            ]
        }
        
        let mut render_masks = [0; _];
        let mut cull_masks = ChunkMeshCullMasks::default();
        
        // Create cull masks and unculled render masks. 
        for y in 0..PADDED_LENGTH {
            let [
                (_prev_chunk_y, _prev_block_y),
                (curr_chunk_y, curr_block_y),
                (_next_chunk_y, _next_block_y),
            ] = cc_indexes(y as i32 - 1, 3, LENGTH_SQ as u64);
            for z in 0..PADDED_LENGTH {
                let [
                    (_prev_chunk_z, _prev_block_z),
                    (curr_chunk_z, curr_block_z),
                    (_next_chunk_z, _next_block_z),
                ] = cc_indexes(z as i32 - 1, 9, LENGTH as u64);
                for x in 0..PADDED_LENGTH {
                    let [
                        (_prev_chunk_x, _prev_block_x),
                        (curr_chunk_x, curr_block_x),
                        (_next_chunk_x, _next_block_x),
                    ] = cc_indexes(x as i32 - 1, 1, 1);

                    // Safe as ContainedBlockPosition::from_block_component_wrapped multiplied by 1/LENGTH/LENGTH_SQ returns x/z/y indexes that when added together are always less than ChunkBlockIndex::MAX_INDEX.
                    let Some(block_data) = context.get_block_data(curr_chunk_x + curr_chunk_y + curr_chunk_z, unsafe { ChunkBlockIndex::new(curr_block_x + curr_block_y + curr_block_z) }) else {
                        continue;
                    };

                    if let Some(model_index) = block_data.block_model_index
                    && let Some(model) = context.model_lookup.entries.get(model_index as usize) {
                        if x > 0 && x < PADDED_LENGTH - 1
                        && y > 0 && y < PADDED_LENGTH - 1
                        && z > 0 && z < PADDED_LENGTH - 1 {
                            // Add flag to indicate what faces we should render for this block.
                            let xz = (x - 1) + (z - 1) * LENGTH;
                            let zx = (z - 1) + (x - 1) * LENGTH;
                            let mut last = 0;
                            for i in 0..7 {
                                let end_index = if i != 6 { model.face_end_indices[i] } else { model.parts.len() as u16 };
                                if end_index <= last {
                                    continue;
                                }
                                render_masks[if i == 2 || i == 3 { zx } else { xz } + i * LENGTH_SQ] |= 1 << (y - 1);
                                last = end_index;
                            }
    
                        }

                        cull_masks.cull_many(IAxisFlags::all(), USizeVec3::new(x, y, z));
                    }
                    // TODO: decide whether culling should be block or model specific
                    // TODO: consider providing some sort of block tags to this render stage
                }
            }
        }

        // Apply culling to our render masks.
        for z in 0..LENGTH {
            for x in 0..LENGTH {
                let xz = x + z * LENGTH;
                let zx = z + x * LENGTH;

                let mut any_mask = 0u32;
                #[expect(clippy::erasing_op, clippy::identity_op)]
                {
                    let y = !cull_masks.0[xz + 0 * LENGTH_SQ];
                    any_mask |= y;
                    render_masks[xz + 0 * LENGTH_SQ] &= y;

                    let neg_y = !cull_masks.0[xz + 1 * LENGTH_SQ];
                    any_mask |= neg_y;
                    render_masks[xz + 1 * LENGTH_SQ] &= neg_y;
                    
                    let x = !cull_masks.0[zx + 2 * LENGTH_SQ];
                    any_mask |= x;
                    render_masks[zx + 2 * LENGTH_SQ] &= x;
                    
                    let neg_x = !cull_masks.0[zx + 3 * LENGTH_SQ];
                    any_mask |= neg_x;
                    render_masks[zx + 3 * LENGTH_SQ] &= neg_x;

                    let z = !cull_masks.0[xz + 4 * LENGTH_SQ];
                    any_mask |= z;
                    render_masks[xz + 4 * LENGTH_SQ] &= z;
                    
                    let neg_z = !cull_masks.0[xz + 5 * LENGTH_SQ];
                    any_mask |= neg_z;
                    render_masks[xz + 5 * LENGTH_SQ] &= neg_z;
                }
                render_masks[xz + 6 * LENGTH_SQ] &= any_mask;
            }
        }

        render_masks
    }
}

/// Wrapper around a set of face cull masks that provides convenience methods for culling faces next to a block.
#[derive(Debug)]
pub struct ChunkMeshCullMasks(pub [u32; LENGTH_SQ * 6]);

impl ChunkMeshCullMasks {
    /// Culls all faces.
    pub fn cull_all(&mut self, position: USizeVec3) {
        self.cull_neg_y(position);
        self.cull_y(position);
        self.cull_neg_x(position);
        self.cull_x(position);
        self.cull_neg_z(position);
        self.cull_z(position);
    }
    
    /// Culls the specified faces.
    pub fn cull_many(&mut self, faces: IAxisFlags, position: USizeVec3) {
        if faces.contains(IAxisFlags::NEG_Y) {
            self.cull_neg_y(position);
        }
        if faces.contains(IAxisFlags::Y) {
            self.cull_y(position);
        }
        if faces.contains(IAxisFlags::NEG_X) {
            self.cull_neg_x(position);
        }    
        if faces.contains(IAxisFlags::X) {
            self.cull_x(position);
        }
        if faces.contains(IAxisFlags::NEG_Z) {
            self.cull_neg_z(position);
        }
        if faces.contains(IAxisFlags::Z) {
            self.cull_z(position);
        }
    }

    /// Culls the specified face.
    pub fn cull_single(&mut self, face: IAxis, position: USizeVec3) {
        match face {
            IAxis::X => self.cull_x(position),
            IAxis::NegX => self.cull_neg_x(position),
            IAxis::Y => self.cull_y(position),
            IAxis::NegY => self.cull_neg_y(position),
            IAxis::Z => self.cull_z(position),
            IAxis::NegZ => self.cull_neg_z(position),
        }
    }

    /// Culls the specified axis.
    pub fn cull_axis(&mut self, axis: UAxis, position: USizeVec3) {
        match axis {
            UAxis::X => {
                self.cull_neg_x(position);
                self.cull_x(position);
            },
            UAxis::Y => {
                self.cull_neg_y(position);
                self.cull_y(position);
            },
            UAxis::Z => {
                self.cull_neg_z(position);
                self.cull_z(position);
            }
        }
    }

    /// Culls the positive y face of the block at `(x - 1, y - 2, z - 1)`.
    pub fn cull_neg_y(&mut self, position: USizeVec3) {
        if !Self::in_bounds(position.x) || !Self::in_bounds(position.z) || position.y < 2 { 
            return;
        }
        self.0[(position.x - 1) + (position.z - 1) * LENGTH] |= 1 << (position.y - 2);
    }

    /// Culls the negative y face of the block at `(x - 1, y, z - 1)`.
    pub fn cull_y(&mut self, position: USizeVec3) {
        if !Self::in_bounds(position.x) || !Self::in_bounds(position.z) || position.y >= LENGTH { 
            return;
        }
        self.0[(position.x - 1) + (position.z - 1) * LENGTH + LENGTH_SQ] |= 1 << position.y;
    }

    /// Culls the positive x face of the block at `(x - 2, y - 1, z - 1)`.
    pub fn cull_neg_x(&mut self, position: USizeVec3) {
        if !Self::in_bounds(position.y) || !Self::in_bounds(position.z) || position.x < 2 { 
            return;
        }
        self.0[(position.z - 1) + (position.x - 2) * LENGTH + 2 * LENGTH_SQ] |= 1 << (position.y - 1);
    }

    /// Culls the negative x face of the block at `(x, y - 1, z - 1)`.
    pub fn cull_x(&mut self, position: USizeVec3) {
        if !Self::in_bounds(position.y) || !Self::in_bounds(position.z) || position.x >= LENGTH { 
            return;
        }
        self.0[(position.z - 1) + position.x * LENGTH + 3 * LENGTH_SQ] |= 1 << (position.y - 1);
    }

    /// Culls the positive z face of the block at `(x - 1, y - 1, z - 2)`.
    pub fn cull_neg_z(&mut self, position: USizeVec3) {
        if !Self::in_bounds(position.x) || !Self::in_bounds(position.y) || position.z < 2 { 
            return;
        }
        self.0[(position.x - 1) + (position.z - 2) * LENGTH + 4 * LENGTH_SQ] |= 1 << (position.y - 1);
    }

    /// Culls the negative z face of the block at `(x - 1, y - 1, z)`.
    pub fn cull_z(&mut self, position: USizeVec3) {
        if !Self::in_bounds(position.x) || !Self::in_bounds(position.y) || position.z >= LENGTH { 
            return;
        }
        self.0[(position.x - 1) + position.z * LENGTH + 5 * LENGTH_SQ] |= 1 << (position.y - 1);
    }

    /// Returns `true` if the given value is more than `0` and less than or equal to [`LENGTH`].
    pub fn in_bounds(x: usize) -> bool {
        x > 0 && x <= LENGTH
    }
}

impl Default for ChunkMeshCullMasks {
    fn default() -> Self {
        Self([0; _])
    }
}