//! Ecs types to help with reading/handling input.

use std::hash::Hash;

use bevy_ecs::resource::Resource;
use hashbrown::{HashMap, hash_map::Entry};

use crate::backend::prismatic::InputTrackerButtonState;

#[derive(Resource, Clone, Debug)]
pub struct ButtonInput<T: Eq + Hash> {
    pub frame: HashMap<T, InputTrackerButtonState>,
    pub tick: HashMap<T, InputTrackerButtonState>,
}

impl<T: Eq + Hash> ButtonInput<T> {
    /// Sets frame and tick states.
    pub fn update(&mut self, states: HashMap<T, InputTrackerButtonState>) 
    where T: Clone {
        states.iter().for_each(|(button, state)| {
            match self.tick.entry(button.clone()) {
                Entry::Occupied(mut occupied_entry) => {
                    *occupied_entry.get_mut() = if matches!(state, InputTrackerButtonState::PressedAndReleased) { InputTrackerButtonState::PressedAndReleased } else { occupied_entry.get().update(state.was_pressed()) };
                },
                Entry::Vacant(vacant_entry) => { vacant_entry.insert(*state); },
            };
        });
        self.frame = states;
    }

    /// Advances tick states to what they should be on the next tick.
    pub fn advance_next_tick(&mut self) {
        self.tick.values_mut().for_each(|s| *s = s.advance_next_frame());
    }
}

impl<T: Eq + Hash> Default for ButtonInput<T> {
    fn default() -> Self {
        Self { 
            frame: Default::default(), 
            tick: Default::default(),
        }
    }
}