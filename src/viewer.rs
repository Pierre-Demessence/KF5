//! The model viewer. The camera, clip clock and pointer capture are independent of play.
//! Each sample is a whole game tick, including both ends of a clip.

pub mod models;

use std::f32::consts::{FRAC_PI_2, TAU};

use glam::Vec2;
use models::{CATALOG, Clip, Model};

use crate::render::{PictureSize, PreviewWindow};
use crate::ui::viewer::{Layout, ROWS};

/// Everything the 3D pass needs. Camera offsets are fractions of the preview window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub model: Model,
    pub clip: Option<Clip>,
    pub frame: u32,
    pub window: PreviewWindow,
    pub yaw: f32,
    pub pitch: f32,
    pub pan: Vec2,
    pub zoom: f32,
    pub bright: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    Category,
    Animation,
}

/// Mouse targets and their keyboard equivalents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Open(Menu),
    Filter(Option<&'static str>),
    Select(Model),
    Page(isize),
    ChangeModel(isize),
    Animate(Clip),
    Play,
    Loop,
    Speed,
    Step(i32),
    Scrub,
    Spin,
    Light,
    Reset,
    Stage,
    Exit,
}

/// Only this part of the state affects the panels. The frame number and playhead
/// move independently so playback never has to repaint a list or a metal frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Panel {
    pub model: Model,
    pub clip: Option<Clip>,
    pub category: Option<&'static str>,
    pub scroll: usize,
    pub menu: Option<Menu>,
    pub hover: Option<Action>,
    pub playing: bool,
    pub looping: bool,
    pub speed: usize,
    pub spin: bool,
    pub bright: bool,
}

