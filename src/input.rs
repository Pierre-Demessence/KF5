//! Keys and mouse buttons to game actions. The one non-test file that names winit's key types.
//!
//! Keys are physical positions (`KeyCode`), not the letters they type: an AZERTY keyboard walks
//! with ZQSD, the keys at the places WASD occupies on a QWERTY one. The mouse is not inverted:
//! moving it up looks up (`game::mouse_look` turns its counts into the view's turn).

use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, PhysicalKey};

/// F6 opens or closes the viewer from anywhere in the game.
pub(crate) fn viewer_toggle(key: PhysicalKey, state: ElementState, repeat: bool) -> bool {
    key == PhysicalKey::Code(KeyCode::F6) && state.is_pressed() && !repeat
}

pub(crate) fn viewer_key(
    key: PhysicalKey,
    state: ElementState,
    repeat: bool,
) -> Option<crate::viewer::Action> {
    use crate::viewer::Action;
    let PhysicalKey::Code(key) = key else {
        return None;
    };
    if !state.is_pressed() {
        return None;
    }
    Some(match key {
        KeyCode::ArrowLeft => Action::Step(-1),
        KeyCode::ArrowRight => Action::Step(1),
        KeyCode::ArrowUp => Action::ChangeModel(-1),
        KeyCode::ArrowDown => Action::ChangeModel(1),
        _ if repeat => return None,
        KeyCode::KeyR => Action::Reset,
        KeyCode::KeyL => Action::Loop,
        KeyCode::Space => Action::Play,
        KeyCode::Escape => Action::Exit,
        _ => return None,
    })
}

pub(crate) fn viewer_button(button: MouseButton) -> Option<bool> {
    match button {
        MouseButton::Left => Some(false),
        MouseButton::Right | MouseButton::Middle => Some(true),
        _ => None,
    }
}

/// What the player asks for, the controls table of `docs/design/gameplay.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// W: walk forward.
    Forward,
    /// S: walk back.
    Back,
    /// A: strafe left.
    StrafeLeft,
    /// D: strafe right.
    StrafeRight,
    /// Left arrow: turn left, for play without the mouse.
    TurnLeft,
    /// Right arrow: turn right.
    TurnRight,
    /// Up arrow: look up.
    LookUp,
    /// Down arrow: look down.
    LookDown,
    /// Shift: run.
    Run,
    /// F or the left mouse button: attack.
    Attack,
    /// E: talk, take an item, touch a waystone.
    Act,
    /// R: eat a herb.
    Eat,
    /// Tab or I: the equipment screen.
    Equipment,
    /// Esc: the pause menu.
    Pause,
    /// Enter: start from the title, start again from the ending. Keep it the last action:
    /// [`Action::COUNT`] counts up to it.
    Confirm,
}

impl Action {
    /// How many actions there are, which the bits of an [`Actions`] set must hold.
    const COUNT: usize = Self::Confirm as usize + 1;
}

/// A set of actions, one bit each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Actions(u32);

impl Actions {
    pub fn insert(&mut self, action: Action) {
        self.0 |= Self::bit(action);
    }

    pub fn contains(self, action: Action) -> bool {
        self.0 & Self::bit(action) != 0
    }

    /// The bit of `action`. An action past the last bit of the integer stops the build here,
    /// instead of sharing a bit with another or overflowing the shift.
    const fn bit(action: Action) -> u32 {
        const {
            assert!(
                Action::COUNT <= u32::BITS as usize,
                "an `Actions` set holds one bit per action"
            );
        }
        1 << action as u32
    }
}

