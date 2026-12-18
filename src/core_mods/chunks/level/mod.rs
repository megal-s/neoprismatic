use std::sync::atomic::{AtomicUsize, Ordering};

use bevy_ecs::{component::Component, entity::Entity, lifecycle::HookContext, query::Added, resource::Resource, system::{Commands, Res}, world::DeferredWorld};
use hashbrown::HashMap;
use neoprismatic_proc_macro::Deref;

use crate::{backend::ecs::{entity::{RenderWorldCounterpart, RenderWorldReplicated}, render::{MainDevice, MainSurfaceConfiguration}}, core_mods::chunks::level::render::LevelDepthTexture, replicate_components};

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
#[component(immutable, on_insert, on_discard)]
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

    /// Component on_insert lifecycle hook. Adds this to [`LevelEntityLookup`] and panics if it already exists.
    fn on_insert(mut world: DeferredWorld, context: HookContext) {
        if let Ok(entity_ref) = world.get_entity(context.entity)
        && let Some(level_id) = entity_ref.get::<Self>().map(|id| id.0)
        && let Some(_) = world.resource_mut::<LevelEntityLookup>().0.insert(level_id, context.entity) {
            panic!("Two levels with matching id present: {}", level_id);
        }
    }

    /// Component on_discard lifecycle hook. Removes this from [`LevelEntityLookup`].
    fn on_discard(mut world: DeferredWorld, context: HookContext) {
        if let Ok(entity_ref) = world.get_entity(context.entity)
        && let Some(level_id) = entity_ref.get::<Self>().map(|id| id.0) {
            world.resource_mut::<LevelEntityLookup>().0.remove(&level_id);
        }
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

replicate_components! {
    /// Replicates [`LevelId`]'s components to the render world and initializes level rendering components. 
    pub fn replicate_level_ids(
        main_world_query: Query<data: &LevelId, filter: Added<LevelId>>,
        main_world_removed_components: RemovedComponents<LevelId>,
        extra_render_world_params: (Res<MainDevice>, Res<MainSurfaceConfiguration>),
        insert: |render_world_commands: &mut Commands, _, render_world_counterpart: RenderWorldCounterpart, main_world_level_id: &LevelId, (main_device, main_surface_configuration): &mut (Res<MainDevice>, Res<MainSurfaceConfiguration>)| {
            if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(*render_world_counterpart.get()) {
                render_world_entity_commands
                    .insert(*main_world_level_id)
                    // TODO: this create the depth texture even if we dont need it, we should probably figure out a way to do this better.
                    .insert_if_new(LevelDepthTexture::new(main_surface_configuration.width, main_surface_configuration.height, main_device));
            }
        },
        remove: |render_world_commands: &mut Commands, _, render_world_counterpart: RenderWorldCounterpart, _| {
            if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(*render_world_counterpart.get()) {
                render_world_entity_commands
                    .remove::<LevelId>()
                    .remove::<LevelDepthTexture>();
            }
        },
    )
}

/// Id of the level this entity belongs to.
/// 
/// If the entity with this has [`RenderWorldReplicated`], a copy of this value will be replicated to the render world.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Deref)]
pub struct LevelOwned(pub usize);

impl From<LevelId> for LevelOwned {
    fn from(value: LevelId) -> Self {
        Self(value.0)
    }
}

replicate_components! {
    /// Replicates [`LevelOwned`] components to the render world.
    (clone_on_changed) pub fn replicate_level_owned(component: LevelOwned)
}
