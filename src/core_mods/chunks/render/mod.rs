use std::{array, num::NonZeroU64};

use bevy_ecs::{component::Component, query::Changed, resource::Resource, system::{Commands, Populated, Query, Res, ResMut}, world::{FromWorld, World}};
use bytemuck::{Pod, Zeroable};
use glam::{BVec2, IVec3, U8Vec2, U8Vec3, U16Vec4};
use hashbrown::HashMap;
use neoprismatic_proc_macro::{Deref, DerefMut};
use wgpu::{util::DeviceExt, wgt::DrawIndexedIndirectArgs};

use crate::{axis::AxisRotation, backend::ecs::{entity::{MainWorldCounterpart, RenderWorldCounterpart}, extract::ExtractedMut, render::{MainDevice, MainQueue, MainSurfaceConfiguration, MainSurfaceTexture}}, core_mods::{camera::{CameraBindGroup, MainCamera}, chunks::{LENGTH_CU, block::render::{BlockModelLayer, BlockModelLayerFlags, BlockQuadBindGroup, BlockTextureBindGroup}, level::{LevelEntityLookup, LevelOwned, render::LevelDepthTexture}, render::build::{ChunkMesh, ChunkMeshBuilder}}}};

pub mod build;
pub mod debug;

/// Render pipelines used for rendering chunk meshes.
#[derive(Resource, Debug)]
pub struct ChunkRenderPipelines {
    /// Shader shared by all pipelines.
    pub shader: wgpu::ShaderModule,
    /// Corresponds to [`BlockModelLayer::Opaque`].
    pub opaque: wgpu::RenderPipeline,
    /// Corresponds to [`BlockModelLayer::OpaqueNoBackface`].
    pub opaque_backface_culled: wgpu::RenderPipeline,
    /// Corresponds to [`BlockModelLayer::Transparent`].
    pub transparent: wgpu::RenderPipeline,
    /// Corresponds to [`BlockModelLayer::TransparentNoBackface`].
    pub transparent_backface_culled: wgpu::RenderPipeline,
}

impl ChunkRenderPipelines {
    /// Initializes [`ChunkRenderPipelines`].
    pub fn init(
        mut commands: Commands,
        camera_bind_group: Res<CameraBindGroup>,
        block_quad_bind_group: Res<BlockQuadBindGroup>,
        block_texture_bind_group: Res<BlockTextureBindGroup>,
        chunk_bind_group_layouts: Res<ChunkBindGroupLayouts>,
        main_device: Res<MainDevice>,
        main_surface_configuration: Res<MainSurfaceConfiguration>,
    ) {
        let shader = main_device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(include_str!("chunk.wgsl").into()),
        });
        commands.insert_resource(Self::new_with_shader(
            shader,
            &[
                Some(&camera_bind_group.layout),
                Some(&block_quad_bind_group.layout),
                Some(&block_texture_bind_group.layout),
                Some(&chunk_bind_group_layouts.data),
                Some(&chunk_bind_group_layouts.quads),
            ],
            main_surface_configuration.format,
            &main_device,
        ));
    }

    /// Reinitializes [`ChunkRenderPipelines`].
    /// 
    /// Should be run if the surface configuration or any bind group layouts become outdated.
    pub fn reinit(
        mut existing: ResMut<Self>,
        camera_bind_group: Res<CameraBindGroup>,
        block_quad_bind_group: Res<BlockQuadBindGroup>,
        block_texture_bind_group: Res<BlockTextureBindGroup>,
        chunk_bind_group_layouts: Res<ChunkBindGroupLayouts>,
        main_device: Res<MainDevice>,
        main_surface_configuration: Res<MainSurfaceConfiguration>,
    ) {
        *existing = Self::new_with_shader(
            existing.shader.clone(), 
            &[
                Some(&camera_bind_group.layout),
                Some(&block_quad_bind_group.layout),
                Some(&block_texture_bind_group.layout),
                Some(&chunk_bind_group_layouts.data),
                Some(&chunk_bind_group_layouts.quads),
            ],
            main_surface_configuration.format,
            &main_device,
        );
    }

    pub fn new_with_shader(shader: wgpu::ShaderModule, bind_group_layouts: &[Option<&wgpu::BindGroupLayout>; 5], surface_texture_format: wgpu::TextureFormat, device: &wgpu::Device) -> Self {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts,
            immediate_size: 0,
        });

        let mut pipeline_descriptor = wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState { 
                module: &shader, 
                entry_point: None, 
                compilation_options: wgpu::PipelineCompilationOptions::default(), 
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<ChunkInstanceData>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Uint32,
                        1 => Uint32,
                        2 => Uint32,
                    ],
                })], 
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: None,
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState { 
                    format: surface_texture_format, 
                    blend: Some(wgpu::BlendState::REPLACE), 
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState { 
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None, 
                front_face: wgpu::FrontFace::Ccw, 
                cull_mode: None,
                unclipped_depth: false, 
                polygon_mode: wgpu::PolygonMode::Fill, 
                conservative: false, 
            }, 
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }), 
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            }, 
            multiview_mask: None, 
            cache: None, 
        };

        let opaque = device.create_render_pipeline(&pipeline_descriptor);
        pipeline_descriptor.primitive.cull_mode = Some(wgpu::Face::Back);
        let opaque_backface_culled = device.create_render_pipeline(&pipeline_descriptor);

        pipeline_descriptor.depth_stencil.as_mut().unwrap().depth_write_enabled = Some(false);
        let transparent_targets = [Some(wgpu::ColorTargetState {
            format: surface_texture_format, 
            blend: Some(wgpu::BlendState::ALPHA_BLENDING), 
            write_mask: wgpu::ColorWrites::ALL,
        })];
        pipeline_descriptor.fragment.as_mut().unwrap().targets = &transparent_targets;
        let transparent_backface_culled = device.create_render_pipeline(&pipeline_descriptor);
        pipeline_descriptor.primitive.cull_mode = None;
        let transparent = device.create_render_pipeline(&pipeline_descriptor);

        Self {
            shader,
            opaque,
            opaque_backface_culled,
            transparent,
            transparent_backface_culled,
        }
    }
}

/// Index buffer used for rendering block quads.
/// 
/// Indices are always in the order `[0, 3, 1, 1, 3, 2]`.
#[derive(Resource, Debug, Deref, DerefMut)]
pub struct ChunkIndexBuffer(pub wgpu::Buffer);

impl ChunkIndexBuffer {
    /// Default number of quads this buffer should support.
    /// 
    /// This is the number of quads for a chunk with a 6 sided block at every available position.
    pub const DEFAULT_QUADS: u32 = (LENGTH_CU * 6) as u32;

    /// Increment to grow this buffer in.
    /// 
    /// This is enough to add an additional quad to every block within a chunk.
    pub const INCREMENT: u32 = LENGTH_CU as u32;

