//! Ecs types to help with reading/handling input.

use std::hash::Hash;

use bevy_ecs::{resource::Resource, schedule::SystemSet, system::ResMut};
use glam::DVec2;
use hashbrown::{HashMap, hash_map::Entry};
use winit::dpi::PhysicalSize;

use crate::backend::prismatic::InputTrackerButtonState;

#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum InputTickSystems {
    /// Runs [`ButtonInput::advance_next_tick`] on all button input types.
    AdvanceButtonInput,
}

// TODO: in future consider making both of these per window.
// TODO: add controller/gamepad support.

#[derive(Resource, Clone, Default, Debug)]
pub struct CursorInput {
    /// Whether the cursor is currently on the main window.
    pub hovered: bool,
    /// Scale to apply to the physical position/delta to get logical position/delta.
    pub inverse_window_scale_factor: f64,
    /// Scale to apply to the physical position/delta to get a position/delta divided by the windows min/max (ranging 0..1).
    pub inverse_window_dimensions: DVec2,

    /// Physical position of the cursor on the screen.
    /// 
    /// This may be outdated in the case [`hovered`](Self::hovered) is false, consider using [`CursorInput::get_current_physical_position`] instead.
    pub physical_position: DVec2,

    /// Delta of the cursor since last frame.
    /// 
    /// If using this for rotating a player/camera consider using [`CursorInput::get_clamped_delta`] instead, and multiplying by your sensitivity value.
    pub physical_delta: DVec2,
}

impl CursorInput {
    pub fn update(
        &mut self, 
        hovered: bool, 
        last_position: DVec2, 
        position: DVec2, 
        window_size: Option<PhysicalSize<u32>>,
        window_scale_factor: Option<f64>,
    ) {
        self.hovered = hovered;
        self.physical_position = position;
        self.physical_delta = position - last_position;

        self.inverse_window_scale_factor = 1. / window_scale_factor.unwrap_or(1.);
        self.inverse_window_dimensions = window_size.map_or(DVec2::ZERO, |window_size| {
            DVec2::new(
                1. / window_size.width as f64, 
                1. / window_size.height as f64,
            )
        });
    }

    /// Returns the current physical cursor position.
    pub fn get_current_physical_position(&self) -> Option<DVec2> {
        match self.hovered {
            true => Some(self.physical_position),
            false => None,
        }
    }

    /// Returns the physical delta movement of the cursor this frame.
    pub fn get_physical_delta(&self) -> DVec2 {
        self.physical_delta
    }
    
    /// Returns the current logical cursor position. 
    pub fn get_current_logical_position(&self) -> Option<DVec2> {
        match self.hovered {
            true => Some(self.physical_position * self.inverse_window_scale_factor),
            false => None,
        }
    }

    /// Returns the logical delta movement of the cursor this frame.
    pub fn get_logical_delta(&self) -> DVec2 {
        self.physical_delta * self.inverse_window_scale_factor
    }

    /// Returns the current cursor position scaled so that 0,0 is the top left of the window and 1,1 is the bottom right.
    /// 
    /// Values can be expected to be between 0..1 but may exceed this range if the cursor is moved outside of the window whilst a mouse-button is down.
    pub fn get_current_clamped_position(&self) -> Option<DVec2> {
        match self.hovered {
            true => Some(self.physical_position * self.inverse_window_dimensions),
            false => None,
        }
    }

    /// Returns the delta movement of the cursor this frame scaled the same way as [`CursorInput::get_current_clamped_position`].
    /// 
    /// Values can be expected to be between -1..1 but may exceed this range if the cursor is moved outside of the window whilst a mouse-button is down.
    pub fn get_clamped_delta(&self) -> DVec2 {
        self.physical_delta * self.inverse_window_dimensions
    }
}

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

    /// System that advances tick states to what they should be on the next tick.
    pub fn advance_next_tick(mut res: ResMut<Self>) where T: Send + Sync + 'static {
        res.tick.values_mut().for_each(|s| *s = s.advance_next_frame());
    }

    /// Returns the frame state of the given button.
    pub fn get_frame_state(&self, button: &T) -> InputTrackerButtonState {
        self.frame.get(button).cloned().unwrap_or_default()
    }

    /// Returns the tick state of the given button.
    pub fn get_tick_state(&self, button: &T) -> InputTrackerButtonState {
        self.tick.get(button).cloned().unwrap_or_default()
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