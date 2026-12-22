//! The window: the winit event loop that plays the game, draws its HUD and text and keeps the title
//! bar.
//!
//! Everything that has a rule is a pure type the tests call without a window or a GPU:
//! [`Stepper`] turns the frames' time into the game's fixed steps, [`Session`] holds the keys, the
//! focus, the title, the pause menu, the equipment screen, the mouse and where the cursor is,
//! [`Play`] runs one frame of the game from the two and works the screens' keys and clicks,
//! [`OverlayCache`] says when the overlay's image must be made again and [`Bench`] times a `--bench`
//! run. `Running` only joins them to the window and the renderer.

use std::collections::VecDeque;
use std::f64::consts::TAU;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use glam::Vec2;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{DeviceEvent, DeviceId, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{CursorGrabMode, Window, WindowAttributes, WindowId};

use crate::actors::{equipment_frame, frame_of, title_frame, title_view};
use crate::game::combat::Weapon;
use crate::game::tuning::{CUE_TURN_RATE, STEP};
use crate::game::{Game, Input, Start, mouse_look};
use crate::input::{Action, Actions, Held};
use crate::menu::{self, Menu, Settings};
use crate::pixels::OVERLAY_LINES;
use crate::render::{
    Frame, Gpu, OverlayImage, PictureSize, Renderer, Scene, Target, WindowSurface, require_adapter,
};
use crate::ui::ending::EndingState;
use crate::ui::equipment::{self, Act, Choice, EquipmentState};
use crate::ui::hud::{Hud, HudState};
use crate::ui::menu::MenuState;
use crate::ui::overlay::OverlayState;
use crate::ui::title::TitleState;
use crate::viewer::Viewer;
use crate::world::World;
use crate::world::views::View;

/// The title is rebuilt at this interval, so it refreshes several times a second.
const TITLE_REFRESH: Duration = Duration::from_millis(250);
/// The frame rate in the title averages the frames of this long, so it does not jump around.
const STATS_WINDOW: Duration = Duration::from_secs(1);

/// How bright the picture is while the game is not playing (paused, or the window without the
/// focus), which says that the game stands still. The overlay is not dimmed.
pub const PAUSE_DIM: f32 = 0.45;

/// The most time one frame adds to the game, in seconds, so that a stall (a window dragged, a
/// debugger) does not make the game jump or spiral.
const MAX_FRAME_SECONDS: f64 = 0.25;
/// The most steps one frame runs. Past it the rest waits for the next frames.
const MAX_STEPS: u32 = 5;
/// The game's step in seconds.
const STEP_SECONDS: f64 = STEP as f64;

/// How long a `--bench` run draws before it counts, for the shaders and the caches to settle.
const BENCH_WARM_UP: Duration = Duration::from_secs(1);

/// Set to any value, it opens the window out of sight: off every screen, without the focus and, on
/// Windows, without a taskbar button. The tests that open and close the real window set it, so no
/// window pops up over the desktop while they run.
pub const OFFSCREEN_VARIABLE: &str = "KF5_OFFSCREEN_WINDOW";

/// The attributes of a window that opens out of sight. The position lies past the left and the top
/// of any desktop, yet inside the coordinates every Windows message can carry.
fn offscreen(attributes: WindowAttributes) -> WindowAttributes {
    without_taskbar_button(
        attributes
            .with_position(PhysicalPosition::new(-30_000, -30_000))
            .with_active(false),
    )
}

#[cfg(windows)]
fn without_taskbar_button(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    attributes.with_skip_taskbar(true)
}

#[cfg(not(windows))]
fn without_taskbar_button(attributes: WindowAttributes) -> WindowAttributes {
    attributes
}

/// What the command line chooses for the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowOptions {
    /// The window's first size in physical pixels, whatever the display scaling.
    pub size: (u32, u32),
    /// The 3D picture's height in lines.
    pub lines: u32,
    /// Whether presenting waits for the display's refresh.
    pub vsync: bool,
    /// The seed of the level's scatter of trees, rocks and motes.
    pub seed: u64,
    /// Where the player starts, with what the start gives.
    pub start: Start,
    /// Whether the title shows first and the game waits for Enter: set by the command line when no
    /// `--start` was given and the window is neither a bench run nor the model viewer, which open
    /// on the game.
    pub title: bool,
    /// `--weapon`: a weapon taken and put in hand at the start, over the start's own.
    pub weapon: Option<Weapon>,
    /// `--bench`: the seconds to count frames for. The window then ignores the keyboard, the mouse
    /// and the focus, turns the player once round, measures itself and exits.
    pub bench: Option<f32>,
    /// Open on the model viewer, with the game stopped underneath.
    pub viewer: bool,
}

/// Frame rate averaged over the last `STATS_WINDOW`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct FrameSample {
    fps: f32,
    frame_ms: f32,
}

/// Keeps the frames of the last `window` and reports a [`FrameSample`] over them every `interval`.
struct FrameStats {
    interval: Duration,
    window: Duration,
    /// The frames inside the window, oldest first, and their total time.
    frames: VecDeque<Duration>,
    covered: Duration,
    since_report: Duration,
}

impl FrameStats {
    fn new(interval: Duration, window: Duration) -> Self {
        Self {
            interval,
            window,
            frames: VecDeque::new(),
            covered: Duration::ZERO,
            since_report: Duration::ZERO,
        }
    }

    /// Records one frame that took `frame_time`; returns a sample when the interval is over.
    fn record(&mut self, frame_time: Duration) -> Option<FrameSample> {
        self.frames.push_back(frame_time);
        self.covered += frame_time;
        self.since_report += frame_time;
        // Drop the oldest frames while the rest still covers the window.
        while let Some(&oldest) = self.frames.front() {
            if self.covered - oldest < self.window {
                break;
            }
            self.covered -= oldest;
            self.frames.pop_front();
        }
        if self.since_report < self.interval {
            return None;
        }
        self.since_report = Duration::ZERO;
        let seconds = self.covered.as_secs_f32();
        let count = self.frames.len() as f32;
        Some(FrameSample {
            fps: count / seconds,
            frame_ms: seconds * 1000.0 / count,
        })
    }
}

/// What the game is doing, which the title says after the frame rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlayState {
    /// The game runs and the mouse turns the view (or the window is a bench run): nothing to say.
    Playing,
    /// The game runs and the cursor is free, so the mouse does not turn the view until a click.
    ClickToLook,
    /// The game stands still: paused, or the window lacks the focus.
    Paused,
    /// The game stands still under the equipment screen, which the window's keys and mouse work.
    Equipment,
    /// The title shows and the game has not begun.
    Title,
    Viewer,
}

/// The window title, e.g. `KF5 | 540 lines | V-Sync on | 60 FPS (16.7 ms) | click to look`: the
/// picture's actual line count, the V-Sync state, the frame rate, then what the game is doing.
/// Without a sample yet, the frame rate part is left out instead of showing zeros.
fn title(
    picture: PictureSize,
    vsync: bool,
    sample: Option<FrameSample>,
    state: PlayState,
) -> String {
    let mut text = format!(
        "KF5 | {} lines | V-Sync {}",
        picture.height,
        if vsync { "on" } else { "off" }
    );
    if let Some(sample) = sample {
        text.push_str(&format!(
            " | {:.0} FPS ({:.1} ms)",
            sample.fps, sample.frame_ms
        ));
    }
    match state {
        PlayState::Playing => {}
        PlayState::ClickToLook => text.push_str(" | click to look"),
        PlayState::Paused => text.push_str(" | paused"),
        PlayState::Equipment => text.push_str(" | equipment"),
        PlayState::Title => text.push_str(" | title"),
        PlayState::Viewer => text.push_str(" | model viewer"),
    }
    text
}

/// The game's time, which the scene moves by: it counts only while the game is not paused.
#[derive(Debug, Default)]
struct PlayClock {
    seconds: f64,
}

impl PlayClock {
    /// Moves on by `seconds` unless the game is `paused`.
    fn advance(&mut self, seconds: f32, paused: bool) {
        if !paused {
            self.seconds += f64::from(seconds);
        }
    }

    /// The seconds the game has run, pauses left out.
    fn seconds(&self) -> f32 {
        self.seconds as f32
    }
}

/// A frame's time as the game takes it: not negative and never over [`MAX_FRAME_SECONDS`]. A time
/// that is not a number counts as nothing.
fn frame_seconds(seconds: f64) -> f64 {
    if seconds.is_nan() {
        0.0
    } else {
        seconds.clamp(0.0, MAX_FRAME_SECONDS)
    }
}

/// What a frame owes the game: some steps, then the picture drawn `alpha` of the way from the step
/// before the last to the last.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Steps {
    count: u32,
    alpha: f32,
}

/// Turns the time of the frames into the game's fixed steps. The game moves by steps of exactly
/// 1/60 s however long the frames are, so a fast display and a slow one play the same game.
#[derive(Debug, Default)]
struct Stepper {
    /// The time no step has used yet, in seconds: under one step, unless a stall left more than
    /// [`MAX_STEPS`] steps owing.
    leftover: f64,
}

impl Stepper {
    /// Adds a frame of `seconds` and takes the steps it makes up: at most [`MAX_STEPS`], and the
    /// time they leave carries over to the next frame, so a slow frame loses nothing. The time a
    /// frame adds is held to [`MAX_FRAME_SECONDS`], and so is what waits for the steps: a machine
    /// that cannot keep up plays slowly and does not run the steps it owes in a burst later.
    fn advance(&mut self, seconds: f64) -> Steps {
        self.leftover = (self.leftover + frame_seconds(seconds)).min(MAX_FRAME_SECONDS);
        let mut count = 0;
        while count < MAX_STEPS && self.leftover >= STEP_SECONDS {
            self.leftover -= STEP_SECONDS;
            count += 1;
        }
        Steps {
            count,
            alpha: (self.leftover / STEP_SECONDS).min(1.0) as f32,
        }
    }
}

/// The equipment screen while it is open: the slot and item chosen on it, and the real seconds it
/// has been open, which turn its item while the play clock stands still.
#[derive(Clone, Copy, Debug, PartialEq)]
struct EquipmentScreen {
    choice: Choice,
    seconds: f64,
}

impl EquipmentScreen {
    fn new(choice: Choice) -> Self {
        Self {
            choice,
            seconds: 0.0,
        }
    }

    /// The item's turn in radians: the pickup cue's rate over the time open, as
    /// `--menu equipment --time` draws it.
    fn turn(&self) -> f32 {
        CUE_TURN_RATE * self.seconds as f32
    }
}

/// The title while it shows: the real seconds it has been up, which move the forest behind it while
/// the play clock stands still.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct TitleScreen {
    seconds: f64,
}

/// Where the cursor is in the window, as shares of its size: 0 at the left and the top, 1 at the
/// right and the bottom. A share is the same place on the overlay at any size the window and the
/// overlay have.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pointer {
    x: f32,
    y: f32,
}

impl Pointer {
    /// The middle of the window.
    const MIDDLE: Pointer = Pointer { x: 0.5, y: 0.5 };

    /// The pointer at `position`, in the pixels of a window of `size`: none for a window with no
    /// room to point in.
    fn at(position: PhysicalPosition<f64>, size: PhysicalSize<u32>) -> Option<Pointer> {
        if size.width == 0 || size.height == 0 {
            return None;
        }
        Some(Pointer {
            x: (position.x / f64::from(size.width)) as f32,
            y: (position.y / f64::from(size.height)) as f32,
        })
    }

    /// The same place on an overlay of `size`, in its pixels.
    fn on(self, size: PictureSize) -> Vec2 {
        Vec2::new(self.x * size.width as f32, self.y * size.height as f32)
    }
}

/// The input and the clock of the game, which the window's focus, the pause, the equipment screen
/// and the mouse's grab govern.
///
/// The game is *playing* when the window has the focus, is not paused and has no title or equipment
/// screen open. Esc toggles the pause, which is the pause menu's being open; pausing or losing the
/// focus frees the mouse. A left click on a window with the focus grabs the mouse and unpauses, and
/// that click is not an attack ([`Play`] gives the clicks of the screens to them first). The mouse
/// turns the view only while playing with the mouse grabbed. Losing the focus forgets the keys,
/// the presses and the mouse's movement (the releases go to another window), and getting it back
/// does not grab the mouse: a click does. The equipment screen frees the cursor while it is open,
/// to point with, and the grab comes back when it closes, so closing it needs no click; opening and
/// closing it drop the presses and the movement gathered. A bench run ignores all of it and always
/// plays.
///
/// The window feeds `held` with each key and button event and passes what `Held` says of it
/// ([`Play::key_pressed`], [`Play::button_pressed`]), so this file names no key type.
#[derive(Debug)]
struct Session {
    /// The keys and buttons that are down.
    held: Held,
    /// The presses since the last step, which the next step takes.
    pending: Actions,
    focused: bool,
    /// Whether the pause menu is open: the game stands still under it.
    paused: bool,
    /// The pause menu's chosen row, made again at each opening.
    menu: Menu,
    /// Whether the player has the mouse grabbed, which the window turns into the cursor's grab
    /// (see [`Session::grabbed`]: a screen to point at lends the cursor back).
    grabbed: bool,
    /// The mouse's movement since the last frame, in counts.
    mouse: (f64, f64),
    /// Where the cursor is, while it is over the window.
    pointer: Option<Pointer>,
    /// Whether the window is to put the cursor in the middle of the window, which it does once
    /// and clears. A screen to point at shows the cursor again where it was hidden: in the middle
    /// on Windows, where a grab confines a hidden cursor to the middle of the window, and where it
    /// was left on a platform that lets it be, where it could lie over a part of the screen.
    recentre: bool,
    clock: PlayClock,
    /// The equipment screen, while it is open. Never open while paused: Tab is not heard in a
    /// pause, and Esc closes the screen without pausing.
    screen: Option<EquipmentScreen>,
    /// The title, from the window's opening until the game begins.
    title: Option<TitleScreen>,
    /// Whether the closing screen shows its lines, which the cursor points at: a grabbed mouse is
    /// lent back, as for the equipment screen.
    ending: bool,
    viewer: Option<Viewer>,
    /// A bench run: always playing, never grabbing, deaf to the keyboard, the mouse and the focus.
    bench: bool,
}

impl Session {
    /// A window starts with the mouse free and not paused; `focused` says whether it has the focus.
    fn new(focused: bool) -> Self {
        Self {
            held: Held::default(),
            pending: Actions::default(),
            focused,
            paused: false,
            menu: Menu::default(),
            grabbed: false,
            mouse: (0.0, 0.0),
            pointer: None,
            recentre: false,
            clock: PlayClock::default(),
            screen: None,
            title: None,
            ending: false,
            viewer: None,
            bench: false,
        }
    }

    /// The session of a bench run.
    fn bench() -> Self {
        Self {
            bench: true,
            ..Self::new(true)
        }
    }

    fn playing(&self) -> bool {
        self.bench
            || (self.focused
                && !self.paused
                && self.screen.is_none()
                && self.title.is_none()
                && self.viewer.is_none())
    }

    /// Whether the cursor is to be grabbed: the player has the mouse grabbed and no screen is open
    /// to point at, which needs the cursor free and shown. The grab comes back when the screen
    /// closes.
    fn grabbed(&self) -> bool {
        self.grabbed && self.screen.is_none() && self.viewer.is_none() && !self.ending
    }

    /// What the title says. A screen in a window without the focus is deaf, like a pause, and says
    /// so.
    fn state(&self) -> PlayState {
        if self.viewer.is_some() {
            PlayState::Viewer
        } else if self.screen.is_some() && self.focused {
            PlayState::Equipment
        } else if self.title.is_some() && self.focused {
            PlayState::Title
        } else if !self.playing() {
            PlayState::Paused
        } else if self.grabbed || self.bench || self.ending {
            // A click beside the closing screen's prompt grabs nothing.
            PlayState::Playing
        } else {
            PlayState::ClickToLook
        }
    }

    /// Whether the keys and the mouse count: a bench run and a window without the focus are deaf.
    fn listening(&self) -> bool {
        self.focused && !self.bench
    }

    /// The window gained or lost the focus. A window that lost it forgets everything the player
    /// was doing and frees the mouse; the pause stays as it was.
    fn set_focus(&mut self, focused: bool) {
        if self.bench {
            return;
        }
        self.focused = focused;
        if !focused {
            self.held.clear();
            if let Some(viewer) = &mut self.viewer {
                viewer.leave();
            }
            self.stop_playing();
        }
    }

    /// The game stops playing: the mouse is freed, and what was gathered for the next step and
    /// the next frame is dropped.
    fn stop_playing(&mut self) {
        self.pending = Actions::default();
        self.mouse = (0.0, 0.0);
        self.grabbed = false;
    }

    /// Preserve the play state and any open equipment screen. Neither receives
    /// input under the viewer, including presses waiting for a game step.
    fn toggle_viewer(&mut self, size: PictureSize) {
        self.held.clear();
        self.forget_gathered();
        if self.viewer.take().is_none() {
            if self.grabbed() {
                self.recentre = true;
                self.pointer = Some(Pointer::MIDDLE);
            }
            let mut viewer = Viewer::default();
            if let Some(pointer) = self.pointer {
                viewer.motion(size, pointer.on(size));
            }
            self.viewer = Some(viewer);
        }
    }

    /// Opens the equipment screen on `choice`. What was gathered for the game is dropped, so no
    /// press made before the screen reaches a step after it. A grabbed mouse is lent back: the
    /// cursor is shown, in the middle of the window, which is over none of the screen's targets.
    fn open_screen(&mut self, choice: Choice) {
        self.screen = Some(EquipmentScreen::new(choice));
        self.forget_gathered();
        if self.grabbed {
            self.recentre = true;
            self.pointer = Some(Pointer::MIDDLE);
        }
    }

    /// Opens the pause menu on its first row. A grabbed mouse is lent back: the cursor is shown, in
    /// the middle of the window, which is over none of the menu's rows.
    fn open_menu(&mut self) {
        self.paused = true;
        self.menu = Menu::default();
        if self.grabbed {
            self.recentre = true;
            self.pointer = Some(Pointer::MIDDLE);
        }
        self.stop_playing();
    }

    /// Closes the pause menu and goes on with the game; the mouse stays free until a click.
    fn resume(&mut self) {
        self.paused = false;
    }

    /// The title is over and the game begins: what was gathered under it is dropped, so no press
    /// made before reaches the first step.
    fn begin(&mut self) {
        self.title = None;
        self.forget_gathered();
    }

    /// The closing screen shows its lines: the cursor is lent back to point at its prompt, in the
    /// middle of the window, which is over nothing.
    fn show_ending(&mut self) {
        self.ending = true;
        self.forget_gathered();
        if self.grabbed {
            self.recentre = true;
            self.pointer = Some(Pointer::MIDDLE);
        }
    }

    /// A new game begins from the closing screen: a mouse that was grabbed is grabbed again.
    fn start_over(&mut self) {
        self.ending = false;
        self.forget_gathered();
    }

    /// Closes the equipment screen. Nothing is gathered under it today (its keys queue no press and
    /// the mouse counts nothing); the drop keeps it so, should either change.
    fn close_screen(&mut self) {
        self.screen = None;
        self.forget_gathered();
    }

    fn forget_gathered(&mut self) {
        self.pending = Actions::default();
        self.mouse = (0.0, 0.0);
    }

    /// A key event has just gone through `held`; `press` is the action of a new press of it, if it
    /// was one (never a repeat). While paused the key is still tracked, so a release is not lost,
    /// but a press is not taken: the game does not hear it.
    fn key_pressed(&mut self, press: Option<Action>) {
        if !self.listening() {
            self.held.clear();
            return;
        }
        match press {
            Some(Action::Pause) if self.paused => self.resume(),
            Some(Action::Pause) => self.open_menu(),
            Some(action) if self.playing() => self.pending.insert(action),
            _ => {}
        }
    }

