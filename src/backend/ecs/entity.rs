//! Ecs types/systems used to manage/differentiate entities.

use bevy_ecs::{component::Component, entity::Entity, lifecycle::HookContext, query::{With, Without}, resource::Resource, schedule::SystemSet, system::{Commands, Query, ResMut}, world::DeferredWorld};
use neoprismatic_proc_macro::Deref;

use crate::backend::ecs::extract::ExtractedMut;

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
pub(crate) fn sync_entity_counterparts(
    mut render_world_commands: Commands,
    render_world_removed: Query<&HiddenCounterpart, Without<MainWorldCounterpart>>,
    mut render_world_despawned: ResMut<DespawnedCounterparts>,

    ExtractedMut((
        mut main_world_commands,
        main_world_has_counterpart, 
        main_world_needs_counterpart,
        main_world_removed,
        mut main_world_despawned,
    )): ExtractedMut<(
        Commands,
        Query<(&mut RenderWorldCounterpart, &mut HiddenCounterpart), With<RenderWorldReplicated>>,
        Query<Entity, (With<RenderWorldReplicated>, Without<RenderWorldCounterpart>)>,
        Query<(Entity, &HiddenCounterpart), Without<RenderWorldCounterpart>>,
        ResMut<DespawnedCounterparts>,
    )>,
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

/// Macro that will generate a system for inserting/removing components on an entity's RenderWorldCounterpart.
/// 
/// Systems generated by this macro should be run *after* [`SyncEntityCounterpartsSystem`].
/// 
/// **Example A**
/// ```
/// replicate_components! {
///     /// Creates a clone of Foo on RenderWorldCounterpart whenever the value of Foo changes in the main world.
///     fn replicate_foo_changes(
///         main_world_query: Query<data: &Foo, filter: Changed<Foo>>,
///         main_world_removed_components: RemovedComponents<Foo>,
///         insert: |render_world_commands: &mut Commands, _main_world_entity, render_world_counterpart: RenderWorldCounterpart, query_data: &Foo| {
///             if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(*render_world_counterpart.get()) {
///                 let foo = query_data;
///             
///                 render_world_entity_commands.insert(query_data.clone());
///             }
///         },
///         remove: |render_world_commands: &mut Commands, _main_world_entity, render_world_counterpart: RenderWorldCounterpart| {
///             if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(*render_world_counterpart.get()) {
///                 render_world_entity_commands.remove::<Foo>();
///             }
///         },
///     )
/// }
/// ```
/// 
/// **Example B**
/// ```
/// replicate_components! {
///     /// Creates set of components on RenderWorldCounterpart and access resources from both worlds when we first add Foo.
///     pub fn replicate_foo_addition(
///         main_world_query: Query<data: &Foo, filter: Added<Foo>>,
///         main_world_removed_components: RemovedComponents<Foo>,
///         // Optional, allows system params in the render world.
///         extra_render_world_params: Res<MainDevice>,
///         // Optional, allows system params extracted from the main world.
///         extra_main_world_params: ResMut<Counter>,
///         insert: |render_world_commands: &mut Commands, _main_world_entity, render_world_counterpart: RenderWorldCounterpart, query_data: &Foo, extra_render_world_params: &mut Res<MainDevice>, mut extra_main_world_params: &mut ResMut<Counter>| {
///             if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(*render_world_counterpart.get()) {
///                 let foo = query_data;
///                 let main_device = extra_render_world_params;
///                 let mut counter = extra_main_world_commands;
///     
///                 render_world_entity_commands
///                     .insert(FooRenderPipeline::new(&main_device))
///                     .insert(FooBindGroup::new(foo, &main_device));
///                 
///                 counter.increment();
///             }
///         },
///         remove: |render_world_commands: &mut Commands, _main_world_entity, render_world_counterpart: RenderWorldCounterpart, _extra_render_world_params, _extra_main_world_params| {
///             if let Ok(mut render_world_entity_commands) = render_world_commands.get_entity(*render_world_counterpart.get()) {
///                 render_world_entity_commands
///                     .remove::<FooRenderPipeline>()
///                     .remove::<FooBindGroup>();
///             }
///         },
///     )
/// }
/// ```
/// 
/// **Example C**
/// ```
/// replicate_components!(
///     /// Creates Bar from Foo and inserts it onto RenderWorldCounterpart whenever Foo changes.
///     (simple) fn replicate_foo_changes_to_bar (
///         main_world_query: Query<data: &Foo, filter: Changed<Foo>>,
///         main_world_removed_components: RemovedComponents<Foo>,
///         insert: |render_entity_commands: mut EntityCommands<'_>, query_data: &Foo| { 
///             let foo = query_data;
///             render_entity_commands.insert(Bar::from(*foo)); 
///         }
///         remove: |render_entity_commands: mut EntityCommands<'_>| {
///             render_entity_commands.remove::<Bar>();
///         }
///     )
/// )
/// ```
/// 
/// **Example D**
/// ```
/// replicate_components! {
///     /// Clones Foo onto RenderWorldCounterpart whenever Foo changes.
///     (clone_on_changed) fn replicate_foo_changes(component: Foo)
/// }
/// ```
#[macro_export]
macro_rules! replicate_components {
    (
        $(#[$func_attr:meta])*
        $v:vis fn $name:ident (
            main_world_query: Query< data: $query_data:ty $(, super_filter: $query_super_filter:ty)? $(, filter: $query_filter:ty)? >, 
            main_world_removed_components: RemovedComponents< $removed_component_type:ty >,
            $(extra_render_world_params: $rw_params:ty ,)?
            $(extra_main_world_params: $mw_params:ty ,)?
            insert: $insert_block:expr,
            remove: $remove_block:expr $(,)?
        )
    ) => {
        $(#[$func_attr])*
        $v fn $name(
            mut render_world_commands: bevy_ecs::system::Commands,
            $crate::backend::ecs::extract::ExtractedMut((
                main_world_components,
                render_world_counterparts,
                mut main_world_removed_components,
                $(mut $crate::replicate_components!(__maybe_ident extra_main_world_params $mw_params))?
            )): $crate::backend::ecs::extract::ExtractedMut<(
                bevy_ecs::system::Query<
                    (
                        bevy_ecs::entity::Entity, 
                        &$crate::backend::ecs::entity::RenderWorldCounterpart, 
                        $query_data
                    ), 
                    (
                        bevy_ecs::query::Or<(
                            bevy_ecs::query::Changed<$crate::backend::ecs::entity::RenderWorldCounterpart>,
                            $($query_filter)?
                        )>,
                        $($query_super_filter)?
                    ),
                >,
                bevy_ecs::system::Query<&$crate::backend::ecs::entity::RenderWorldCounterpart>,
                bevy_ecs::lifecycle::RemovedComponents<$removed_component_type>,
                $($mw_params)?
            )>,
            $(mut extra_render_world_params: $rw_params)?
        ) {
            main_world_removed_components.read().for_each(|main_world_entity| {
                if let Ok(render_world_counterpart) = render_world_counterparts.get(main_world_entity) {
                    $remove_block(
                        &mut render_world_commands, 
                        $crate::backend::ecs::entity::MainWorldEntity(main_world_entity),
                        *render_world_counterpart,
                        
                        $(&mut $crate::replicate_components!(__maybe_ident extra_render_world_params $rw_params), )?
                        $(&mut $crate::replicate_components!(__maybe_ident extra_main_world_params $mw_params), )?
                    )
                }
            });
            main_world_components.into_iter().for_each(|(main_world_entity, render_world_counterpart, query_data)| {
                $insert_block(
                    &mut render_world_commands, 
                    $crate::backend::ecs::entity::MainWorldEntity(main_world_entity),
                    *render_world_counterpart,
                    query_data,
                    
                    $(&mut $crate::replicate_components!(__maybe_ident extra_render_world_params $rw_params), )?
                    $(&mut $crate::replicate_components!(__maybe_ident extra_main_world_params $mw_params), )?
                )
            });
        }
    };

    (
        $(#[$func_attr:meta])*
        (clone_on_added) $v:vis fn $name:ident ( component: $component:ty $(,)? )
    ) => {
        $crate::replicate_components!(
            $(#[$func_attr])*
            (simple) $v fn $name (
                main_world_query: Query<data: &$component, filter: bevy_ecs::system::Added<$component>>,
                main_world_removed_components: RemovedComponents<$component>,
                insert: |mut ent_cmd: bevy_ecs::system::EntityCommands<'_>, value: &$component| { ent_cmd.insert(value.clone()); },
                remove: |mut ent_cmd: bevy_ecs::system::EntityCommands<'_>| { ent_cmd.remove::<$component>(); },
            )
        );
    };
    (
        $(#[$func_attr:meta])*
        (clone_on_changed) $v:vis fn $name:ident ( component: $component:ty $(,)? )
    ) => {
        $crate::replicate_components!(
            $(#[$func_attr])*
            (simple) $v fn $name (
                main_world_query: Query<data: &$component, filter: bevy_ecs::query::Changed<$component>>,
                main_world_removed_components: RemovedComponents<$component>,
                insert: |mut ent_cmd: bevy_ecs::system::EntityCommands<'_>, value: &$component| { ent_cmd.insert(value.clone()); },
                remove: |mut ent_cmd: bevy_ecs::system::EntityCommands<'_>| { ent_cmd.remove::<$component>(); },
            )
        );
    };
    (
        $(#[$func_attr:meta])*
        (simple) $v:vis fn $name:ident ( 
            main_world_query: Query< data: $query_data:ty $(, super_filter: $query_super_filter:ty)? $(, filter: $query_filter:ty)? >, 
            main_world_removed_components: RemovedComponents< $removed_component_type:ty >,
            insert: $insert_block:expr,
            remove: $remove_block:expr $(,)?
        )
    ) => {
        $crate::replicate_components!(
            $(#[$func_attr])*
            $v fn $name (
                main_world_query: Query<data: $query_data $(, super_filter: $query_super_filter)? $(, filter: $query_filter)?>,
                main_world_removed_components: RemovedComponents<$removed_component_type>,
                insert: |cmd: &mut bevy_ecs::system::Commands, _, ent: $crate::backend::ecs::entity::RenderWorldCounterpart, query_data: $query_data| {
                    if let Ok(ent_cmd) = cmd.get_entity(*ent.get()) {
                        $insert_block(ent_cmd, query_data);
                    }
                },
                remove: |cmd: &mut bevy_ecs::system::Commands, _, ent: $crate::backend::ecs::entity::RenderWorldCounterpart| {
                    if let Ok(ent_cmd) = cmd.get_entity(*ent.get()) {
                        $remove_block(ent_cmd);
                    }
                }
            )
        );
    };

    // Arm used to define ident for optionally specified types.
    (__maybe_ident $name:ident $type:ty) => { $name };
}