//! The model viewer shares the equipment screen's ground, metal frame, plates and type.
//! A control has one rectangle for both drawing and hit testing.

use glam::Vec2;

use super::equipment::{
    self, Align, FACE, GOLD_DIM, GOLD_LIT, LOAD_UNDER, MUTED, PALE, RIM_DIM, WELL, colour, disc,
    label, plate, polygon,
};
use crate::pixels::{Canvas, Rect};
use crate::render::{OverlayImage, PictureSize, PreviewWindow};
use crate::viewer::{Action, Menu, Panel, Row, SPEEDS, Viewer, models::CATALOG};

pub(crate) const ROWS: usize = 14;

pub(crate) struct Layout {
    size: PictureSize,
    scale: f32,
}

struct Button {
    rect: Rect,
    name: &'static str,
    action: Action,
    active: bool,
}

impl Layout {
    pub fn new(size: PictureSize) -> Self {
        Self {
            size,
            scale: equipment::layout(size).scale,
        }
    }

    pub fn stage(&self) -> Rect {
        self.place(356, 88, 882, 446)
    }

    fn place(&self, x: i32, y: i32, width: i32, height: i32) -> Rect {
        let edge = |coord: i32, centre: i32, total: u32| {
            (total as f32 * 0.5 + (coord - centre) as f32 * self.scale).round() as i32
        };
        let left = edge(x, 640, self.size.width);
        let top = edge(y, 360, self.size.height);
        Rect {
            x: left,
            y: top,
            w: edge(x + width, 640, self.size.width) - left,
            h: edge(y + height, 360, self.size.height) - top,
        }
    }

    pub fn window(&self) -> PreviewWindow {
        equipment::share(self.stage(), self.size)
    }

    pub fn track(&self) -> Rect {
        self.place(364, 649, 866, 40)
    }

    fn row(&self, i: usize) -> Rect {
        self.place(28, 120 + 37 * i as i32, 286, 34)
    }

    fn buttons(&self, panel: &Panel) -> Vec<Button> {
        let mut buttons = Vec::new();
        let mut add = |rect, name, action, active| {
            buttons.push(Button {
                rect,
                name,
                action,
                active,
            })
        };
        let rows = panel.rows();
        add(
            self.place(28, 62, 286, 44),
            panel.category.unwrap_or("All models"),
            Action::Open(Menu::Category),
            panel.menu == Some(Menu::Category),
        );
        for (i, row) in rows.iter().skip(panel.scroll).take(ROWS).enumerate() {
            if let Row::Entry(model) = row {
                add(
                    self.row(i),
                    model.name(),
                    Action::Select(*model),
                    *model == panel.model,
                );
            }
        }
        if panel.scroll > 0 {
            add(self.place(28, 652, 82, 42), "Up", Action::Page(-1), false);
        }
        if panel.scroll + ROWS < rows.len() {
            add(self.place(232, 652, 82, 42), "Down", Action::Page(1), false);
        }
        add(
            self.place(780, 18, 104, 40),
            "Light",
            Action::Light,
            panel.bright,
        );
        add(
            self.place(896, 18, 104, 40),
            "Spin",
            Action::Spin,
            panel.spin,
        );
        add(self.place(1012, 18, 104, 40), "Reset", Action::Reset, false);
        add(self.place(1128, 18, 124, 40), "Return", Action::Exit, false);
        if let Some(clip) = panel.clip {
            let at = |x, w| self.place(x, 592, w, 46);
            add(
                at(344, 286),
                clip.name(),
                Action::Open(Menu::Animation),
                panel.menu == Some(Menu::Animation),
            );
            add(at(646, 60), "", Action::Step(-1), false);
            add(
                at(714, 110),
                if panel.playing { "Pause" } else { "Play" },
                Action::Play,
                false,
            );
            add(at(832, 60), "", Action::Step(1), false);
            add(at(908, 98), "Loop", Action::Loop, panel.looping);
            add(at(1014, 82), SPEEDS[panel.speed].1, Action::Speed, false);
        }
        match panel.menu {
            Some(Menu::Category) => {
                let mut categories = vec![None];
                for model in CATALOG {
                    let category = Some(model.category());
                    if categories.last() != Some(&category) {
                        categories.push(category);
                    }
                }
                for (i, category) in categories.into_iter().enumerate() {
                    add(
                        self.place(28, 108 + i as i32 * 40, 286, 40),
                        category.unwrap_or("All models"),
                        Action::Filter(category),
                        panel.category == category,
                    );
                }
            }
            Some(Menu::Animation) => {
                let clips = panel.model.clips();
                for (i, &clip) in clips.iter().enumerate() {
                    add(
                        self.place(344, 590 - (clips.len() - i) as i32 * 40, 286, 40),
                        clip.name(),
                        Action::Animate(clip),
                        panel.clip == Some(clip),
                    );
                }
            }
            None => (),
        }
        buttons
    }