    /// Creates a new buffer with the given quad count.
    pub fn new(quad_count: u32, device: &wgpu::Device) -> Self {
        let indices = (0..quad_count).flat_map(|i| {
            let i = i << 2;
            #[expect(clippy::identity_op, reason = "readability")]
            [i | 0, i | 3, i | 1, i | 1, i | 3, i | 2]
        }).collect::<Vec<_>>();
        Self(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ChunkMeshIndexBuffer"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        }))
    }

    /// Grows this to support the given number of quads if it doesnt already.
    pub fn grow(&mut self, quad_count: u32, device: &wgpu::Device) {
        if quad_count as u64 * 6 * size_of::<u32>() as u64 <= self.0.size() {
            // Already big enough.
            return;
        }
        // Grow by INCREMENT to hopefully avoid further reallocations.
        *self = Self::new(quad_count.next_multiple_of(Self::INCREMENT), device);
    }
}

impl FromWorld for ChunkIndexBuffer {
    fn from_world(world: &mut World) -> Self {
        Self::new(Self::DEFAULT_QUADS, world.resource::<MainDevice>())
    }
}

/// Bind group layouts used for bind groups within [`ChunkDrawData`].
#[derive(Resource, Debug)]
pub struct ChunkBindGroupLayouts {
    /// Layout used for [`ChunkDrawData::chunk_data_bind_group`].
    pub data: wgpu::BindGroupLayout,
    /// Layout used for [`ChunkDrawData::quad_data_bind_group`].
    pub quads: wgpu::BindGroupLayout,
}

impl ChunkBindGroupLayouts {
    /// Maximum number of quad buffers that may be bound.
    pub const MAX_QUAD_BUFFER_BINDINGS: u32 = 4;
}

impl FromWorld for ChunkBindGroupLayouts {
    fn from_world(world: &mut World) -> Self {
        let main_device = world.resource::<MainDevice>();
        Self {
            data: main_device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { 
                label: Some("ChunkBindGroupLayouts::data"), 
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer { 
                            ty: wgpu::BufferBindingType::Storage { read_only: true }, 
                            has_dynamic_offset: false, 
                            min_binding_size: None, 
                        },
                        count: None,
                    },
                ], 
            }),
            quads: main_device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("ChunkBindGroupLayouts::quads"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true }, 
                            has_dynamic_offset: false, 
                            min_binding_size: None, 
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer { 
                            ty: wgpu::BufferBindingType::Storage { read_only: true }, 
                            has_dynamic_offset: false, 
                            min_binding_size: None, 
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer { 
                            ty: wgpu::BufferBindingType::Storage { read_only: true }, 
                            has_dynamic_offset: false, 
                            min_binding_size: None, 
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer { 
                            ty: wgpu::BufferBindingType::Storage { read_only: true }, 
                            has_dynamic_offset: false, 
                            min_binding_size: None, 
                        },
                        count: None,
                    },
                ],
            }),
        }
    }
}

/// Manages data related to drawing chunks. 
#[derive(Component, Debug)]
pub struct ChunkDrawData {
    /// Staging belt used to write to all buffers.
    pub staging_belt: wgpu::util::StagingBelt,
    /// Maximum size any quad buffer/entry may be.
    pub max_quad_buffer_size: u64,

    /// Chunk position to entry lookup table.
    pub lookup: HashMap<IVec3, ChunkBindGroupLookupResult>,

    /// Per-chunk & per-quad data entries.
    pub data_entries: Vec<ChunkBindGroupDataBufferEntry>,
    /// Per-instance data entries.
    pub instance_entries: Vec<ChunkBindGroupInstanceBufferEntry>,

    /// Next [chunk data buffer](Self::chunk_data_buffer) index.
    pub next_chunk_index: usize,
    /// Next [quad data buffer](Self::quad_data_buffers) address.
    pub next_data_address: wgpu::BufferAddress,
    /// Next [instance buffer](Self::instance_buffer) address.
    pub next_instance_address: wgpu::BufferAddress,
    
    /// Amount of space allocated but not currently in use.
    pub total_wasted_space: wgpu::BufferAddress,
    /// Unused allocations within [`data_entries`](Self::data_entries) with at least 1 quad.
    pub data_gaps: Vec<usize>,
    /// Unused allocations within [`data_entries`](Self::data_entries) with 0 quads.
    pub zero_size_data_gaps: Vec<usize>,
    /// Unused allocations within [`instance_entries`](Self::instance_entries).
    pub instance_gaps: Vec<usize>,

    /// Number of draw args we'll need to render all the chunk in this's lookup.
    pub draw_arg_count: usize,
    /// Last index for each [render layer](BlockModelLayer), this relates directly to how [`draw_args_buffer`](Self::draw_args_buffer) is segmented.
    pub layer_end_indices: [usize; 6],

    /// Buffer containing the [`DrawIndexedIndirectArgs`](wgpu::util::DrawIndexedIndirectArgs) used for draw calls.
    pub draw_args_buffer: wgpu::Buffer,
    /// Buffer containing [`ChunkInstanceData`]'s, used as the instance buffer in draw calls.
    pub instance_buffer: wgpu::Buffer,

    /// Buffer containing [`GpuChunkData`]'s, used within [`quad_data_bind_group`](Self::quad_data_bind_group).
    pub chunk_data_buffer: wgpu::Buffer,
    /// Buffer containing [`GpuChunkQuad`]'s, used within [`quad_data_bind_group`](Self::quad_data_bind_group).
    pub quad_data_buffers: Vec<wgpu::Buffer>,
    /// Bind group holding per chunk data ([`chunk_data_buffer`](Self::chunk_data_buffer)).
    pub chunk_data_bind_group: wgpu::BindGroup,
    /// Bind group holding per quad data ([`quad_data_buffers`](Self::quad_data_buffers)).
    pub quad_data_bind_group: wgpu::BindGroup,
}

impl ChunkDrawData {
    /// Multiplier to apply to a quad buffer entry's size when first being reserved so that it has space to grow further without a new allocation.
    pub const RESERVED_SPACE_MUL: f64 = 1.2;

    /// Initial size used when creating quad data buffers.
    pub const INITIAL_QUAD_BUFFER_SIZE: wgpu::BufferAddress = (size_of::<GpuChunkQuad>() * LENGTH_CU) as wgpu::BufferAddress;

