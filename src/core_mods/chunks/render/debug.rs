use bevy_ecs::{resource::Resource, system::{Commands, Populated, Res, ResMut}};
use glam::{IVec3, Vec4};
use wgpu::util::DeviceExt;

use crate::{backend::{ecs::{entity::MainWorldCounterpart, render::{MainDevice, MainQueue, MainSurfaceConfiguration, MainSurfaceTexture}}, transform::AffineTransform}, core_mods::{camera::{CameraBindGroup, MainCamera}, chunks::{LENGTH, level::{LevelEntityLookup, LevelOwned, render::LevelDepthTexture}, position::{BlockPosition, ChunkPosition}}}, num_traits::Zero};

/// Marker resource to indicate [`ChunkGridDisplay`] should be enabled.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct ChunkGridDisplayEnabled;

/// Visualizes the chunk grid.
#[derive(Resource, Debug)]
pub struct ChunkGridDisplay {
    pub shader: wgpu::ShaderModule,
    pub vertex_buffer: wgpu::Buffer,
    pub current_position: ChunkPosition,
    pub pipeline: wgpu::RenderPipeline,
}

impl ChunkGridDisplay {
    pub fn positions_relative(position: ChunkPosition) -> Vec<Vec4> {
        let mut out = Vec::new();
        for x in 0..33 {
            for z in 0..33 {
                let is_center = (x == 15 || x == 16) && (z == 15 || z == 16);
                #[expect(clippy::manual_range_contains)]
                let is_outer = x < 14 || x > 17 || z < 14 || z > 17;
                let weight = if is_center { 1.0 } else if !is_outer { 0.5 } else { 0.0 };
                
                out.push(((position + IVec3::new(16 - x, -16, 16 - z)).to_block_position()).as_vec3().extend(weight));
                out.push(((position + IVec3::new(16 - x, 15, 16 - z)).to_block_position()).as_vec3().extend(weight));
                
                out.push(((position + IVec3::new(-16, 16 - x, 16 - z)).to_block_position()).as_vec3().extend(weight));
                out.push(((position + IVec3::new(15, 16 - x, 16 - z)).to_block_position()).as_vec3().extend(weight));

                out.push(((position + IVec3::new(16 - x, 16 - z, -16)).to_block_position()).as_vec3().extend(weight));
                out.push(((position + IVec3::new(16 - x, 16 - z, 15)).to_block_position()).as_vec3().extend(weight));

            }
        }

        out
    }
    
    /// Initializes [`ChunkGridDisplay`].
    pub fn init(
        mut commands: Commands,
        camera_bind_group: Res<CameraBindGroup>,
        main_device: Res<MainDevice>,
        main_surface_configuration: Res<MainSurfaceConfiguration>,
    ) {
        let shader = main_device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(include_str!("chunk_grid_display.wgsl").into()),
        });
        
        let vertex_buffer = main_device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ChunkGridDisplay::vertex_buffer"),
            contents: bytemuck::cast_slice(&Self::positions_relative(ChunkPosition::ZERO)),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        commands.insert_resource(Self::new_with_shader(
            shader,
            vertex_buffer,
            ChunkPosition::ZERO,
            &camera_bind_group.layout,
            main_surface_configuration.format,
            &main_device,
        ));
    }

    /// Reinitializes [`ChunkGridDisplay`].
    /// 
    /// Should be run if either the surface configuration or the camera bind group layout become outdated.
    pub fn reinit(
        mut existing: ResMut<Self>,
        camera_bind_group: Res<CameraBindGroup>,
        main_device: Res<MainDevice>,
        main_surface_configuration: Res<MainSurfaceConfiguration>,
    ) {
        *existing = Self::new_with_shader(
            existing.shader.clone(), 
            existing.vertex_buffer.clone(),
            existing.current_position,
            &camera_bind_group.layout,
            main_surface_configuration.format,
            &main_device,
        );
    }

    pub fn new_with_shader(shader: wgpu::ShaderModule, vertex_buffer: wgpu::Buffer, current_position: ChunkPosition, camera_bind_group_layout: &wgpu::BindGroupLayout, surface_texture_format: wgpu::TextureFormat, device: &wgpu::Device) -> Self {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(camera_bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&layout),
            vertex: wgpu::VertexState { 
                module: &shader, 
                entry_point: None, 
                compilation_options: wgpu::PipelineCompilationOptions::default(), 
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vec4>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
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
                topology: wgpu::PrimitiveTopology::LineList,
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
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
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
        });

        Self {
            shader,
            vertex_buffer,
            current_position,
            pipeline,
        }
    }
}

pub fn update_chunk_grid_display_positions(
    mut chunk_grid_display: ResMut<ChunkGridDisplay>,
    main_cameras: Populated<(&MainCamera, &AffineTransform)>,
    main_queue: Res<MainQueue>,
) {
    let Some((_main_camera, main_camera_transform)) = main_cameras.iter().min_by_key(|(m, _)| **m) else {
        return;
    };

    let camera_chunk_position = BlockPosition::from(main_camera_transform.translation).to_chunk_position();
    if camera_chunk_position == chunk_grid_display.current_position {
        return;
    }

    chunk_grid_display.current_position = camera_chunk_position;
    main_queue.write_buffer(
        &chunk_grid_display.vertex_buffer, 
        0, 
        bytemuck::cast_slice(&ChunkGridDisplay::positions_relative(camera_chunk_position)),
    );
}

#[expect(clippy::too_many_arguments)]
pub fn draw_chunk_grid_display(
    chunk_grid_display: Res<ChunkGridDisplay>,
    camera_bind_group: Res<CameraBindGroup>,
    main_surface_texture: Res<MainSurfaceTexture>,
    main_device: Res<MainDevice>,
    main_queue: Res<MainQueue>,

    level_entity_lookup: Res<LevelEntityLookup>,
    main_cameras: Populated<(&MainCamera, &LevelOwned, &MainWorldCounterpart)>,
    depth_textures: Populated<&LevelDepthTexture>,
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
    let Ok(level_depth_texture) = depth_textures.get(level_entity) else {
        return;
    };

    let view = main_surface_texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = main_device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("draw_chunk_grid_display::encoder") });

    {
        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor { 
            label: Some("ChunkGridDisplay::render_pipeline pass"), 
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
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }), 
                stencil_ops: None,
            }), 
            timestamp_writes: None, 
            occlusion_query_set: None, 
            multiview_mask: None, 
        });

        render_pass.set_bind_group(0, Some(&camera_bind_group.bind_group), &[main_camera_buffer_offset as u32]);
        
        render_pass.set_vertex_buffer(0, chunk_grid_display.vertex_buffer.slice(..));
        
        render_pass.set_pipeline(&chunk_grid_display.pipeline);
        render_pass.draw(0..(chunk_grid_display.vertex_buffer.size() / size_of::<Vec4>() as u64) as u32, 0..1);
    }

    main_queue.submit([encoder.finish()]);
}