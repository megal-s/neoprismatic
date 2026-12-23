use std::sync::atomic::{AtomicU64, Ordering};

use bevy_app::App as BevyApp;
use bevy_ecs::{component::Component, entity::Entity, lifecycle::HookContext, query::Added, resource::Resource, schedule::IntoScheduleConfigs, system::{Commands, Res}, world::DeferredWorld};
use hashbrown::HashMap;
use neoprismatic_proc_macro::Deref;

use crate::{backend::{ecs::{entity::{RenderWorldCounterpart, RenderWorldReplicated, SyncEntityCounterpartsSystem}, extract::Extract, render::{MainDevice, MainSurfaceConfiguration, Render, RenderAppLabel, RenderSystems}}, identifier::IdStr, modloader::{LoadingMod, ModLoaderContext, SemVer, entry::HardcodedModEntry}}, core_mods::{AUTHORS, CREDIT, CURRENT_API_VER, ICON, LICENSE, MOD_ID_LEVEL, SOURCE, level::render::{LevelDepthTexture, recreate_level_depth_textures}}, replicate_components};

pub mod render;

pub const CORE_LEVEL_DETAILS: HardcodedModEntry = HardcodedModEntry {
    mod_id: IdStr::try_new_const(MOD_ID_LEVEL).unwrap(),
    source_id: SOURCE,
    mod_version: SemVer::V1,
    api_version: CURRENT_API_VER,
    license: LICENSE,
    name: "Prismatic Core: Level",
    author: AUTHORS,
    credit: CREDIT,
    description: Some("Adds levels to the game, which act like dimensions/sub-worlds."),
    icon: ICON,
    dependencies: &[],
    location: MOD_ID_LEVEL,
};

pub fn on_load(_context: &ModLoaderContext, _loading_mod: &LoadingMod, bevy_app: &mut BevyApp) -> anyhow::Result<()> {
    // Reset next level id.
    NEXT_LEVEL_ID.store(0, Ordering::SeqCst);
    
    bevy_app
        .init_resource::<LevelEntityLookup>()
        .sub_app_mut(RenderAppLabel)
            .init_resource::<LevelEntityLookup>()
            // TODO: put this into a set.
            .add_systems(Render, recreate_level_depth_textures.run_if(MainSurfaceConfiguration::dimensions_changed).in_set(RenderSystems::Prepare))
            .add_systems(Extract, (
                replicate_level_ids.after(SyncEntityCounterpartsSystem),
                replicate_level_owned.after(SyncEntityCounterpartsSystem),
            ));
    
    Ok(())
}

/// Next level id.
pub(crate) static NEXT_LEVEL_ID: AtomicU64 = AtomicU64::new(0);

/// Lookup used to get id's associated with a given entity.
/// 
/// The entities stored within this resource are those from the world it was accessed from.
#[derive(Resource, Default, Debug)]
pub struct LevelEntityLookup(HashMap<u64, Entity>);

impl LevelEntityLookup {
    pub fn get(&self) -> &HashMap<u64, Entity> {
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
pub struct LevelId(u64);

impl LevelId {
    /// Creates a new level id.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the held id.
    pub fn get(&self) -> u64 {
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
        if next == u64::MAX {
            panic!("Reached maximum number of levels possible {}", u64::MAX);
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
pub struct LevelOwned(pub u64);

impl From<LevelId> for LevelOwned {
    fn from(value: LevelId) -> Self {
        Self(value.0)
    }
}

replicate_components! {
    /// Replicates [`LevelOwned`] components to the render world.
    (clone_on_changed) pub fn replicate_level_owned(component: LevelOwned)
}
