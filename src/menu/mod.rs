//! The pause menu's rules: its rows, the chosen row, what a key or a click on a row does and what
//! changes outside the menu. Pure: no GPU, no window and no clock. [`Menu`] holds the chosen row
//! and [`Settings`] the values the rows change; the window feeds them keys and clicks
//! (`src/app.rs`) and `src/ui/menu.rs` draws what they say. The rows are Resume, V-Sync and Quit,
//! and Volume joins them with the sound (M1.11); `docs/design/gameplay.md` has the keys.

use crate::input::Action;

/// One row of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// Closes the menu and goes on with the game.
    Resume,
    /// Whether presenting waits for the display's refresh: on or off.
    Vsync,
    /// Ends the game and closes the window.
    Quit,
}

impl Row {
    /// The rows, top first.
    pub const ALL: [Row; 3] = [Row::Resume, Row::Vsync, Row::Quit];

    /// The row's place in [`Row::ALL`].
    pub fn index(self) -> usize {
        Row::ALL
            .iter()
            .position(|row| *row == self)
            .unwrap_or_default()
    }
}

/// What the rows change: the values the game keeps while it runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Whether presenting waits for the display's refresh.
    pub vsync: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { vsync: true }
    }
}

/// What a key does in the menu; [`Key::of`] maps the game's actions to these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// The row above, the first going round to the last.
    Up,
    /// The row below, the last going round to the first.
    Down,
    /// On V-Sync: off.
    Left,
    /// On V-Sync: on.
    Right,
    /// The chosen row's act.
    Activate,
}

impl Key {
    /// The key of the menu that `action` stands for, if any: W and S or Up and Down choose a row, A
    /// and D or Left and Right change the value of a row that has one, Enter or E acts. Esc is the
    /// window's: it closes the menu as it opened it.
    pub fn of(action: Action) -> Option<Key> {
        match action {
            Action::Forward | Action::LookUp => Some(Key::Up),
            Action::Back | Action::LookDown => Some(Key::Down),
            Action::StrafeLeft | Action::TurnLeft => Some(Key::Left),
            Action::StrafeRight | Action::TurnRight => Some(Key::Right),
            Action::Act | Action::Confirm => Some(Key::Activate),
            _ => None,
        }
    }
}

/// What a key or a click changed outside the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Resume: the menu closes and the game goes on.
    Resumed,
    /// Quit: the window closes and the process exits 0.
    Quit,
    /// V-Sync changed; [`Settings::vsync`] holds the new value.
    VsyncChanged,
}

/// The chosen row of the open menu. The window keeps it while the menu is open and makes a new one
/// at each opening, so it opens on Resume.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Menu {
    chosen: Row,
}

impl Default for Menu {
    fn default() -> Self {
        Menu {
            chosen: Row::Resume,
        }
    }
}

impl Menu {
    /// The chosen row.
    pub fn chosen(&self) -> Row {
        self.chosen
    }

    /// A key went down (not an OS repeat). Up and Down move the choice round the rows; Left and
    /// Right set V-Sync off and on when it is chosen (nothing happens when it is so already, or on
    /// another row); Enter and E act.
    pub fn key(&mut self, key: Key, settings: &mut Settings) -> Option<Event> {
        match key {
            Key::Up => {
                self.chosen = Row::ALL[(self.chosen.index() + Row::ALL.len() - 1) % Row::ALL.len()];
                None
            }
            Key::Down => {
                self.chosen = Row::ALL[(self.chosen.index() + 1) % Row::ALL.len()];
                None
            }
            Key::Left | Key::Right if self.chosen == Row::Vsync => {
                set_vsync(key == Key::Right, settings)
            }
            Key::Left | Key::Right => None,
            Key::Activate => self.act(settings),
        }
    }

    /// The left button went down on `row`: the row is chosen and acts, as Enter does on it.
    pub fn click(&mut self, row: Row, settings: &mut Settings) -> Option<Event> {
        self.chosen = row;
        self.act(settings)
    }

    /// What the chosen row does: Resume resumes, V-Sync turns over and Quit quits.
    fn act(&mut self, settings: &mut Settings) -> Option<Event> {
        match self.chosen {
            Row::Resume => Some(Event::Resumed),
            Row::Vsync => set_vsync(!settings.vsync, settings),
            Row::Quit => Some(Event::Quit),
        }
    }
}

