//! Ecs types used to help with extracting data from the main app to sub-apps.

use std::mem;

use bevy_ecs::{change_detection::Tick, resource::Resource, schedule::ScheduleLabel, system::{ReadOnlySystemParam, Res, ResMut, SystemAccess, SystemMeta, SystemParam, SystemParamItem, SystemParamValidationError}, world::{World, unsafe_world_cell::UnsafeWorldCell}};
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
pub struct Extracted<'w, 's, P: ReadOnlySystemParam + 'static>(SystemParamItem<'w, 's, P>);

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
            param_state: P::init_state(&mut extracted_world.0),
            extracted_world_state: Res::<ExtractedWorld>::init_state(world),
        }
    }
    
    fn init_access(
        state: &Self::State,
        system_meta: &mut SystemMeta,
        system_access: &mut SystemAccess,
        world: &mut World,
    ) {
        let mut extracted_world = world.resource_mut::<ExtractedWorld>();
        P::init_access(&state.param_state, system_meta, system_access, &mut extracted_world.0);
    }
    
    unsafe fn get_param<'w, 's>(
        state: &'s mut Self::State,
        system_meta: &SystemMeta,
        world: UnsafeWorldCell<'w>,
        change_tick: Tick,
    ) -> Result<Self::Item<'w, 's>, SystemParamValidationError> {
        let extracted_world: &'w mut ExtractedWorld = unsafe { ResMut::<ExtractedWorld>::get_param(&mut state.extracted_world_state, system_meta, world, change_tick) }?.into_inner();
        let extracted_world_cell: UnsafeWorldCell<'w> = extracted_world.0.as_unsafe_world_cell();
        Ok(Extracted(unsafe { P::get_param(&mut state.param_state, system_meta, extracted_world_cell, change_tick) }?))
    }
}

pub struct ExtractedState<P: SystemParam + 'static> {
    param_state: P::State,
    extracted_world_state: <Res<'static, ExtractedWorld> as SystemParam>::State,
}

/// System param that allows mutable access to other system params from the [`ExtractedWorld`] during [`Extract`].<br>
/// *[`ExtractedWorld`] will always be the main world if present in the render world.* 
/// 
/// Will fail validation if [`ExtractedWorld`] is not present or if wrapped system param would fail.
#[derive(Deref, DerefMut)]
pub struct ExtractedMut<'w, 's, P: SystemParam + 'static>(SystemParamItem<'w, 's, P>);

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
            param_state: P::init_state(&mut extracted_world.0),
            extracted_world_state: ResMut::<ExtractedWorld>::init_state(world),
        }
    }
    
    fn init_access(
        state: &Self::State,
        system_meta: &mut SystemMeta,
        system_access: &mut SystemAccess,
        world: &mut World,
    ) {
        let mut extracted_world = world.resource_mut::<ExtractedWorld>();
        P::init_access(&state.param_state, system_meta, system_access, &mut extracted_world.0);
    }
    
    unsafe fn get_param<'w, 's>(
        state: &'s mut Self::State,
        system_meta: &SystemMeta,
        world: UnsafeWorldCell<'w>,
        change_tick: Tick,
    ) -> Result<Self::Item<'w, 's>, SystemParamValidationError> {
        let extracted_world: &'w mut ExtractedWorld = unsafe { ResMut::<ExtractedWorld>::get_param(&mut state.extracted_world_state, system_meta, world, change_tick) }?.into_inner();
        let extracted_world_cell: UnsafeWorldCell<'w> = extracted_world.0.as_unsafe_world_cell();
        Ok(ExtractedMut(unsafe { P::get_param(&mut state.param_state, system_meta, extracted_world_cell, change_tick) }?))
    }
}

pub struct ExtractedMutState<P: SystemParam + 'static> {
    param_state: P::State,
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