    /// Creates a new chunk draw data instance.
    pub fn new(chunk_bind_group_layouts: &ChunkBindGroupLayouts, device: &wgpu::Device) -> Self {
        let device_limits = device.limits();

        let chunk_data_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ChunkDrawData::chunk_data_buffer"),
            size: size_of::<GpuChunkData>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let chunk_data_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ChunkDrawData::chunk_data_bind_group"),
            layout: &chunk_bind_group_layouts.data,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &chunk_data_buffer,
                    offset: 0,
                    size: None,
                }),
            }],
        });

        let first_quad_data_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ChunkDrawData::quad_data_buffers"),
            size: Self::INITIAL_QUAD_BUFFER_SIZE,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut quad_data_bind_group_entries = Vec::with_capacity(4);
        quad_data_bind_group_entries.push(wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &first_quad_data_buffer,
                offset: 0,
                size: None,
            }),
        });

        for i in 0..3 {
            quad_data_bind_group_entries.push(wgpu::BindGroupEntry {
                binding: i + 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &first_quad_data_buffer,
                    offset: 0,
                    size: NonZeroU64::new(size_of::<GpuChunkQuad>() as u64),
                }),
            });
        }

        let quad_data_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ChunkDrawData::quad_data_bind_group"),
            layout: &chunk_bind_group_layouts.quads,
            entries: &quad_data_bind_group_entries,
        });

        Self {
            staging_belt: wgpu::util::StagingBelt::new(
                device.clone(), 
                // Enough for a chunk with a quad on every block.
                (size_of::<GpuChunkQuad>() * LENGTH_CU) as wgpu::BufferAddress,
            ),
            max_quad_buffer_size: device_limits.max_buffer_size.min(device_limits.max_storage_buffer_binding_size),
            lookup: HashMap::new(),
            data_entries: Vec::new(),
            instance_entries: Vec::new(),
            next_chunk_index: 0,
            next_data_address: 0,
            next_instance_address: 0,
            total_wasted_space: 0,
            data_gaps: Vec::new(),
            zero_size_data_gaps: Vec::new(),
            instance_gaps: Vec::new(),
            draw_arg_count: 0,
            layer_end_indices: [0; _],
            draw_args_buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ChunkDrawData::draw_args_buffer"),
                size: (size_of::<DrawIndexedIndirectArgs>() * 6) as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            instance_buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ChunkDrawData::instance_buffer"),
                size: (size_of::<ChunkInstanceData>() * 6) as wgpu::BufferAddress,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            chunk_data_buffer,
            quad_data_buffers: vec![first_quad_data_buffer],
            chunk_data_bind_group,
            quad_data_bind_group,
        }
    }

    /// Removes entries tied to the given position and updates available gaps so it may be reclaimed later.
    pub fn remove(&mut self, position: &IVec3) {
        let Some(lookup_result) = self.lookup.remove(position) else {
            return;
        };
        let data_entry = self.data_entries.get(lookup_result.data_entry_index).expect("ChunkBindGroupLookupResult containing invalid entry");
        match data_entry.get_quad_data_capacity() == 0 {
            true => self.zero_size_data_gaps.push(lookup_result.data_entry_index),
            false => self.data_gaps.push(lookup_result.data_entry_index),
        }
        
        let instance_entry = self.instance_entries.get(lookup_result.instance_entry_index).expect("ChunkBindGroupLookupResult containing invalid entry");
        self.instance_gaps.push(lookup_result.instance_entry_index);
        
        self.draw_arg_count -= instance_entry.instance_count() as usize;
        self.total_wasted_space += data_entry.get_quad_data_capacity() + instance_entry.get_capacity();
    }

    /// Adds new entries for the given position.
    pub fn add(&mut self, position: IVec3, quad_count: usize, layers: BlockModelLayerFlags, layer_end_indices: [usize; 5], device: &wgpu::Device, buffer_reallocations: &mut HashMap<usize, wgpu::BufferAddress>) -> Option<(ChunkBindGroupDataBufferEntry, ChunkBindGroupInstanceBufferEntry)> {
        let quad_size = (quad_count * size_of::<GpuChunkQuad>()) as wgpu::BufferAddress;
        if let Some(lookup_result) = self.lookup.get(&position) {
            let data_entry = self.data_entries.get_mut(lookup_result.data_entry_index).expect("ChunkBindGroupLookupResult containing invalid entry");
            let instance_entry = self.instance_entries.get_mut(lookup_result.instance_entry_index).expect("ChunkBindGroupLookupResult containing invalid entry");
            match (data_entry.get_quad_data_capacity() >= quad_size, instance_entry.instance_count() == layers.bits().count_ones()) {
                (true, true) => {
                    data_entry.quad_count = quad_count;
                    instance_entry.layers = layers;
                    instance_entry.layer_end_indices = layer_end_indices;

                    return Some((*data_entry, *instance_entry));
                },
                (true, false) => {
                    data_entry.quad_count = quad_count;
                    let data_entry = *data_entry;

                    let old_instance_entry_index = lookup_result.instance_entry_index;
                    let old_instance_entry_capacity = instance_entry.get_capacity();
                    let old_instance_count = instance_entry.instance_count();

                    let (new_instance_entry_index, new_instance_entry) = self.add_new_instance(layers, layer_end_indices);
                    
                    self.instance_gaps.push(old_instance_entry_index);

                    self.draw_arg_count = self.draw_arg_count - old_instance_count as usize + new_instance_entry.instance_count() as usize;
                    self.total_wasted_space += old_instance_entry_capacity;

                    self.lookup.get_mut(&position).unwrap().instance_entry_index = new_instance_entry_index;
                    return Some((data_entry, new_instance_entry));
                },
                (false, true) => {
                    let old_instance_entry = *instance_entry;
                    let instance_entry_index = lookup_result.instance_entry_index;
                    
                    instance_entry.layers = layers;
                    instance_entry.layer_end_indices = layer_end_indices;
                    let instance_entry = *instance_entry;
                    
                    let old_data_entry_index = lookup_result.data_entry_index;
                    let old_data_entry_capacity = data_entry.get_quad_data_capacity();

                    let (new_data_entry_index, new_data_entry) = match self.add_new_data(position, quad_count, quad_size, device, buffer_reallocations) {
                        Some(data) => data,
                        None => {
                            // Failed to create a data entry so revert to previous version.
                            *self.instance_entries.get_mut(instance_entry_index).unwrap() = old_instance_entry;
                            return None;
                        },
                    };
                    
                    match old_data_entry_capacity == 0 {
                        true => self.zero_size_data_gaps.push(old_data_entry_index),
                        false => self.data_gaps.push(old_data_entry_index),
                    }
                    self.total_wasted_space += old_data_entry_capacity;

                    self.lookup.get_mut(&position).unwrap().data_entry_index = new_data_entry_index;
                    return Some((new_data_entry, instance_entry));
                },
                (false, false) => { /* Handle below, make changes only after running Self::add_new_data so we can leave data in the case of a failiure */ },
            }
        }

        let (data_entry_index, data_entry) = self.add_new_data(position, quad_count, quad_size, device, buffer_reallocations)?;
        let (instance_entry_index, instance_entry) = self.add_new_instance(layers, layer_end_indices);
        if let Some(old_lookup_result) = self.lookup.insert(position, ChunkBindGroupLookupResult { 
            data_entry_index, 
            instance_entry_index, 
        }) {
            let old_data_entry = self.data_entries.get(old_lookup_result.data_entry_index).unwrap();
            match old_data_entry.get_quad_data_capacity() == 0 {
                true => self.zero_size_data_gaps.push(old_lookup_result.data_entry_index),
                false => self.data_gaps.push(old_lookup_result.data_entry_index),
            }

            let old_instance_entry = self.instance_entries.get(old_lookup_result.instance_entry_index).unwrap();
            
            self.draw_arg_count -= old_instance_entry.instance_count() as usize;
            self.total_wasted_space += data_entry.get_quad_data_capacity() + instance_entry.get_capacity();
        }
        self.draw_arg_count += instance_entry.instance_count() as usize;
        Some((data_entry, instance_entry))
    }

    /// Allocates a new [`ChunkBindGroupDataBufferEntry`] in [`data_entries`](Self::data_entries) and returns a copy of it.
    /// 
    /// Returns `None` and does not allocate in the case `quad_size` exceeds [`max_size`](Self::max_size).
    fn add_new_data(&mut self, debug_position: IVec3, quad_count: usize, quad_size: wgpu::BufferAddress, device: &wgpu::Device, buffer_allocations: &mut HashMap<usize, wgpu::BufferAddress>) -> Option<(usize, ChunkBindGroupDataBufferEntry)> {
        if quad_size > self.max_quad_buffer_size {
            eprintln!("[ChunkBindGroups] Failed to create data entry for chunk mesh at {debug_position}, too many quads [{quad_size}B / {}B]", self.max_quad_buffer_size);
            return None;
        }
 
        // We can simplify if our chunk has no quad data
        if quad_size == 0 {
            if let Some(entry_index) = self.zero_size_data_gaps.pop() {
                let entry = self.data_entries.get_mut(entry_index).unwrap();
                return Some((entry_index, *entry));
            }
            
            let entry = ChunkBindGroupDataBufferEntry {
                chunk_data_index: self.next_chunk_index,
                quad_count,
                quad_data_address: self.next_data_address,
                quad_data_end_address: self.next_data_address,
            };

            self.next_chunk_index += 1;
            self.data_entries.push(entry);
            return Some((self.data_entries.len() - 1, entry));
        }

        // Check if there's an existing gap we can slot this entry into.
        if let Some(data_gap_index) = self.data_gaps.iter().position(|index| self.data_entries.get(*index).is_some_and(|entry| entry.get_quad_data_capacity() >= quad_size)) {
            let found_entry_index = self.data_gaps.remove(data_gap_index);
            let entry = self.data_entries.get_mut(found_entry_index).unwrap();
            self.total_wasted_space -= entry.get_quad_data_capacity();

            entry.quad_count = quad_count;
            return Some((found_entry_index, *entry));
        }

        let capacity = ((quad_size as f64 * Self::RESERVED_SPACE_MUL) as wgpu::BufferAddress).next_multiple_of(size_of::<GpuChunkQuad>() as u64).min(self.max_quad_buffer_size);
        
        // TODO: at some point change this to split between buffer/binding separately
        // Check if this entry will fit within the current buffer, if not allocate it in the next buffer.
        let target_buffer = (self.next_data_address + capacity) / self.max_quad_buffer_size;
        if target_buffer >= ChunkBindGroupLayouts::MAX_QUAD_BUFFER_BINDINGS as u64 {
            eprintln!("[ChunkDrawData] Failed to create data entry for chunk mesh at {debug_position}, too many buffer bindings, [{target_buffer} / {}]", ChunkBindGroupLayouts::MAX_QUAD_BUFFER_BINDINGS);
            return None;
        }

        let current_buffer_index = self.next_data_address / self.max_quad_buffer_size;
        if target_buffer != current_buffer_index {
            let allocated_from_skipped_buffer = self.next_data_address % self.max_quad_buffer_size;
            if let Some(skipped_buffer) = self.quad_data_buffers.get(current_buffer_index as usize) 
            && let skipped_data_size = skipped_buffer.size().max(buffer_allocations.get(&(current_buffer_index as usize)).copied().unwrap_or_default()) - allocated_from_skipped_buffer
            && skipped_data_size > size_of::<GpuChunkQuad>() as u64 {
                self.total_wasted_space = skipped_data_size;
                self.data_entries.push(ChunkBindGroupDataBufferEntry { 
                    chunk_data_index: self.next_chunk_index,
                    quad_count, 
                    quad_data_address: self.next_data_address, 
                    quad_data_end_address: self.next_data_address + skipped_data_size,
                });
                self.data_gaps.push(self.data_entries.len() - 1);
            }
            
            self.next_chunk_index += 1;
            self.next_data_address += self.next_data_address.next_multiple_of(self.max_quad_buffer_size);
        }

        if target_buffer as usize >= self.quad_data_buffers.len() {
            self.quad_data_buffers.push(device.create_buffer(&wgpu::wgt::BufferDescriptor { 
                label: Some("ChunkDrawData::quad_data_buffers"), 
                size: Self::INITIAL_QUAD_BUFFER_SIZE.max(capacity), 
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, 
                mapped_at_creation: false, 
            }));
        }
        else if let required_buffer_size = self.next_data_address % self.max_quad_buffer_size + capacity 
        && self.quad_data_buffers[current_buffer_index as usize].size() < required_buffer_size {
            buffer_allocations.insert(current_buffer_index as usize, required_buffer_size);
        }

        let entry = ChunkBindGroupDataBufferEntry {
            chunk_data_index: self.next_chunk_index,
            quad_count,
            quad_data_address: self.next_data_address,
            quad_data_end_address: self.next_data_address + capacity,
        };

        self.next_chunk_index += 1;
        self.next_data_address += capacity;
        
        self.data_entries.push(entry);
        Some((self.data_entries.len() - 1, entry))
    }

    /// Allocates a new [`ChunkBindGroupInstanceBufferEntry`] in [`instance_entries`](Self::instance_entries) and returns a copy of it.
    fn add_new_instance(&mut self, layers: BlockModelLayerFlags, layer_end_indices: [usize; 5]) -> (usize, ChunkBindGroupInstanceBufferEntry) {
        // Check if there's an existing gap we can slot this entry into.
        if let Some(instance_gap_index) = self.instance_gaps.iter().position(|index| self.instance_entries.get(*index).is_some_and(|entry| entry.instance_count() == layers.bits().count_ones())) {
            let found_entry_index = self.instance_gaps.remove(instance_gap_index);
            let entry = self.instance_entries.get_mut(found_entry_index).unwrap();
            self.total_wasted_space -= entry.get_capacity();

            entry.layers = layers;
            entry.layer_end_indices = layer_end_indices;
            return (found_entry_index, *entry);
        }

        // TODO: grow the instance buffer if/when needed.

        let capacity = layers.bits().count_ones() as wgpu::BufferAddress * size_of::<ChunkInstanceData>() as wgpu::BufferAddress;
        let entry = ChunkBindGroupInstanceBufferEntry {
            layers,
            layer_end_indices,
            instance_data_address: self.next_instance_address,
            instance_data_end_address: self.next_instance_address + capacity,
        };

        self.next_instance_address += capacity;
        self.instance_entries.push(entry);
        (self.instance_entries.len() - 1, entry)
    }
}

