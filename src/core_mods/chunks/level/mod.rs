use std::sync::atomic::{AtomicUsize, Ordering};

use bevy_ecs::{component::Component, entity::Entity, lifecycle::HookContext, resource::Resource, world::DeferredWorld};
use hashbrown::HashMap;
use neoprismatic_proc_macro::Deref;

use crate::{backend::ecs::{entity::{FromCounterpartRef, RenderWorldReplicated}, render::{MainDevice, MainSurfaceConfiguration}}, core_mods::chunks::level::render::LevelDepthTexture};

pub mod render;

/// Next level id.
pub(crate) static NEXT_LEVEL_ID: AtomicUsize = AtomicUsize::new(0);

/// Lookup used to get id's associated with a given entity.
/// 
/// The entities stored within this resource are those from the world it was accessed from.
#[derive(Resource, Default, Debug)]
pub struct LevelEntityLookup(HashMap<usize, Entity>);

impl LevelEntityLookup {
    pub fn get(&self) -> &HashMap<usize, Entity> {
        &self.0
    }

    pub fn lookup(&self, id: LevelOwned) -> Option<Entity> {
        self.0.get(&id.0).copied()
    }
}

/// Id used for a level.
/// 
/// This should be unique such that only one entity with this level id exists in each world at a time.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Deref)]
#[require(RenderWorldReplicated)]
#[component(immutable)]
pub struct LevelId(usize);

impl LevelId {
    /// Creates a new level id.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the held id.
    pub fn get(&self) -> usize {
        self.0
    }

    /// Component on_add lifecycle hook run only in the render world. Adds other components related to rendering.
    pub(crate) fn on_add_render(mut world: DeferredWorld, context: HookContext) {
        let main_device = world.resource::<MainDevice>();
        let main_surface_configuration = world.resource::<MainSurfaceConfiguration>();

        let level_depth_texture = LevelDepthTexture::new(
            main_surface_configuration.width, 
            main_surface_configuration.height, 
            main_device,
        );
        
        if let Ok(mut level_entity_commands) = world.commands().get_entity(context.entity) {
            level_entity_commands.insert((
                level_depth_texture,
            ));
        }
    }

    /// Component on_insert lifecycle hook. Adds this to [`LevelEntityLookup`] and panics if it already exists.
    pub(crate) fn on_insert_common(mut world: DeferredWorld, context: HookContext) {
        if let Ok(entity_ref) = world.get_entity(context.entity)
        && let Some(level_id) = entity_ref.get::<Self>().map(|id| id.0)
        && let Some(_) = world.resource_mut::<LevelEntityLookup>().0.insert(level_id, context.entity) {
            panic!("Two levels with matching id present: {}", level_id);
        }
    }

    /// Component on_remove lifecycle hook. Removes this from [`LevelEntityLookup`].
    pub(crate) fn on_remove_common(mut world: DeferredWorld, context: HookContext) {
        if let Ok(entity_ref) = world.get_entity(context.entity)
        && let Some(level_id) = entity_ref.get::<Self>().map(|id| id.0) {
            world.resource_mut::<LevelEntityLookup>().0.remove(&level_id);
        }
    }

    /// Component on_remove lifecycle hook run only in the render world. Removes other components related to rendering.
    pub(crate) fn on_remove_render(mut world: DeferredWorld, context: HookContext) {
        if let Ok(mut level_entity_commands) = world.commands().get_entity(context.entity) {
            level_entity_commands.remove::<(
                LevelDepthTexture,
            )>();
        }

        // Call original on_remove hook.
        Self::on_remove_common(world, context);
    }
}

impl Default for LevelId {
    fn default() -> Self {
        let next = NEXT_LEVEL_ID.fetch_add(1, Ordering::SeqCst);
        if next == usize::MAX {
            panic!("Reached maximum number of levels possible {}", usize::MAX);
        }
        Self(next)
    }
}

impl FromCounterpartRef for LevelId {
    type Src = Self;

    fn from_counterpart(source: &Self::Src, _main_world_entity: crate::backend::ecs::entity::MainWorldEntity, _render_world_entity: crate::backend::ecs::entity::RenderWorldEntity) -> Self {
        *source
    }
}

/// Id of the level this entity belongs to.
/// 
/// If the entity with this has [`RenderWorldReplicated`], a copy of this value will be replicated to the render world.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Deref)]
pub struct LevelOwned(pub usize);

impl FromCounterpartRef for LevelOwned {
    type Src = Self;

    fn from_counterpart(source: &Self::Src, _main_world_entity: crate::backend::ecs::entity::MainWorldEntity, _render_world_entity: crate::backend::ecs::entity::RenderWorldEntity) -> Self {
        *source
    }
}