use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use u2_core::protocol::Keys;

#[derive(Clone, Default, PartialEq)]
pub struct State {
    pub connected: bool,
    pressed: Vec<&'static str>,
    pub unknown: u32,
    pub sticks: [[f32; 2]; 2],
    pub triggers: [f32; 2],
}

fn axis(v: u8) -> f32 {
    ((f32::from(v) - 127.5) / 127.5).clamp(-1.0, 1.0)
}

impl State {
    pub fn from_keys(keys: &Keys) -> Self {
        State {
            connected: true,
            pressed: keys.pressed(),
            unknown: keys.unknown_bits(),
            sticks: [
                [axis(keys.left[0]), axis(keys.left[1])],
                [axis(keys.right[0]), axis(keys.right[1])],
            ],
            triggers: [f32::from(keys.lt) / 255.0, f32::from(keys.rt) / 255.0],
        }
    }

    pub fn down(&self, button: &str) -> bool {
        match button {
            "LT" if self.triggers[0] > 0.5 => true,
            "RT" if self.triggers[1] > 0.5 => true,
            _ => self.pressed.contains(&button),
        }
    }
}

#[derive(Clone, Default)]
pub struct Input {
    state: Arc<Mutex<State>>,
    wanted: Arc<AtomicBool>,
    rumble: Arc<Mutex<Option<[u8; 2]>>>,
}

impl Input {
    pub fn state(&self) -> State {
        self.lock().clone()
    }

    pub fn set(&self, state: State) -> bool {
        let mut cur = self.lock();
        let changed = *cur != state;
        *cur = state;
        changed
    }

    pub fn want(&self, on: bool) {
        self.wanted.store(on, Ordering::Relaxed);
    }

    pub fn test_rumble(&self, levels: Option<[u8; 2]>) {
        *self.rumble.lock().unwrap_or_else(|e| e.into_inner()) = levels;
    }

    pub fn rumble_levels(&self) -> Option<[u8; 2]> {
        *self.rumble.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn wanted(&self) -> bool {
        self.wanted.load(Ordering::Relaxed)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}