/// Type used within [`ChunkDrawData`] to keep track of chunk and quad data allocations.
#[derive(Clone, Copy, Debug)]
pub struct ChunkBindGroupDataBufferEntry {
    /// Index used to derive the chunk data address.
    pub chunk_data_index: usize,
    /// Number of quads this entry actually has stored within it.
    pub quad_count: usize,
    /// First buffer address this entry's quad data is stored at.
    pub quad_data_address: wgpu::BufferAddress,
    /// Buffer address this entry has reserved to expand into.
    pub quad_data_end_address: wgpu::BufferAddress,
}

impl ChunkBindGroupDataBufferEntry {
    /// Returns the address within [`ChunkDrawData::chunk_data_buffer`] this entry lies.
    pub fn get_chunk_data_address(&self) -> wgpu::BufferAddress {
        (self.chunk_data_index * size_of::<GpuChunkData>()) as wgpu::BufferAddress
    }

    /// Returns the size of the quad data within this entry.
    pub fn get_quad_data_size(&self) -> wgpu::BufferAddress {
        (self.quad_count * size_of::<GpuChunkQuad>()) as wgpu::BufferAddress
    }

    /// Returns the total capacity for quad data this entry has.
    pub fn get_quad_data_capacity(&self) -> wgpu::BufferAddress {
        self.quad_data_end_address - self.quad_data_address
    }
}

