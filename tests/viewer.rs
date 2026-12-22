//! Exercise the viewer through the real model, overlay and present passes.
mod common;

use common::{Image, save, shared_scene, with_gpu};
use kf5::render::{BACKDROP, Offscreen, PictureSize};
use kf5::ui::viewer::Cache;
use kf5::viewer::{Viewer, models::CATALOG};

#[test]
fn every_catalog_entry_draws_and_a_scrubbed_pose_is_reproducible() {
    with_gpu(|gpu| {
        let scene = shared_scene();
        let size = (1280, 720);
        let overlay = PictureSize::new(size, 720);
        let mut target = Offscreen::new(gpu, size, scene);
        let mut viewer = Viewer::default();
        for &model in CATALOG {
            viewer.select(model);
            let mut view = viewer.view(overlay);
            // Without the panels, the viewport must contain the entire drawing.
            let mut draw = |v: &kf5::viewer::View| {
                Image::new(
                    size,
                    target
                        .render_viewer(gpu, &scene.world, v, 540)
                        .expect("viewer drawn"),
                )
            };
            let image = draw(&view);
            let w = view.window;
            let mut visible = 0;
            for (i, pixel) in image.pixels().iter().enumerate() {
                if pixel[..3]
                    .iter()
                    .zip(BACKDROP)
                    .all(|(&c, b)| c.abs_diff(b) <= 1)
                {
                    continue;
                }
                let x = (i % image.width) as f32;
                let y = (i / image.width) as f32;
                assert!((w.x * 1280. - 2. ..(w.x + w.width) * 1280. + 2.).contains(&x));
                assert!((w.y * 720. - 2. ..(w.y + w.height) * 720. + 2.).contains(&y));
                visible += 1;
            }
            assert!(visible > 250, "{model:?} covers only {visible} pixels");
            if let Some(clip) = view.clip {
                view.frame = clip.frames() / 2;
                assert!(image.rgba != draw(&view).rgba, "{model:?} did not move");
                view.frame = 0;
                assert!(image.rgba == draw(&view).rgba, "{model:?} did not rewind");
            }
        }
        let mut cache = Cache::default();
        for (index, name) in [
            (0, "viewer.png"),
            (1, "viewer-husk.png"),
            (2, "viewer-warden.png"),
            (15, "viewer-tree.png"),
        ] {
            viewer.select(CATALOG[index]);
            let panels = cache.update(overlay, &viewer).unwrap();
            target.set_overlay(gpu, Some(&panels));
            let view = viewer.view(overlay);
            let pixels = target.render_viewer(gpu, &scene.world, &view, 540).unwrap();
            let image = Image::new(size, pixels);
            save(name, &image);
            assert!(image.pixel(20, 20)[..3] != BACKDROP);
        }
    });
}