pub(crate) const SPEEDS: [(f64, &str); 4] =
    [(1., "1x"), (0.5, "0.5x"), (0.25, "0.25x"), (2., "2x")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Heading(&'static str),
    Entry(Model),
}

impl Panel {
    pub fn entries(&self) -> impl Iterator<Item = Model> {
        CATALOG
            .iter()
            .copied()
            .filter(|model| self.category.is_none_or(|name| model.category() == name))
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut heading = self.category;
        for model in self.entries() {
            if heading != Some(model.category()) {
                heading = Some(model.category());
                rows.push(Row::Heading(model.category()));
            }
            rows.push(Row::Entry(model));
        }
        rows
    }

    fn scroll_by(&mut self, by: isize) {
        self.scroll = self
            .scroll
            .saturating_add_signed(by)
            .min(self.rows().len().saturating_sub(ROWS));
    }
}

#[derive(Clone, Copy, Debug)]
enum Drag {
    Orbit,
    Pan,
    Scrub,
}

#[derive(Debug)]
pub struct Viewer {
    panel: Panel,
    position: f64,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan: Vec2,
    drag: Option<Drag>,
    pointer: Option<Vec2>,
    wheel: f32,
}

impl Default for Viewer {
    fn default() -> Self {
        let model = CATALOG[0];
        let clip = model.clips().first().copied();
        Self {
            panel: Panel {
                model,
                clip,
                category: None,
                scroll: 0,
                menu: None,
                hover: None,
                playing: clip.is_some(),
                looping: true,
                speed: 0,
                spin: false,
                bright: false,
            },
            position: 0.,
            yaw: 0.,
            pitch: 0.15,
            zoom: 1.,
            pan: Vec2::ZERO,
            drag: None,
            pointer: None,
            wheel: 0.,
        }
    }
}

impl Viewer {
    pub fn view(&self, size: PictureSize) -> View {
        View {
            model: self.panel.model,
            clip: self.panel.clip,
            frame: self.frame(),
            window: Layout::new(size).window(),
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: self.zoom,
            bright: self.panel.bright,
            pan: self.pan,
        }
    }

    pub(crate) fn panel(&self, size: PictureSize) -> Panel {
        let mut panel = self.panel;
        if let Some(at) = self.pointer {
            panel.hover = Layout::new(size)
                .target(&panel, at)
                .filter(|action| *action != Action::Stage);
        }
        panel
    }

    pub fn frame(&self) -> u32 {
        self.position as u32
    }

    pub fn advance(&mut self, seconds: f64) {
        if self.panel.spin {
            self.yaw = (self.yaw + seconds as f32 * TAU / 12.).rem_euclid(TAU);
        }
        if self.panel.playing
            && let Some(clip) = self.panel.clip
        {
            self.position += seconds * 60. * SPEEDS[self.panel.speed].0;
            // An exact tick expressed in seconds can land a few ulps short
            // when converted back. Snap within a nanosecond before wrapping.
            let nearest = self.position.round();
            if (self.position - nearest).abs() < 60e-9 {
                self.position = nearest;
            }
            let end = f64::from(clip.frames());
            if self.panel.looping {
                // Hold the final sample for one tick, just like every other frame.
                self.position %= end + 1.;
            } else if self.position >= end {
                self.position = end;
                self.panel.playing = false;
            }
        }
    }

    fn reset_camera(&mut self) {
        self.yaw = 0.;
        self.pitch = 0.15;
        self.pan = Vec2::ZERO;
        self.zoom = 1.;
        self.panel.spin = false;
    }

    pub fn select(&mut self, model: Model) {
        if self
            .panel
            .category
            .is_some_and(|name| name != model.category())
        {
            self.panel.category = None;
        }
        self.drag = None;
        self.panel.menu = None;
        self.panel.model = model;
        self.panel.clip = model.clips().first().copied();
        self.panel.playing = self.panel.clip.is_some();
        self.position = 0.;
        self.reset_camera();
        self.reveal_selection();
    }

    fn reveal_selection(&mut self) {
        let model = self.panel.model;
        let rows = self.panel.rows();
        let index = rows
            .iter()
            .position(|row| *row == Row::Entry(model))
            .expect("model in catalog");
        if index < self.panel.scroll {
            self.panel.scroll = index.saturating_sub(1);
        } else if index >= self.panel.scroll + ROWS {
            self.panel.scroll = index + 1 - ROWS;
        }
    }

    fn seek(&mut self, frame: f64) {
        if let Some(clip) = self.panel.clip {
            self.panel.playing = false;
            self.panel.spin = false;
            self.position = frame.round().clamp(0., f64::from(clip.frames()));
        }
    }

    /// True asks the window to return to the game. Escape closes an open menu first.
    pub(crate) fn act(&mut self, action: Action) -> bool {
        let menu = self.panel.menu.take();
        match action {
            Action::Exit => return menu.is_none(),
            Action::Open(which) if menu != Some(which) => self.panel.menu = Some(which),
            Action::Filter(category) => {
                self.panel.category = category;
                self.panel.scroll = 0;
                let first = self.panel.entries().next().expect("nonempty category");
                if category.is_some_and(|name| name != self.panel.model.category()) {
                    self.select(first);
                } else {
                    self.reveal_selection();
                }
            }
            Action::Select(model) => self.select(model),
            Action::ChangeModel(by) => {
                let count = self.panel.entries().count();
                let index = self
                    .panel
                    .entries()
                    .position(|m| m == self.panel.model)
                    .expect("selection in category");
                let next = self
                    .panel
                    .entries()
                    .nth((index as isize + by).rem_euclid(count as isize) as usize)
                    .unwrap();
                self.select(next);
            }
            Action::Page(by) => self.panel.scroll_by(by * ROWS as isize),
            Action::Animate(clip) => {
                self.panel.clip = Some(clip);
                self.position = 0.;
                self.panel.playing = true;
            }
            Action::Play if let Some(clip) = self.panel.clip => {
                self.panel.playing = !self.panel.playing;
                if self.panel.playing && self.frame() == clip.frames() {
                    self.position = 0.;
                }
                if !self.panel.playing {
                    self.seek(self.frame().into());
                }
            }
            Action::Loop => self.panel.looping = !self.panel.looping,
            Action::Speed => self.panel.speed = (self.panel.speed + 1) % SPEEDS.len(),
            Action::Step(by) => self.seek(f64::from(self.frame()) + f64::from(by)),
            Action::Light => self.panel.bright = !self.panel.bright,
            Action::Spin => self.panel.spin = !self.panel.spin,
            Action::Reset => self.reset_camera(),
            _ => {}
        }
        false
    }

    pub fn motion(&mut self, size: PictureSize, at: Vec2) {
        let previous = self.pointer.replace(at);
        let (Some(drag), Some(previous)) = (self.drag, previous) else {
            return;
        };
        let layout = Layout::new(size);
        let stage = layout.stage();
        let delta = (at - previous) / Vec2::new(stage.w.max(1) as f32, stage.h.max(1) as f32);
        match drag {
            Drag::Orbit => {
                self.yaw = (self.yaw + delta.x * TAU).rem_euclid(TAU);
                self.pitch = (self.pitch + delta.y * TAU * 0.5).clamp(-FRAC_PI_2, FRAC_PI_2);
            }
            Drag::Pan => self.pan += delta,
            Drag::Scrub => self.scrub(&layout, at.x),
        }
    }

    fn scrub(&mut self, layout: &Layout, x: f32) {
        if let Some(clip) = self.panel.clip {
            let track = layout.track();
            let share = (x - track.x as f32) / (track.w - 1).max(1) as f32;
            self.seek(f64::from(share) * f64::from(clip.frames()));
        }
    }

    pub fn press(&mut self, size: PictureSize, secondary: bool) -> bool {
        let Some(at) = self.pointer else { return false };
        let layout = Layout::new(size);
        let action = layout.target(&self.panel, at);
        match action {
            Some(Action::Stage) => {
                self.panel.spin = false;
                self.drag = Some(if secondary { Drag::Pan } else { Drag::Orbit });
            }
            Some(Action::Scrub) if !secondary => {
                self.drag = Some(Drag::Scrub);
                self.scrub(&layout, at.x);
            }
            Some(action) if !secondary => return self.act(action),
            _ => self.panel.menu = None,
        }
        false
    }

    pub fn release(&mut self) {
        self.drag = None;
    }

    pub fn leave(&mut self) {
        self.release();
        self.pointer = None;
    }

    pub fn wheel(&mut self, size: PictureSize, lines: f32) {
        let Some(at) = self.pointer else { return };
        if self.panel.menu.is_some() {
            return;
        }
        let layout = Layout::new(size);
        if layout.stage().contains(at.x as i32, at.y as i32) {
            self.zoom = (self.zoom * 1.15_f32.powf(lines)).clamp(0.2, 12.);
        } else if at.x < layout.stage().x as f32 {
            self.wheel -= lines * 3.;
            self.panel.scroll_by(self.wheel.trunc() as isize);
            self.wheel = self.wheel.fract();
        }
    }
}
