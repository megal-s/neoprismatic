//! Ecs types/systems used to manage/differentiate entities.

use bevy_ecs::{component::Component, entity::Entity, lifecycle::{HookContext, RemovedComponents}, query::{Changed, Or, With, Without}, resource::Resource, schedule::SystemSet, system::{Commands, Query, ResMut}, world::DeferredWorld};
use neoprismatic_proc_macro::Deref;

use crate::backend::ecs::extract::{Extracted, ExtractedMut};

/// Syncs entity counterparts.
#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct SyncEntityCounterpartsSystem;

/// Wrapper type used to mark an entity as belonging to the main world.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deref)]
pub struct MainWorldEntity(pub Entity);

impl From<Entity> for MainWorldEntity {
    fn from(value: Entity) -> Self {
        Self(value)
    }
}

impl From<MainWorldEntity> for Entity {
    fn from(value: MainWorldEntity) -> Self {
        value.0
    }
}

/// Wrapper type used to mark an entity as belonging to the render world.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Deref)]
pub struct RenderWorldEntity(pub Entity);

impl From<Entity> for RenderWorldEntity {
    fn from(value: Entity) -> Self {
        Self(value)
    }
}

impl From<RenderWorldEntity> for Entity {
    fn from(value: RenderWorldEntity) -> Self {
        value.0
    }
}

/// Marker component to indicate this entity should be replicated to the render world.
/// 
/// This will not create an entity with a matching [`Entity`].
/// You may find this entity's counterpart via [`RenderWorldCounterpart`].
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
#[component(on_remove)]
pub struct RenderWorldReplicated;

impl RenderWorldReplicated {
    /// Component on_remove lifecycle hook. Ensures [`RenderWorldCounterpart`] is removed alongside this.
    fn on_remove(mut world: DeferredWorld, context: HookContext) {
        if let Ok(mut entity_commands) = world.commands().get_entity(context.entity) {
            entity_commands.remove::<RenderWorldCounterpart>();
        }
    }
}

/// Component that holds the render world counterpart to this entity.
/// 
/// Not to be confused with [`RenderWorldCounterpart`], this component should be used in the main world.
#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[require(RenderWorldReplicated)]
pub struct RenderWorldCounterpart(RenderWorldEntity);

impl RenderWorldCounterpart {
    /// Returns the render world counterpart to this entity.
    pub fn get(self) -> RenderWorldEntity {
        self.0
    }
}

impl From<RenderWorldCounterpart> for RenderWorldEntity {
    fn from(value: RenderWorldCounterpart) -> Self {
        value.0
    }
}

impl From<RenderWorldCounterpart> for Entity {
    fn from(value: RenderWorldCounterpart) -> Self {
        value.0.0
    }
}

/// Component that holds the main world counterpart to this entity.
/// 
/// Not to be confused with [`RenderWorldCounterpart`], this component should be used in the render world.
#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[component(immutable)]
pub struct MainWorldCounterpart(MainWorldEntity);

impl MainWorldCounterpart {
    /// Returns the main world counterpart to this entity.
    pub fn get(self) -> MainWorldEntity {
        self.0
    }
}

impl From<MainWorldCounterpart> for MainWorldEntity {
    fn from(value: MainWorldCounterpart) -> Self {
        value.0
    }
}

impl From<MainWorldCounterpart> for Entity {
    fn from(value: MainWorldCounterpart) -> Self {
        value.0.0
    }
}

/// Private resource used to track entity counterparts that need to be removed/updated in response to an entity being despawned whilst still having a HiddenCounterpart.
#[derive(Resource, Default, Debug)]
pub(crate) struct DespawnedCounterparts(pub Vec<Entity>);

/// Private component used to hold a duplicate of the render/main world entity held by [`RenderWorldCounterpart`]/[`MainWorldCounterpart`].
#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[component(on_despawn)]
pub(crate) struct HiddenCounterpart(pub Entity);

