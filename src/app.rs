//! The window: the winit event loop, its input, the play clock and the title bar.

use std::collections::VecDeque;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::input::Held;
use crate::render::{
    Camera, Frame, Gpu, PictureSize, Renderer, Scene, Target, WindowSurface, require_adapter,
};
use crate::world::views;

/// The title is rebuilt at this interval, so it refreshes several times a second.
const TITLE_REFRESH: Duration = Duration::from_millis(250);
/// The frame rate in the title averages the frames of this long, so it does not jump around.
const STATS_WINDOW: Duration = Duration::from_secs(1);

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowOptions {
    /// The window's first size in physical pixels, whatever the display scaling.
    pub size: (u32, u32),
    /// The 3D picture's height in lines.
    pub lines: u32,
    /// Whether presenting waits for the display's refresh.
    pub vsync: bool,
    /// The seed of the level's scatter of trees, rocks and motes.
    pub seed: u64,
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

/// The window title, e.g. `KF5 | 540 lines | V-Sync on | 60 FPS (16.7 ms)`: the picture's actual
/// line count, the V-Sync state, then the frame rate. Without a sample yet, the frame rate part is
/// left out instead of showing zeros.
fn title(picture: PictureSize, vsync: bool, sample: Option<FrameSample>) -> String {
    let base = format!(
        "KF5 | {} lines | V-Sync {}",
        picture.height,
        if vsync { "on" } else { "off" }
    );
    match sample {
        Some(sample) => format!("{base} | {:.0} FPS ({:.1} ms)", sample.fps, sample.frame_ms),
        None => base,
    }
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

/// The input and the clock of the game, which the window's focus governs: without the focus the
/// clock stands still, and a key that was down is forgotten, since its release goes to another
/// window.
#[derive(Debug)]
struct Session {
    /// The keys and buttons that are down.
    held: Held,
    focused: bool,
    clock: PlayClock,
}

impl Session {
    /// A window starts with the focus.
    fn new() -> Self {
        Self {
            held: Held::default(),
            focused: true,
            clock: PlayClock::default(),
        }
    }

    fn set_focus(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.held.clear();
        }
    }

    /// Moves the clock on by the time of one frame, unless the window lacks the focus.
    fn advance(&mut self, seconds: f32) {
        self.clock.advance(seconds, !self.focused);
    }
}

/// Opens the window and runs until it is closed.
pub fn run(options: WindowOptions) -> Result<()> {
    // The level takes a second or so to make; it is made while the window and the device open.
    let scene = thread::spawn(move || Scene::build(options.seed));
    let event_loop = EventLoop::new().context("could not start the event loop")?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        running: None,
        scene: Some(scene),
        options,
        error: None,
    };
    event_loop
        .run_app(&mut app)
        .context("the event loop failed")?;
    app.error.map_or(Ok(()), Err)
}

struct App {
    running: Option<Running>,
    /// The level being made, until the window takes it.
    scene: Option<JoinHandle<Scene>>,
    options: WindowOptions,
    /// Why the window could not open or had to close, returned by [`run`].
    error: Option<anyhow::Error>,
}