/// Sets V-Sync to `on`; nothing happened when it is already so.
fn set_vsync(on: bool, settings: &mut Settings) -> Option<Event> {
    if settings.vsync == on {
        return None;
    }
    settings.vsync = on;
    Some(Event::VsyncChanged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Action;

    fn menu_on(row: Row) -> Menu {
        Menu { chosen: row }
    }

    #[test]
    fn the_menu_opens_on_resume_and_has_the_three_rows_of_the_design() {
        assert_eq!(Menu::default().chosen(), Row::Resume);
        assert_eq!(Row::ALL, [Row::Resume, Row::Vsync, Row::Quit]);
        for (index, row) in Row::ALL.into_iter().enumerate() {
            assert_eq!(row.index(), index);
        }
        assert!(
            Settings::default().vsync,
            "V-Sync starts on, as the window does"
        );
    }

    #[test]
    fn up_and_down_choose_a_row_and_go_round_at_the_ends() {
        let mut settings = Settings::default();
        let mut menu = Menu::default();
        assert_eq!(menu.key(Key::Up, &mut settings), None);
        assert_eq!(
            menu.chosen(),
            Row::Quit,
            "up from the first goes to the last"
        );
        menu.key(Key::Down, &mut settings);
        assert_eq!(
            menu.chosen(),
            Row::Resume,
            "down from the last goes to the first"
        );
        menu.key(Key::Down, &mut settings);
        assert_eq!(menu.chosen(), Row::Vsync);
        menu.key(Key::Up, &mut settings);
        assert_eq!(menu.chosen(), Row::Resume);
        assert_eq!(settings, Settings::default(), "choosing changes no value");
    }

    #[test]
    fn enter_on_resume_resumes_and_on_quit_quits() {
        let mut settings = Settings::default();
        assert_eq!(
            menu_on(Row::Resume).key(Key::Activate, &mut settings),
            Some(Event::Resumed)
        );
        assert_eq!(
            menu_on(Row::Quit).key(Key::Activate, &mut settings),
            Some(Event::Quit)
        );
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn enter_on_v_sync_turns_it_over_each_time() {
        let mut settings = Settings::default();
        let mut menu = menu_on(Row::Vsync);
        assert_eq!(
            menu.key(Key::Activate, &mut settings),
            Some(Event::VsyncChanged)
        );
        assert!(!settings.vsync);
        assert_eq!(
            menu.key(Key::Activate, &mut settings),
            Some(Event::VsyncChanged)
        );
        assert!(settings.vsync);
        assert_eq!(menu.chosen(), Row::Vsync, "the menu stays open on the row");
    }

    #[test]
    fn left_sets_v_sync_off_and_right_sets_it_on_and_a_second_press_changes_nothing() {
        let mut settings = Settings::default();
        let mut menu = menu_on(Row::Vsync);
        assert_eq!(
            menu.key(Key::Right, &mut settings),
            None,
            "it is on already"
        );
        assert_eq!(
            menu.key(Key::Left, &mut settings),
            Some(Event::VsyncChanged)
        );
        assert!(!settings.vsync);
        assert_eq!(menu.key(Key::Left, &mut settings), None);
        assert_eq!(
            menu.key(Key::Right, &mut settings),
            Some(Event::VsyncChanged)
        );
        assert!(settings.vsync);
    }

    #[test]
    fn left_and_right_do_nothing_on_the_other_rows() {
        for row in [Row::Resume, Row::Quit] {
            let mut settings = Settings::default();
            let mut menu = menu_on(row);
            for key in [Key::Left, Key::Right] {
                assert_eq!(menu.key(key, &mut settings), None, "{row:?} {key:?}");
            }
            assert_eq!((menu.chosen(), settings), (row, Settings::default()));
        }
    }

    #[test]
    fn a_click_on_a_row_chooses_it_and_does_what_enter_does() {
        let mut settings = Settings::default();
        let mut menu = Menu::default();
        assert_eq!(
            menu.click(Row::Vsync, &mut settings),
            Some(Event::VsyncChanged)
        );
        assert_eq!((menu.chosen(), settings.vsync), (Row::Vsync, false));
        assert_eq!(menu.click(Row::Quit, &mut settings), Some(Event::Quit));
        assert_eq!(menu.chosen(), Row::Quit);
        assert_eq!(menu.click(Row::Resume, &mut settings), Some(Event::Resumed));
        assert_eq!(menu.chosen(), Row::Resume);
    }

    #[test]
    fn the_keys_of_the_design_are_the_menus() {
        let table = [
            (Action::Forward, Key::Up),
            (Action::LookUp, Key::Up),
            (Action::Back, Key::Down),
            (Action::LookDown, Key::Down),
            (Action::StrafeLeft, Key::Left),
            (Action::TurnLeft, Key::Left),
            (Action::StrafeRight, Key::Right),
            (Action::TurnRight, Key::Right),
            (Action::Act, Key::Activate),
            (Action::Confirm, Key::Activate),
        ];
        for (action, key) in table {
            assert_eq!(Key::of(action), Some(key), "{action:?}");
        }
        for action in [
            Action::Run,
            Action::Attack,
            Action::Eat,
            Action::Equipment,
            Action::Pause,
        ] {
            assert_eq!(Key::of(action), None, "{action:?} is not the menu's");
        }
    }
}