/// Type used within [`ChunkDrawData`] to keep track of instance data allocations.
#[derive(Clone, Copy, Debug)]
pub struct ChunkBindGroupInstanceBufferEntry {
    /// Layers this entry renders.
    pub layers: BlockModelLayerFlags,
    /// End indices for each layer.
    pub layer_end_indices: [usize; 5],
    /// First buffer address this entry's instance data is stored at.
    pub instance_data_address: wgpu::BufferAddress,
    /// Buffer address this entry's instance data is stored at.
    pub instance_data_end_address: wgpu::BufferAddress,
}

impl ChunkBindGroupInstanceBufferEntry {
    /// Returns the total capacity of this entry.
    pub fn get_capacity(&self) -> wgpu::BufferAddress {
        self.instance_data_end_address - self.instance_data_address
    }

    /// Returns the first instance of this entry.
    pub fn first_instance(&self) -> u32 {
        (self.instance_data_address / size_of::<ChunkInstanceData>() as u64) as u32
    }

    /// Returns the number of instances in this entry.
    pub fn instance_count(&self) -> u32 {
        self.layers.bits().count_ones()
    }

    /// Returns the quad `start` and `end` indices per layer for this entry's mesh.
    pub fn layer_start_end_indices(&self, quad_count: usize) -> Vec<(BlockModelLayer, usize, usize)> {
        let mut start_end_indices = Vec::new();
        
        let mut last = 0;
        let mut layers = self.layers.bits();
        while layers != 0 {
            let layer_index = layers.trailing_zeros();
            layers &= !(1 << layer_index);
            
            let end = if layer_index == 5 { quad_count } else { self.layer_end_indices[layer_index as usize] };
            start_end_indices.push((BlockModelLayer::try_from(layer_index as usize).unwrap(), last, end));
            last = end;
        }
        start_end_indices
    }
}

/// Set of indexes returned by [`ChunkDrawData::lookup`].
#[derive(Clone, Copy, Debug)]
pub struct ChunkBindGroupLookupResult {
    /// Index within [`ChunkDrawData::data_entries`].
    pub data_entry_index: usize,
    /// Index within [`ChunkDrawData::instance_entries`].
    pub instance_entry_index: usize,
}

/// [Chunk meshes](ChunkMesh) extracted from the main world.
#[derive(Component, Default, Debug, Deref, DerefMut)]
pub struct LastFrameChunkMeshes(pub HashMap<IVec3, Option<ChunkMesh>>);

// TODO: change this to closer match how it looks in the chunk shader.
/// Per quad chunk data for use on the gpu.
#[repr(C, align(8))]
#[derive(Pod, Zeroable, Clone, Copy, PartialEq, Eq, Debug)]
pub struct GpuChunkQuad {
    /// [`BlockQuadBindGroup`](crate::core_mods::chunks::block::render::BlockQuadBindGroup) buffer index.
    pub quad_index: u32,
    /// [`BlockTextureBindGroup`](crate::core_mods::chunks::block::render::BlockTextureBindGroup) texture array index.
    pub texture_index: u32,
    /// Subsection for the texture pointed to by [`texture_index`](Self::texture_index).
    /// 
    /// This is converted to a floating point number in the chunk shader where `0` is `0.0` and `u16::MAX` is `1.0`.
    pub texture_subsection: U16Vec4,
    // TODO: a lot of this is unused due to needing to match alignment we'll probably split this/combine it with other stuff in the future.
    /// Packed rotation & flipped axes applied to the texture pointed to by [`texture_index`](Self::texture_index).
    /// 
    /// `2xu2`: `rotation & 0x2 | (flipped_axes & 0x2) << 2`.
    pub texture_rotation: u32,
    /// Packed xyz translation & greedy meshing data.
    /// 
    /// `5xu5 + u3`: `x & 0x1F | (y & 0x1F) << 5 | (z & 0x1F) << 10 | (width & 0x1F) << 15 | (height & 0x1F) << 20 | (face & 0x7) << 25`.
    pub translation_dimensions: u32,
}

impl GpuChunkQuad {
    /// Packs a texture's rotation and flipped axes so that they may be used for [`texture_rotation`](Self::texture_rotation).
    pub fn pack_texture_rotation(rotation: AxisRotation, flipped_axes: BVec2) -> u32 {
        (rotation as u32 & 0x2) | flipped_axes.bitmask() << 2
    }
    
    /// Packs a translation so that it may be used for [`translation`](Self::translation).
    pub fn pack_translation_dimensions(translation: U8Vec3, size: U8Vec2, face: u8) -> u32 {
        (translation.x as u32 & 0x1F) | 
        ((translation.y as u32 & 0x1F) << 5) | 
        ((translation.z as u32 & 0x1F) << 10) |
        ((size.x as u32 & 0x1F) << 15) | 
        ((size.y as u32 & 0x1F) << 20) | 
        ((face as u32 & 0x7) << 25)
    }
}

/// Per chunk data for use on the gpu.
/// 
/// This struct must be explicitly padded to 16 bytes to match wgpu's `ivec3`.
#[repr(C, align(16))]
#[derive(Pod, Zeroable, Clone, Copy, PartialEq, Eq, Debug)]
pub struct GpuChunkData {
    /// Position at which this chunk lies.
    pub position: IVec3,
    pub _padding0: [u8; 16 - size_of::<IVec3>()],
}

impl GpuChunkData {
    pub fn new(position: IVec3) -> Self {
        Self {
            position,
            ..Zeroable::zeroed()
        }
    }
}

/// Per instance chunk data for use on the gpu.
/// 
/// One instance exists per-chunk per-layer, meaning if you have a chunk that draws to both the `Opaque` and `Cutout` layers there will be two instances.
#[repr(C)]
#[derive(Pod, Zeroable, Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChunkInstanceData {
    /// Index at which this chunk's data is located within the chunk data buffer.
    chunk_data_index: u32,
    /// Index of the quad buffer this chunk's quad data is stored within.
    quad_data_buffer: u32,
    /// Index offset to apply when reading from the quad data buffer.
    quad_data_index: u32,
}