    /// A mouse button event has just gone through `held`; `press` is the action of a new press.
    /// The left button is the attack, except for the click that grabs the mouse.
    fn button_pressed(&mut self, press: Option<Action>) {
        if !self.listening() {
            self.held.clear();
            return;
        }
        match press {
            Some(Action::Attack) if !self.grabbed => {
                self.held.clear_buttons();
                self.grabbed = true;
                self.paused = false;
            }
            Some(action) if self.playing() => self.pending.insert(action),
            _ => {}
        }
    }

    /// The mouse moved by `(dx, dy)` counts (raw, not the cursor's position).
    fn motion(&mut self, dx: f64, dy: f64) {
        if self.playing() && self.grabbed {
            self.mouse.0 += dx;
            self.mouse.1 += dy;
        }
    }

    /// The mouse's movement since the last call, in counts.
    fn take_mouse(&mut self) -> (f64, f64) {
        std::mem::take(&mut self.mouse)
    }

    /// What the next step is given: the keys that are down, and the presses since the last step,
    /// which it takes, so a press reaches one step only.
    fn take_input(&mut self) -> Input {
        Input {
            held: self.held.actions(),
            pressed: std::mem::take(&mut self.pending),
        }
    }

    /// Moves the clock on by the time of one frame, unless the game is not playing.
    fn advance(&mut self, seconds: f32) {
        self.clock.advance(seconds, !self.playing());
    }
}

/// The screens that take the mouse's clicks before the game does.
#[derive(Clone, Copy)]
enum Screen {
    Title,
    Ending,
    Equipment,
    Menu,
}

/// The game as the window plays it: the rules, the keys and the focus, and the clock that turns
/// frames into steps.
struct Play {
    game: Game,
    session: Session,
    /// What the pause menu's rows change.
    settings: Settings,
    /// The view the title shows behind its name.
    title_view: View,
    /// Whether the player chose to end the game (Quit, or Esc on the title): the window closes.
    quit: bool,
    /// Whether Enter or a click on the closing screen asked for a new game, which the next frame
    /// makes.
    restart: bool,
    stepper: Stepper,
    /// How far between the last two steps the picture is drawn, from 0 to 1.
    alpha: f32,
    /// A bench run's turn in radians a second, in place of the mouse: one circle per run.
    spin: Option<f64>,
}

impl Play {
    fn new(
        world: &World,
        start: Start,
        weapon: Option<Weapon>,
        session: Session,
        spin: Option<f64>,
    ) -> Self {
        Self {
            game: Game::new(world, start, start.loadout(weapon)),
            session,
            settings: Settings::default(),
            title_view: title_view(world),
            quit: false,
            restart: false,
            stepper: Stepper::default(),
            alpha: 0.0,
            spin,
        }
    }

    /// The play as the window begins it: a player who starts at the wake-up wakes there, once the
    /// title is over. A bench run measures the game awake.
    fn opening(mut self, start: Start) -> Self {
        if start == Start::Ravine && !self.session.bench {
            self.game.wake_up();
        }
        self
    }

    /// A new game from the wake-up, whatever the window began with: every monster, item, flag and
    /// hint is back as at a first start, and nothing is carried over.
    fn start_over(&mut self, world: &World) {
        self.game = Game::new(world, Start::Ravine, Start::Ravine.loadout(None));
        self.game.wake_up();
        self.session.start_over();
        self.stepper = Stepper::default();
        self.alpha = 0.0;
    }

    /// One frame of `seconds`: the mouse turns the view, then the game runs the steps that the
    /// time makes up, and the picture will be drawn between the last two. Nothing but the turn
    /// itself happens unless the game is playing: no step, no clock. Under the equipment screen
    /// only the screen's item turns, by the frame's time held as a step's is.
    fn frame(&mut self, world: &World, seconds: f64) {
        if std::mem::take(&mut self.restart) {
            self.start_over(world);
        }
        if let Some(viewer) = &mut self.session.viewer {
            if self.session.focused {
                viewer.advance(frame_seconds(seconds));
            }
            return;
        }
        if let Some(title) = &mut self.session.title {
            if self.session.focused {
                title.seconds += frame_seconds(seconds);
            }
            return;
        }
        if let Some(screen) = &mut self.session.screen {
            screen.seconds += frame_seconds(seconds);
            return;
        }
        // The mouse at every frame, not every step: a frame with no step still turns the view.
        match self.spin {
            Some(rate) => self.game.look((rate * seconds) as f32, 0.0),
            None => {
                let (dx, dy) = self.session.take_mouse();
                if dx != 0.0 || dy != 0.0 {
                    let (yaw, pitch) = mouse_look(dx as f32, dy as f32);
                    self.game.look(yaw, pitch);
                }
            }
        }
        if !self.session.playing() {
            return;
        }
        let seconds = frame_seconds(seconds);
        let steps = self.stepper.advance(seconds);
        for _ in 0..steps.count {
            let input = self.session.take_input();
            for event in self.game.update(world, &input) {
                log::debug!("{event:?}");
            }
        }
        self.alpha = steps.alpha;
        self.session.advance(seconds as f32);
        if self.game.ending_shows() && !self.session.ending {
            self.session.show_ending();
        }
    }

    /// The frame the game shows now: the player's view between the last two steps, the monsters,
    /// the weapon, the flashes and the fade, at the play clock's time, in a picture of `lines`
    /// lines. The picture is dimmed while the game is not playing, and as dim as the scene already
    /// is in a conversation. Under the equipment screen it
    /// is the screen's preview, undimmed, in the windows of its layout on an overlay of `overlay`,
    /// and under the title it is the forest, dimmed, at the title's own time.
    fn picture(&self, lines: u32, overlay: PictureSize) -> Frame {
        if let Some(title) = self.session.title {
            return title_frame(&self.title_view, lines, title.seconds as f32);
        }
        if let Some(screen) = self.session.screen {
            let loadout = self.game.loadout();
            let state = EquipmentState::new(screen.choice, loadout);
            return equipment_frame(loadout, &state, overlay, lines, screen.turn());
        }
        let frame = frame_of(&self.game, lines, self.alpha, self.session.clock.seconds());
        Frame {
            dim: if self.session.playing() {
                frame.dim
            } else {
                frame.dim.min(PAUSE_DIM)
            },
            ..frame
        }
    }

    /// What the HUD shows: the health and the swing bar, the other three parts drained.
    fn hud_state(&self) -> HudState {
        HudState::new(
            self.game.health_fraction(),
            self.game.swing_fraction(),
            0.0,
            0.0,
            0.0,
        )
    }

    /// What an overlay of `overlay`'s size shows: the HUD, with the name of the item the pickup cue
    /// holds once it is in view, what the stranger is saying or the prompt and the hint, and over
    /// them the pause menu while it is open; or the equipment screen, while it is open; or the
    /// title; or the closing screen once the player has stepped through the gate.
    fn overlay_state(&self, overlay: PictureSize) -> OverlayState {
        OverlayState {
            hud: self.hud_state(),
            item_name: self.game.item_cue().and_then(|cue| cue.name()),
            prompt: self.game.prompt(),
            hint: self.game.hint(),
            conversation: self.game.conversation(),
            equipment: self.screen_state(overlay),
            title: self.session.title.map(|_| TitleState {
                hover: self.over_title_prompt(overlay),
            }),
            ending: self.game.is_ending().then(|| EndingState {
                lines: self.game.ending_shows(),
                hover: self.over_ending_prompt(overlay),
            }),
            menu: self.session.paused.then(|| MenuState {
                chosen: self.session.menu.chosen(),
                vsync: self.settings.vsync,
                hover: self.row_under_pointer(overlay),
            }),
        }
    }

    /// The place of the cursor on an overlay of `overlay`'s size, while the window hears it: a
    /// window without the focus is deaf to the pointer as to the keys.
    fn pointer_on(&self, overlay: PictureSize) -> Option<Vec2> {
        self.session
            .pointer
            .filter(|_| self.session.listening())
            .map(|pointer| pointer.on(overlay))
    }

    /// Whether the cursor is over the title's prompt.
    fn over_title_prompt(&self, overlay: PictureSize) -> bool {
        self.pointer_on(overlay)
            .is_some_and(|at| crate::ui::title::layout(overlay).over_prompt(at))
    }

    /// Whether the cursor is over the closing screen's prompt, which shows with its lines.
    fn over_ending_prompt(&self, overlay: PictureSize) -> bool {
        self.session.ending
            && self
                .pointer_on(overlay)
                .is_some_and(|at| crate::ui::ending::layout(overlay).over_prompt(at))
    }

    /// The row of the pause menu the cursor is over, if any.
    fn row_under_pointer(&self, overlay: PictureSize) -> Option<menu::Row> {
        self.pointer_on(overlay)
            .and_then(|at| crate::ui::menu::layout(overlay).row_at(at))
    }

    /// What the equipment screen shows on an overlay of `overlay`'s size, while it is open: what
    /// the player has chosen and what the pointer is over, which depends on where the screen's
    /// boxes stand at that size. A window without the focus is deaf, to the pointer as to the keys.
    fn screen_state(&self, overlay: PictureSize) -> Option<EquipmentState> {
        let screen = self.session.screen?;
        let state = EquipmentState::new(screen.choice, self.game.loadout());
        let hover = self
            .session
            .pointer
            .filter(|_| self.session.listening())
            .and_then(|pointer| equipment::layout(overlay).target_at(&state, pointer.on(overlay)));
        Some(state.with_hover(hover))
    }

    /// A key event has just gone through the session's `held`; `press` is the action of a new
    /// press of it, if it was one. Tab or I opens the equipment screen while the game plays, unless
    /// an item cue or a conversation lasts or the player is waking or dying or the game is over;
    /// Enter on the closing screen's lines asks for a new game; while the screen is
    /// open the keys are its own and none reaches the game (Esc closes it and does not pause). Under the title Enter begins the
    /// game and Esc quits; while the pause menu is open its keys are its own (Esc closes it, as it
    /// opened it). A window without the focus is deaf to all of it, as the session is.
    fn key_pressed(&mut self, press: Option<Action>) {
        if self.session.listening() {
            if self.session.title.is_some() {
                match press {
                    Some(Action::Confirm) => self.session.begin(),
                    Some(Action::Pause) => self.quit = true,
                    _ => {}
                }
                return;
            }
            if self.session.screen.is_some() {
                if let Some(action) = press {
                    self.screen_key(action);
                }
                return;
            }
            if self.session.paused && press.is_some_and(|action| action != Action::Pause) {
                if let Some(key) = press.and_then(menu::Key::of) {
                    let event = self.session.menu.key(key, &mut self.settings);
                    self.menu_event(event);
                }
                return;
            }
            if press == Some(Action::Confirm) && self.session.ending && self.session.playing() {
                self.restart = true;
                return;
            }
            if press == Some(Action::Equipment) && self.session.playing() && !self.game.is_held() {
                self.game.pack_opened();
                self.session.open_screen(Choice::open(self.game.loadout()));
                return;
            }
        }
        self.session.key_pressed(press);
    }

    /// A mouse button event has just gone through the session's `held`, in a window whose overlay
    /// is `overlay`'s size. A left click on the open equipment screen is the screen's: it acts on
    /// what the pointer is over ([`Play::click_on_screen`]) and never grabs the mouse, and the
    /// button is taken back from `held` as the grabbing click is, so a button still down when the
    /// screen closes is no attack held.
    fn button_pressed(&mut self, press: Option<Action>, overlay: PictureSize) {
        if self.session.listening() {
            let screen = if self.session.title.is_some() {
                Some(Screen::Title)
            } else if self.session.screen.is_some() {
                Some(Screen::Equipment)
            } else if self.session.paused {
                Some(Screen::Menu)
            } else if self.session.ending {
                Some(Screen::Ending)
            } else {
                None
            };
            if let Some(screen) = screen {
                if press.is_some() {
                    self.session.held.clear_buttons();
                }
                if press == Some(Action::Attack) {
                    match screen {
                        Screen::Title => self.click_on_title(overlay),
                        Screen::Ending => self.click_on_ending(overlay),
                        Screen::Equipment => self.click_on_screen(overlay),
                        Screen::Menu => self.click_on_menu(overlay),
                    }
                }
                return;
            }
        }
        self.session.button_pressed(press);
    }

    /// A click on the title: on the prompt it begins the game as Enter does, and grabs the mouse,
    /// since the click is the player's own; anywhere else it does nothing.
    fn click_on_title(&mut self, overlay: PictureSize) {
        if self.over_title_prompt(overlay) {
            self.session.begin();
            self.session.button_pressed(Some(Action::Attack));
        }
    }

    /// A click on the closing screen: on the prompt it starts over as Enter does, and grabs the
    /// mouse, as the title's prompt does; anywhere else it does nothing.
    fn click_on_ending(&mut self, overlay: PictureSize) {
        if self.over_ending_prompt(overlay) {
            self.restart = true;
            self.session.button_pressed(Some(Action::Attack));
        }
    }

    /// A click on the pause menu does what Enter does on the row under the cursor, which it
    /// chooses; a click on no row does nothing. Resume by a click grabs the mouse, as a click on a
    /// window does.
    fn click_on_menu(&mut self, overlay: PictureSize) {
        let Some(row) = self.row_under_pointer(overlay) else {
            return;
        };
        let event = self.session.menu.click(row, &mut self.settings);
        if event == Some(menu::Event::Resumed) {
            self.session.button_pressed(Some(Action::Attack));
        } else {
            self.menu_event(event);
        }
    }

    /// What a key or a click of the pause menu changed outside it. V-Sync is read from
    /// `self.settings` by the window; Resume closes the menu and the mouse stays free until a click.
    fn menu_event(&mut self, event: Option<menu::Event>) {
        match event {
            Some(menu::Event::Resumed) => self.session.resume(),
            Some(menu::Event::Quit) => self.quit = true,
            Some(menu::Event::VsyncChanged) | None => {}
        }
    }

    /// A click on the open equipment screen, on an overlay of `overlay`'s size, does what the keys
    /// do for what the pointer is over: it chooses a slot, shows the item before or after, or
    /// wears or takes off as E does. A click on nothing does nothing, and the chosen slot is not
    /// a target, so a click on it keeps the item chosen in it.
    fn click_on_screen(&mut self, overlay: PictureSize) {
        let Some(EquipmentScreen { choice, .. }) = self.session.screen else {
            return;
        };
        let Some(hover) = self.screen_state(overlay).and_then(|state| state.hover) else {
            return;
        };
        let loadout = self.game.loadout();
        let moved = match hover {
            equipment::Target::Slot(slot) => Choice::at(slot, loadout),
            equipment::Target::PreviousItem => choice.previous_item(loadout),
            equipment::Target::NextItem => choice.next_item(loadout),
            equipment::Target::Act => {
                self.act_on_screen(choice);
                return;
            }
        };
        if let Some(screen) = &mut self.session.screen {
            screen.choice = moved;
        }
    }

    /// A press on the open equipment screen: W and S or Up and Down choose the slot, A and D or
    /// Left and Right the item, E wears the item shown or takes it off, and Tab, I or Esc close.
    fn screen_key(&mut self, action: Action) {
        let Some(EquipmentScreen { choice, .. }) = self.session.screen else {
            return;
        };
        let loadout = self.game.loadout();
        let moved = match action {
            Action::Forward | Action::LookUp => choice.previous_slot(loadout),
            Action::Back | Action::LookDown => choice.next_slot(loadout),
            Action::StrafeLeft | Action::TurnLeft => choice.previous_item(loadout),
            Action::StrafeRight | Action::TurnRight => choice.next_item(loadout),
            Action::Act => {
                self.act_on_screen(choice);
                return;
            }
            Action::Equipment | Action::Pause => {
                self.session.close_screen();
                return;
            }
            _ => return,
        };
        if let Some(screen) = &mut self.session.screen {
            screen.choice = moved;
        }
    }

    /// E on the screen at `choice`: wears the item shown, or takes it off when it is the one worn.
    /// The choice stays on the same slot and item, and the screen shows the new loadout.
    fn act_on_screen(&mut self, choice: Choice) {
        let loadout = self.game.loadout();
        let item = choice.shown(loadout);
        match (EquipmentState::new(choice, loadout).act(), item) {
            (Act::Wear, Some(item)) => {
                // The screen shows only the pack's things of the slot, which can always be worn.
                if let Err(error) = self.game.wear(choice.slot, item) {
                    log::warn!("could not wear {item:?}: {error:?}");
                }
            }
            (Act::TakeOff, _) => {
                self.game.take_off(choice.slot);
            }
            _ => {}
        }
    }
}

/// The overlay's image as the window keeps it: made again only when what it shows changed or the
/// overlay's size did, since the image is uploaded each time and a bar moves a pixel at most 80
/// times a second.
#[derive(Default)]
struct OverlayCache {
    /// The HUD, painted for one overlay size.
    made: Option<(PictureSize, Hud)>,
    /// What the image last made showed.
    shown: Option<OverlayState>,
}

impl OverlayCache {
    /// The image to give the renderer for an overlay of `size` that shows `state`, or `None` when
    /// the one it has is still right. A new size paints a new HUD, which costs more than a frame.
    fn update(&mut self, size: PictureSize, state: OverlayState) -> Option<OverlayImage> {
        if self.made.as_ref().is_none_or(|(made, _)| *made != size) {
            self.made = Some((size, Hud::new(size)));
            self.shown = None;
        }
        if self.shown == Some(state) {
            return None;
        }
        self.shown = Some(state);
        self.made.as_ref().map(|(_, hud)| state.image(hud))
    }
}

/// What a finished `--bench` run counted.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BenchCount {
    frames: u64,
    /// The time the counted frames took.
    seconds: f64,
    slowest: Duration,
}

/// A `--bench` run's clock: it lets the first second go by, then counts the frames until the time
/// asked for is up. It counts the time the loop's passes took, whether or not they drew, so a
/// window that cannot draw still ends (the window turns that into an error).
#[derive(Debug)]
struct Bench {
    seconds: f64,
    warmed: Duration,
    counted: Duration,
    frames: u64,
    slowest: Duration,
}

impl Bench {
    fn new(seconds: f64) -> Self {
        Self {
            seconds,
            warmed: Duration::ZERO,
            counted: Duration::ZERO,
            frames: 0,
            slowest: Duration::ZERO,
        }
    }

    /// One pass of the loop that took `frame_time` and drew a frame when `drawn`. Gives the count
    /// once the time is up. The pass that ends the warm-up is not counted.
    fn frame(&mut self, frame_time: Duration, drawn: bool) -> Option<BenchCount> {
        if self.warmed < BENCH_WARM_UP {
            self.warmed += frame_time;
            return None;
        }
        self.counted += frame_time;
        if drawn {
            self.frames += 1;
            self.slowest = self.slowest.max(frame_time);
        }
        let seconds = self.counted.as_secs_f64();
        (seconds >= self.seconds).then_some(BenchCount {
            frames: self.frames,
            seconds,
            slowest: self.slowest,
        })
    }
}

/// What a bench run says about itself: the options it ran with and what it measured.
#[derive(Clone, Copy, Debug)]
struct BenchReport {
    start: Start,
    size: (u32, u32),
    vsync: bool,
    lines: u32,
    /// From the start of the program to the first presented frame.
    ready: Duration,
    count: BenchCount,
}