struct Running {
    // Fields drop in this order: the swap chain and the renderer go before the device and the
    // window they use.
    surface: WindowSurface,
    renderer: Renderer,
    gpu: Gpu,
    window: Arc<Window>,
    /// Where the picture is seen from: the ravine at the wake-up, until the player can walk.
    camera: Camera,
    /// The picture's height in lines.
    lines: u32,
    vsync: bool,
    session: Session,
    stats: FrameStats,
    last_frame: Instant,
    /// The latest frame rate sample and the picture size the title shows.
    sample: Option<FrameSample>,
    picture: PictureSize,
    /// The title the window has now: set again only when it changes.
    window_title: String,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        let Some(scene) = self.scene.take() else {
            return;
        };
        match Running::new(event_loop, self.options, scene) {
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
        match event {
            WindowEvent::Resized(size) => running.surface.resize(&running.gpu, size.into()),
            WindowEvent::KeyboardInput { event, .. } => {
                running
                    .session
                    .held
                    .key(event.physical_key, event.state, event.repeat);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                running.session.held.button(button, state);
            }
            WindowEvent::Focused(focused) => running.session.set_focus(focused),
            WindowEvent::RedrawRequested => {
                if let Some(message) = running.gpu.take_error() {
                    self.error = Some(anyhow::anyhow!(message));
                    event_loop.exit();
                    return;
                }
                running.redraw();
            }
            _ => {}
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
        scene: JoinHandle<Scene>,
    ) -> Result<Self> {
        let picture = PictureSize::new(options.size, options.lines);
        let window_title = title(picture, options.vsync, None);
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
        let view = views::named(&scene.world, views::DEFAULT).context("the default view exists")?;
        let renderer = Renderer::new(&gpu, surface.format(), &scene);
        Ok(Self {
            window,
            gpu,
            surface,
            renderer,
            camera: Camera::from(view),
            lines: options.lines,
            vsync: options.vsync,
            session: Session::new(),
            stats: FrameStats::new(TITLE_REFRESH, STATS_WINDOW),
            last_frame: Instant::now(),
            sample: None,
            picture,
            window_title,
        })
    }

    /// Sets the window title when the sample or the picture size changed it.
    fn refresh_title(&mut self) {
        let text = title(self.picture, self.vsync, self.sample);
        if text != self.window_title {
            self.window.set_title(&text);
            self.window_title = text;
        }
    }

    fn redraw(&mut self) {
        let now = Instant::now();
        let frame_time = now - self.last_frame;
        self.last_frame = now;
        self.session.advance(frame_time.as_secs_f32());
        if let Some(sample) = self.stats.record(frame_time) {
            self.sample = Some(sample);
            self.refresh_title();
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
            return;
        };
        // The frame's own size, which can differ from the window's for a moment after a resize.
        let target_size = (frame.texture.width(), frame.texture.height());
        let picture = PictureSize::new(target_size, self.lines);
        if picture != self.picture {
            self.picture = picture;
            self.refresh_title();
        }
        let shown = Frame {
            time: self.session.clock.seconds(),
            ..Frame::new(self.camera, self.lines)
        };
        self.renderer.render(
            &self.gpu,
            &shown,
            Target {
                view: &view,
                size: target_size,
            },
        );
        self.surface.present(&self.gpu, frame);
    }
}

#[cfg(test)]
mod tests {
    use winit::event::ElementState;
    use winit::keyboard::{KeyCode, PhysicalKey};

    use super::*;
    use crate::input::{Action, Actions};

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn press(session: &mut Session, key: KeyCode) {
        session
            .held
            .key(PhysicalKey::Code(key), ElementState::Pressed, false);
    }

    #[test]
    fn losing_the_focus_forgets_the_keys_that_were_down() {
        let mut session = Session::new();
        press(&mut session, KeyCode::KeyW);
        press(&mut session, KeyCode::ShiftLeft);
        assert!(session.held.actions().contains(Action::Forward));
        session.set_focus(false);
        assert_eq!(session.held.actions(), Actions::default());
        session.set_focus(true);
        assert_eq!(
            session.held.actions(),
            Actions::default(),
            "getting the focus back does not bring them back"
        );
    }

    #[test]
    fn the_clock_stands_still_without_the_focus_and_carries_on_with_it() {
        let mut session = Session::new();
        session.advance(0.5);
        assert_eq!(session.clock.seconds(), 0.5);
        session.set_focus(false);
        session.advance(10.0);
        assert_eq!(session.clock.seconds(), 0.5);
        session.set_focus(true);
        session.advance(0.25);
        assert_eq!(session.clock.seconds(), 0.75);
    }

    #[test]
    fn a_new_session_has_the_focus_and_no_key_down() {
        let session = Session::new();
        assert!(session.focused);
        assert_eq!(session.held.actions(), Actions::default());
        assert_eq!(session.clock.seconds(), 0.0);
    }

    #[test]
    fn the_title_shows_the_picture_lines_v_sync_the_frame_rate_and_frame_time() {
        let sample = FrameSample {
            fps: 60.0,
            frame_ms: 16.67,
        };
        assert_eq!(
            title(PictureSize::new((1280, 720), 540), true, Some(sample)),
            "KF5 | 540 lines | V-Sync on | 60 FPS (16.7 ms)"
        );
    }

    #[test]
    fn the_title_has_no_frame_rate_before_the_first_sample() {
        assert_eq!(
            title(PictureSize::new((1280, 720), 540), true, None),
            "KF5 | 540 lines | V-Sync on"
        );
    }

    #[test]
    fn the_title_shows_when_v_sync_is_off() {
        assert_eq!(
            title(PictureSize::new((1280, 720), 540), false, None),
            "KF5 | 540 lines | V-Sync off"
        );
    }

    #[test]
    fn the_title_shows_the_lines_the_picture_has() {
        assert_eq!(
            title(PictureSize::new((1920, 1080), 270), true, None),
            "KF5 | 270 lines | V-Sync on"
        );
        assert_eq!(
            title(PictureSize::new((1280, 720), 1080), true, None),
            "KF5 | 1080 lines | V-Sync on"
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
}
