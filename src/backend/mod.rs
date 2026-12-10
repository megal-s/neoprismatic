use std::env;

use winit::event_loop::EventLoop;

use crate::backend::{modloader::ModLoader, prismatic::{GameState, Prismatic}};

pub mod modloader;

// TODO: add a module with rendering for the modloader/main menu
pub mod ecs_extract;
pub mod ecs_input;
pub mod ecs_render;
pub mod ecs_entity;
pub mod identifier;
pub mod prismatic;
pub mod transform;

pub fn init() -> anyhow::Result<()> {
    let bin_dir = env::current_exe()?;
    let root_dir = bin_dir.parent().ok_or(anyhow::anyhow!("Binary path missing parent"))?;
    
    let mut prismatic = Prismatic {
        main_window_state: Default::default(),
        bevy_app: Default::default(),
        
        modloader: Box::into_raw(Box::new(ModLoader::new(root_dir.to_path_buf()))),
        game_state: GameState::default(),

        root_dir: root_dir.to_path_buf(),
    };
    EventLoop::new()?.run_app(&mut prismatic)?;
    Ok(())
}