/// The one line a bench run prints: `bench: <start>, <W>x<H>, V-Sync <on or off>, <lines> lines:
/// ready in <s> s; <n> frames in <s> s = <fps> FPS (slowest frame <ms> ms)`.
fn bench_line(report: &BenchReport) -> String {
    let BenchReport {
        start,
        size,
        vsync,
        lines,
        ready,
        count,
    } = *report;
    let fps = if count.seconds > 0.0 {
        count.frames as f64 / count.seconds
    } else {
        0.0
    };
    format!(
        "bench: {}, {}x{}, V-Sync {}, {lines} lines: ready in {:.2} s; {} frames in {:.2} s = \
         {fps:.1} FPS (slowest frame {:.1} ms)",
        Start::NAMES[start as usize],
        size.0,
        size.1,
        if vsync { "on" } else { "off" },
        ready.as_secs_f64(),
        count.frames,
        count.seconds,
        count.slowest.as_secs_f64() * 1000.0,
    )
}

/// Grabs the cursor (kept in the window and hidden) or frees it (free and shown). `Confined` is the
/// grab Windows has; where it is missing `Locked` is tried. A grab that fails is a warning and
/// never an error: the mouse is read raw, so the view still turns, and the cursor stays shown.
fn set_cursor_grab(window: &Window, grab: bool) {
    if !grab {
        if let Err(error) = window.set_cursor_grab(CursorGrabMode::None) {
            log::warn!("could not free the cursor: {error}");
        }
        window.set_cursor_visible(true);
        return;
    }
    match window
        .set_cursor_grab(CursorGrabMode::Confined)
        .or_else(|_| window.set_cursor_grab(CursorGrabMode::Locked))
    {
        Ok(()) => window.set_cursor_visible(false),
        Err(error) => log::warn!("could not grab the cursor: {error}"),
    }
}

/// Puts the cursor in the middle of the window. A platform that cannot move it leaves it where it
/// is, which is only less tidy: the screen that asked for it points with the cursor wherever it is.
fn centre_cursor(window: &Window) {
    let size = window.inner_size();
    let middle = PhysicalPosition::new(size.width / 2, size.height / 2);
    if let Err(error) = window.set_cursor_position(middle) {
        log::debug!("could not move the cursor: {error}");
    }
}

/// Opens the window and runs until it is closed, or until a bench run is done, when it prints its
/// line.
pub fn run(options: WindowOptions) -> Result<()> {
    let started = Instant::now();
    // The level takes a second or so to make; it is made while the window and the device open.
    let scene = thread::spawn(move || Scene::build(options.seed));
    let event_loop = EventLoop::new().context("could not start the event loop")?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        running: None,
        scene: Some(scene),
        options,
        started,
        error: None,
        report: None,
    };
    event_loop
        .run_app(&mut app)
        .context("the event loop failed")?;
    if let Some(error) = app.error {
        return Err(error);
    }
    if let Some(line) = app.report {
        println!("{line}");
    }
    Ok(())
}

struct App {
    running: Option<Running>,
    /// The level being made, until the window takes it.
    scene: Option<JoinHandle<Scene>>,
    options: WindowOptions,
    /// When [`run`] began, for the time the first frame took.
    started: Instant,
    /// Why the window could not open or had to close, returned by [`run`].
    error: Option<anyhow::Error>,
    /// The line a bench run that finished prints.
    report: Option<String>,
}