/// Organization type used to make [`update_chunk_bind_groups`] a little cleaner.
#[derive(Debug)]
pub struct ChunkMeshBufferEntry {
    /// Position of the chunk this entry is for.
    position: IVec3,
    /// Mesh to added to [`ChunkDrawData`].
    mesh: ChunkMesh,
    /// [`ChunkDrawData::data_entries`] entry holding this mesh's chunk/quad data.
    buffer_data_entry: ChunkBindGroupDataBufferEntry,
    /// [`ChunkDrawData::instance_entries`] entry hoding this mesh's instance data.
    buffer_instance_entry: ChunkBindGroupInstanceBufferEntry,
}

/// Extracts chunk meshes from [`ChunkMeshBuilder`]'s that have finished building and inserts them into [`LastFrameChunkMeshes`].
pub fn extract_finished_chunk_meshes(
    main_world_builders: ExtractedMut<Query<(&RenderWorldCounterpart, &mut ChunkMeshBuilder)>>,
    mut render_world_meshes: Query<&mut LastFrameChunkMeshes>,
) {
    main_world_builders.into_inner().into_iter().for_each(|(render_world_counterpart, mut chunk_mesh_builder)| {
        let Ok(mut last_frame_chunk_meshes) = render_world_meshes.get_mut(*render_world_counterpart.get()) else {
            return;
        };
        let mut meshes = HashMap::new();

        chunk_mesh_builder.0.extract_if(|_, maybe_task| maybe_task.as_ref().is_none_or(|task| task.is_finished())).for_each(|(position, maybe_task)| {
            // Safe as we're getting our keys directly from another hashmap.
            unsafe { meshes.insert_unique_unchecked(position, maybe_task.map(futures_lite::future::block_on)) };
        });
        last_frame_chunk_meshes.0 = meshes;
    });
}

