//! Ecs types used to help with extracting data from the main app to sub-apps.

use std::mem;

use bevy_ecs::{change_detection::Tick, resource::Resource, schedule::ScheduleLabel, system::{ReadOnlySystemParam, Res, ResMut, SystemAccess, SystemMeta, SystemParam, SystemParamItem, SystemParamValidationError, SystemState}, world::{DeferredWorld, World, unsafe_world_cell::UnsafeWorldCell}};
use neoprismatic_proc_macro::{Deref, DerefMut};

/// Schedule used for the extract stage of the render sub-app.
#[derive(ScheduleLabel, Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Extract;

/// [`World`] swapped out with the main app's world during render sub-app extraction.
#[derive(Resource, Default)]
pub(crate) struct ExtractionWorld(pub World);

/// [`World`] extracted from the main app. Only available during render sub-app extraction.
#[derive(Resource, Default)]
pub(crate) struct ExtractedWorld(pub World);

/// System param that allows immutable access to other system params from the [`ExtractedWorld`] during [`Extract`].<br>
/// *[`ExtractedWorld`] will always be the main world if present in the render world.* 
/// 
/// Will fail validation if [`ExtractedWorld`] is not present or if wrapped system param would fail.
#[derive(Deref)]
pub struct Extracted<'w, 's, P: ReadOnlySystemParam + 'static>(pub SystemParamItem<'w, 's, P>);

impl<'w, 's, P: ReadOnlySystemParam + 'static> Extracted<'w, 's, P> {
    pub fn into_inner(self) -> SystemParamItem<'w, 's, P> {
        self.0
    }
}

unsafe impl<P: ReadOnlySystemParam + 'static> ReadOnlySystemParam for Extracted<'_, '_, P> {}
unsafe impl<P: ReadOnlySystemParam + 'static> SystemParam for Extracted<'_, '_, P> {
    type State = ExtractedState<P>;
    type Item<'w, 's> = Extracted<'w, 's, P>;

    fn init_state(world: &mut World) -> Self::State {
        let mut extracted_world = world.resource_mut::<ExtractedWorld>();
        ExtractedState {
            param_system_state: SystemState::new(&mut extracted_world.0),
            extracted_world_state: Res::<ExtractedWorld>::init_state(world),
        }
    }
    
    fn init_access(
        state: &Self::State,
        system_meta: &mut SystemMeta,
        system_access: &mut SystemAccess,
        world: &mut World,
    ) {
        Res::<ExtractedWorld>::init_access(
            &state.extracted_world_state, 
            system_meta, 
            system_access, 
            world,
        );
    }
    
    unsafe fn get_param<'w, 's>(
        state: &'s mut Self::State,
        system_meta: &SystemMeta,
        world: UnsafeWorldCell<'w>,
        change_tick: Tick,
    ) -> Result<Self::Item<'w, 's>, SystemParamValidationError> {
        let extracted_world: &'w ExtractedWorld = unsafe { Res::<ExtractedWorld>::get_param(&mut state.extracted_world_state, system_meta, world, change_tick) }?.into_inner();
        Ok(Extracted(state.param_system_state.get(&extracted_world.0)?))
    }

    fn apply(state: &mut Self::State, _system_meta: &SystemMeta, world: &mut World) {
        let mut extracted_world = world.resource_mut::<ExtractedWorld>();
        state.param_system_state.apply(&mut extracted_world.0);
    }

    fn queue(state: &mut Self::State, _system_meta: &SystemMeta, mut world: DeferredWorld) {
        if !state.param_system_state.meta().has_deferred() {
            return;
        }
        let param_meta = state.param_system_state.meta().clone();
        let mut extracted_world_state = world.resource_mut::<ExtractedWorld>();
        // Queue into extracted world buffer.
        unsafe { P::queue(state.param_system_state.param_state_mut(), &param_meta, extracted_world_state.0.as_unsafe_world_cell().into_deferred()); }
        // Ensure main world is flushed when the render world is.
        world.commands().queue(|render_world: &mut World| {
            render_world.resource_mut::<ExtractedWorld>().0.flush();
        });
    }
}

pub struct ExtractedState<P: SystemParam + 'static> {
    param_system_state: SystemState<P>,
    extracted_world_state: <Res<'static, ExtractedWorld> as SystemParam>::State,
}