struct Running {
    // Fields drop in this order: the swap chain and the renderer go before the device and the
    // window they use.
    surface: WindowSurface,
    renderer: Renderer,
    gpu: Gpu,
    window: Arc<Window>,
    options: WindowOptions,
    /// The level, which the game runs on; the renderer holds its own copy of what it draws.
    world: World,
    play: Play,
    overlay: OverlayCache,
    viewer_cache: crate::ui::viewer::Cache,
    /// Whether the window's cursor is grabbed, as the window last set it.
    cursor_grabbed: bool,
    /// The overlay's size as it was last drawn: the layout the player sees, which a click is
    /// placed on.
    overlay_size: PictureSize,
    /// The picture's height in lines.
    lines: u32,
    /// Whether presenting waits for the display's refresh, as the surface was last set.
    vsync: bool,
    stats: FrameStats,
    last_frame: Instant,
    /// The latest frame rate sample and the picture size the title shows.
    sample: Option<FrameSample>,
    picture: PictureSize,
    /// The title the window has now: set again only when it changes.
    window_title: String,
    started: Instant,
    /// How long the first presented frame took to come, once there is one.
    ready: Option<Duration>,
    bench: Option<Bench>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        let Some(scene) = self.scene.take() else {
            return;
        };
        match Running::new(event_loop, self.options, self.started, scene) {
            Ok(running) => self.running = Some(running),
            Err(error) => {
                self.error = Some(error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let WindowEvent::CloseRequested = event {
            event_loop.exit();
            return;
        }
        let Some(running) = &mut self.running else {
            return;
        };
        let play = &mut running.play;
        match event {
            WindowEvent::Resized(size) => running.surface.resize(&running.gpu, size.into()),
            WindowEvent::KeyboardInput { event, .. } => {
                let session = &mut play.session;
                if session.listening()
                    && crate::input::viewer_toggle(event.physical_key, event.state, event.repeat)
                {
                    session.toggle_viewer(running.overlay_size);
                } else if let Some(viewer) = &mut session.viewer {
                    if session.focused
                        && crate::input::viewer_key(event.physical_key, event.state, event.repeat)
                            .is_some_and(|action| viewer.act(action))
                    {
                        session.toggle_viewer(running.overlay_size);
                    }
                } else {
                    let press = session
                        .held
                        .key(event.physical_key, event.state, event.repeat);
                    play.key_pressed(press);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let session = &mut play.session;
                if let Some(viewer) = &mut session.viewer {
                    if let Some(secondary) = crate::input::viewer_button(button) {
                        if !state.is_pressed() {
                            viewer.release();
                        } else if session.focused && viewer.press(running.overlay_size, secondary) {
                            session.toggle_viewer(running.overlay_size);
                        }
                    }
                } else {
                    let press = session.held.button(button, state);
                    play.button_pressed(press, running.overlay_size);
                }
            }
            WindowEvent::MouseWheel { delta, .. } if play.session.focused => {
                if let Some(viewer) = &mut play.session.viewer {
                    use winit::event::MouseScrollDelta;
                    let lines = match delta {
                        MouseScrollDelta::LineDelta(_, lines) => lines,
                        MouseScrollDelta::PixelDelta(point) => point.y as f32 / 40.,
                    };
                    viewer.wheel(running.overlay_size, lines);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                play.session.pointer = Pointer::at(position, running.window.inner_size());
                if let (Some(viewer), Some(pointer)) =
                    (&mut play.session.viewer, play.session.pointer)
                {
                    viewer.motion(running.overlay_size, pointer.on(running.overlay_size));
                }
            }
            WindowEvent::CursorLeft { .. } => {
                play.session.pointer = None;
                if let Some(viewer) = &mut play.session.viewer {
                    viewer.leave();
                }
            }
            WindowEvent::Focused(focused) => play.session.set_focus(focused),
            WindowEvent::RedrawRequested => {
                if let Some(message) = running.gpu.take_error() {
                    self.error = Some(anyhow::anyhow!(message));
                    event_loop.exit();
                    return;
                }
                match running.redraw() {
                    Ok(Some(line)) => {
                        self.report = Some(line);
                        event_loop.exit();
                    }
                    Ok(None) => {}
                    Err(error) => {
                        self.error = Some(error);
                        event_loop.exit();
                    }
                }
            }
            _ => {}
        }
        running.sync_cursor();
        running.sync_vsync();
        if running.play.quit {
            event_loop.exit();
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        // The raw movement of the mouse, not the cursor's position: a grabbed cursor stops at the
        // window's edge, and the view must go on turning.
        if let (Some(running), DeviceEvent::MouseMotion { delta: (dx, dy) }) =
            (&mut self.running, event)
        {
            running.play.session.motion(dx, dy);
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(running) = &self.running {
            running.window.request_redraw();
        }
    }
}

impl Running {
    fn new(
        event_loop: &ActiveEventLoop,
        options: WindowOptions,
        started: Instant,
        scene: JoinHandle<Scene>,
    ) -> Result<Self> {
        let picture = PictureSize::new(options.size, options.lines);
        // A bench run is always playing; any other window starts playing with the mouse free.
        let session = if options.bench.is_some() {
            Session::bench()
        } else {
            Session::new(true)
        };
        let mut session = session;
        if options.title {
            session.title = Some(TitleScreen::default());
        }
        if options.viewer {
            session.toggle_viewer(PictureSize::new(options.size, OVERLAY_LINES));
        }
        let window_title = title(picture, options.vsync, None, session.state());
        // The instance reads WGPU_BACKEND and the other WGPU_* variables. The adapter is checked
        // before the window opens, so a machine without one never shows a window.
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(event_loop.owned_display_handle()),
            ));
        require_adapter(&instance)?;

        let mut attributes = Window::default_attributes()
            .with_title(&window_title)
            .with_inner_size(PhysicalSize::new(options.size.0, options.size.1));
        if options.bench.is_some() {
            // A bench run opens on the screen like any window, but does not take the focus from
            // what the user is doing.
            attributes = attributes.with_active(false);
        }
        if std::env::var_os(OFFSCREEN_VARIABLE).is_some() {
            attributes = offscreen(attributes);
        }
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .context("could not open the window")?,
        );
        let raw_surface = WindowSurface::create(&instance, window.clone())?;
        let gpu = Gpu::new(instance, Some(&raw_surface))?;
        let surface = WindowSurface::new(&gpu, raw_surface, window.clone(), options.vsync)?;
        let scene = scene
            .join()
            .map_err(|_| anyhow!("the level could not be made"))?;
        let renderer = Renderer::new(&gpu, surface.format(), &scene);
        // The renderer has uploaded what it draws; the game keeps the level's data.
        let Scene { world, .. } = scene;
        if options.bench.is_none() {
            // A window that opens without the focus (out of sight, behind another) does not play
            // until it has it.
            session.focused = window.has_focus();
        }
        let spin = options.bench.map(|seconds| TAU / f64::from(seconds));
        let mut play =
            Play::new(&world, options.start, options.weapon, session, spin).opening(options.start);
        play.settings.vsync = options.vsync;
        Ok(Self {
            window,
            gpu,
            surface,
            renderer,
            options,
            world,
            play,
            overlay: OverlayCache::default(),
            viewer_cache: crate::ui::viewer::Cache::default(),
            cursor_grabbed: false,
            overlay_size: PictureSize::new(options.size, OVERLAY_LINES),
            lines: options.lines,
            vsync: options.vsync,
            stats: FrameStats::new(TITLE_REFRESH, STATS_WINDOW),
            last_frame: Instant::now(),
            sample: None,
            picture,
            window_title,
            started,
            ready: None,
            bench: options.bench.map(|seconds| Bench::new(f64::from(seconds))),
        })
    }

    /// Sets the window title when the sample, the picture size or what the game is doing changed it.
    fn refresh_title(&mut self) {
        let text = title(
            self.picture,
            self.play.settings.vsync,
            self.sample,
            self.play.session.state(),
        );
        if text != self.window_title {
            self.window.set_title(&text);
            self.window_title = text;
        }
    }

    /// Grabs or frees the window's cursor when the session's wish for it changed, and puts it in
    /// the middle of the window when the session asks, which is after it was freed.
    fn sync_cursor(&mut self) {
        let wanted = self.play.session.grabbed();
        if wanted != self.cursor_grabbed {
            self.cursor_grabbed = wanted;
            set_cursor_grab(&self.window, wanted);
        }
        if std::mem::take(&mut self.play.session.recentre) {
            centre_cursor(&self.window);
        }
    }

    /// Sets the surface's V-Sync again when the pause menu changed it.
    fn sync_vsync(&mut self) {
        let wanted = self.play.settings.vsync;
        if wanted != self.vsync {
            self.vsync = wanted;
            self.surface.set_vsync(&self.gpu, wanted);
        }
    }

    /// One pass of the loop: the game goes on by the time since the last, then a frame is drawn
    /// and presented. Gives the line of a bench run that has just finished, or an error when the
    /// run could not draw.
    fn redraw(&mut self) -> Result<Option<String>> {
        let now = Instant::now();
        let frame_time = now - self.last_frame;
        self.last_frame = now;
        self.play.frame(&self.world, frame_time.as_secs_f64());
        if let Some(sample) = self.stats.record(frame_time) {
            self.sample = Some(sample);
        }

        let size = self.window.inner_size();
        let acquired = if size.width == 0 || size.height == 0 {
            None
        } else {
            self.surface.acquire(&self.gpu)
        };
        let Some((frame, view)) = acquired else {
            // Minimised, occluded or just rebuilt: do not spin while there is nothing to draw.
            std::thread::sleep(Duration::from_millis(10));
            return self.count_bench_pass(frame_time, false);
        };
        // The frame's own size, which can differ from the window's for a moment after a resize.
        let target_size = (frame.texture.width(), frame.texture.height());
        self.picture = PictureSize::new(target_size, self.lines);
        let overlay_size = PictureSize::new(target_size, OVERLAY_LINES);
        if self.overlay_size != overlay_size
            && let Some(viewer) = &mut self.play.session.viewer
        {
            viewer.release();
            if let Some(pointer) = self.play.session.pointer {
                viewer.motion(overlay_size, pointer.on(overlay_size));
            }
        }
        self.overlay_size = overlay_size;
        let target = Target {
            view: &view,
            size: target_size,
        };
        if let Some(viewer) = &self.play.session.viewer {
            self.overlay.shown = None;
            if let Some(image) = self.viewer_cache.update(overlay_size, viewer) {
                self.renderer.set_overlay(&self.gpu, Some(&image));
            }
            self.renderer.render_viewer(
                &self.gpu,
                &self.world,
                &viewer.view(overlay_size),
                self.lines,
                target,
            );
        } else {
            self.viewer_cache = crate::ui::viewer::Cache::default();
            if let Some(image) = self
                .overlay
                .update(overlay_size, self.play.overlay_state(overlay_size))
            {
                self.renderer.set_overlay(&self.gpu, Some(&image));
            }
            let shown = self.play.picture(self.lines, overlay_size);
            self.renderer.render(&self.gpu, &shown, target);
        }
        self.surface.present(&self.gpu, frame);
        if self.ready.is_none() {
            let ready = self.started.elapsed();
            log::info!("ready in {:.2} s", ready.as_secs_f64());
            self.ready = Some(ready);
        }
        self.refresh_title();
        self.count_bench_pass(frame_time, true)
    }

    /// Hands a pass of the loop to the bench run, if this is one. Gives its line when the run is
    /// over. A run whose window never presented a frame has no frame rate to report: it ends with
    /// an error instead of going on for good.
    fn count_bench_pass(&mut self, frame_time: Duration, drawn: bool) -> Result<Option<String>> {
        let Some(count) = self
            .bench
            .as_mut()
            .and_then(|bench| bench.frame(frame_time, drawn))
        else {
            return Ok(None);
        };
        let ready = self.ready.with_context(|| {
            format!(
                "the bench window presented no frame in {:.1} s",
                count.seconds
            )
        })?;
        Ok(Some(bench_line(&BenchReport {
            start: self.options.start,
            size: self.options.size,
            vsync: self.options.vsync,
            lines: self.options.lines,
            ready,
            count,
        })))
    }
}

#[cfg(test)]
mod tests {
    use winit::event::{ElementState, MouseButton};
    use winit::keyboard::{KeyCode, PhysicalKey};

    use super::*;
    use crate::art::trig::{forward_of, yaw_of};
    use crate::game::Pose;
    use crate::game::combat::SwingPhase;
    use crate::game::fixture::first;
    use crate::game::items::{Loadout, Slot};
    use crate::game::monsters::MonsterPhase;
    use crate::game::test_support::{put_player, set_health, slay_warden};
    use crate::game::tuning::{
        HEALTH_MAX, MOUSE_DEGREES_PER_COUNT, RUN_LOAD_LIMIT, RUN_SPEED, WALK_SPEED,
    };
    use crate::headless::shot_loadout;
    use crate::pixels::Rect;
    use crate::world::markers::ItemKind;

    const MS: fn(u64) -> Duration = Duration::from_millis;
    const DOWN: ElementState = ElementState::Pressed;
    const UP: ElementState = ElementState::Released;

    fn key(session: &mut Session, code: KeyCode, state: ElementState) {
        let press = session.held.key(PhysicalKey::Code(code), state, false);
        session.key_pressed(press);
    }

    fn press(session: &mut Session, code: KeyCode) {
        key(session, code, DOWN);
    }

    fn release(session: &mut Session, code: KeyCode) {
        key(session, code, UP);
    }

    /// A press and a release, which is how a key toggles twice.
    fn tap(session: &mut Session, code: KeyCode) {
        press(session, code);
        release(session, code);
    }

    fn click(session: &mut Session, state: ElementState) {
        let press = session.held.button(MouseButton::Left, state);
        session.button_pressed(press);
    }

    /// A session with the focus, playing, with the mouse grabbed.
    fn grabbed() -> Session {
        let mut session = Session::new(true);
        click(&mut session, DOWN);
        click(&mut session, UP);
        assert!(session.grabbed() && session.playing());
        session
    }

    fn input_of(session: &mut Session) -> Input {
        session.take_input()
    }

    #[test]
    fn a_new_session_has_the_focus_the_mouse_free_and_no_key_down() {
        let mut session = Session::new(true);
        assert!(session.focused && session.playing() && !session.grabbed());
        assert_eq!(session.state(), PlayState::ClickToLook);
        assert_eq!(input_of(&mut session), Input::default());
        assert_eq!(session.clock.seconds(), 0.0);
    }

    #[test]
    fn a_window_without_the_focus_is_not_playing_and_hears_nothing() {
        let mut session = Session::new(false);
        assert!(!session.playing());
        assert_eq!(session.state(), PlayState::Paused);
        press(&mut session, KeyCode::KeyW);
        click(&mut session, DOWN);
        session.motion(5.0, 5.0);
        assert_eq!(input_of(&mut session), Input::default());
        assert!(
            !session.grabbed(),
            "a click without the focus grabs nothing"
        );
        assert_eq!(session.take_mouse(), (0.0, 0.0));
        session.set_focus(true);
        assert!(session.playing());
    }

    #[test]
    fn escape_toggles_the_pause_and_a_held_escape_does_not() {
        let mut session = Session::new(true);
        press(&mut session, KeyCode::Escape);
        assert!(session.paused && !session.playing());
        assert_eq!(session.state(), PlayState::Paused);
        // The operating system repeating the key is not a press.
        let repeat = session
            .held
            .key(PhysicalKey::Code(KeyCode::Escape), DOWN, true);
        session.key_pressed(repeat);
        assert!(session.paused, "a repeat does not toggle");
        release(&mut session, KeyCode::Escape);
        assert!(session.paused);
        press(&mut session, KeyCode::Escape);
        assert!(!session.paused && session.playing());
        assert_eq!(
            session.state(),
            PlayState::ClickToLook,
            "leaving the pause does not grab the mouse"
        );
    }

    #[test]
    fn pausing_frees_the_mouse_and_drops_what_was_gathered() {
        let mut session = grabbed();
        press(&mut session, KeyCode::KeyF);
        session.motion(4.0, -2.0);
        press(&mut session, KeyCode::Escape);
        assert!(!session.grabbed(), "the pause frees the mouse");
        assert_eq!(session.take_mouse(), (0.0, 0.0));
        assert_eq!(input_of(&mut session).pressed, Actions::default());
    }

    #[test]
    fn a_click_grabs_the_mouse_unpauses_and_is_not_an_attack() {
        for paused in [false, true] {
            let mut session = Session::new(true);
            if paused {
                press(&mut session, KeyCode::Escape);
            }
            press(&mut session, KeyCode::KeyW);
            click(&mut session, DOWN);
            assert!(session.grabbed() && session.playing(), "paused: {paused}");
            assert_eq!(session.state(), PlayState::Playing);
            let input = input_of(&mut session);
            assert!(
                !input.held.contains(Action::Attack) && !input.pressed.contains(Action::Attack),
                "paused {paused}: the click that grabs is not an attack"
            );
            assert!(
                input.held.contains(Action::Forward),
                "a key held through the click stays held"
            );
            click(&mut session, UP);
            let input = input_of(&mut session);
            assert!(!input.held.contains(Action::Attack));
            assert!(!input.pressed.contains(Action::Attack));
        }
    }

    #[test]
    fn a_click_on_a_grabbed_mouse_is_an_attack_once() {
        let mut session = grabbed();
        click(&mut session, DOWN);
        let input = input_of(&mut session);
        assert!(input.pressed.contains(Action::Attack) && input.held.contains(Action::Attack));
        let input = input_of(&mut session);
        assert!(
            !input.pressed.contains(Action::Attack) && input.held.contains(Action::Attack),
            "the press is taken once, the button stays down"
        );
        click(&mut session, UP);
        assert_eq!(input_of(&mut session), Input::default());
    }

    #[test]
    fn losing_the_focus_forgets_the_keys_the_presses_and_the_movement_and_frees_the_mouse() {
        let mut session = grabbed();
        press(&mut session, KeyCode::KeyW);
        press(&mut session, KeyCode::ShiftLeft);
        session.motion(3.0, 3.0);
        assert!(input_of(&mut session).held.contains(Action::Forward));
        press(&mut session, KeyCode::KeyF);
        session.set_focus(false);
        assert!(!session.playing() && !session.grabbed());
        assert_eq!(session.state(), PlayState::Paused);
        assert_eq!(session.take_mouse(), (0.0, 0.0));
        assert_eq!(input_of(&mut session), Input::default());
        session.set_focus(true);
        assert!(session.playing());
        assert!(
            !session.grabbed(),
            "getting the focus back does not grab the mouse"
        );
        assert_eq!(session.state(), PlayState::ClickToLook);
        assert_eq!(
            input_of(&mut session),
            Input::default(),
            "nor does it bring the keys back"
        );
    }

    #[test]
    fn losing_the_focus_does_not_change_the_pause() {
        let mut session = Session::new(true);
        press(&mut session, KeyCode::Escape);
        session.set_focus(false);
        session.set_focus(true);
        assert!(session.paused && !session.playing());
        let mut session = Session::new(true);
        session.set_focus(false);
        session.set_focus(true);
        assert!(!session.paused && session.playing());
    }

    #[test]
    fn the_mouse_counts_only_while_playing_and_grabbed() {
        let mut session = Session::new(true);
        session.motion(10.0, 10.0);
        assert_eq!(
            session.take_mouse(),
            (0.0, 0.0),
            "a free mouse counts nothing"
        );

        let mut session = grabbed();
        session.motion(10.0, -4.0);
        session.motion(2.5, 1.0);
        assert_eq!(session.take_mouse(), (12.5, -3.0), "the counts add up");
        assert_eq!(session.take_mouse(), (0.0, 0.0), "taken once");

        press(&mut session, KeyCode::Escape);
        session.motion(10.0, 10.0);
        assert_eq!(session.take_mouse(), (0.0, 0.0), "paused");

        let mut session = grabbed();
        session.set_focus(false);
        session.motion(10.0, 10.0);
        assert_eq!(session.take_mouse(), (0.0, 0.0), "without the focus");
    }

    #[test]
    fn a_press_reaches_exactly_one_input() {
        let mut session = Session::new(true);
        press(&mut session, KeyCode::KeyR);
        press(&mut session, KeyCode::KeyW);
        let first = input_of(&mut session);
        assert!(first.pressed.contains(Action::Eat) && first.pressed.contains(Action::Forward));
        assert!(first.held.contains(Action::Eat) && first.held.contains(Action::Forward));
        let second = input_of(&mut session);
        assert_eq!(second.pressed, Actions::default(), "a press is taken once");
        assert!(second.held.contains(Action::Forward));
        release(&mut session, KeyCode::KeyW);
        release(&mut session, KeyCode::KeyR);
        assert_eq!(input_of(&mut session), Input::default());
    }

    #[test]
    fn a_tap_shorter_than_a_step_is_pressed_but_not_held() {
        let mut session = Session::new(true);
        press(&mut session, KeyCode::KeyE);
        release(&mut session, KeyCode::KeyE);
        let input = input_of(&mut session);
        assert!(input.pressed.contains(Action::Act));
        assert!(!input.held.contains(Action::Act));
    }

    #[test]
    fn a_press_while_paused_is_not_heard_but_a_release_is_tracked() {
        let mut session = Session::new(true);
        press(&mut session, KeyCode::KeyW);
        tap(&mut session, KeyCode::Escape);
        assert!(session.paused);
        // The player lets go of W and taps F during the pause.
        release(&mut session, KeyCode::KeyW);
        tap(&mut session, KeyCode::KeyF);
        tap(&mut session, KeyCode::Escape);
        assert!(!session.paused);
        assert_eq!(
            input_of(&mut session),
            Input::default(),
            "W is up and the tap was not heard"
        );
        // A key held through the pause carries on.
        press(&mut session, KeyCode::KeyD);
        tap(&mut session, KeyCode::Escape);
        tap(&mut session, KeyCode::Escape);
        assert!(!session.paused);
        assert!(input_of(&mut session).held.contains(Action::StrafeRight));
    }

    #[test]
    fn the_clock_stands_still_without_the_focus_and_while_paused_and_carries_on_after() {
        let mut session = Session::new(true);
        session.advance(0.5);
        assert_eq!(session.clock.seconds(), 0.5);
        session.set_focus(false);
        session.advance(10.0);
        assert_eq!(session.clock.seconds(), 0.5);
        session.set_focus(true);
        session.advance(0.25);
        assert_eq!(session.clock.seconds(), 0.75);
        tap(&mut session, KeyCode::Escape);
        session.advance(10.0);
        assert_eq!(session.clock.seconds(), 0.75, "paused");
        tap(&mut session, KeyCode::Escape);
        session.advance(0.25);
        assert_eq!(session.clock.seconds(), 1.0);
    }

    #[test]
    fn a_bench_session_always_plays_and_ignores_the_keys_the_mouse_and_the_focus() {
        let mut session = Session::bench();
        assert!(session.playing() && !session.grabbed());
        assert_eq!(session.state(), PlayState::Playing);
        press(&mut session, KeyCode::KeyW);
        press(&mut session, KeyCode::Escape);
        click(&mut session, DOWN);
        session.motion(5.0, 5.0);
        session.set_focus(false);
        assert!(session.playing(), "the pause and the focus do nothing");
        assert!(!session.grabbed(), "a bench run never grabs the mouse");
        assert_eq!(input_of(&mut session), Input::default());
        assert_eq!(session.take_mouse(), (0.0, 0.0));
        session.advance(1.0);
        assert_eq!(session.clock.seconds(), 1.0);
    }

    #[test]
    fn the_mouse_is_never_grabbed_while_the_game_is_not_playing() {
        // A long fixed script of the things a player does, in every order that matters.
        let mut session = Session::new(true);
        let mut seed = 12_345u32;
        for step in 0..2000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            match (seed >> 16) % 6 {
                0 => press(&mut session, KeyCode::Escape),
                1 => release(&mut session, KeyCode::Escape),
                2 => click(&mut session, DOWN),
                3 => click(&mut session, UP),
                4 => session.set_focus(seed & 0x100 != 0),
                _ => session.motion(1.0, 1.0),
            }
            assert!(
                !session.grabbed() || session.playing(),
                "step {step}: grabbed while not playing"
            );
            assert!(
                session.playing() || session.mouse == (0.0, 0.0),
                "step {step}: movement gathered while not playing"
            );
        }
    }

    #[test]
    fn the_title_shows_the_picture_lines_v_sync_the_frame_rate_and_frame_time() {
        let sample = FrameSample {
            fps: 60.0,
            frame_ms: 16.67,
        };
        assert_eq!(
            title(
                PictureSize::new((1280, 720), 540),
                true,
                Some(sample),
                PlayState::Playing
            ),
            "KF5 | 540 lines | V-Sync on | 60 FPS (16.7 ms)"
        );
    }

    #[test]
    fn the_title_has_no_frame_rate_before_the_first_sample() {
        assert_eq!(
            title(
                PictureSize::new((1280, 720), 540),
                true,
                None,
                PlayState::Playing
            ),
            "KF5 | 540 lines | V-Sync on"
        );
    }

    #[test]
    fn the_title_shows_when_v_sync_is_off() {
        assert_eq!(
            title(
                PictureSize::new((1280, 720), 540),
                false,
                None,
                PlayState::Playing
            ),
            "KF5 | 540 lines | V-Sync off"
        );
    }

    #[test]
    fn the_title_shows_the_lines_the_picture_has() {
        assert_eq!(
            title(
                PictureSize::new((1920, 1080), 270),
                true,
                None,
                PlayState::Playing
            ),
            "KF5 | 270 lines | V-Sync on"
        );
        assert_eq!(
            title(
                PictureSize::new((1280, 720), 1080),
                true,
                None,
                PlayState::Playing
            ),
            "KF5 | 1080 lines | V-Sync on"
        );
    }

    #[test]
    fn the_title_ends_with_what_the_game_is_doing() {
        let picture = PictureSize::new((1280, 720), 540);
        let sample = Some(FrameSample {
            fps: 143.0,
            frame_ms: 6.99,
        });
        assert_eq!(
            title(picture, true, sample, PlayState::Paused),
            "KF5 | 540 lines | V-Sync on | 143 FPS (7.0 ms) | paused"
        );
        assert_eq!(
            title(picture, false, sample, PlayState::ClickToLook),
            "KF5 | 540 lines | V-Sync off | 143 FPS (7.0 ms) | click to look"
        );
        assert_eq!(
            title(picture, true, sample, PlayState::Equipment),
            "KF5 | 540 lines | V-Sync on | 143 FPS (7.0 ms) | equipment"
        );
        assert_eq!(
            title(picture, true, None, PlayState::Paused),
            "KF5 | 540 lines | V-Sync on | paused",
            "the state follows the picture's part even without a sample"
        );
    }

    #[test]
    fn the_play_clock_counts_while_playing_and_stops_while_paused() {
        let mut clock = PlayClock::default();
        assert_eq!(clock.seconds(), 0.0);
        clock.advance(0.5, false);
        clock.advance(0.25, false);
        assert_eq!(clock.seconds(), 0.75);
        clock.advance(10.0, true);
        assert_eq!(clock.seconds(), 0.75, "a paused frame adds nothing");
        clock.advance(0.25, false);
        assert_eq!(clock.seconds(), 1.0, "it carries on from where it stopped");
    }

    #[test]
    fn stats_report_once_per_interval() {
        let mut stats = FrameStats::new(MS(250), Duration::from_secs(1));
        for _ in 0..24 {
            assert_eq!(stats.record(MS(10)), None);
        }
        let sample = stats.record(MS(10)).expect("the interval is over");
        assert!((sample.fps - 100.0).abs() < 0.01);
        assert!((sample.frame_ms - 10.0).abs() < 0.01);
        assert_eq!(stats.record(MS(10)), None);
    }

    #[test]
    fn stats_cover_the_last_window_not_the_whole_run() {
        let mut stats = FrameStats::new(MS(250), Duration::from_secs(1));
        // Two slow seconds, then two fast ones: the last sample follows the fast frames.
        for _ in 0..20 {
            stats.record(MS(100));
        }
        let mut last = None;
        for _ in 0..200 {
            last = stats.record(MS(10)).or(last);
        }
        let sample = last.expect("reported");
        assert!((sample.frame_ms - 10.0).abs() < 0.5, "{sample:?}");
    }

    #[test]
    fn stats_keep_a_frame_longer_than_the_window() {
        let mut stats = FrameStats::new(MS(250), Duration::from_secs(1));
        let sample = stats.record(Duration::from_secs(2)).expect("reported");
        assert!((sample.frame_ms - 2000.0).abs() < 0.01);
    }

    /// The steps a run of frames makes, and the alpha after the last.
    fn steps_of(frames: &[f64]) -> (u32, f32) {
        let mut stepper = Stepper::default();
        let mut total = 0;
        let mut alpha = 0.0;
        for &seconds in frames {
            let steps = stepper.advance(seconds);
            total += steps.count;
            alpha = steps.alpha;
        }
        (total, alpha)
    }

    #[test]
    fn a_frame_of_a_step_makes_one_step_and_a_shorter_one_none() {
        let mut stepper = Stepper::default();
        assert_eq!(
            stepper.advance(STEP_SECONDS),
            Steps {
                count: 1,
                alpha: 0.0
            }
        );
        let half = stepper.advance(STEP_SECONDS / 2.0);
        assert_eq!(
            half,
            Steps {
                count: 0,
                alpha: 0.5
            },
            "half a step waits, and the picture is drawn half way"
        );
        let more = stepper.advance(STEP_SECONDS / 2.0);
        assert_eq!(more.count, 1, "the two halves make a step");
    }

    #[test]
    fn a_slow_frame_makes_steps_and_carries_the_rest_over() {
        // Frames of 2.5, 0.75 and 1.9 steps: 2 (left 0.5), 1 (left 0.25), 2 (left 0.15).
        let mut stepper = Stepper::default();
        let counts_and_alphas: Vec<(u32, f32)> = [2.5, 0.75, 1.9]
            .iter()
            .map(|steps| {
                let made = stepper.advance(steps * STEP_SECONDS);
                (made.count, made.alpha)
            })
            .collect();
        let expected = [(2, 0.5), (1, 0.25), (2, 0.15)];
        for ((count, alpha), (want_count, want_alpha)) in
            counts_and_alphas.into_iter().zip(expected)
        {
            assert_eq!(count, want_count);
            assert!(
                (alpha - want_alpha).abs() < 1e-4,
                "{alpha} for {want_alpha}"
            );
        }
    }

    #[test]
    fn frames_of_any_length_make_the_same_steps_over_the_same_time() {
        // Ten seconds in frames of 1/30, 1/60, 1/144, 1/240 and 1/1000 s: the steps follow the
        // time, give or take the one step the leftover can hold and the one that the truncated
        // count of frames can cost.
        for frame in [
            1.0 / 30.0,
            1.0 / 60.0,
            1.0 / 144.0,
            1.0 / 240.0,
            1.0 / 1000.0,
        ] {
            let frames = vec![frame; (10.0 / frame) as usize];
            let (total, _) = steps_of(&frames);
            assert!(
                (599..=600).contains(&total),
                "{total} steps in 10 s at {frame} s a frame"
            );
        }
    }

    #[test]
    fn a_frame_makes_five_steps_at_most_and_the_rest_waits() {
        let mut stepper = Stepper::default();
        // 12 steps and a half: 5 now, 5 on the next frame, then the last 2 and the half a step.
        assert_eq!(stepper.advance(12.5 * STEP_SECONDS).count, 5);
        assert_eq!(stepper.advance(0.0).count, 5);
        let last = stepper.advance(0.0);
        assert_eq!(last.count, 2);
        assert!((last.alpha - 0.5).abs() < 1e-4);
        assert_eq!(stepper.advance(0.0).count, 0);
    }

    #[test]
    fn a_stall_adds_a_quarter_of_a_second_at_most() {
        // A frame of ten seconds counts as 0.25 s: 15 steps less the rounding, run over three
        // frames, never more than five at a time, and none after that.
        let (total, _) = steps_of(&[10.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(
            (14..=15).contains(&total),
            "a stall made {total} steps, a quarter of a second makes 15"
        );
        let mut stepper = Stepper::default();
        let first = stepper.advance(10.0);
        assert_eq!(first.count, 5);
        assert_eq!(first.alpha, 1.0, "what still waits shows as a whole step");
    }

    #[test]
    fn a_machine_too_slow_to_keep_up_does_not_owe_more_than_a_quarter_of_a_second() {
        // Every frame lasts 0.2 s, 12 steps, of which five run: the debt would grow without
        // bound. It stays within what a stall makes, so a good frame later does not run a burst.
        let mut stepper = Stepper::default();
        for _ in 0..100 {
            stepper.advance(0.2);
        }
        assert!(stepper.leftover <= MAX_FRAME_SECONDS);
        let mut owed = 0;
        loop {
            let made = stepper.advance(0.0).count;
            if made == 0 {
                break;
            }
            owed += made;
        }
        assert!(owed <= 15, "{owed} steps owed");
    }

    #[test]
    fn a_time_that_is_not_a_number_or_is_negative_adds_nothing() {
        let mut stepper = Stepper::default();
        stepper.advance(STEP_SECONDS * 0.5);
        for bad in [f64::NAN, -1.0, f64::NEG_INFINITY] {
            let made = stepper.advance(bad);
            assert_eq!(
                made,
                Steps {
                    count: 0,
                    alpha: 0.5
                },
                "{bad}"
            );
        }
        assert_eq!(stepper.advance(f64::INFINITY).count, 5, "held to a quarter");
    }

    /// A level to play on, which the tests of the loop share.
    fn play_at(start: Start, session: Session) -> Play {
        Play::new(first(), start, Some(Weapon::Hatchet), session, None)
    }

    /// Runs `frames` frames of `seconds` each.
    fn run(play: &mut Play, frames: usize, seconds: f64) {
        for _ in 0..frames {
            play.frame(first(), seconds);
        }
    }

    /// The distance on the ground between two poses.
    fn pose_of(play: &Play) -> Pose {
        play.game.pose(play.alpha)
    }

    fn apart(a: Pose, b: Pose) -> f32 {
        glam::Vec2::new(a.eye.x - b.eye.x, a.eye.z - b.eye.z).length()
    }

    #[test]
    fn viewer_borrows_the_cursor_and_stops_play_without_spending_game_time() {
        let mut play = play_at(Start::Ravine, grabbed());
        press(&mut play.session, KeyCode::KeyW);
        play.session.motion(50., 70.);
        let before = play.picture(540, OVERLAY);
        play.session.toggle_viewer(OVERLAY);
        assert_eq!(play.session.state(), PlayState::Viewer);
        assert!(!play.session.grabbed());
        assert!(!play.session.playing());
        play.session.motion(300., 200.);
        run(&mut play, 10, STEP_SECONDS);
        assert_eq!(play.session.viewer.as_ref().unwrap().frame(), 10);
        play.session.toggle_viewer(OVERLAY);
        assert!(play.session.grabbed());
        assert_eq!(play.picture(540, OVERLAY), before);
        assert_eq!(play.session.take_input(), Input::default());

        tap_on(&mut play, KeyCode::Tab);
        let equipment = play.picture(540, OVERLAY);
        play.session.toggle_viewer(OVERLAY);
        play.session.set_focus(false);
        run(&mut play, 10, STEP_SECONDS);
        assert_eq!(play.session.viewer.as_ref().unwrap().frame(), 0);
        play.session.set_focus(true);
        play.session.toggle_viewer(OVERLAY);
        assert_eq!(play.picture(540, OVERLAY), equipment);
        assert!(!play.session.grabbed());
    }

    #[test]
    fn a_play_holds_what_its_start_gives_and_the_weapon_asked_for_in_hand() {
        let in_hand = |start, weapon| {
            Play::new(first(), start, weapon, Session::new(true), None)
                .game
                .weapon()
        };
        assert_eq!(
            in_hand(Start::Ravine, None),
            None,
            "the start gives nothing"
        );
        assert_eq!(in_hand(Start::Stranger, None), None);
        assert_eq!(in_hand(Start::Forest, None), Some(Weapon::Hatchet));
        assert_eq!(in_hand(Start::Gate, None), Some(Weapon::Maul));
        let maul = Some(Weapon::Maul);
        assert_eq!(
            in_hand(Start::Ravine, maul),
            maul,
            "--weapon puts it in hand"
        );
        let hatchet = Some(Weapon::Hatchet);
        assert_eq!(
            in_hand(Start::Gate, hatchet),
            hatchet,
            "over the start's own"
        );
    }

    #[test]
    fn the_game_walks_the_same_distance_whatever_the_frames_are() {
        // Two seconds of Forward at the walk speed, in frames of 1/30, 1/60 and 1/240 s.
        let mut walked = Vec::new();
        for frame in [1.0 / 30.0, 1.0 / 60.0, 1.0 / 240.0] {
            let mut play = play_at(Start::Ravine, Session::new(true));
            let start = pose_of(&play);
            press(&mut play.session, KeyCode::KeyW);
            run(&mut play, (2.0 / frame) as usize, frame);
            walked.push(apart(start, pose_of(&play)));
        }
        let want = 2.0 * WALK_SPEED;
        for (distance, frame) in walked.iter().zip(["1/30", "1/60", "1/240"]) {
            assert!(
                (distance - want).abs() < 0.12,
                "{distance} m in frames of {frame} s, want about {want}"
            );
        }
    }

    #[test]
    fn nothing_moves_while_the_game_is_paused_or_the_window_lacks_the_focus() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        press(&mut play.session, KeyCode::KeyW);
        run(&mut play, 30, 1.0 / 60.0);
        let walking = pose_of(&play);
        let clock = play.session.clock.seconds();
        assert!(
            apart(
                pose_of(&play),
                pose_of(&play_at(Start::Ravine, Session::new(true)))
            ) > 0.5
        );

        let leftover = play.stepper.leftover;
        tap(&mut play.session, KeyCode::Escape);
        run(&mut play, 120, 1.0 / 60.0);
        assert_eq!(pose_of(&play), walking, "paused: not a step");
        assert_eq!(play.session.clock.seconds(), clock, "paused: no clock");
        assert_eq!(play.stepper.leftover, leftover, "paused: no time owed");

        tap(&mut play.session, KeyCode::Escape);
        let hold = play.session.held.actions();
        assert!(
            hold.contains(Action::Forward),
            "W was held through the pause"
        );
        run(&mut play, 10, 1.0 / 60.0);
        assert_ne!(pose_of(&play), walking, "it walks again");

        // Without the focus: the keys are forgotten and nothing runs.
        play.session.set_focus(false);
        let blurred = pose_of(&play);
        let clock = play.session.clock.seconds();
        run(&mut play, 120, 1.0 / 60.0);
        assert_eq!(pose_of(&play), blurred);
        assert_eq!(play.session.clock.seconds(), clock);
        play.session.set_focus(true);
        run(&mut play, 60, 1.0 / 60.0);
        assert_eq!(
            apart(blurred, pose_of(&play)),
            0.0,
            "the keys are not back with the focus"
        );
        assert!(play.session.clock.seconds() > clock, "the clock runs again");
    }

    #[test]
    fn a_stall_runs_five_steps_and_no_more_in_its_frame() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        let start = pose_of(&play);
        press(&mut play.session, KeyCode::KeyW);
        play.frame(first(), 10.0);
        let moved = apart(start, pose_of(&play));
        assert!(
            (moved - 5.0 * WALK_SPEED * STEP).abs() < 0.01,
            "{moved} m in a stalled frame"
        );
    }

    #[test]
    fn the_mouse_turns_the_view_at_every_frame_even_when_no_step_runs() {
        let mut play = play_at(Start::Ravine, grabbed());
        let before = pose_of(&play);
        play.session.motion(100.0, -50.0);
        // A frame of a thousandth of a second is no step.
        play.frame(first(), 0.001);
        assert_eq!(play.stepper.leftover, 0.001, "no step ran");
        let after = pose_of(&play);
        let (yaw, pitch) = mouse_look(100.0, -50.0);
        assert!((after.yaw - before.yaw - yaw).abs() < 1e-5);
        assert!((after.pitch - before.pitch - pitch).abs() < 1e-5);
        assert!(
            (yaw / MOUSE_DEGREES_PER_COUNT.to_radians() - 100.0).abs() < 1e-3,
            "a count turns the view by the sensitivity"
        );
        assert_eq!(after.eye, before.eye, "the eye did not move");
        // The movement is used up: another frame turns nothing.
        play.frame(first(), 0.001);
        assert_eq!(pose_of(&play).yaw, after.yaw);
    }

    #[test]
    fn the_mouse_does_not_turn_a_free_or_a_paused_view() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        let before = pose_of(&play);
        play.session.motion(100.0, 100.0);
        play.frame(first(), 0.01);
        assert_eq!(pose_of(&play), before, "a free mouse turns nothing");
        let mut play = play_at(Start::Ravine, grabbed());
        press(&mut play.session, KeyCode::Escape);
        let before = pose_of(&play);
        play.session.motion(100.0, 100.0);
        play.frame(first(), 0.01);
        assert_eq!(pose_of(&play), before, "a paused game turns nothing");
    }

    #[test]
    fn the_picture_is_drawn_between_the_last_two_steps() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        press(&mut play.session, KeyCode::KeyW);
        play.frame(first(), STEP_SECONDS * 2.5);
        assert!((play.alpha - 0.5).abs() < 1e-4);
        let eye = pose_of(&play).eye;
        let (before, after) = (play.game.pose(0.0).eye, play.game.pose(1.0).eye);
        assert!((eye - (before + after) / 2.0).length() < 1e-4);
        assert!(
            (after - before).length() > 0.0,
            "the eye moved over the last step"
        );
    }