pub fn update_chunk_bind_groups(
    meshes: Populated<(&mut LastFrameChunkMeshes, &mut ChunkDrawData), Changed<LastFrameChunkMeshes>>,
    bind_group_layouts: Res<ChunkBindGroupLayouts>,
    mut index_buffer: ResMut<ChunkIndexBuffer>,
    main_device: Res<MainDevice>,
    main_queue: Res<MainQueue>,
) {
    // Store highest quad in case we need to grow our index buffer.
    let mut highest_quad_count = 0;
    // Iterate through meshes modified/removed this frame and update each level's `ChunkDrawData`.
    meshes.into_iter().filter(|(lfcm, _)| !lfcm.0.is_empty()).for_each(|(mut last_frame_meshes, mut draw_data)| {
        let initial_chunk_data_size = draw_data.chunk_data_buffer.size();
        let initial_quad_data_size = draw_data.quad_data_buffers.iter().map(|b| b.size()).sum::<wgpu::BufferAddress>();
        
        let (modified, removed): (Vec<_>, Vec<_>) = last_frame_meshes.0.drain().partition(|(_, mesh)| mesh.is_some());
        for (position, _) in removed {
            draw_data.remove(&position);
        }

        let mut buffer_allocations = HashMap::new();
        let mut modified = modified.into_iter().filter_map(|(position, mesh)| {
            let mesh = mesh.unwrap();
            // TODO: we're currently just passing in all of our mesh's data, we could probably replace these params with a direct mesh reference.
            let (buffer_data_entry, buffer_instance_entry) = draw_data.add(position, mesh.quads.len(), mesh.layers, mesh.layer_end_indices, &main_device, &mut buffer_allocations)?;
            Some(ChunkMeshBufferEntry {
                position,
                mesh,
                buffer_data_entry,
                buffer_instance_entry,
            })
        }).collect::<Vec<_>>();
        
        let mut encoder = main_device.create_command_encoder(&wgpu::wgt::CommandEncoderDescriptor { label: None });
        
        // TODO: clean up buffer resizing
        for (buffer_index, size) in buffer_allocations {
            let old_buffer = &draw_data.quad_data_buffers[buffer_index];
            let new_buffer = main_device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ChunkDrawData::quad_data_buffers"),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            encoder.copy_buffer_to_buffer(
                old_buffer, 
                0, 
                &new_buffer, 
                0, 
                old_buffer.size(),
            );

            draw_data.quad_data_buffers[buffer_index] = new_buffer;
        }

        if (draw_data.data_entries.len() * size_of::<GpuChunkData>()) as u64 > draw_data.chunk_data_buffer.size() {
            let new_buffer = main_device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ChunkDrawData::chunk_data_buffer"),
                size: ((draw_data.data_entries.len().next_power_of_two() * size_of::<GpuChunkData>()) as u64).min(draw_data.max_quad_buffer_size),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            encoder.copy_buffer_to_buffer(
                &draw_data.chunk_data_buffer, 
                0, 
                &new_buffer, 
                0, 
                draw_data.chunk_data_buffer.size(),
            );

            draw_data.chunk_data_buffer = new_buffer;
        }

        if (draw_data.draw_arg_count * size_of::<ChunkInstanceData>()) as u64 > draw_data.instance_buffer.size()
        || (draw_data.draw_arg_count * size_of::<DrawIndexedIndirectArgs>()) as u64 > draw_data.draw_args_buffer.size() {
            let new_buffer_size = draw_data.draw_arg_count.next_power_of_two();
            
            let new_instance_buffer = main_device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ChunkDrawData::instance_buffer"),
                size: ((new_buffer_size * size_of::<ChunkInstanceData>()) as u64).min(draw_data.max_quad_buffer_size),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let new_draw_args_buffer = main_device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ChunkDrawData::draw_args_buffer"),
                size: ((new_buffer_size * size_of::<DrawIndexedIndirectArgs>()) as u64).min(draw_data.max_quad_buffer_size),
                usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            encoder.copy_buffer_to_buffer(
                &draw_data.instance_buffer, 
                0, 
                &new_instance_buffer, 
                0, 
                draw_data.instance_buffer.size(),
            );
            encoder.copy_buffer_to_buffer(
                &draw_data.draw_args_buffer, 
                0, 
                &new_draw_args_buffer, 
                0, 
                draw_data.draw_args_buffer.size(),
            );

            draw_data.instance_buffer = new_instance_buffer;
            draw_data.draw_args_buffer = new_draw_args_buffer;
        }

        // TODO: we'll need to resize instance & draw args buffers.

        modified.sort_by_key(|a| a.buffer_data_entry.quad_data_address);
        
        let ChunkDrawData {
            staging_belt,
            max_quad_buffer_size: max_size,
            lookup,
            data_entries,
            instance_entries,
            // next_chunk_index,
            // next_data_address,
            // next_instance_address,
            // total_wasted_space,
            // data_gaps,
            // zero_size_data_gaps,
            // instance_gaps,
            draw_arg_count,
            layer_end_indices,
            draw_args_buffer,
            instance_buffer,
            chunk_data_buffer,
            quad_data_buffers,
            chunk_data_bind_group,
            quad_data_bind_group,
            ..
        } = &mut *draw_data;

        // Write chunk/quad data.
        let mut i = 0; 
        while let Some(entry) = modified.get(i) {
            highest_quad_count = highest_quad_count.max(entry.mesh.quads.len() as u32);
            
            // Index of the quad data buffer we're targeting.
            let target_quad_buffer_index = entry.buffer_data_entry.quad_data_address / *max_size;
            
            // Number of contiguous entries to write.
            let mut joined_count = 1;
            // Last address of all joined quad data.
            let mut joined_quad_data_end_address = entry.buffer_data_entry.quad_data_end_address;
            // Combine any contiguous entries within the same buffer into one write.
            while let Some(adjacent_entry) = modified.get(i + joined_count)
            && joined_quad_data_end_address + 1 == adjacent_entry.buffer_data_entry.quad_data_address
            && target_quad_buffer_index == adjacent_entry.buffer_data_entry.quad_data_address / *max_size {
                joined_quad_data_end_address = adjacent_entry.buffer_data_entry.quad_data_end_address;
                joined_count += 1;
            }
    
            // Write quad data.
            let joined_quad_data_size = joined_quad_data_end_address - entry.buffer_data_entry.quad_data_address;
            if let Some(non_zero_joined_quad_data_size) = NonZeroU64::new(joined_quad_data_size) {
                let target_quad_buffer = quad_data_buffers.get(target_quad_buffer_index as usize).expect("[update_chunk_bind_groups] ChunkMeshBufferEntry points to invalid quad data buffer");
                let mut quad_buffer_view = staging_belt.write_buffer(
                    &mut encoder, 
                    target_quad_buffer, 
                    entry.buffer_data_entry.quad_data_address % *max_size, 
                    non_zero_joined_quad_data_size,
                );

                let mut offset = 0;
                for joined_entry in &modified[i..(i + joined_count)] {
                    quad_buffer_view
                        .slice(offset..(offset + joined_entry.buffer_data_entry.get_quad_data_size() as usize))
                        // TODO: we should probably map this at the end of ChunkMesh::build (mesh building has no impact on frames, this function does).
                        .copy_from_slice(bytemuck::cast_slice(&joined_entry.mesh.quads.iter().map(|q| q.1).collect::<Vec<_>>()));
                    offset += joined_entry.buffer_data_entry.get_quad_data_capacity() as usize;
                }
            }

            // Write chunk data.
            let mut chunk_buffer_view = staging_belt.write_buffer(
                &mut encoder, 
                chunk_data_buffer, 
                entry.buffer_data_entry.get_chunk_data_address(), 
                NonZeroU64::new((size_of::<GpuChunkData>() * joined_count) as u64).unwrap(),
            );

            for chunk_index in 0..joined_count {
                let entry = modified.get(i + chunk_index).unwrap();
                let offset = size_of::<GpuChunkData>() * chunk_index;

                chunk_buffer_view
                    .slice(offset..(offset + size_of::<GpuChunkData>()))
                    .copy_from_slice(bytemuck::bytes_of(&GpuChunkData::new(entry.position)));
            }

            // Advance loop.
            i += joined_count;
        }
        modified.sort_by_key(|a| a.buffer_instance_entry.instance_data_address);
        
        // Write instance data.
        let mut i = 0; 
        while let Some(entry) = modified.get(i) {
            
            // Number of contiguous entries to write.
            let mut joined_count = 1;
            // Last address of all joined instance data.
            let mut joined_instance_data_end_address = entry.buffer_instance_entry.instance_data_end_address;
            // Combine any contiguous entries within the same buffer into one write.
            while let Some(adjacent_entry) = modified.get(i + joined_count)
            && joined_instance_data_end_address == adjacent_entry.buffer_instance_entry.instance_data_address {
                joined_instance_data_end_address = adjacent_entry.buffer_instance_entry.instance_data_end_address;
                joined_count += 1;
            }
            
            // Write instance data.
            let joined_instance_data_size = joined_instance_data_end_address - entry.buffer_instance_entry.instance_data_address;
            let Some(non_zero_joined_instance_data_size) = NonZeroU64::new(joined_instance_data_size) else {
                i += joined_count;
                continue;
            };
            
            let mut instance_buffer_view = staging_belt.write_buffer(
                &mut encoder, 
                instance_buffer, 
                entry.buffer_instance_entry.instance_data_address, 
                non_zero_joined_instance_data_size,
            );

            let mut offset = 0;
            for joined_entry in &modified[i..(i + joined_count)] {
                let mut instance_data = Vec::with_capacity(joined_entry.buffer_instance_entry.instance_count() as usize);
                for (_, start, _) in joined_entry.buffer_instance_entry.layer_start_end_indices(joined_entry.buffer_data_entry.quad_count) {
                    instance_data.push(ChunkInstanceData {
                        chunk_data_index: joined_entry.buffer_data_entry.chunk_data_index as u32,
                        quad_data_buffer: (entry.buffer_data_entry.quad_data_address / *max_size) as u32,
                        quad_data_index: ((joined_entry.buffer_data_entry.quad_data_address % *max_size) / size_of::<GpuChunkQuad>() as u64 + start as u64) as u32,
                    });
                }
                
                instance_buffer_view
                    .slice(offset..(offset + size_of::<ChunkInstanceData>() * joined_entry.buffer_instance_entry.instance_count() as usize))
                    .copy_from_slice(bytemuck::cast_slice(&instance_data));
                offset += joined_entry.buffer_instance_entry.get_capacity() as usize;
            }
            
            // Advance loop.
            i += joined_count;
        }
        
        // Write draw args.
        if *draw_arg_count != 0 {
            let mut draw_args: [Vec<_>; 6] = Default::default();
            for (data_entry, instance_entry) in lookup
                .values()
                .filter_map(|lookup_result| Some((data_entries.get(lookup_result.data_entry_index)?, instance_entries.get(lookup_result.instance_entry_index)?))) {
                
                for (instance_offset, (layer, start, end)) in instance_entry.layer_start_end_indices(data_entry.quad_count).into_iter().enumerate() {
                    let count = end - start;
                    draw_args[layer as usize].push(DrawIndexedIndirectArgs {
                        index_count: count as u32 * 6,
                        instance_count: 1,
                        first_index: 0,
                        base_vertex: 0,
                        first_instance: instance_entry.first_instance() + instance_offset as u32,
                    });
                }
            }

            let mut last = 0;
            *layer_end_indices = array::from_fn(|i| {
                last += draw_args[i].len();
                last
            });

            staging_belt.write_buffer(
                &mut encoder, 
                draw_args_buffer, 
                0, 
                NonZeroU64::new((*draw_arg_count * size_of::<DrawIndexedIndirectArgs>()) as u64).unwrap(),
            ).copy_from_slice(bytemuck::cast_slice(&draw_args.into_iter().flatten().collect::<Vec<_>>()));
        }

        staging_belt.finish();
        main_queue.submit([encoder.finish()]);
        staging_belt.recall();

        if chunk_data_buffer.size() != initial_chunk_data_size {
            *chunk_data_bind_group = main_device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ChunkDrawData::chunk_data_bind_group"),
                layout: &bind_group_layouts.data,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: chunk_data_buffer,
                        offset: 0,
                        size: None,
                    }),
                }],
            });
        }

        if quad_data_buffers.iter().map(|b| b.size()).sum::<wgpu::BufferAddress>() != initial_quad_data_size {
            let mut quad_data_entries = Vec::with_capacity(4);
            for i in 0..4 {
                let Some(buffer) = quad_data_buffers.get(i) else {
                    quad_data_entries.push(wgpu::BindGroupEntry {
                        binding: i as u32,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { 
                            buffer: quad_data_buffers.first().expect("ChunkDrawData should have at least one quad data buffer"), 
                            offset: 0, 
                            size: NonZeroU64::new(size_of::<GpuChunkQuad>() as u64), 
                        }),
                    });
                    continue;
                };
                quad_data_entries.push(wgpu::BindGroupEntry {
                    binding: i as u32,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { 
                        buffer, 
                        offset: 0, 
                        size: None, 
                    }),
                });
            }
    
            *quad_data_bind_group = main_device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ChunkDrawData::quad_data_bind_group"),
                layout: &bind_group_layouts.quads,
                entries: &quad_data_entries,
            });
        }
    });

    index_buffer.grow(highest_quad_count, &main_device);
}