impl HiddenCounterpart {
    /// Component on_despawn lifecycle hook. Ensures counterparts are updated correctly when an entity holding a [`HiddenCounterpart`] is despawned.
    pub fn on_despawn(mut world: DeferredWorld, context: HookContext) {
        if let Ok(entity_ref) = world.get_entity(context.entity)
        && let Some(hidden_counterpart_entity) = entity_ref.get::<Self>().map(|c| c.0) 
        && let Some(mut despawned_counterparts) = world.get_resource_mut::<DespawnedCounterparts>() {
            despawned_counterparts.0.push(hidden_counterpart_entity);
        }
    }
}

/// Syncs main/render world counterparts.
/// 
/// Because [`HiddenCounterpart`] is pub(crate) this must be too.
#[expect(clippy::type_complexity)]
#[expect(clippy::too_many_arguments)]
pub(crate) fn sync_entity_counterparts(
    mut render_world_commands: Commands,
    render_world_removed: Query<&HiddenCounterpart, Without<MainWorldCounterpart>>,
    mut render_world_despawned: ResMut<DespawnedCounterparts>,

    mut main_world_commands: ExtractedMut<Commands>,
    main_world_has_counterpart: ExtractedMut<Query<(&mut RenderWorldCounterpart, &mut HiddenCounterpart), With<RenderWorldReplicated>>>,
    main_world_needs_counterpart: Extracted<Query<Entity, (With<RenderWorldReplicated>, Without<RenderWorldCounterpart>)>>,
    main_world_removed: Extracted<Query<(Entity, &HiddenCounterpart), Without<RenderWorldCounterpart>>>,
    mut main_world_despawned: ExtractedMut<ResMut<DespawnedCounterparts>>,
) {
    // Render world entities that have had their MainWorldCounterpart component removed but still exist within the world.
    //
    // This shouldnt actually ever have any entries but we'll protect against it anyways in case a mod is doing some weird stuff.
    render_world_removed.into_iter().for_each(|hidden_main_world_counterpart| {
        if main_world_has_counterpart.contains(hidden_main_world_counterpart.0) {
            main_world_commands.entity(hidden_main_world_counterpart.0).remove::<(RenderWorldCounterpart, HiddenCounterpart)>();
        }
    });

    // Render world entities that have despawned whilst still having their HiddenCounterpart component.
    //
    // When despawning render world entities via this system we should always remove the HiddenCounterpart beforehand to prevent false positives.
    render_world_despawned.0.iter().for_each(|main_world_counterpart| {
        if main_world_has_counterpart.contains(*main_world_counterpart) {
            main_world_commands.entity(*main_world_counterpart).remove::<(RenderWorldCounterpart, HiddenCounterpart)>();
        }
    });
    render_world_despawned.0.clear();

    // Main world entities that have had their RenderWorldReplicated and/or their RenderWorldCounterpart component(s) removed.
    main_world_removed.into_iter().for_each(|(main_world_entity, hidden_render_world_counterpart)| {
        if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(hidden_render_world_counterpart.0) {
            // Remove hidden counterpart component first to prevent it's on_despawn lifecycle hook from triggering.
            render_world_entity_commands.remove::<HiddenCounterpart>();
            render_world_entity_commands.despawn();
        }
        main_world_commands.entity(main_world_entity).remove::<HiddenCounterpart>();
    });

    // Main world entities that have a RenderWorldReplicated component but dont currently have a RenderWorldCounterpart component.
    //
    // This doesn't account for the entity having a HiddenComponent so this can run for entities that have just had their previous render world counterpart despawned in the loop above.
    main_world_needs_counterpart.into_iter().for_each(|main_world_entity| {
        let render_world_entity = render_world_commands.spawn((
            MainWorldCounterpart(MainWorldEntity(main_world_entity)),
            HiddenCounterpart(main_world_entity),
        )).id();
        main_world_commands.entity(main_world_entity).insert((
            RenderWorldCounterpart(RenderWorldEntity(render_world_entity)),
            HiddenCounterpart(render_world_entity),
        ));
    });

    // Main world entities that have despawned whilst still having their HiddenCounterpart component.
    main_world_despawned.0.iter().for_each(|render_world_entity| {
        if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(*render_world_entity) {
            // Remove hidden counterpart component first to prevent it's on_despawn lifecycle hook from triggering.
            render_world_entity_commands.remove::<HiddenCounterpart>();
            render_world_entity_commands.despawn();
        }
    });
    main_world_despawned.0.clear();
}