    #[test]
    fn the_hud_shows_the_health_and_the_swing_bar_with_the_other_parts_drained() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        assert_eq!(play.hud_state(), HudState::new(1.0, 1.0, 0.0, 0.0, 0.0));
        // Shift and Forward run, which drains the swing bar and not the health.
        press(&mut play.session, KeyCode::ShiftLeft);
        press(&mut play.session, KeyCode::KeyW);
        run(&mut play, 60, 1.0 / 60.0);
        let state = play.hud_state();
        assert!(
            state.swing < 0.8,
            "a second of running costs 0.3: {state:?}"
        );
        assert_eq!(state.health, 1.0);
        assert_eq!((state.magic, state.spell, state.breath), (0.0, 0.0, 0.0));
    }

    #[test]
    fn a_bench_run_turns_the_player_once_round_in_its_time_without_moving_it() {
        let seconds = 4.0;
        let mut play = Play::new(
            first(),
            Start::Gate,
            Some(Weapon::Hatchet),
            Session::bench(),
            Some(TAU / seconds),
        );
        let start = pose_of(&play);
        let mut yaws = vec![start.yaw];
        for _ in 0..240 {
            play.frame(first(), seconds / 240.0);
            yaws.push(pose_of(&play).yaw);
        }
        let end = pose_of(&play);
        assert_eq!(end.eye, start.eye, "it stands where it started");
        assert!(
            (end.yaw - start.yaw).abs() < 1e-3,
            "a full circle in its time: {} to {}",
            start.yaw,
            end.yaw
        );
        // Every direction is drawn: the yaw covers the whole circle in turn.
        let mut seen = [false; 8];
        for yaw in yaws {
            let eighth =
                (yaw.rem_euclid(std::f32::consts::TAU) / (std::f32::consts::TAU / 8.0)) as usize;
            seen[eighth.min(7)] = true;
        }
        assert!(seen.iter().all(|&s| s), "{seen:?}");
    }

    #[test]
    fn a_bench_run_plays_the_real_game_and_no_monster_wakes_or_hurts_it() {
        // No worm lies within the 7 m that wakes it of any start, and the bench player turns on
        // the spot, so the run draws the creatures asleep and the player unharmed, every time.
        for start in [Start::Ravine, Start::Stranger, Start::Forest, Start::Gate] {
            let mut play = Play::new(
                first(),
                start,
                Some(Weapon::Hatchet),
                Session::bench(),
                Some(TAU / 4.0),
            );
            for _ in 0..(4 * 60) {
                play.frame(first(), 1.0 / 60.0);
            }
            assert!(
                play.game
                    .monsters()
                    .iter()
                    .all(|m| m.phase == crate::game::monsters::MonsterPhase::Sleeping),
                "{start:?}"
            );
            assert_eq!(play.hud_state().health, 1.0, "{start:?}");
        }
    }

    /// A small overlay for the tests of the overlay's image: the HUD made for it is quick to paint,
    /// and the red bar still has a few lines.
    const SMALL: PictureSize = PictureSize {
        width: 320,
        height: 180,
    };

    /// An overlay state that shows the HUD and no name.
    fn shows(hud: HudState) -> OverlayState {
        OverlayState {
            hud,
            ..OverlayState::default()
        }
    }

    #[test]
    fn the_overlay_is_made_again_only_when_it_changed_or_the_size_did() {
        let mut overlay = OverlayCache::default();
        let full = shows(HudState::new(1.0, 1.0, 0.0, 0.0, 0.0));
        let image = overlay.update(SMALL, full).expect("the first image");
        assert_eq!(image.size, SMALL);
        assert!(
            overlay.update(SMALL, full).is_none(),
            "the same state again is not made again"
        );
        // Two values on the same 1/512 step are the same state: no pixel differs.
        let nearly = shows(HudState::new(1.0, 1.0 - 0.0003, 0.0, 0.0, 0.0));
        assert!(overlay.update(SMALL, nearly).is_none());
        let spent = shows(HudState::new(1.0, 0.5, 0.0, 0.0, 0.0));
        let half = overlay.update(SMALL, spent).expect("the bar moved");
        let back = overlay.update(SMALL, full).expect("and moved back");
        assert!(
            half.rgba != back.rgba,
            "a half bar and a full one are two pictures"
        );
        assert!(
            back.rgba == image.rgba,
            "the same state is the same picture"
        );
        assert!(overlay.update(SMALL, full).is_none());
        // A new size is a new HUD and a new image, even for the same state.
        let wider = PictureSize {
            width: 400,
            ..SMALL
        };
        let image = overlay.update(wider, full).expect("a new size");
        assert_eq!(image.size, wider);
        assert!(overlay.update(wider, full).is_none());
    }

    #[test]
    fn the_image_the_overlay_makes_is_the_huds_for_a_state_with_no_name() {
        let mut overlay = OverlayCache::default();
        let state = shows(HudState::new(0.5, 0.25, 0.0, 0.0, 0.0));
        let image = overlay.update(SMALL, state).expect("an image");
        assert!(
            image == Hud::new(SMALL).overlay(&state.hud),
            "the image is what the HUD draws for the state"
        );
    }

    #[test]
    fn the_name_of_an_item_is_made_again_and_uploaded_when_it_appears_and_when_it_goes_only() {
        let mut overlay = OverlayCache::default();
        let hud = HudState::new(1.0, 1.0, 0.0, 0.0, 0.0);
        let plain = shows(hud);
        let named = OverlayState {
            hud,
            item_name: Some("Rusted Hatchet"),
            ..OverlayState::default()
        };
        let bare = overlay.update(SMALL, plain).expect("the first image");
        assert!(overlay.update(SMALL, plain).is_none());
        let with = overlay.update(SMALL, named).expect("the name appears");
        assert!(with.rgba != bare.rgba, "the name is in the image");
        for _ in 0..3 {
            assert!(
                overlay.update(SMALL, named).is_none(),
                "the name stays: no new image, so no upload"
            );
        }
        let other = OverlayState {
            item_name: Some("Grave Maul"),
            ..named
        };
        let swapped = overlay.update(SMALL, other).expect("another name");
        assert!(swapped.rgba != with.rgba);
        let gone = overlay.update(SMALL, plain).expect("the name goes");
        assert!(gone == bare, "the HUD's own image again");
        assert!(overlay.update(SMALL, plain).is_none());
    }

    /// A play whose player has pressed the action key at the Rusted Hatchet, standing where the
    /// `item-get` view puts them: its cue has just begun.
    fn play_in_the_hatchets_cue() -> Play {
        let world = first();
        let view = crate::world::views::named(world, crate::world::views::ITEM_GET)
            .expect("the view exists");
        let mut play = play_at(Start::Ravine, Session::new(true));
        play.game = Game::placed(
            world,
            crate::world::markers::Placement {
                position: world.terrain.ground(view.eye.x, view.eye.z),
                yaw: view.yaw,
            },
            world.markers.start,
            crate::game::items::Loadout::default(),
        );
        let mut act = Actions::default();
        act.insert(Action::Act);
        play.game.update(
            world,
            &Input {
                held: act,
                pressed: act,
            },
        );
        assert!(play.game.item_cue().is_some(), "the cue began");
        play
    }

    /// A play whose player has just pressed the action key at the stranger.
    fn play_in_the_conversation() -> Play {
        let world = first();
        let view =
            crate::world::views::named(world, crate::world::views::TALK).expect("the view exists");
        let mut play = play_at(Start::Stranger, Session::new(true));
        play.game = Game::placed(
            world,
            crate::world::markers::Placement {
                position: world.terrain.ground(view.eye.x, view.eye.z),
                yaw: view.yaw,
            },
            world.markers.start,
            Loadout::default(),
        );
        tap_on(&mut play, KeyCode::KeyE);
        play.frame(world, 0.017);
        assert!(play.game.conversation().is_some(), "he talks");
        play
    }

    #[test]
    fn a_game_opens_with_the_waking_once_the_title_is_over_and_a_bench_and_the_other_starts_do_not()
    {
        let overlay = PictureSize::new((1280, 720), OVERLAY_LINES);
        let mut session = Session::new(true);
        session.title = Some(TitleScreen::default());
        let mut play = play_at(Start::Ravine, session).opening(Start::Ravine);
        run(&mut play, 200, 0.017);
        assert_eq!(play.game.fade(), 1.0, "it waits under the title");
        tap_on(&mut play, KeyCode::Enter);
        assert_eq!(play.picture(540, overlay).fade, 0.0, "black");
        run(&mut play, 60, 0.017);
        let fade = play.picture(540, overlay).fade;
        assert!((0.45..0.55).contains(&fade), "half way: {fade}");
        assert_eq!(play.overlay_state(overlay).hint, None);
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.session.screen, None, "nothing opens in the waking");
        run(&mut play, 60, 0.017);
        assert_eq!(play.picture(540, overlay).fade, 1.0);
        assert_eq!(
            play.overlay_state(overlay).hint,
            Some(crate::game::story::Hint::Walk)
        );
        for start in [Start::Stranger, Start::Forest, Start::Gate] {
            let play = play_at(start, Session::new(true)).opening(start);
            assert_eq!(play.game.fade(), 0.0, "{start:?}");
        }
        let play = play_at(Start::Ravine, Session::bench()).opening(Start::Ravine);
        assert_eq!(play.game.fade(), 0.0, "a bench run");
    }

    #[test]
    fn the_overlay_shows_the_prompt_and_opening_the_pack_ends_its_hint() {
        use crate::game::story::{Hint, Prompt};
        let world = first();
        let overlay = PictureSize::new((1280, 720), OVERLAY_LINES);
        let mut play = play_in_the_conversation();
        assert_eq!(play.overlay_state(overlay).prompt, None, "he talks");
        while play.game.conversation().is_some() {
            tap_on(&mut play, KeyCode::KeyE);
            play.frame(world, 0.017);
        }
        assert_eq!(play.overlay_state(overlay).prompt, Some(Prompt::Talk));

        let mut play = play_in_the_hatchets_cue();
        while play.game.item_cue().is_some() {
            assert_eq!(play.overlay_state(overlay).hint, None);
            play.frame(world, 0.017);
        }
        assert_eq!(play.overlay_state(overlay).hint, Some(Hint::Pack));
        tap_on(&mut play, KeyCode::Tab);
        tap_on(&mut play, KeyCode::KeyE);
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(
            play.overlay_state(overlay).hint,
            Some(Hint::Strike),
            "the hatchet is in hand"
        );
    }

    #[test]
    fn a_conversation_shows_on_the_overlay_goes_on_by_the_action_key_and_dims_the_picture() {
        let world = first();
        let mut play = play_in_the_conversation();
        let overlay = PictureSize::new((1280, 720), OVERLAY_LINES);
        let shown = |play: &Play| play.overlay_state(overlay).conversation;
        assert_eq!(shown(&play), play.game.conversation());
        run(&mut play, 60, 1.0 / 60.0);
        let said = shown(&play).expect("it goes on");
        assert!(said.is_whole());
        let light = crate::game::tuning::TALK_LIGHT;
        assert!((play.picture(540, overlay).dim - light).abs() < 1e-3);
        // The equipment screen does not open over it, and a pause holds it and is no brighter.
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.session.screen, None);
        tap_on(&mut play, KeyCode::Escape);
        assert!(play.session.paused);
        assert!((play.picture(540, overlay).dim - PAUSE_DIM.min(light)).abs() < 1e-3);
        run(&mut play, 60, 1.0 / 60.0);
        assert_eq!(shown(&play), Some(said), "nothing goes on in a pause");
        tap_on(&mut play, KeyCode::Escape);
        tap_on(&mut play, KeyCode::KeyE);
        play.frame(world, 0.017);
        assert_ne!(shown(&play).expect("the next line").line, said.line);
        while play.game.conversation().is_some() {
            tap_on(&mut play, KeyCode::KeyE);
            play.frame(world, 0.017);
        }
        assert_eq!(shown(&play), None);
        tap_on(&mut play, KeyCode::Tab);
        assert!(play.session.screen.is_some(), "once it is over it opens");
    }

    #[test]
    fn the_overlay_names_the_item_from_the_end_of_its_float_until_it_flies_away() {
        let world = first();
        let mut play = play_in_the_hatchets_cue();
        assert_eq!(
            play.overlay_state(SMALL),
            shows(play.hud_state()),
            "the press"
        );
        for step in 1..174 {
            play.game.update(world, &Input::default());
            let expected = (step >= 42).then_some("Rusted Hatchet");
            assert_eq!(play.overlay_state(SMALL).item_name, expected, "step {step}");
            assert_eq!(
                play.overlay_state(SMALL).hud,
                play.hud_state(),
                "step {step}"
            );
        }
        // The name goes with the item as it leaves for the player, 30 steps before the cue ends.
        for step in 174..204 {
            play.game.update(world, &Input::default());
            assert!(
                play.game.item_cue().is_some(),
                "step {step}: it still flies"
            );
            assert_eq!(
                play.overlay_state(SMALL),
                shows(play.hud_state()),
                "step {step}"
            );
        }
        play.game.update(world, &Input::default());
        assert!(play.game.item_cue().is_none(), "the cue is over");
        let first_item = OverlayState {
            hint: Some(crate::game::story::Hint::Pack),
            ..shows(play.hud_state())
        };
        assert_eq!(play.overlay_state(SMALL), first_item);
    }

    #[test]
    fn a_cue_makes_the_overlay_three_times_and_the_hint_after_it_once_and_no_other_frame_does() {
        let world = first();
        let mut play = play_in_the_hatchets_cue();
        let mut overlay = OverlayCache::default();
        let mut made = Vec::new();
        let mut images = Vec::new();
        if let Some(image) = overlay.update(SMALL, play.overlay_state(SMALL)) {
            made.push(0);
            images.push(image);
        }
        for step in 1..=210 {
            play.game.update(world, &Input::default());
            if let Some(image) = overlay.update(SMALL, play.overlay_state(SMALL)) {
                made.push(step);
                images.push(image);
            }
        }
        assert_eq!(
            made,
            [0, 42, 174, 204],
            "made at the press, when the name appears, when it goes (as the item flies away) and \
             when the first item is in the pack, which brings a hint"
        );
        assert!(images[1] != images[0], "the name is in the second image");
        assert!(images[2] == images[0], "and gone from the third");
    }

    /// A key event on the whole play, as the window gives it: through `held`, then to the screen or
    /// the session.
    fn key_on(play: &mut Play, code: KeyCode, state: ElementState) {
        let press = play.session.held.key(PhysicalKey::Code(code), state, false);
        play.key_pressed(press);
    }

    fn tap_on(play: &mut Play, code: KeyCode) {
        key_on(play, code, DOWN);
        key_on(play, code, UP);
    }

    fn click_on(play: &mut Play) {
        for state in [DOWN, UP] {
            let press = play.session.held.button(MouseButton::Left, state);
            play.button_pressed(press, SMALL);
        }
    }

    /// The overlay of a window 1280 wide and 720 high, which the tests of the pointer point on.
    const OVERLAY: PictureSize = PictureSize {
        width: 1280,
        height: 720,
    };

    /// Points the cursor at the middle of `rect`, a box of the overlay of `size`.
    fn point_at(play: &mut Play, size: PictureSize, rect: Rect) {
        play.session.pointer = Some(Pointer {
            x: (rect.x as f32 + rect.w as f32 / 2.0) / size.width as f32,
            y: (rect.y as f32 + rect.h as f32 / 2.0) / size.height as f32,
        });
    }

    /// A left click with the cursor where it is, in a window whose overlay is `OVERLAY`.
    fn click_here(play: &mut Play) {
        for state in [DOWN, UP] {
            let press = play.session.held.button(MouseButton::Left, state);
            play.button_pressed(press, OVERLAY);
        }
    }

    /// A play at the ravine's start whose player has taken and wears what `loadout` says.
    fn play_with(loadout: Loadout, session: Session) -> Play {
        let mut play = play_at(Start::Ravine, session);
        play.game = Game::new(first(), Start::Ravine, loadout);
        play
    }

    /// The choice of the open equipment screen.
    fn choice_of(play: &Play) -> Option<Choice> {
        play.session.screen.map(|screen| screen.choice)
    }

    /// Stands the player `metres` before the first worm's post, facing it.
    fn before_the_worm(play: &mut Play, metres: f32) {
        let world = first();
        let worm = &world.markers.monsters[0];
        let ahead = forward_of(worm.yaw);
        let at = glam::Vec2::new(worm.post.x, worm.post.z) + ahead * metres;
        put_player(
            &mut play.game,
            world,
            glam::Vec3::new(at.x, 0.0, at.y),
            yaw_of(-ahead),
        );
    }

    #[test]
    fn tab_or_i_opens_the_equipment_screen_and_tab_i_or_escape_closes_it_without_a_pause() {
        for open in [KeyCode::Tab, KeyCode::KeyI] {
            for close in [KeyCode::Tab, KeyCode::KeyI, KeyCode::Escape] {
                let mut play = play_at(Start::Ravine, Session::new(true));
                tap_on(&mut play, open);
                let opened = Choice::open(play.game.loadout());
                assert_eq!(
                    play.session.screen,
                    Some(EquipmentScreen::new(opened)),
                    "{open:?}"
                );
                assert!(!play.session.playing(), "the game stands still");
                assert_eq!(play.session.state(), PlayState::Equipment);
                tap_on(&mut play, close);
                assert_eq!(play.session.screen, None, "{open:?} then {close:?}");
                assert!(
                    !play.session.paused && play.session.playing(),
                    "{close:?} closes and does not pause"
                );
                assert_eq!(play.session.state(), PlayState::ClickToLook);
            }
        }
        // With the screen closed, Esc pauses as before and Tab is not heard in the pause.
        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Escape);
        assert!(play.session.paused);
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.session.screen, None, "not over a pause");
        assert!(play.session.paused, "and the pause stays");
    }

    #[test]
    fn the_screen_does_not_open_in_a_cue_while_dying_without_the_focus_or_in_a_bench() {
        let world = first();
        let mut play = play_in_the_hatchets_cue();
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.session.screen, None, "an item cue");
        while play.game.item_cue().is_some() {
            play.game.update(world, &play.session.take_input());
        }
        tap_on(&mut play, KeyCode::Tab);
        assert!(
            play.session.screen.is_some(),
            "once the cue is over it opens"
        );

        let mut play = play_at(Start::Ravine, Session::new(true));
        set_health(&mut play.game, 1.0);
        before_the_worm(&mut play, 2.0);
        for _ in 0..600 {
            if play.game.is_dying() {
                break;
            }
            play.game.update(world, &Input::default());
        }
        assert!(play.game.is_dying(), "the worm struck");
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.session.screen, None, "dying");

        let mut play = play_at(Start::Ravine, Session::new(true));
        play.session.set_focus(false);
        tap_on(&mut play, KeyCode::Tab);
        play.session.set_focus(true);
        assert_eq!(play.session.screen, None, "without the focus");

        let mut play = Play::new(first(), Start::Ravine, None, Session::bench(), Some(1.0));
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.session.screen, None, "a bench run is deaf");
    }

    #[test]
    fn nothing_in_the_game_moves_under_the_screen_whatever_the_keys_and_it_goes_on_after() {
        let world = first();
        // The hatchet in hand, so that an attack that got through would swing, and two herbs with
        // the health under the most, so that an R that got through would eat one.
        let kit = Loadout::new(
            &[ItemKind::HealingHerb, ItemKind::HealingHerb],
            &[ItemKind::RustedHatchet],
        );
        let mut play = play_with(kit, grabbed());
        set_health(&mut play.game, HEALTH_MAX / 2.0);
        before_the_worm(&mut play, 5.0);
        run(&mut play, 20, 1.0 / 60.0);
        assert_eq!(
            play.game.monsters()[0].phase,
            MonsterPhase::Rising,
            "the worm is rising when the screen opens"
        );
        // An attack and a turn waiting for their step when the screen opens are dropped with it.
        tap_on(&mut play, KeyCode::KeyF);
        play.session.motion(40.0, 0.0);
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(
            play.session.pending,
            Actions::default(),
            "the attack is dropped"
        );
        assert_eq!(play.session.mouse, (0.0, 0.0), "the turn is dropped");
        let pose = pose_of(&play);
        let monsters = play.game.monsters();
        let hud = play.hud_state();
        let loadout = play.game.loadout().clone();
        let health = play.game.health();
        let (clock, leftover, alpha) = (
            play.session.clock.seconds(),
            play.stepper.leftover,
            play.alpha,
        );
        for frame in 0..600 {
            match frame % 8 {
                0 => tap_on(&mut play, KeyCode::KeyF),
                1 => tap_on(&mut play, KeyCode::KeyR),
                2 => click_on(&mut play),
                3 => key_on(&mut play, KeyCode::ShiftLeft, DOWN),
                4 => tap_on(&mut play, KeyCode::KeyW),
                5 => tap_on(&mut play, KeyCode::ArrowLeft),
                6 => key_on(&mut play, KeyCode::KeyD, DOWN),
                _ => play.session.motion(30.0, -10.0),
            }
            play.frame(world, 1.0 / 60.0);
            assert_eq!(pose_of(&play), pose, "frame {frame}: the player stands");
        }
        assert_eq!(play.game.monsters(), monsters, "the worm stands still");
        assert_eq!(play.hud_state(), hud, "no bar moves");
        assert_eq!(play.session.clock.seconds(), clock, "the play clock stands");
        assert_eq!(play.stepper.leftover, leftover, "no time owed");
        assert_eq!(play.alpha, alpha);

        key_on(&mut play, KeyCode::ShiftLeft, UP);
        key_on(&mut play, KeyCode::KeyD, UP);
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(pose_of(&play), pose, "the game goes on where it stood");
        run(&mut play, 30, 1.0 / 60.0);
        assert_eq!(play.game.swing_view().phase, SwingPhase::Idle, "no swing");
        assert_eq!(play.game.loadout(), &loadout, "no herb eaten");
        assert_eq!(play.game.health(), health, "and none healed");
        assert_ne!(play.game.monsters(), monsters, "the worm goes on rising");
        assert!(play.session.clock.seconds() > clock, "the clock runs again");
        assert_eq!(pose_of(&play).eye, pose.eye, "no key is held");

        // A key still held when the screen closes is held in the game, as through a pause.
        tap_on(&mut play, KeyCode::Tab);
        key_on(&mut play, KeyCode::KeyW, DOWN);
        tap_on(&mut play, KeyCode::Tab);
        let standing = pose_of(&play);
        run(&mut play, 10, 1.0 / 60.0);
        assert!(apart(standing, pose_of(&play)) > 0.3, "it walks");
    }

    #[test]
    fn closing_the_screen_drops_what_waits_for_the_game() {
        let mut play = play_at(Start::Ravine, grabbed());
        tap_on(&mut play, KeyCode::Tab);
        // Nothing queues under the screen, so a press and a turn are put there by hand: what the
        // test sees is the drop on closing.
        play.session.pending.insert(Action::Attack);
        play.session.mouse = (5.0, 5.0);
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(
            play.session.pending,
            Actions::default(),
            "the press is dropped"
        );
        assert_eq!(play.session.mouse, (0.0, 0.0), "the turn is dropped");
    }

    #[test]
    fn under_the_screen_the_mouse_turns_nothing_the_cursor_is_free_and_the_grab_returns_with_the_game()
     {
        let mut play = play_at(Start::Ravine, grabbed());
        tap_on(&mut play, KeyCode::Tab);
        let opened = choice_of(&play);
        let before = pose_of(&play);
        play.session.motion(100.0, 50.0);
        play.frame(first(), 0.01);
        assert_eq!(pose_of(&play), before, "the mouse turns nothing");
        assert!(!play.session.grabbed(), "the cursor is free to point with");
        // The cursor sits in the middle of the window, over none of the screen's targets, so a
        // click does nothing: it grabs nothing and no attack waits.
        click_on(&mut play);
        assert!(!play.session.grabbed(), "a click does not grab the cursor");
        assert_eq!(play.session.pending, Actions::default(), "no attack waits");
        assert_eq!(choice_of(&play), opened);
        tap_on(&mut play, KeyCode::Tab);
        assert!(play.session.grabbed(), "the grab is back with the game");
        assert_eq!(
            play.session.state(),
            PlayState::Playing,
            "closing needs no click to look"
        );
        play.session.motion(100.0, 0.0);
        play.frame(first(), 0.001);
        assert!(
            pose_of(&play).yaw != before.yaw,
            "the mouse turns the view again"
        );

        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Tab);
        click_on(&mut play);
        assert!(
            !play.session.grabbed(),
            "a click on the screen grabs nothing"
        );
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.session.state(), PlayState::ClickToLook);

        // A button still down when the screen closes is not an attack held into the game.
        let mut play = play_at(Start::Ravine, grabbed());
        tap_on(&mut play, KeyCode::Tab);
        let press = play.session.held.button(MouseButton::Left, DOWN);
        play.button_pressed(press, SMALL);
        tap_on(&mut play, KeyCode::Tab);
        assert!(
            !play.session.take_input().held.contains(Action::Attack),
            "the click made under the screen is not held into the game"
        );
    }

    #[test]
    fn losing_the_focus_keeps_the_screen_open_and_deaf_and_the_focus_back_grabs_nothing() {
        let loadout = shot_loadout(None);
        let mut play = play_with(loadout.clone(), grabbed());
        tap_on(&mut play, KeyCode::Tab);
        let opened = choice_of(&play).expect("open");
        play.session.set_focus(false);
        assert_eq!(choice_of(&play), Some(opened), "still open");
        assert_eq!(play.session.state(), PlayState::Paused);
        assert!(!play.session.grabbed(), "the mouse is freed");
        tap_on(&mut play, KeyCode::KeyD);
        tap_on(&mut play, KeyCode::KeyE);
        tap_on(&mut play, KeyCode::Escape);
        assert_eq!(choice_of(&play), Some(opened), "deaf");
        assert_eq!(play.game.loadout(), &loadout);
        play.session.set_focus(true);
        assert_eq!(play.session.state(), PlayState::Equipment);
        assert!(!play.session.grabbed());
        tap_on(&mut play, KeyCode::KeyD);
        assert_eq!(choice_of(&play), Some(opened.next_item(&loadout)));
    }

    #[test]
    fn the_pointer_is_the_cursors_place_as_shares_of_the_window_and_the_same_place_on_any_overlay()
    {
        let window = PhysicalSize::new(1920, 1080);
        let pointer = Pointer::at(PhysicalPosition::new(960.0, 270.0), window).expect("a place");
        assert_eq!(pointer, Pointer { x: 0.5, y: 0.25 });
        assert_eq!(pointer.on(OVERLAY), Vec2::new(640.0, 180.0));
        assert_eq!(pointer.on(SMALL), Vec2::new(160.0, 45.0));
        assert_eq!(Pointer::MIDDLE.on(OVERLAY), Vec2::new(640.0, 360.0));
        // A cursor dragged out of the window still has a place, outside it.
        let out = Pointer::at(PhysicalPosition::new(-10.0, 2000.0), window).expect("a place");
        assert!(out.x < 0.0 && out.y > 1.0);
        // A window with no room has no place to point at.
        for window in [
            PhysicalSize::new(0, 100),
            PhysicalSize::new(100, 0),
            PhysicalSize::new(0, 0),
        ] {
            assert_eq!(Pointer::at(PhysicalPosition::new(5.0, 5.0), window), None);
        }
    }

    #[test]
    fn the_screen_lights_the_target_under_the_pointer_and_nothing_where_it_is_over_none_or_away() {
        let mut play = play_with(shot_loadout(Some(Weapon::Hatchet)), Session::new(true));
        tap_on(&mut play, KeyCode::Tab);
        let layout = equipment::layout(OVERLAY);
        let hover = |play: &Play| play.screen_state(OVERLAY).expect("open").hover;
        let chosen = choice_of(&play).expect("open").slot;
        assert_eq!(hover(&play), None, "no pointer yet");
        for (slot, plate) in Slot::ALL.into_iter().zip(layout.slots) {
            point_at(&mut play, OVERLAY, plate);
            // The slot that is chosen is lit already: it is not what the pointer is over.
            let over = (slot != chosen).then_some(equipment::Target::Slot(slot));
            assert_eq!(hover(&play), over, "{slot:?} with {chosen:?} chosen");
        }
        let (previous, next) = equipment::arrow_zones(&layout);
        let shown = play.screen_state(OVERLAY).expect("open").shown;
        let prompt = equipment::prompt_zone(&layout, shown.expect("an item"));
        for (zone, target) in [
            (previous, equipment::Target::PreviousItem),
            (next, equipment::Target::NextItem),
            (prompt, equipment::Target::Act),
        ] {
            point_at(&mut play, OVERLAY, zone);
            assert_eq!(hover(&play), Some(target));
        }
        // Over a window of the 3D, the name or the ground there is nothing to light.
        for rect in [layout.item, layout.figure, layout.name, layout.load] {
            point_at(&mut play, OVERLAY, rect);
            assert_eq!(hover(&play), None, "{rect:?}");
        }
        // The same place in the window is the same target on an overlay of another size.
        point_at(&mut play, OVERLAY, layout.slots[1]);
        let small = play.screen_state(SMALL).expect("open").hover;
        assert_eq!(small, Some(equipment::Target::Slot(Slot::Head)));
        // The pointer leaves the window: nothing is lit.
        play.session.pointer = None;
        assert_eq!(hover(&play), None);
        // A window without the focus is deaf, as to the keys, and hears again with it.
        point_at(&mut play, OVERLAY, layout.slots[1]);
        play.session.set_focus(false);
        assert_eq!(hover(&play), None);
        play.session.set_focus(true);
        assert_eq!(hover(&play), Some(equipment::Target::Slot(Slot::Head)));
    }

    #[test]
    fn a_click_on_a_slot_an_arrow_or_the_prompt_does_what_the_keys_do() {
        let loadout = shot_loadout(Some(Weapon::Hatchet));
        let mut play = play_with(loadout.clone(), Session::new(true));
        tap_on(&mut play, KeyCode::Tab);
        let layout = equipment::layout(OVERLAY);
        let open = Choice::open(&loadout);
        // A slot's plate chooses the slot, on the item it wears, as W and S do.
        point_at(&mut play, OVERLAY, layout.slots[2]);
        click_here(&mut play);
        assert_eq!(choice_of(&play), Some(Choice::at(Slot::Body, &loadout)));
        point_at(&mut play, OVERLAY, layout.slots[0]);
        click_here(&mut play);
        assert_eq!(choice_of(&play), Some(open));
        // The arrows show the item after and the item before, as D and A do, and go round.
        let (previous, next) = equipment::arrow_zones(&layout);
        point_at(&mut play, OVERLAY, next);
        click_here(&mut play);
        assert_eq!(choice_of(&play), Some(open.next_item(&loadout)));
        click_here(&mut play);
        assert_eq!(choice_of(&play), Some(open), "round to the first");
        point_at(&mut play, OVERLAY, previous);
        click_here(&mut play);
        assert_eq!(choice_of(&play), Some(open.previous_item(&loadout)));
        // The plate of the slot that is chosen keeps the item chosen in it.
        point_at(&mut play, OVERLAY, layout.slots[0]);
        click_here(&mut play);
        assert_eq!(choice_of(&play), Some(open.previous_item(&loadout)));
        // The prompt wears the maul that is shown and then takes it off, as E does. Its word gets
        // longer and shorter at its left end, so the pointer, put in the middle of the shorter
        // zone, is over the prompt again after each click.
        let shown = play.screen_state(OVERLAY).expect("open").shown;
        point_at(
            &mut play,
            OVERLAY,
            equipment::prompt_zone(&layout, shown.expect("an item")),
        );
        click_here(&mut play);
        assert_eq!(play.game.weapon(), Some(Weapon::Maul));
        click_here(&mut play);
        assert_eq!(play.game.weapon(), None);
        assert_eq!(choice_of(&play), Some(open.previous_item(&loadout)));
        // Nothing of it queued a press or grabbed the mouse.
        assert_eq!(play.session.pending, Actions::default());
        assert!(!play.session.grabbed());
    }

    #[test]
    fn a_click_on_nothing_a_right_click_and_one_with_no_pointer_or_no_focus_do_nothing() {
        let loadout = shot_loadout(Some(Weapon::Hatchet));
        let mut play = play_with(loadout.clone(), Session::new(true));
        tap_on(&mut play, KeyCode::Tab);
        let layout = equipment::layout(OVERLAY);
        let open = choice_of(&play);
        click_here(&mut play);
        for rect in [layout.item, layout.figure, layout.name, layout.load] {
            point_at(&mut play, OVERLAY, rect);
            click_here(&mut play);
        }
        assert_eq!(choice_of(&play), open, "no pointer, and nothing under it");
        assert_eq!(play.game.loadout(), &loadout);
        // The right button is not the screen's.
        point_at(&mut play, OVERLAY, layout.slots[1]);
        for state in [DOWN, UP] {
            let press = play.session.held.button(MouseButton::Right, state);
            play.button_pressed(press, OVERLAY);
        }
        assert_eq!(choice_of(&play), open);
        // A window without the focus is deaf, and a click with it is heard.
        play.session.set_focus(false);
        click_here(&mut play);
        assert_eq!(choice_of(&play), open);
        play.session.set_focus(true);
        click_here(&mut play);
        assert_eq!(choice_of(&play), Some(Choice::at(Slot::Head, &loadout)));
        // The button is not held on into the game.
        assert!(!play.session.held.actions().contains(Action::Attack));
    }

    #[test]
    fn the_screen_lends_the_grabbed_cursor_back_in_the_middle_and_the_grab_returns_when_it_closes()
    {
        let mut play = play_at(Start::Ravine, grabbed());
        assert!(play.session.grabbed() && !play.session.recentre);
        // The hidden cursor may have been left anywhere; the screen shows it in the middle of the
        // window, over none of its parts.
        play.session.pointer = Some(Pointer { x: 0.9, y: 0.1 });
        tap_on(&mut play, KeyCode::Tab);
        assert!(!play.session.grabbed(), "free and shown to point with");
        assert!(play.session.recentre, "and put in the middle");
        assert_eq!(play.session.pointer, Some(Pointer::MIDDLE));
        for overlay in [OVERLAY, SMALL] {
            let state = play.screen_state(overlay).expect("open");
            assert_eq!(
                state.hover, None,
                "nothing is lit in the middle at {overlay:?}"
            );
        }
        tap_on(&mut play, KeyCode::Escape);
        assert!(play.session.grabbed(), "the grab is back with the game");
        assert_eq!(play.session.state(), PlayState::Playing);

        // A free cursor is left where it is.
        let mut play = play_at(Start::Ravine, Session::new(true));
        let place = Some(Pointer { x: 0.9, y: 0.1 });
        play.session.pointer = place;
        tap_on(&mut play, KeyCode::Tab);
        assert!(!play.session.grabbed() && !play.session.recentre);
        assert_eq!(play.session.pointer, place);
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.session.state(), PlayState::ClickToLook);

        // A focus lost under the screen frees the mouse for good: closing grabs nothing.
        let mut play = play_at(Start::Ravine, grabbed());
        tap_on(&mut play, KeyCode::Tab);
        play.session.set_focus(false);
        play.session.set_focus(true);
        tap_on(&mut play, KeyCode::Tab);
        assert!(!play.session.grabbed());
        assert_eq!(play.session.state(), PlayState::ClickToLook);
    }

    #[test]
    fn the_overlay_is_made_again_when_the_pointer_goes_to_another_target_and_not_while_it_stays() {
        let world = first();
        let mut play = play_with(shot_loadout(None), Session::new(true));
        tap_on(&mut play, KeyCode::Tab);
        let layout = equipment::layout(SMALL);
        let (head, body) = (layout.slots[1], layout.slots[2]);
        let mut overlay = OverlayCache::default();
        let script = [
            (None, true),
            (Some(head), true),
            (Some(head), false),
            (Some(head.inset(2)), false),
            (Some(body), true),
            (Some(layout.item), true),
            (Some(layout.figure), false),
            (None, false),
            (Some(head), true),
        ];
        for (step, (place, remade)) in script.into_iter().enumerate() {
            match place {
                Some(rect) => point_at(&mut play, SMALL, rect),
                None => play.session.pointer = None,
            }
            play.frame(world, 1.0 / 60.0);
            let made = overlay.update(SMALL, play.overlay_state(SMALL));
            assert_eq!(made.is_some(), remade, "step {step}");
        }
    }

    #[test]
    fn the_screens_keys_choose_the_slot_and_the_item_as_choice_moves() {
        type Move = fn(Choice, &Loadout) -> Choice;
        let loadout = shot_loadout(Some(Weapon::Maul));
        let mut play = play_with(loadout.clone(), Session::new(true));
        tap_on(&mut play, KeyCode::Tab);
        let mut want = Choice::open(&loadout);
        assert_eq!(choice_of(&play), Some(want));
        tap_on(&mut play, KeyCode::KeyS);
        assert_eq!(choice_of(&play).map(|c| c.slot), Some(Slot::Head), "down");
        tap_on(&mut play, KeyCode::KeyW);
        tap_on(&mut play, KeyCode::KeyW);
        assert_eq!(choice_of(&play).map(|c| c.slot), Some(Slot::Legs), "up");
        want = Choice::at(Slot::Legs, &loadout);
        // Each key of the item is pressed on the weapon slot, the only one with two items, where it
        // moves. With two items a slot's next and previous are the same item, so this shows that
        // each key moves and not which way: no slot of the real items has three.
        let moves: [(KeyCode, Move); 12] = [
            (KeyCode::KeyS, Choice::next_slot),
            (KeyCode::KeyD, Choice::next_item),
            (KeyCode::ArrowRight, Choice::next_item),
            (KeyCode::KeyA, Choice::previous_item),
            (KeyCode::ArrowLeft, Choice::previous_item),
            (KeyCode::ArrowDown, Choice::next_slot),
            (KeyCode::ArrowUp, Choice::previous_slot),
            (KeyCode::KeyD, Choice::next_item),
            (KeyCode::KeyW, Choice::previous_slot),
            (KeyCode::KeyA, Choice::previous_item),
            (KeyCode::ArrowDown, Choice::next_slot),
            (KeyCode::KeyR, |choice, _| choice),
        ];
        for (code, step) in moves {
            tap_on(&mut play, code);
            want = step(want, &loadout);
            assert_eq!(choice_of(&play), Some(want), "{code:?}");
        }
        assert_eq!(play.game.loadout(), &loadout, "moving wears nothing");
    }

    #[test]
    fn e_on_the_screen_wears_the_shown_item_takes_off_the_worn_one_and_does_nothing_when_empty() {
        use ItemKind::{GraveMaul, HideCap, RustedHatchet};
        let mut play = play_with(
            Loadout::new(&[GraveMaul, HideCap], &[RustedHatchet]),
            Session::new(true),
        );
        let shown = |play: &Play| play.screen_state(SMALL).and_then(|state| state.shown);
        tap_on(&mut play, KeyCode::Tab);
        let opened = choice_of(&play);
        assert_eq!(
            shown(&play).map(|s| (s.item, s.worn)),
            Some((RustedHatchet, true))
        );
        tap_on(&mut play, KeyCode::KeyE);
        assert_eq!(play.game.weapon(), None, "taken off");
        assert_eq!(choice_of(&play), opened, "on the same item");
        assert_eq!(
            shown(&play).map(|s| (s.item, s.worn)),
            Some((RustedHatchet, false))
        );
        tap_on(&mut play, KeyCode::KeyE);
        assert_eq!(play.game.weapon(), Some(Weapon::Hatchet), "worn again");
        tap_on(&mut play, KeyCode::KeyD);
        tap_on(&mut play, KeyCode::KeyE);
        assert_eq!(play.game.weapon(), Some(Weapon::Maul), "the maul in place");
        let state = play.screen_state(SMALL).expect("open");
        assert_eq!(state.load_tenths, 90, "the load the screen shows");
        assert_eq!(
            state.shown.map(|s| (s.item, s.worn)),
            Some((GraveMaul, true))
        );
        tap_on(&mut play, KeyCode::KeyS);
        tap_on(&mut play, KeyCode::KeyE);
        assert_eq!(play.game.loadout().worn().item(Slot::Head), Some(HideCap));
        tap_on(&mut play, KeyCode::KeyS);
        let before = play.game.loadout().clone();
        assert_eq!(shown(&play), None, "the body slot has nothing");
        tap_on(&mut play, KeyCode::KeyE);
        assert_eq!(play.game.loadout(), &before, "E does nothing");
        assert_eq!(
            play.screen_state(SMALL).map(|s| s.act()),
            Some(Act::Nothing)
        );
    }

    /// Holds Shift and Forward for a second of frames and gives how far the player went.
    fn run_for_a_second(play: &mut Play) -> f32 {
        let start = pose_of(play);
        key_on(play, KeyCode::ShiftLeft, DOWN);
        key_on(play, KeyCode::KeyW, DOWN);
        run(play, 60, 1.0 / 60.0);
        key_on(play, KeyCode::ShiftLeft, UP);
        key_on(play, KeyCode::KeyW, UP);
        apart(start, pose_of(play))
    }

    #[test]
    fn a_heavy_load_worn_through_the_screen_stops_the_run_and_taking_the_maul_off_restores_it() {
        use ItemKind::{GraveMaul, HideCap, PaddedCoat, RustedHatchet, WrappedBoots};
        let taken = Loadout::new(
            &[GraveMaul, HideCap, PaddedCoat, WrappedBoots],
            &[RustedHatchet],
        );
        // The maul, then the cap, the coat and the boots, all with the screen's own keys.
        let dress = |play: &mut Play| {
            tap_on(play, KeyCode::Tab);
            tap_on(play, KeyCode::KeyD);
            tap_on(play, KeyCode::KeyE);
            for _ in 0..3 {
                tap_on(play, KeyCode::KeyS);
                tap_on(play, KeyCode::KeyE);
            }
            tap_on(play, KeyCode::Tab);
        };
        let mut play = play_with(taken.clone(), Session::new(true));
        dress(&mut play);
        let worn = play.game.loadout().worn();
        assert_eq!(worn.weapon(), Some(Weapon::Maul));
        for (slot, item) in [
            (Slot::Head, HideCap),
            (Slot::Body, PaddedCoat),
            (Slot::Legs, WrappedBoots),
        ] {
            assert_eq!(worn.item(slot), Some(item));
        }
        assert!(worn.load() > RUN_LOAD_LIMIT, "{}", worn.load());
        let heavy = run_for_a_second(&mut play);
        assert!((heavy - WALK_SPEED).abs() < 0.15, "{heavy} m: a walk");

        let mut play = play_with(taken, Session::new(true));
        dress(&mut play);
        tap_on(&mut play, KeyCode::Tab);
        tap_on(&mut play, KeyCode::KeyE);
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.game.weapon(), None, "the maul is off");
        assert!(play.game.loadout().worn().load() <= RUN_LOAD_LIMIT);
        let light = run_for_a_second(&mut play);
        assert!((light - RUN_SPEED).abs() < 0.15, "{light} m: a run");
    }

    #[test]
    fn the_screen_makes_the_overlay_when_it_opens_at_each_change_and_when_it_closes_only() {
        let world = first();
        let mut play = play_with(shot_loadout(None), Session::new(true));
        let mut overlay = OverlayCache::default();
        let script = [
            (None, 10),
            (Some(KeyCode::Tab), 30),
            (Some(KeyCode::KeyD), 30),
            (Some(KeyCode::KeyF), 30),
            (Some(KeyCode::KeyR), 30),
            (Some(KeyCode::KeyE), 30),
            (Some(KeyCode::KeyS), 30),
            (Some(KeyCode::Tab), 10),
        ];
        let mut made = Vec::new();
        let mut images = Vec::new();
        for (index, (key, frames)) in script.into_iter().enumerate() {
            if let Some(code) = key {
                tap_on(&mut play, code);
            }
            for _ in 0..frames {
                play.frame(world, 1.0 / 60.0);
                if let Some(image) = overlay.update(SMALL, play.overlay_state(SMALL)) {
                    made.push(index);
                    images.push(image);
                }
            }
        }
        assert_eq!(
            made,
            [0, 1, 2, 5, 6, 7],
            "the HUD, the opening, the item, the wearing, the slot and the closing; \
             a key that changes nothing and the turning item make none"
        );
        assert!(images[1] != images[0], "the screen is not the HUD");
        assert!(images[5] == images[0], "closed, the HUD's own image again");
    }

    #[test]
    fn the_screens_item_turns_by_the_frames_time_from_zero_while_the_play_clock_stands() {
        let world = first();
        let overlay = PictureSize::new((1280, 720), OVERLAY_LINES);
        let turn_of = |play: &Play| {
            let preview = play.picture(540, overlay).preview.expect("a preview");
            preview.item.expect("an item").turn
        };
        let mut play = play_with(shot_loadout(None), Session::new(true));
        run(&mut play, 30, 1.0 / 60.0);
        let clock = play.session.clock.seconds();
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(turn_of(&play), 0.0);
        run(&mut play, 60, 1.0 / 60.0);
        assert!(
            (turn_of(&play) - CUE_TURN_RATE).abs() < 1e-4,
            "a second's turn"
        );
        play.frame(world, 10.0);
        assert!(
            (turn_of(&play) - CUE_TURN_RATE * 1.25).abs() < 1e-4,
            "a stall adds a quarter of a second, as to the game"
        );
        play.frame(world, f64::NAN);
        assert!((turn_of(&play) - CUE_TURN_RATE * 1.25).abs() < 1e-4);
        assert_eq!(play.session.clock.seconds(), clock, "the play clock stood");
        tap_on(&mut play, KeyCode::Tab);
        run(&mut play, 10, 1.0 / 60.0);
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(turn_of(&play), 0.0, "it opens again from the start");
    }

    #[test]
    fn the_picture_is_the_worlds_with_the_screen_closed_and_the_screens_preview_when_open() {
        let overlay = PictureSize::new((1280, 720), OVERLAY_LINES);
        let mut play = play_with(shot_loadout(Some(Weapon::Maul)), Session::new(true));
        run(&mut play, 10, 1.0 / 60.0);
        let world_frame = play.picture(540, overlay);
        assert_eq!(
            world_frame,
            Frame {
                dim: 1.0,
                ..frame_of(&play.game, 540, play.alpha, play.session.clock.seconds())
            }
        );
        assert_eq!(world_frame.preview, None);
        tap_on(&mut play, KeyCode::Tab);
        tap_on(&mut play, KeyCode::KeyS);
        let loadout = play.game.loadout().clone();
        let choice = Choice::at(Slot::Head, &loadout);
        let state = EquipmentState::new(choice, &loadout);
        let screen = play.picture(540, overlay);
        assert_eq!(screen, equipment_frame(&loadout, &state, overlay, 540, 0.0));
        assert_eq!((screen.dim, screen.fade), (1.0, 1.0), "not a dimmed world");
        assert_eq!(play.overlay_state(overlay).equipment, Some(state));
        tap_on(&mut play, KeyCode::Tab);
        assert_eq!(play.picture(540, overlay), world_frame, "where it stood");
        assert_eq!(play.overlay_state(overlay), shows(play.hud_state()));
    }

    #[test]
    fn a_bench_run_counts_after_a_second_and_ends_when_its_time_is_up() {
        let mut bench = Bench::new(2.0);
        // A second of warm-up: ten frames of 100 ms, none of them counted.
        for _ in 0..10 {
            assert_eq!(bench.frame(MS(100), true), None);
        }
        assert_eq!(bench.frames, 0);
        // Then 2 s of frames of 10 ms, with one slow one.
        let mut count = None;
        for n in 0..300 {
            let time = if n == 50 { MS(40) } else { MS(10) };
            count = bench.frame(time, true);
            if count.is_some() {
                break;
            }
        }
        let count = count.expect("the time is up");
        assert!(count.seconds >= 2.0 && count.seconds < 2.02, "{count:?}");
        assert_eq!(count.slowest, MS(40));
        assert!((190..=200).contains(&count.frames), "{count:?}");
    }

    #[test]
    fn a_bench_run_that_cannot_draw_still_ends_and_counts_no_frames() {
        let mut bench = Bench::new(1.0);
        let mut count = None;
        for _ in 0..1000 {
            count = bench.frame(MS(10), false);
            if count.is_some() {
                break;
            }
        }
        let count = count.expect("the time is up");
        assert_eq!(count.frames, 0);
        assert_eq!(count.slowest, Duration::ZERO);
    }

    #[test]
    fn the_bench_line_names_the_options_and_the_measure() {
        let report = BenchReport {
            start: Start::Gate,
            size: (1920, 1080),
            vsync: false,
            lines: 540,
            ready: MS(1624),
            count: BenchCount {
                frames: 1432,
                seconds: 10.0,
                slowest: MS(9) + Duration::from_micros(412),
            },
        };
        assert_eq!(
            bench_line(&report),
            "bench: gate, 1920x1080, V-Sync off, 540 lines: ready in 1.62 s; \
             1432 frames in 10.00 s = 143.2 FPS (slowest frame 9.4 ms)"
        );
        let line = bench_line(&BenchReport {
            start: Start::Ravine,
            size: (640, 360),
            vsync: true,
            lines: 270,
            count: BenchCount {
                frames: 0,
                seconds: 0.0,
                slowest: Duration::ZERO,
            },
            ..report
        });
        assert_eq!(
            line,
            "bench: ravine, 640x360, V-Sync on, 270 lines: ready in 1.62 s; \
             0 frames in 0.00 s = 0.0 FPS (slowest frame 0.0 ms)",
            "no frames is no rate, not a division by zero"
        );
        assert!(!line.contains('\n'), "one line");
    }

    #[test]
    fn every_start_has_a_name_the_bench_line_can_print() {
        for name in Start::NAMES {
            let start = Start::named(name).expect("a start");
            let line = bench_line(&BenchReport {
                start,
                size: (1, 1),
                vsync: true,
                lines: 1,
                ready: Duration::ZERO,
                count: BenchCount {
                    frames: 1,
                    seconds: 1.0,
                    slowest: Duration::ZERO,
                },
            });
            assert!(line.starts_with(&format!("bench: {name}, ")), "{line}");
        }
    }

    /// A play under the title, the window's session with the focus.
    fn on_the_title() -> Play {
        let mut session = Session::new(true);
        session.title = Some(TitleScreen::default());
        play_at(Start::Ravine, session)
    }

    /// The pause menu's state in the overlay of `OVERLAY`, while it is open.
    fn menu_of(play: &Play) -> Option<MenuState> {
        play.overlay_state(OVERLAY).menu
    }

    #[test]
    fn under_the_title_nothing_plays_and_only_the_titles_own_clock_runs() {
        let mut play = on_the_title();
        assert!(!play.session.playing());
        assert_eq!(play.session.state(), PlayState::Title);
        press(&mut play.session, KeyCode::KeyW);
        let (pose, clock) = (pose_of(&play), play.session.clock.seconds());
        run(&mut play, 120, 1.0 / 60.0);
        assert_eq!(pose_of(&play), pose, "no step runs");
        assert_eq!(
            play.session.clock.seconds(),
            clock,
            "the play clock stands still"
        );
        assert_eq!(play.stepper.leftover, 0.0, "no time is owed");
        let seconds = play.session.title.expect("the title").seconds;
        assert!(
            (seconds - 2.0).abs() < 1e-9,
            "the title's clock ran {seconds} s"
        );
        // Without the focus the forest stands still too.
        play.session.set_focus(false);
        run(&mut play, 60, 1.0 / 60.0);
        assert_eq!(play.session.title.expect("the title").seconds, seconds);
        assert_eq!(
            play.session.state(),
            PlayState::Paused,
            "a deaf window says paused"
        );
        assert_eq!(
            title(
                PictureSize::new((1280, 720), 540),
                true,
                None,
                PlayState::Title
            ),
            "KF5 | 540 lines | V-Sync on | title"
        );
    }

    #[test]
    fn the_title_shows_the_dimmed_forest_at_its_own_time_and_the_title_over_it() {
        let mut play = on_the_title();
        run(&mut play, 30, 1.0 / 60.0);
        let frame = play.picture(540, OVERLAY);
        assert_eq!(frame.dim, crate::actors::TITLE_DIM);
        assert_eq!(frame.camera, crate::render::Camera::from(play.title_view));
        assert_eq!(frame.time, 0.5);
        assert!(frame.preview.is_none() && frame.fade == 1.0);
        assert_eq!(
            frame.actors,
            crate::render::Actors::default(),
            "nothing moves in it"
        );
        let shown = play.overlay_state(OVERLAY);
        assert_eq!(shown.title, Some(TitleState { hover: false }));
        assert_eq!((shown.menu, shown.equipment), (None, None));
        // The same title, drawn again later, is another picture of the forest and the same overlay.
        run(&mut play, 30, 1.0 / 60.0);
        assert_eq!(play.picture(540, OVERLAY).time, 1.0);
        assert_eq!(play.overlay_state(OVERLAY), shown);
        // The game begun, the world is the game's again.
        tap_on(&mut play, KeyCode::Enter);
        assert_eq!(play.picture(540, OVERLAY).dim, 1.0);
        assert_eq!(play.overlay_state(OVERLAY).title, None);
    }

    #[test]
    fn enter_begins_the_game_at_its_start_and_esc_quits() {
        let mut play = on_the_title();
        let start = pose_of(&play);
        // The other keys are not the title's: none opens a screen or queues a press.
        for code in [
            KeyCode::KeyW,
            KeyCode::KeyE,
            KeyCode::KeyF,
            KeyCode::Tab,
            KeyCode::KeyI,
        ] {
            tap_on(&mut play, code);
        }
        assert!(play.session.title.is_some() && play.session.screen.is_none());
        assert!(!play.session.paused && !play.quit);
        assert_eq!(play.session.pending, Actions::default());
        tap_on(&mut play, KeyCode::Enter);
        assert!(play.session.title.is_none() && play.session.playing());
        assert!(
            !play.quit && !play.session.grabbed(),
            "the mouse stays free until a click"
        );
        assert_eq!(play.session.state(), PlayState::ClickToLook);
        assert_eq!(
            pose_of(&play),
            start,
            "it begins where a game starts without --start"
        );
        press(&mut play.session, KeyCode::KeyW);
        run(&mut play, 30, 1.0 / 60.0);
        assert!(apart(start, pose_of(&play)) > 0.5, "and it plays");

        let mut play = on_the_title();
        tap_on(&mut play, KeyCode::Escape);
        assert!(play.quit, "Esc on the title quits");
        assert!(
            !play.session.paused && play.session.title.is_some(),
            "and opens no menu"
        );
    }

    #[test]
    fn a_window_without_the_focus_hears_neither_enter_nor_esc_on_the_title() {
        let mut play = on_the_title();
        play.session.set_focus(false);
        tap_on(&mut play, KeyCode::Enter);
        tap_on(&mut play, KeyCode::Escape);
        assert!(play.session.title.is_some() && !play.quit);
    }

    #[test]
    fn the_prompt_lights_under_the_cursor_and_a_click_on_it_begins_the_game_and_grabs_the_mouse() {
        let mut play = on_the_title();
        let prompt = crate::ui::title::layout(OVERLAY).prompt;
        let hovered = |play: &Play| play.overlay_state(OVERLAY).title.expect("the title").hover;
        assert!(!hovered(&play));
        point_at(&mut play, OVERLAY, prompt);
        assert!(hovered(&play));
        // The same place in the window is the prompt on an overlay of another size.
        assert!(play.over_title_prompt(SMALL));
        // The pointer lights it and chooses nothing; a click elsewhere does nothing.
        let corner = Rect {
            x: 10,
            y: 10,
            w: 4,
            h: 4,
        };
        point_at(&mut play, OVERLAY, corner);
        assert!(!hovered(&play));
        click_here(&mut play);
        assert!(play.session.title.is_some() && !play.session.grabbed());
        // Another button is not a click on it.
        point_at(&mut play, OVERLAY, prompt);
        let press = play.session.held.button(MouseButton::Right, DOWN);
        play.button_pressed(press, OVERLAY);
        assert!(play.session.title.is_some());
        // The pointer leaves the window, or the window loses the focus: nothing is lit.
        play.session.pointer = None;
        assert!(!hovered(&play));
        point_at(&mut play, OVERLAY, prompt);
        play.session.set_focus(false);
        assert!(!hovered(&play));
        click_here(&mut play);
        assert!(
            play.session.title.is_some(),
            "a window without the focus is deaf"
        );
        play.session.set_focus(true);

        click_here(&mut play);
        assert!(play.session.title.is_none() && play.session.playing());
        assert!(
            play.session.grabbed(),
            "the click that began the game grabs the mouse"
        );
        let input = input_of(&mut play.session);
        assert!(
            !input.held.contains(Action::Attack) && !input.pressed.contains(Action::Attack),
            "and is not an attack"
        );
    }

    #[test]
    fn esc_opens_the_pause_menu_on_resume_and_esc_closes_it_and_nothing_runs_under_it() {
        let mut play = play_at(Start::Ravine, grabbed());
        assert_eq!(menu_of(&play), None);
        tap_on(&mut play, KeyCode::Escape);
        assert_eq!(
            menu_of(&play),
            Some(MenuState {
                chosen: menu::Row::Resume,
                vsync: true,
                hover: None
            })
        );
        assert_eq!(play.session.state(), PlayState::Paused);
        assert!(!play.session.grabbed(), "the pause frees the mouse");
        assert_eq!(
            play.picture(540, OVERLAY).dim,
            PAUSE_DIM,
            "over the dimmed view"
        );
        // The game stands still and hears none of its keys.
        let (pose, clock) = (pose_of(&play), play.session.clock.seconds());
        for code in [
            KeyCode::KeyF,
            KeyCode::KeyR,
            KeyCode::Tab,
            KeyCode::ShiftLeft,
        ] {
            tap_on(&mut play, code);
        }
        run(&mut play, 120, 1.0 / 60.0);
        assert_eq!(
            (pose_of(&play), play.session.clock.seconds()),
            (pose, clock)
        );
        assert!(
            play.session.screen.is_none(),
            "Tab opens no equipment screen in a pause"
        );
        assert_eq!(play.session.pending, Actions::default());
        assert!(menu_of(&play).is_some());
        tap_on(&mut play, KeyCode::Escape);
        assert_eq!(menu_of(&play), None);
        assert!(play.session.playing() && !play.quit);
        assert_eq!(
            play.session.state(),
            PlayState::ClickToLook,
            "Esc resumes and the mouse stays free until a click"
        );
    }

    #[test]
    fn the_menu_opens_on_resume_each_time_and_the_keys_choose_a_row() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Escape);
        let chosen = |play: &Play| menu_of(play).expect("open").chosen;
        for (code, row) in [
            (KeyCode::KeyS, menu::Row::Vsync),
            (KeyCode::ArrowDown, menu::Row::Quit),
            (KeyCode::KeyS, menu::Row::Resume),
            (KeyCode::KeyW, menu::Row::Quit),
            (KeyCode::ArrowUp, menu::Row::Vsync),
        ] {
            tap_on(&mut play, code);
            assert_eq!(chosen(&play), row, "{code:?}");
        }
        assert!(
            !play.quit && play.session.paused,
            "choosing does nothing else"
        );
        tap_on(&mut play, KeyCode::Escape);
        tap_on(&mut play, KeyCode::Escape);
        assert_eq!(
            chosen(&play),
            menu::Row::Resume,
            "a new opening starts on Resume"
        );
    }

    #[test]
    fn enter_or_e_on_resume_resumes_with_the_mouse_free() {
        for code in [KeyCode::Enter, KeyCode::KeyE] {
            let mut play = play_at(Start::Ravine, grabbed());
            tap_on(&mut play, KeyCode::Escape);
            tap_on(&mut play, code);
            assert_eq!(menu_of(&play), None, "{code:?}");
            assert!(play.session.playing() && !play.quit);
            assert!(
                !play.session.grabbed(),
                "{code:?}: the mouse is free until a click"
            );
            assert_eq!(
                play.session.pending,
                Actions::default(),
                "the key was the menu's"
            );
        }
    }

    #[test]
    fn v_sync_turns_over_with_enter_and_is_set_off_and_on_with_the_side_keys() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Escape);
        // The side keys do nothing on the other rows.
        for code in [
            KeyCode::KeyA,
            KeyCode::KeyD,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
        ] {
            tap_on(&mut play, code);
        }
        assert!(play.settings.vsync);
        tap_on(&mut play, KeyCode::KeyS);
        tap_on(&mut play, KeyCode::Enter);
        assert!(!play.settings.vsync, "Enter turns it over");
        assert_eq!(menu_of(&play).map(|menu| menu.vsync), Some(false));
        assert!(play.session.paused, "the menu stays open");
        tap_on(&mut play, KeyCode::KeyE);
        assert!(play.settings.vsync, "and so does E");
        tap_on(&mut play, KeyCode::KeyA);
        assert!(!play.settings.vsync, "A sets it off");
        tap_on(&mut play, KeyCode::ArrowLeft);
        assert!(!play.settings.vsync, "and Left when it is off");
        tap_on(&mut play, KeyCode::KeyD);
        assert!(play.settings.vsync, "D sets it on");
        tap_on(&mut play, KeyCode::ArrowLeft);
        assert!(!play.settings.vsync);
        tap_on(&mut play, KeyCode::ArrowRight);
        assert!(play.settings.vsync);
        assert!(!play.quit && play.session.paused);
    }

    #[test]
    fn quit_ends_the_game_and_only_quit_does() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Escape);
        tap_on(&mut play, KeyCode::KeyW);
        assert!(!play.quit, "choosing Quit is not quitting");
        tap_on(&mut play, KeyCode::Enter);
        assert!(play.quit);
        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Escape);
        tap_on(&mut play, KeyCode::Enter);
        tap_on(&mut play, KeyCode::Escape);
        tap_on(&mut play, KeyCode::Escape);
        assert!(!play.quit, "Resume and Esc do not quit");
    }

    #[test]
    fn the_pointer_lights_a_row_and_a_click_does_what_enter_does_on_it() {
        let layout = crate::ui::menu::layout(OVERLAY);
        let [resume, vsync, quit] = layout.rows;
        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Escape);
        assert_eq!(menu_of(&play).and_then(|menu| menu.hover), None);
        point_at(&mut play, OVERLAY, quit);
        assert_eq!(
            menu_of(&play).map(|menu| (menu.chosen, menu.hover)),
            Some((menu::Row::Resume, Some(menu::Row::Quit))),
            "pointing lights a row and chooses none"
        );
        // The same place is the same row on an overlay of another size.
        assert_eq!(play.row_under_pointer(SMALL), Some(menu::Row::Quit));
        // A click on V-Sync chooses it and turns it over; the menu stays open.
        point_at(&mut play, OVERLAY, vsync);
        click_here(&mut play);
        assert!(!play.settings.vsync && play.session.paused && !play.quit);
        assert_eq!(
            menu_of(&play).map(|menu| menu.chosen),
            Some(menu::Row::Vsync)
        );
        click_here(&mut play);
        assert!(play.settings.vsync);
        // A click on nothing (the heading, the panel's edge, outside it), another button, a window
        // without the focus and a cursor that left do nothing.
        let corner = Rect {
            x: 5,
            y: 5,
            w: 4,
            h: 4,
        };
        let panel_edge = Rect {
            x: layout.panel.x + 2,
            y: layout.panel.y + 2,
            w: 4,
            h: 4,
        };
        for rect in [layout.heading, panel_edge, corner] {
            point_at(&mut play, OVERLAY, rect);
            click_here(&mut play);
        }
        point_at(&mut play, OVERLAY, quit);
        let press = play.session.held.button(MouseButton::Right, DOWN);
        play.button_pressed(press, OVERLAY);
        play.session.pointer = None;
        click_here(&mut play);
        play.session.pointer = Some(Pointer::MIDDLE);
        click_here(&mut play);
        point_at(&mut play, OVERLAY, quit);
        play.session.set_focus(false);
        assert_eq!(
            menu_of(&play).and_then(|menu| menu.hover),
            None,
            "deaf: nothing is lit"
        );
        click_here(&mut play);
        assert!(play.session.paused && !play.quit && play.settings.vsync);
        play.session.set_focus(true);
        // Quit quits.
        point_at(&mut play, OVERLAY, quit);
        click_here(&mut play);
        assert!(play.quit);
        // Resume resumes and grabs the mouse: the click is the player's own, and not an attack.
        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Escape);
        point_at(&mut play, OVERLAY, resume);
        click_here(&mut play);
        assert!(play.session.playing() && play.session.grabbed() && !play.quit);
        assert_eq!(menu_of(&play), None);
        assert_eq!(input_of(&mut play.session), Input::default());
    }

    #[test]
    fn a_menu_opened_from_a_grabbed_mouse_shows_the_cursor_over_no_row() {
        let mut play = play_at(Start::Ravine, grabbed());
        tap_on(&mut play, KeyCode::Escape);
        assert!(
            std::mem::take(&mut play.session.recentre),
            "the window centres the cursor"
        );
        assert_eq!(play.session.pointer, Some(Pointer::MIDDLE));
        assert_eq!(menu_of(&play).and_then(|menu| menu.hover), None);
        // A mouse that was free stays where it is.
        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Escape);
        assert!(!play.session.recentre);
    }

    #[test]
    fn the_menu_and_the_equipment_screen_never_show_together_and_a_bench_run_has_neither() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        tap_on(&mut play, KeyCode::Tab);
        tap_on(&mut play, KeyCode::Escape);
        let shown = play.overlay_state(OVERLAY);
        assert_eq!(
            (shown.menu, shown.equipment.is_some()),
            (None, false),
            "Esc closed the screen"
        );
        assert!(!play.session.paused);
        let mut play = play_at(Start::Ravine, Session::bench());
        tap_on(&mut play, KeyCode::Escape);
        tap_on(&mut play, KeyCode::Enter);
        assert_eq!(play.overlay_state(OVERLAY).menu, None);
        assert!(play.session.playing() && !play.quit);
    }

    #[test]
    fn the_overlay_is_made_again_when_the_menu_opens_a_row_is_pointed_at_and_v_sync_changes() {
        let mut play = play_at(Start::Ravine, Session::new(true));
        let mut cache = OverlayCache::default();
        let mut made = |play: &Play| cache.update(OVERLAY, play.overlay_state(OVERLAY)).is_some();
        let quit = crate::ui::menu::layout(OVERLAY).rows[2];
        assert!(made(&play), "the first image");
        assert!(!made(&play));
        tap_on(&mut play, KeyCode::Escape);
        assert!(made(&play), "the menu opens");
        assert!(!made(&play), "an open menu is made once");
        point_at(&mut play, OVERLAY, quit);
        assert!(made(&play), "a row is pointed at");
        point_at(&mut play, OVERLAY, quit.inset(3));
        assert!(!made(&play), "moving within a row changes nothing");
        tap_on(&mut play, KeyCode::KeyS);
        assert!(made(&play), "the chosen row moves");
        tap_on(&mut play, KeyCode::Enter);
        assert!(made(&play), "V-Sync turns over");
        tap_on(&mut play, KeyCode::Escape);
        assert!(made(&play), "the menu closes");
    }
    /// A play in front of the gate that the guardian's death has opened, holding the walk key.
    fn walking_into_the_open_gate(session: Session) -> Play {
        let world = first();
        let mut play = play_at(Start::Gate, session);
        slay_warden(&mut play.game);
        for _ in 0..600 {
            if play.game.gate_sunk(1.0) >= 1.0 {
                break;
            }
            run(&mut play, 1, 1.0 / 60.0);
        }
        assert_eq!(play.game.gate_sunk(1.0), 1.0, "the gate opened");
        let gate = &world.markers.gate;
        put_player(&mut play.game, world, gate.approach, yaw_of(gate.into));
        key_on(&mut play, KeyCode::KeyW, DOWN);
        play
    }

    /// Runs `play` until the closing screen shows its lines.
    fn to_the_closing_lines(play: &mut Play) {
        for _ in 0..600 {
            if play.game.ending_shows() {
                return;
            }
            run(play, 1, 1.0 / 60.0);
        }
        panic!("the ending did not come");
    }

    /// The game as a new one from the wake-up stands, as text, to compare two whole games.
    fn a_new_game() -> String {
        let mut game = Game::new(first(), Start::Ravine, Start::Ravine.loadout(None));
        game.wake_up();
        format!("{game:?}")
    }

    fn ending_of(play: &Play) -> Option<EndingState> {
        play.overlay_state(OVERLAY).ending
    }

    #[test]
    fn the_doorway_leads_to_the_closing_screen_and_enter_starts_a_new_game_from_the_wake_up() {
        let mut play = walking_into_the_open_gate(grabbed());
        assert_eq!(ending_of(&play), None);
        for _ in 0..600 {
            if play.game.is_ending() {
                break;
            }
            run(&mut play, 1, 1.0 / 60.0);
        }
        assert_eq!(
            ending_of(&play),
            Some(EndingState::default()),
            "the HUD is gone and the lines wait for the black"
        );
        assert!(play.session.grabbed());
        tap_on(&mut play, KeyCode::Enter);
        assert!(!play.restart, "Enter does nothing before the lines");
        play.session.recentre = false;
        to_the_closing_lines(&mut play);
        assert_eq!(
            ending_of(&play),
            Some(EndingState {
                lines: true,
                hover: false
            })
        );
        assert!(!play.session.grabbed(), "the cursor is lent to the prompt");
        assert!(std::mem::take(&mut play.session.recentre));
        tap_on(&mut play, KeyCode::Tab);
        assert!(play.session.screen.is_none(), "no equipment screen");
        tap_on(&mut play, KeyCode::Enter);
        key_on(&mut play, KeyCode::KeyW, UP);
        run(&mut play, 1, 0.0);
        assert_eq!(format!("{:?}", play.game), a_new_game());
        assert_eq!(ending_of(&play), None);
        assert!(play.session.grabbed(), "the mouse is grabbed again");
        assert_eq!(play.session.pending, Actions::default());
    }

    #[test]
    fn on_the_closing_screen_only_a_click_on_the_prompt_starts_over() {
        let mut play = walking_into_the_open_gate(Session::new(true));
        to_the_closing_lines(&mut play);
        key_on(&mut play, KeyCode::KeyW, UP);
        play.session.pointer = Some(Pointer::MIDDLE);
        click_here(&mut play);
        assert!(!play.restart, "a click beside the prompt does nothing");
        assert!(!play.session.grabbed);
        assert_eq!(play.session.state(), PlayState::Playing, "no click to look");
        let prompt = crate::ui::ending::layout(OVERLAY).prompt;
        point_at(&mut play, OVERLAY, prompt);
        assert_eq!(ending_of(&play).map(|ending| ending.hover), Some(true));
        click_here(&mut play);
        run(&mut play, 1, 0.0);
        assert_eq!(format!("{:?}", play.game), a_new_game());
        assert!(play.session.grabbed(), "the click grabs the mouse");
        assert_eq!(play.session.pending, Actions::default(), "and is no attack");
    }

    #[test]
    fn esc_opens_the_pause_menu_over_the_closing_screen_and_a_deaf_window_does_not_start_over() {
        let mut play = walking_into_the_open_gate(grabbed());
        to_the_closing_lines(&mut play);
        key_on(&mut play, KeyCode::KeyW, UP);
        tap_on(&mut play, KeyCode::Escape);
        let shown = play.overlay_state(OVERLAY);
        assert!(shown.menu.is_some() && shown.ending.is_some());
        tap_on(&mut play, KeyCode::Enter);
        assert!(!play.restart, "Enter is the menu's: it resumes");
        assert!(!play.session.paused);
        assert!(ending_of(&play).is_some_and(|ending| ending.lines));
        play.session.set_focus(false);
        tap_on(&mut play, KeyCode::Enter);
        run(&mut play, 1, 1.0 / 60.0);
        assert!(play.game.is_ending() && !play.restart);
    }
}