    pub fn target(&self, panel: &Panel, at: Vec2) -> Option<Action> {
        let inside = |r: Rect| r.contains(at.x.floor() as i32, at.y.floor() as i32);
        for button in self.buttons(panel).iter().rev() {
            if panel.menu.is_some()
                && !matches!(
                    button.action,
                    Action::Filter(_) | Action::Animate(_) | Action::Open(_)
                )
            {
                continue;
            }
            if inside(button.rect) {
                return Some(button.action);
            }
        }
        if panel.menu.is_some() {
            return None;
        }
        if panel.clip.is_some() && inside(self.track()) {
            return Some(Action::Scrub);
        }
        inside(self.stage()).then_some(Action::Stage)
    }

    fn button(&self, canvas: &mut Canvas, button: Button, hover: Option<Action>) {
        let s = self.scale;
        let Button {
            rect,
            name,
            action,
            active,
        } = button;
        let over = hover == Some(action);
        let (face, rim, ink) = if active {
            (FACE, GOLD_LIT, PALE)
        } else if over {
            (FACE, GOLD_DIM, PALE)
        } else {
            (
                WELL,
                RIM_DIM,
                if matches!(action, Action::Select(_)) {
                    LOAD_UNDER
                } else {
                    PALE
                },
            )
        };
        if matches!(action, Action::Filter(_) | Action::Animate(_)) {
            canvas.fill(rect.inset(-1), colour(WELL));
        }
        plate(
            canvas,
            rect,
            5. * s,
            face,
            rim,
            if active { 2. * s } else { 1.5 * s },
        );
        let centre = Vec2::new(
            rect.x as f32 + 0.5 * rect.w as f32,
            rect.y as f32 + 0.5 * rect.h as f32,
        );
        let triangle = |canvas: &mut Canvas, tip: Vec2, base: Vec2, side: Vec2| {
            polygon(
                canvas,
                &[tip, base + side, base - side],
                if active || over { GOLD_LIT } else { LOAD_UNDER },
            );
        };
        if let Action::Step(by) = action {
            let d = Vec2::X * s * by as f32;
            triangle(canvas, centre + d * 6., centre - d * 7., Vec2::Y * 9. * s);
            let stop = centre + d * 10.;
            canvas.fill(
                Rect {
                    x: (stop.x - s).round() as i32,
                    y: (stop.y - 9. * s).round() as i32,
                    w: (3. * s).round() as i32,
                    h: (18. * s).round() as i32,
                },
                colour(LOAD_UNDER),
            );
            return;
        }
        let list = matches!(
            action,
            Action::Select(_) | Action::Open(_) | Action::Filter(_) | Action::Animate(_)
        );
        if let Action::Open(menu) = action {
            let point = Vec2::new((rect.x + rect.w) as f32 - 22. * s, centre.y);
            let d = Vec2::Y * s * if menu == Menu::Category { 1. } else { -1. };
            triangle(canvas, point + d * 5., point - d * 4., Vec2::X * 7. * s);
        }
        let scale = if list { 2.5 } else { 2.6 };
        let room = if list {
            rect.inset((14. * s).round() as i32)
        } else {
            rect
        };
        let align = if list { Align::Left } else { Align::Centre };
        label(canvas, name, room, align, ink, scale * s);
    }

    fn panels(&self, canvas: &mut Canvas, panel: &Panel) {
        let s = self.scale;
        label(
            canvas,
            "Model viewer",
            self.place(30, 14, 286, 38),
            Align::Left,
            GOLD_LIT,
            3.8 * s,
        );
        label(
            canvas,
            panel.model.name(),
            self.place(344, 14, 424, 46),
            Align::Left,
            PALE,
            4. * s,
        );
        for (i, row) in panel
            .rows()
            .iter()
            .skip(panel.scroll)
            .take(ROWS)
            .enumerate()
        {
            if let Row::Heading(name) = row {
                label(canvas, name, self.row(i), Align::Left, GOLD_LIT, 2.4 * s);
            }
        }
        let count = panel.entries().count();
        let index = panel.entries().position(|m| m == panel.model).unwrap() + 1;
        label(
            canvas,
            &format!("{index} / {count}"),
            self.place(112, 652, 118, 42),
            Align::Centre,
            LOAD_UNDER,
            2.4 * s,
        );
        label(
            canvas,
            "Left drag rotates     Right drag pans     Wheel zooms",
            self.place(344, 550, 906, 34),
            Align::Centre,
            LOAD_UNDER,
            2.25 * s,
        );
        if panel.clip.is_none() {
            label(
                canvas,
                "No animations",
                self.place(344, 595, 906, 42),
                Align::Centre,
                MUTED,
                2.6 * s,
            );
        }
        for button in self.buttons(panel) {
            self.button(canvas, button, panel.hover);
        }
    }

