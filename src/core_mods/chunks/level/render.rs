use bevy_ecs::{component::Component, system::{Populated, Res}};

use crate::backend::ecs::render::{MainDevice, MainSurfaceConfiguration};

/// Depth texture to use when rendering a level.
#[derive(Component, Debug)]
pub struct LevelDepthTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
}

impl LevelDepthTexture {
    /// The texture format used for all depth textures.
    pub const TEXTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

    /// Creates a new depth texture.
    pub fn new(width: u32, height: u32, device: &wgpu::Device) -> Self {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Render level depth texture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Self::TEXTURE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });

        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        Self {
            texture,
            view,
        }
    }
}

/// Recreates [`LevelDepthTexture`]s to match the current [`MainSurfaceConfiguration`].
pub fn recreate_level_depth_textures(
    level_depth_textures: Populated<&mut LevelDepthTexture>,
    main_surface_config: Res<MainSurfaceConfiguration>,
    main_device: Res<MainDevice>,
) {
    level_depth_textures.into_iter().for_each(|depth_texture| {
        *depth_texture.into_inner() = LevelDepthTexture::new(main_surface_config.width, main_surface_config.height, &main_device);
    });
}