/// The action a key stands for, if any.
pub fn key_action(key: KeyCode) -> Option<Action> {
    match key {
        KeyCode::KeyW => Some(Action::Forward),
        KeyCode::KeyS => Some(Action::Back),
        KeyCode::KeyA => Some(Action::StrafeLeft),
        KeyCode::KeyD => Some(Action::StrafeRight),
        KeyCode::ArrowLeft => Some(Action::TurnLeft),
        KeyCode::ArrowRight => Some(Action::TurnRight),
        KeyCode::ArrowUp => Some(Action::LookUp),
        KeyCode::ArrowDown => Some(Action::LookDown),
        KeyCode::ShiftLeft | KeyCode::ShiftRight => Some(Action::Run),
        KeyCode::KeyF => Some(Action::Attack),
        KeyCode::KeyE => Some(Action::Act),
        KeyCode::KeyR => Some(Action::Eat),
        KeyCode::Tab | KeyCode::KeyI => Some(Action::Equipment),
        KeyCode::Escape => Some(Action::Pause),
        KeyCode::Enter => Some(Action::Confirm),
        _ => None,
    }
}

/// The action a mouse button stands for, if any.
pub fn button_action(button: MouseButton) -> Option<Action> {
    match button {
        MouseButton::Left => Some(Action::Attack),
        _ => None,
    }
}

/// The keys and buttons that are down and stand for an action.
#[derive(Debug, Default)]
pub struct Held {
    keys: Vec<KeyCode>,
    buttons: Vec<MouseButton>,
}

impl Held {
    /// A key event. Returns its action when this is a new press of a key that stands for one: not
    /// a repeat, and not a key that is already down. An OS repeat is never a press, so after a
    /// focus change a key the held set forgot does not come back by itself.
    pub fn key(&mut self, key: PhysicalKey, state: ElementState, repeat: bool) -> Option<Action> {
        let PhysicalKey::Code(code) = key else {
            return None;
        };
        match state {
            ElementState::Released => {
                self.keys.retain(|down| *down != code);
                None
            }
            ElementState::Pressed => {
                let action = key_action(code)?;
                if repeat || self.keys.contains(&code) {
                    return None;
                }
                self.keys.push(code);
                Some(action)
            }
        }
    }

    /// A mouse button event, with the same rule as [`Held::key`].
    pub fn button(&mut self, button: MouseButton, state: ElementState) -> Option<Action> {
        match state {
            ElementState::Released => {
                self.buttons.retain(|down| *down != button);
                None
            }
            ElementState::Pressed => {
                let action = button_action(button)?;
                if self.buttons.contains(&button) {
                    return None;
                }
                self.buttons.push(button);
                Some(action)
            }
        }
    }

    /// Forgets every key and button, e.g. when the window loses focus and its release events
    /// never arrive.
    pub fn clear(&mut self) {
        self.keys.clear();
        self.buttons.clear();
    }

    /// Forgets every mouse button and no key: a click the window uses for itself (the one that
    /// grabs the mouse) is taken back, so it never reaches the game as an attack.
    pub fn clear_buttons(&mut self) {
        self.buttons.clear();
    }