/// Trait for creating an instance this component's a main world counterpart.
/// 
/// Implementing [`FromCounterpartRef`] on any type `T` will also implement [`AsCounterpart<T>`] on `<T as FromCounterpartRef>::Src`, thus it is generally preferred you implement [`FromCounterpartRef`].<br>
/// Prefer using [`AsCounterpart`] over [`FromCounterpartRef`] when specifying trait bounds to ensure types that only implement [`AsCounterpart`] can be used as well.
/// 
/// See [`create_component_counterparts`] for a way to apply this when needed.
pub trait FromCounterpartRef: Component {
    type Src: Component;

    /// Creates an instance of this from a reference to `Src`.
    fn from_counterpart(source: &Self::Src, main_world_entity: MainWorldEntity, render_world_entity: RenderWorldEntity) -> Self;
}

/// Trait for creating a render world counterpart of this component.
/// 
/// Implementing [`FromCounterpartRef`] on any type `T` will also implement [`AsCounterpart<T>`] on `<T as FromCounterpartRef>::Src`, thus it is generally preferred you implement [`FromCounterpartRef`].<br>
/// Prefer using [`AsCounterpart`] over [`FromCounterpartRef`] when specifying trait bounds to ensure types that only implement [`AsCounterpart`] can be used as well.
/// 
/// See [`create_component_counterparts`] for a way to apply this when needed.
pub trait AsCounterpart<Dst: Component>: Component {
    /// Creates an instance of Dst from a reference to this.
    fn as_counterpart(&self, main_world_entity: MainWorldEntity, render_world_entity: RenderWorldEntity) -> Dst;
}

impl<T: FromCounterpartRef> AsCounterpart<T> for T::Src {
    fn as_counterpart(&self, main_world_entity: MainWorldEntity, render_world_entity: RenderWorldEntity) -> T {
        T::from_counterpart(self, main_world_entity, render_world_entity)
    }
}

// TODO: consider implementing derive macro for cloning Src and running From<&Src>.
/// Extracts components of type `Src` and inserts a component of type `Dst` onto their [`RenderWorldCounterpart`].
/// 
/// This **MUST** be run after [`SyncEntityCounterpartsSystem`] to function correctly.
#[expect(clippy::type_complexity)]
pub fn create_component_counterparts<Src, Dst>(
    mut commands: Commands,
    main_world_components: Extracted<Query<(Entity, &RenderWorldCounterpart, &Src), Or<(Changed<Src>, Changed<RenderWorldCounterpart>)>>>,
    render_world_counterparts: Extracted<Query<&RenderWorldCounterpart>>,
    mut removed_main_world_components: ExtractedMut<RemovedComponents<Src>>,
) 
where 
    Src: Component + AsCounterpart<Dst>,
    Dst: Component,
{
    removed_main_world_components.read().for_each(|main_world_entity| {
        if let Ok(render_world_counterpart) = render_world_counterparts.get(main_world_entity)
        && let Ok(mut render_world_entity_ref) = commands.get_entity(*render_world_counterpart.get()) {
            render_world_entity_ref.remove::<Dst>();
        }
    });
    main_world_components.into_iter().for_each(|(main_world_entity, render_world_counterpart, source)| {
        if let Ok(mut render_world_entity_ref) = commands.get_entity(*render_world_counterpart.get()) {
            render_world_entity_ref.insert(source.as_counterpart(MainWorldEntity(main_world_entity), render_world_counterpart.get()));
        }
    });
}