// TODO: make all systems using ExtractedMut that can check their conditions using Extracted beforehand do so before actually running and taking exclusive access to ExtractedMut.
/// System param that allows mutable access to other system params from the [`ExtractedWorld`] during [`Extract`].<br>
/// *[`ExtractedWorld`] will always be the main world if present in the render world.* 
/// 
/// Effectively equivalent to having mutable access to the extracted world, [`ExtractedMut`] cannot be run in parallel with any other system that has itself or [`Extracted`], 
/// and only one [`ExtractedMut`] may be present per system.
/// 
/// Will fail validation if [`ExtractedWorld`] is not present or if wrapped system param would fail.
#[derive(Deref, DerefMut)]
pub struct ExtractedMut<'w, 's, P: SystemParam + 'static>(pub SystemParamItem<'w, 's, P>);

impl<'w, 's, P: SystemParam + 'static> ExtractedMut<'w, 's, P> {
    pub fn into_inner(self) -> SystemParamItem<'w, 's, P> {
        self.0
    }
}

unsafe impl<P: SystemParam + 'static> SystemParam for ExtractedMut<'_, '_, P> {
    type State = ExtractedMutState<P>;
    type Item<'w, 's> = ExtractedMut<'w, 's, P>;

    fn init_state(world: &mut World) -> Self::State {
        let mut extracted_world = world.resource_mut::<ExtractedWorld>();
        ExtractedMutState {
            param_system_state: SystemState::new(&mut extracted_world.0),
            extracted_world_state: ResMut::<ExtractedWorld>::init_state(world),
        }
    }
    
    fn init_access(
        state: &Self::State,
        system_meta: &mut SystemMeta,
        system_access: &mut SystemAccess,
        world: &mut World,
    ) {
        ResMut::<ExtractedWorld>::init_access(
            &state.extracted_world_state, 
            system_meta, 
            system_access, 
            world,
        );
    }
    
    unsafe fn get_param<'w, 's>(
        state: &'s mut Self::State,
        system_meta: &SystemMeta,
        world: UnsafeWorldCell<'w>,
        change_tick: Tick,
    ) -> Result<Self::Item<'w, 's>, SystemParamValidationError> {
        let extracted_world: &'w mut ExtractedWorld = unsafe { ResMut::<ExtractedWorld>::get_param(&mut state.extracted_world_state, system_meta, world, change_tick) }?.into_inner();
        Ok(ExtractedMut(state.param_system_state.get_mut(&mut extracted_world.0)?))
    }

    fn apply(state: &mut Self::State, _system_meta: &SystemMeta, world: &mut World) {
        let mut extracted_world = world.resource_mut::<ExtractedWorld>();
        state.param_system_state.apply(&mut extracted_world.0);
    }

    fn queue(state: &mut Self::State, _system_meta: &SystemMeta, mut world: DeferredWorld) {
        if !state.param_system_state.meta().has_deferred() {
            return;
        }
        let param_meta = state.param_system_state.meta().clone();
        let mut extracted_world_state = world.resource_mut::<ExtractedWorld>();
        // Queue into extracted world buffer.
        unsafe { P::queue(state.param_system_state.param_state_mut(), &param_meta, extracted_world_state.0.as_unsafe_world_cell().into_deferred()); }
        // Ensure main world is flushed when the render world is.
        world.commands().queue(|render_world: &mut World| {
            render_world.resource_mut::<ExtractedWorld>().0.flush();
        });
    }
}

pub struct ExtractedMutState<P: SystemParam + 'static> {
    param_system_state: SystemState<P>,
    extracted_world_state: <ResMut<'static, ExtractedWorld> as SystemParam>::State,
}

/// Runs a schedule in the render world that has access to extract params.
pub(crate) fn run_schedule_in_render_world_with_extract(main_world: &mut World, render_world: &mut World, schedule_label: impl ScheduleLabel) {
    let dummy_world = main_world.remove_resource::<ExtractionWorld>().unwrap().0;
    let taken_main_world = mem::replace(main_world, dummy_world);
    render_world.insert_resource(ExtractedWorld(taken_main_world));

    render_world.run_schedule(schedule_label);

    let taken_main_world = render_world.remove_resource::<ExtractedWorld>().unwrap().0;
    let dummy_world = mem::replace(main_world, taken_main_world);
    main_world.insert_resource(ExtractionWorld(dummy_world));
}