    fn timeline(&self, canvas: &mut Canvas, panel: &Panel, frame: u32) {
        let Some(clip) = panel.clip else { return };
        let last = clip.frames();
        let s = self.scale;
        label(
            canvas,
            &format!("{frame} / {last}"),
            self.place(1100, 592, 150, 46),
            Align::Right,
            PALE,
            2.6 * s,
        );
        let rect = self.track();
        let mid = rect.y + rect.h / 2;
        let height = (8. * s).round() as i32;
        let bar = Rect {
            x: rect.x,
            y: mid - height / 2,
            w: rect.w,
            h: height,
        };
        plate(canvas, bar.inset(-2), s, WELL, GOLD_DIM, s);
        let filled = ((bar.w - 1) as f32 * frame as f32 / last as f32).round() as i32;
        canvas.fill(Rect { w: filled, ..bar }, colour(GOLD_LIT));
        let p = Vec2::new((bar.x + filled) as f32, mid as f32);
        disc(canvas, p, 10. * s, None, GOLD_LIT);
        disc(
            canvas,
            p,
            7. * s,
            None,
            if panel.hover == Some(Action::Scrub) {
                PALE
            } else {
                FACE
            },
        );
    }
}

/// Keep the expensive metal and ground for the lifetime of the layout, and
/// a copy with the controls painted on it for as long as only the frame changes.
#[derive(Default)]
pub struct Cache {
    ground: Option<(PictureSize, Canvas)>,
    panels: Option<(Panel, Canvas)>,
    frame: Option<u32>,
}