    /// The actions with at least one key or button down.
    pub fn actions(&self) -> Actions {
        let mut set = Actions::default();
        for key in &self.keys {
            if let Some(action) = key_action(*key) {
                set.insert(action);
            }
        }
        for button in &self.buttons {
            if let Some(action) = button_action(*button) {
                set.insert(action);
            }
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use winit::keyboard::NativeKeyCode;

    use super::*;

    const DOWN: ElementState = ElementState::Pressed;
    const UP: ElementState = ElementState::Released;

    fn code(key: KeyCode) -> PhysicalKey {
        PhysicalKey::Code(key)
    }

    #[test]
    fn the_move_keys_are_the_physical_places_of_wasd() {
        // `KeyCode` names a place on the keyboard, not the letter it types: the place called
        // `KeyW` types Z on an AZERTY keyboard, so ZQSD walks there.
        let table = [
            (KeyCode::KeyW, Action::Forward),
            (KeyCode::KeyS, Action::Back),
            (KeyCode::KeyA, Action::StrafeLeft),
            (KeyCode::KeyD, Action::StrafeRight),
        ];
        for (key, expected) in table {
            assert_eq!(key_action(key), Some(expected), "{key:?}");
        }
    }

    #[test]
    fn the_places_that_hold_zqsd_on_qwerty_do_not_move_the_player() {
        // On a QWERTY keyboard Z and Q are other places; on an AZERTY one the places named
        // `KeyZ` and `KeyQ` type W and A, and are not the walking keys.
        for key in [KeyCode::KeyZ, KeyCode::KeyQ, KeyCode::KeyX, KeyCode::KeyC] {
            assert_eq!(key_action(key), None, "{key:?}");
        }
    }

    #[test]
    fn the_other_keys_of_the_controls_table() {
        let table = [
            (KeyCode::ArrowLeft, Action::TurnLeft),
            (KeyCode::ArrowRight, Action::TurnRight),
            (KeyCode::ArrowUp, Action::LookUp),
            (KeyCode::ArrowDown, Action::LookDown),
            (KeyCode::ShiftLeft, Action::Run),
            (KeyCode::ShiftRight, Action::Run),
            (KeyCode::KeyF, Action::Attack),
            (KeyCode::KeyE, Action::Act),
            (KeyCode::KeyR, Action::Eat),
            (KeyCode::Tab, Action::Equipment),
            (KeyCode::KeyI, Action::Equipment),
            (KeyCode::Escape, Action::Pause),
            (KeyCode::Enter, Action::Confirm),
        ];
        for (key, expected) in table {
            assert_eq!(key_action(key), Some(expected), "{key:?}");
        }
    }

    #[test]
    fn the_left_mouse_button_attacks_and_the_others_do_nothing() {
        assert_eq!(button_action(MouseButton::Left), Some(Action::Attack));
        for button in [
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::Back,
            MouseButton::Forward,
        ] {
            assert_eq!(button_action(button), None, "{button:?}");
        }
    }

    #[test]
    fn keys_outside_the_table_stand_for_nothing() {
        for key in [
            KeyCode::Space,
            KeyCode::KeyV,
            KeyCode::KeyM,
            KeyCode::Digit1,
            KeyCode::Backspace,
            KeyCode::F1,
            KeyCode::ControlLeft,
            KeyCode::AltLeft,
        ] {
            assert_eq!(key_action(key), None, "{key:?}");
        }
        let mut held = Held::default();
        assert_eq!(held.key(code(KeyCode::Space), DOWN, false), None);
        assert_eq!(held.actions(), Actions::default());
    }

    #[test]
    fn a_press_gives_its_action_once_while_the_key_stays_down() {
        let mut held = Held::default();
        assert_eq!(
            held.key(code(KeyCode::KeyW), DOWN, false),
            Some(Action::Forward)
        );
        assert_eq!(
            held.key(code(KeyCode::KeyW), DOWN, false),
            None,
            "a second press of a key that is down is not a press"
        );
        assert!(held.actions().contains(Action::Forward));
        assert_eq!(held.key(code(KeyCode::KeyW), UP, false), None);
        assert!(!held.actions().contains(Action::Forward));
        assert_eq!(
            held.key(code(KeyCode::KeyW), DOWN, false),
            Some(Action::Forward)
        );
    }

    #[test]
    fn an_os_repeat_is_never_a_press() {
        let mut held = Held::default();
        assert_eq!(held.key(code(KeyCode::KeyW), DOWN, true), None);
        assert_eq!(held.actions(), Actions::default());
        // The held set forgot the key at a focus loss; its repeats must not bring it back.
        held.key(code(KeyCode::KeyW), DOWN, false);
        held.clear();
        assert_eq!(held.key(code(KeyCode::KeyW), DOWN, true), None);
        assert_eq!(held.actions(), Actions::default());
    }

    #[test]
    fn an_action_stays_held_while_either_of_its_keys_is_down() {
        let mut held = Held::default();
        held.key(code(KeyCode::ShiftLeft), DOWN, false);
        held.key(code(KeyCode::ShiftRight), DOWN, false);
        held.key(code(KeyCode::ShiftLeft), UP, false);
        assert!(held.actions().contains(Action::Run));
        held.key(code(KeyCode::ShiftRight), UP, false);
        assert_eq!(held.actions(), Actions::default());
        held.key(code(KeyCode::Tab), DOWN, false);
        held.key(code(KeyCode::KeyI), DOWN, false);
        held.key(code(KeyCode::Tab), UP, false);
        assert!(held.actions().contains(Action::Equipment));
    }

    #[test]
    fn the_attack_key_and_the_left_button_hold_the_same_action() {
        let mut held = Held::default();
        assert_eq!(held.button(MouseButton::Left, DOWN), Some(Action::Attack));
        assert_eq!(held.button(MouseButton::Left, DOWN), None);
        held.key(code(KeyCode::KeyF), DOWN, false);
        held.button(MouseButton::Left, UP);
        assert!(held.actions().contains(Action::Attack), "F is still down");
        held.key(code(KeyCode::KeyF), UP, false);
        assert_eq!(held.actions(), Actions::default());
        assert_eq!(held.button(MouseButton::Right, DOWN), None);
        assert_eq!(held.actions(), Actions::default());
    }

    #[test]
    fn releasing_a_key_that_is_not_down_does_nothing() {
        let mut held = Held::default();
        held.key(code(KeyCode::KeyA), UP, false);
        held.key(code(KeyCode::KeyD), DOWN, false);
        held.key(code(KeyCode::KeyA), UP, false);
        assert!(held.actions().contains(Action::StrafeRight));
    }

    #[test]
    fn clearing_forgets_every_key_and_button() {
        let mut held = Held::default();
        held.key(code(KeyCode::KeyW), DOWN, false);
        held.key(code(KeyCode::ShiftLeft), DOWN, false);
        held.button(MouseButton::Left, DOWN);
        held.clear();
        assert_eq!(held.actions(), Actions::default());
        assert_eq!(
            held.key(code(KeyCode::KeyW), DOWN, false),
            Some(Action::Forward)
        );
        assert_eq!(held.button(MouseButton::Left, DOWN), Some(Action::Attack));
    }

    #[test]
    fn clearing_the_buttons_keeps_the_keys() {
        let mut held = Held::default();
        held.key(code(KeyCode::KeyW), DOWN, false);
        held.key(code(KeyCode::KeyF), DOWN, false);
        held.button(MouseButton::Left, DOWN);
        held.clear_buttons();
        assert!(held.actions().contains(Action::Forward));
        assert!(
            held.actions().contains(Action::Attack),
            "F is a key and stays down"
        );
        held.key(code(KeyCode::KeyF), UP, false);
        assert!(
            !held.actions().contains(Action::Attack),
            "the button's attack is gone"
        );
        assert_eq!(
            held.button(MouseButton::Left, DOWN),
            Some(Action::Attack),
            "the next press of the button counts again"
        );
    }

    #[test]
    fn several_keys_make_several_actions() {
        let mut held = Held::default();
        held.key(code(KeyCode::KeyA), DOWN, false);
        held.key(code(KeyCode::KeyW), DOWN, false);
        held.key(code(KeyCode::ShiftLeft), DOWN, false);
        let actions = held.actions();
        assert!(actions.contains(Action::StrafeLeft));
        assert!(actions.contains(Action::Forward));
        assert!(actions.contains(Action::Run));
        assert!(!actions.contains(Action::StrafeRight) && !actions.contains(Action::Back));
    }

    #[test]
    fn a_key_the_system_cannot_name_is_ignored() {
        let mut held = Held::default();
        let unknown = PhysicalKey::Unidentified(NativeKeyCode::Unidentified);
        assert_eq!(held.key(unknown, DOWN, false), None);
        assert_eq!(held.actions(), Actions::default());
    }

    #[test]
    fn every_action_has_its_own_bit() {
        let all = [
            Action::Forward,
            Action::Back,
            Action::StrafeLeft,
            Action::StrafeRight,
            Action::TurnLeft,
            Action::TurnRight,
            Action::LookUp,
            Action::LookDown,
            Action::Run,
            Action::Attack,
            Action::Act,
            Action::Eat,
            Action::Equipment,
            Action::Pause,
            Action::Confirm,
        ];
        assert_eq!(all.len(), Action::COUNT, "the list holds every action");
        for (i, action) in all.into_iter().enumerate() {
            let mut set = Actions::default();
            set.insert(action);
            for (j, other) in all.into_iter().enumerate() {
                assert_eq!(set.contains(other), i == j, "{action:?} {other:?}");
            }
        }
    }
}