#[expect(clippy::too_many_arguments)]
pub fn draw_chunk_meshes(
    chunk_render_pipelines: Res<ChunkRenderPipelines>,
    chunk_index_buffer: Res<ChunkIndexBuffer>,
    block_quad_bind_group: Res<BlockQuadBindGroup>,
    block_texture_bind_group: Res<BlockTextureBindGroup>,
    camera_bind_group: Res<CameraBindGroup>,
    main_surface_texture: Res<MainSurfaceTexture>,
    main_device: Res<MainDevice>,
    main_queue: Res<MainQueue>,

    level_entity_lookup: Res<LevelEntityLookup>,
    main_cameras: Populated<(&MainCamera, &LevelOwned, &MainWorldCounterpart)>,
    draw_data: Populated<(&ChunkDrawData, &LevelDepthTexture)>,
) {
    let Some((_, camera_level_owned, camera_main_world_counterpart)) = main_cameras.iter().min_by_key(|(m, _, _)| **m) else {
        return;
    };
    let Some(main_camera_buffer_offset) = camera_bind_group.get_offset(&camera_main_world_counterpart.get()) else {
        return;
    };

    let Some(level_entity) = level_entity_lookup.lookup(*camera_level_owned) else {
        return;
    };
    let Ok((chunk_draw_data, level_depth_texture)) = draw_data.get(level_entity) else {
        return;
    };

    // Nothing to draw so we'll just skip drawing.
    if chunk_draw_data.layer_end_indices[5] == 0 {
        return;
    }

    let view = main_surface_texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = main_device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("draw_chunk_meshes::encoder") });

    let draw_opaque_and_cutout = chunk_draw_data.layer_end_indices[3] - chunk_draw_data.layer_end_indices[0] > 0;
    if draw_opaque_and_cutout {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { 
            label: Some("ChunkRenderPipelines::opaque/cutout pass"), 
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { 
                view: &view, 
                depth_slice: None, 
                resolve_target: None, 
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })], 
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { 
                view: &level_depth_texture.view, 
                depth_ops: Some(wgpu::Operations { 
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Store,
                }), 
                stencil_ops: None,
            }), 
            timestamp_writes: None, 
            occlusion_query_set: None, 
            multiview_mask: None, 
        });

        render_pass.set_bind_group(0, Some(&camera_bind_group.bind_group), &[main_camera_buffer_offset as u32]);
        render_pass.set_bind_group(1, Some(&block_quad_bind_group.bind_group), &[]);
        render_pass.set_bind_group(2, Some(&block_texture_bind_group.bind_group), &[]);
        render_pass.set_bind_group(3, Some(&chunk_draw_data.chunk_data_bind_group), &[]);
        render_pass.set_bind_group(4, Some(&chunk_draw_data.quad_data_bind_group), &[]);

        render_pass.set_vertex_buffer(0, chunk_draw_data.instance_buffer.slice(..));
        render_pass.set_index_buffer(chunk_index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        
        // TODO: actually implement cutout rendering.
        let pipelines = [
            &chunk_render_pipelines.opaque, 
            &chunk_render_pipelines.opaque_backface_culled, 
            &chunk_render_pipelines.opaque, 
            &chunk_render_pipelines.opaque_backface_culled,
        ];
        let mut last = 0;
        for (i, end_index) in chunk_draw_data.layer_end_indices[0..4].iter().copied().enumerate() {
            if end_index - last > 0 {
                render_pass.set_pipeline(pipelines[i]);
                render_pass.multi_draw_indexed_indirect(
                    &chunk_draw_data.draw_args_buffer, 
                    (last * size_of::<DrawIndexedIndirectArgs>()) as wgpu::BufferAddress, 
                    (end_index - last) as u32,
                );
                last = end_index;
            }
        }
    }

    if chunk_draw_data.layer_end_indices[5] - chunk_draw_data.layer_end_indices[3] > 0 {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { 
            label: Some("ChunkRenderPipelines::transparent pass"), 
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { 
                view: &view, 
                depth_slice: None, 
                resolve_target: None, 
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })], 
            depth_stencil_attachment: if draw_opaque_and_cutout { None } else { 
                Some(wgpu::RenderPassDepthStencilAttachment { 
                    view: &level_depth_texture.view, 
                    depth_ops: None, 
                    stencil_ops: None,
                }) 
            }, 
            timestamp_writes: None, 
            occlusion_query_set: None, 
            multiview_mask: None, 
        });

        render_pass.set_bind_group(0, Some(&camera_bind_group.bind_group), &[main_camera_buffer_offset as u32]);
        render_pass.set_bind_group(1, Some(&block_quad_bind_group.bind_group), &[]);
        render_pass.set_bind_group(2, Some(&block_texture_bind_group.bind_group), &[]);
        render_pass.set_bind_group(3, Some(&chunk_draw_data.chunk_data_bind_group), &[]);
        render_pass.set_bind_group(4, Some(&chunk_draw_data.quad_data_bind_group), &[]);

        render_pass.set_vertex_buffer(0, chunk_draw_data.instance_buffer.slice(..));
        render_pass.set_index_buffer(chunk_index_buffer.slice(..), wgpu::IndexFormat::Uint32);

        let pipelines = [
            &chunk_render_pipelines.transparent, 
            &chunk_render_pipelines.transparent_backface_culled,
        ];
        let mut last = 0;
        for (i, end_index) in chunk_draw_data.layer_end_indices[4..6].iter().copied().enumerate() {
            if end_index - last > 0 {
                render_pass.set_pipeline(pipelines[i]);
                render_pass.multi_draw_indexed_indirect(
                    &chunk_draw_data.draw_args_buffer, 
                    (last * size_of::<DrawIndexedIndirectArgs>()) as wgpu::BufferAddress, 
                    (end_index - last) as u32,
                );
                last = end_index;
            }
        }
    }

    main_queue.submit([encoder.finish()]);
}