impl Cache {
    pub fn update(&mut self, size: PictureSize, viewer: &Viewer) -> Option<OverlayImage> {
        let layout = Layout::new(size);
        if self.ground.as_ref().is_none_or(|(old, _)| *old != size) {
            let mut canvas = Canvas::new(size);
            let design = equipment::layout(size);
            equipment::ground(&mut canvas, &design);
            equipment::frame(&mut canvas, &design, layout.stage());
            canvas.fill(layout.stage(), [0; 4]);
            self.ground = Some((size, canvas));
            self.panels = None;
        }
        let panel = viewer.panel(size);
        if self.panels.as_ref().is_none_or(|(old, _)| *old != panel) {
            let mut canvas = self.ground.as_ref().unwrap().1.clone();
            layout.panels(&mut canvas, &panel);
            self.panels = Some((panel, canvas));
        } else if self.frame == Some(viewer.frame()) {
            return None;
        }
        self.frame = Some(viewer.frame());
        let mut canvas = self.panels.as_ref().unwrap().1.clone();
        layout.timeline(&mut canvas, &panel, viewer.frame());
        Some(canvas.finish())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewer::models::Clip;

    fn centre(rect: Rect) -> Vec2 {
        Vec2::new((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32)
    }

    fn click(viewer: &mut Viewer, size: PictureSize, action: Action) {
        let layout = Layout::new(size);
        let panel = viewer.panel(size);
        let button = layout
            .buttons(&panel)
            .into_iter()
            .find(|b| b.action == action)
            .expect("visible button");
        let p = centre(button.rect);
        assert_eq!(layout.target(&panel, p), Some(action));
        viewer.motion(size, p);
        assert_eq!(viewer.panel(size).hover, Some(action));
        assert!(!viewer.press(size, false));
        viewer.release();
    }

    #[test]
    fn every_model_and_clip_is_reachable_by_mouse_at_each_shape() {
        for width in [960, 1280, 1680] {
            let size = PictureSize { width, height: 720 };
            let mut viewer = Viewer::default();
            for &model in CATALOG {
                click(&mut viewer, size, Action::Open(Menu::Category));
                click(&mut viewer, size, Action::Filter(Some(model.category())));
                click(&mut viewer, size, Action::Select(model));
                assert_eq!(viewer.view(size).model, model);
                if model.clips().is_empty() {
                    let layout = Layout::new(size);
                    assert_eq!(
                        layout.target(&viewer.panel(size), centre(layout.track())),
                        None
                    );
                    assert!(viewer.view(size).clip.is_none());
                }
                for &clip in model.clips() {
                    click(&mut viewer, size, Action::Open(Menu::Animation));
                    click(&mut viewer, size, Action::Animate(clip));
                    assert_eq!(viewer.view(size).clip, Some(clip));
                    assert_eq!(viewer.frame(), 0);
                    assert!(viewer.panel(size).playing);
                    viewer.advance(0.1);
                }
            }
            click(&mut viewer, size, Action::Open(Menu::Category));
            click(&mut viewer, size, Action::Filter(None));
            assert_eq!(viewer.panel(size).entries().count(), CATALOG.len());
            click(&mut viewer, size, Action::Page(-1));
            viewer.motion(size, centre(Layout::new(size).row(0)));
            viewer.wheel(size, 100.);
            click(&mut viewer, size, Action::Select(CATALOG[0]));
            viewer.wheel(size, -100.);
            click(&mut viewer, size, Action::Select(*CATALOG.last().unwrap()));
        }
    }

    #[test]
    fn dragging_the_playhead_pauses_on_any_exact_frame_and_play_restarts_at_the_end() {
        let size = PictureSize::new((16, 9), 720);
        let mut v = Viewer::default();
        click(&mut v, size, Action::Open(Menu::Animation));
        click(&mut v, size, Action::Animate(Clip::Attack));
        let last = Clip::Attack.frames();
        click(&mut v, size, Action::Loop);
        let track = Layout::new(size).track();
        let at = |i: u32| {
            Vec2::new(
                track.x as f32 + i as f32 / last as f32 * (track.w - 1) as f32,
                centre(track).y,
            )
        };
        v.motion(size, at(0));
        v.press(size, false);
        for i in (0..=last).rev() {
            v.motion(size, at(i));
            v.advance(0.25);
            assert_eq!(v.frame(), i);
        }
        v.motion(size, at(last) + Vec2::new(30., -70.));
        v.release();
        assert_eq!(v.frame(), last);
        click(&mut v, size, Action::Step(-1));
        assert_eq!(v.frame(), last - 1);
        click(&mut v, size, Action::Step(1));
        click(&mut v, size, Action::Play);
        assert_eq!(v.frame(), 0);
        v.advance(3.);
        assert!(!v.panel(size).playing);
        assert_eq!(v.frame(), last);
        click(&mut v, size, Action::Loop);
        click(&mut v, size, Action::Play);
        v.advance(f64::from(last + 3) / 60.);
        assert_eq!(v.frame(), 2);
        click(&mut v, size, Action::Play);
        v.advance(1.);
        assert_eq!(v.frame(), 2);
        click(&mut v, size, Action::Speed);
        click(&mut v, size, Action::Play);
        v.advance(1.);
        assert_eq!(v.frame(), 32);
    }

    #[test]
    fn orbit_zoom_and_pan_do_not_repaint_the_panels_or_move_a_paused_clip() {
        let size = PictureSize::new((16, 9), 360);
        let mut v = Viewer::default();
        let mut cache = Cache::default();
        click(&mut v, size, Action::Play);
        let p = centre(Layout::new(size).stage());
        v.motion(size, p);
        let start = v.view(size);
        let initial = cache.update(size, &v).unwrap();
        v.press(size, false);
        v.motion(size, p + Vec2::new(50., 30.));
        v.release();
        v.wheel(size, 2.);
        v.press(size, true);
        v.motion(size, p);
        v.release();
        v.advance(1.);
        let after = v.view(size);
        assert_ne!(after.yaw, start.yaw);
        assert_ne!(after.pitch, start.pitch);
        assert_ne!(after.pan, start.pan);
        assert!(after.zoom > start.zoom);
        assert_eq!(start.frame, after.frame);
        assert!(cache.update(size, &v).is_none());
        click(&mut v, size, Action::Reset);
        assert_eq!(v.view(size), start);
        click(&mut v, size, Action::Spin);
        v.advance(1.);
        assert_ne!(v.view(size).yaw, start.yaw);
        click(&mut v, size, Action::Light);
        assert!(v.view(size).bright);
        assert!(cache.update(size, &v).unwrap().rgba != initial.rgba);
    }
}
