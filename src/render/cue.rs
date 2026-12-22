//! The pickup cue's pose and light: the item the player takes floats from where it lay to a place
//! held in front of the eye and turns there. [`CueDraw`] says which item, where it lay and how far
//! the cue has gone (`Game::item_cue`, through `src/actors.rs`); [`cue_model`] gives the matrix the
//! view-model pass draws it with and [`cue_ambient`] the ambient light it is lit by. Pure: no GPU,
//! so a test can read every number.
//!
//! **Held.** The item is the picture's one subject, so it is held large and centred: the middle of
//! its box straight ahead of the eye and a little above the picture's middle ([`HELD_RISE`]; the
//! room under it is for the item's name, which the overlay draws, `ui::cue`), at the distance that
//! makes its longest side cover [`HELD_SHARE`] of the picture's height ([`held_distance`]), so a
//! maul and a cap fill the view alike. The vertical angle of view is the same at every window
//! shape, so the height sets the size; a window too narrow for the width the item reaches as it
//! turns holds it farther off, to [`HELD_FARTHEST`] at most. It is tipped a little toward the
//! viewer and leans a little to the left: the tip and the lean show a second face, so that a flat
//! blade reads as a solid, and the lean gives the item a held look. It turns about its own
//! vertical axis through the middle of its box. The numbers were set with the picture beside the
//! original's pickup picture (`docs/design/references/06-item-get.png`) for the feel, a comparison
//! and not a match: the layout is this game's own (`docs/decisions.md` D4).
//!
//! **Floating.** The cue's `float` runs from 0 to 1 over the float time of the game, not eased. The
//! item's middle goes in a straight line from where it lay to where it is held, and its
//! orientation turns from the one it lay in to the held one by the shortest arc, both along the
//! smooth curve of [`ease`], so at `float = 0` the matrix is the lying item's own. The light
//! follows the same curve, from the ambient light of a lying item to the cue's ([`cue_ambient`]),
//! so the hand-over from the world's picture to the view-model's shows no jump of place or of
//! light.
//!
//! **Stowing.** When the held part of the cue is over, the cue's `stow` runs from 0 to 1 over the
//! stow time of the game. The item's middle goes in a straight line from where it is held to the
//! player's stomach ([`stomach`]: a little ahead of the eye and well below it, in the camera's own
//! frame, as the weapon in hand is), along [`ease_in`], which starts gently and ends fast, and the
//! item shrinks to [`STOWED_SIZE`] on the way. It goes on turning. The stomach is far below the
//! picture's bottom edge, so the item leaves the middle at once and the picture by that edge, and is
//! gone before it could come near the face.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Mat4, Quat, Vec3};

use super::camera::{Camera, FOV_Y_DEGREES};
use super::creatures::{ItemDraw, lying_ambient};
use crate::art::items::ItemShape;
use crate::art::paint::smoothstep;

/// How much of the picture's height the longest side of a held item covers.
pub const HELD_SHARE: f32 = 0.45;
/// How much of the picture's width the widest an item reaches sideways as it turns (its box's
/// diagonal seen from above, `ItemShape::footprint_diagonal`) may cover: a window too narrow for
/// that at the distance [`HELD_SHARE`] gives holds the item farther off.
pub const HELD_WIDTH_SHARE: f32 = 0.9;
/// How far above the picture's middle the middle of a held item is, as a share of the picture's
/// height.
pub const HELD_RISE: f32 = 0.04;
/// The nearest and the farthest an item is held from the eye, in metres: the cap and the herb are
/// small enough to want the eye close, the maul is long enough to want it away, and a narrow
/// window wants an item that is wide as it turns away as well. The farthest keeps the whole of the
/// largest item (the coat, whose box is 0.95 m from corner to corner) before the fog starts, at
/// 4 m, so that the fog does not pale it, and inside the view-model's planes (`viewmodel.rs`).
const HELD_NEAREST: f32 = 0.45;
const HELD_FARTHEST: f32 = 3.5;
/// How far a held item leans to the left (its top toward the picture's left) and how far its top is
/// tipped toward the viewer, in radians.
pub const HELD_LEAN: f32 = 14.0 * PI / 180.0;
pub const HELD_TIP: f32 = 15.0 * PI / 180.0;
/// The least ambient light, in each channel, that lights the item of the cue once it is held: the
/// ravine's air (0.80, 0.83, 0.80) is dark and the item is the picture's subject, so it is lifted
/// to this (a little over twice the ravine's), while the forest's (1.30, 1.34, 1.30) is lifted by
/// a third. The world's point lights light it as they light the weapon in hand.
pub const CUE_AMBIENT: f32 = 1.7;
/// Where the item goes at the end of the cue, the player's stomach: this far ahead of the eye
/// and this far below it, in the camera's frame, in metres. Low and close enough that the item
/// leaves the picture by its bottom edge and never crosses the face, whatever the pitch of the
/// view.
pub const STOMACH_AHEAD: f32 = 0.2;
/// See [`STOMACH_AHEAD`].
pub const STOMACH_BELOW: f32 = 0.6;
/// How big the item is when it reaches the stomach, as a share of its size held.
pub const STOWED_SIZE: f32 = 0.3;

/// The item of the pickup cue in a frame: where it lay and how far the cue has gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CueDraw {
    /// The item and the place it lay at: it floats from there.
    pub item: ItemDraw,
    /// How far it has floated from where it lay into view, from 0 to 1, not eased.
    pub float: f32,
    /// How far it has turned about its own vertical axis since it was held, in radians.
    pub turn: f32,
    /// How far it has flown from where it is held into the player's stomach, from 0 to 1, not
    /// eased: 0 while it is held.
    pub stow: f32,
}

/// 0 to 1 along a smooth curve that starts and ends flat.
fn ease(x: f32) -> f32 {
    smoothstep(0.0, 1.0, x)
}

/// 0 to 1 along a curve that starts flat and ends fast: the item lifts off its held place gently
/// and is gone into the player at speed.
fn ease_in(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x
}

/// The player's stomach in the camera's frame (x right, y up, the view toward -z):
/// [`STOMACH_AHEAD`] ahead of the eye and [`STOMACH_BELOW`] under it.
fn stomach() -> Vec3 {
    Vec3::new(0.0, -STOMACH_BELOW, -STOMACH_AHEAD)
}

/// The tangent of half the vertical angle of view: half the picture's height at one metre.
fn half_height_per_metre() -> f32 {
    (FOV_Y_DEGREES / 2.0).to_radians().tan()
}

/// How far in front of the eye `shape` is held in a window of this `aspect` (its width over its
/// height), in metres: the greater of the distance where its longest side covers [`HELD_SHARE`] of
/// the picture's height and the distance where its box's diagonal seen from above covers
/// [`HELD_WIDTH_SHARE`] of the picture's width (the most the item reaches sideways as it turns),
/// within [`HELD_NEAREST`] and [`HELD_FARTHEST`]. A window of 16 to 9 or wider asks for the height's
/// distance alone. The width's is the greater only for the four things that lie flat, in a window
/// narrower than 0.58 (the coat) to 0.69 (the herb). Down to an aspect of 0.3 (a window of 300 by
/// 1000) every item stays inside the picture's width as it turns. Narrower than that the items
/// that leave its sides for a part of the turn are the weapons, which only the height sizes, and
/// the coat, which the farthest limit holds from 0.227 down; nothing else breaks.
pub fn held_distance(shape: ItemShape, aspect: f32) -> f32 {
    let half = half_height_per_metre();
    let by_height = shape.longest_side() / (HELD_SHARE * 2.0 * half);
    let by_width = shape.footprint_diagonal() / (HELD_WIDTH_SHARE * 2.0 * half * aspect);
    by_height.max(by_width).clamp(HELD_NEAREST, HELD_FARTHEST)
}

/// Where the middle of `shape`'s box is held, in the camera's frame (x right, y up, the view toward
/// -z), in a window of this `aspect`: straight ahead and [`HELD_RISE`] of the picture's height
/// above its middle.
pub fn held_middle(shape: ItemShape, aspect: f32) -> Vec3 {
    let distance = held_distance(shape, aspect);
    let height = 2.0 * distance * half_height_per_metre();
    Vec3::new(0.0, HELD_RISE * height, -distance)
}

/// How a held `shape` is turned in the camera's frame, `turn` radians into its turn: its own
/// vertical axis (the mesh's y) spins by `turn`, and the whole is tipped and leaned as it is held.
/// A weapon starts with its head to the right and the flat of it to the viewer; the others, whose
/// longest side runs front to back, start with their front to the right and their side to the
/// viewer, so that the longest side lies across the picture and the turn then brings it round.
pub fn held_rotation(shape: ItemShape, turn: f32) -> Quat {
    let tilt = Quat::from_rotation_z(HELD_LEAN) * Quat::from_rotation_x(HELD_TIP);
    let start = if shape.weapon().is_some() {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_y(-FRAC_PI_2)
    };
    tilt * Quat::from_rotation_y(turn) * start
}

/// The matrix that draws the cue's item in the world: its mesh (`ItemShape`'s `item_mesh`, whose
/// box has the middle `middle`) from the pose of the cue seen from `camera`, in a window of this
/// `aspect`.
pub fn cue_model(camera: &Camera, cue: &CueDraw, middle: Vec3, aspect: f32) -> Mat4 {
    let view = camera.view();
    // Where the item lay, in the camera's frame: its box's middle and its orientation.
    let lying = view * cue.item.model();
    let from_at = lying.transform_point3(middle);
    let from_turn = Quat::from_mat4(&lying).normalize();
    let shape = cue.item.shape;
    let eased = ease(cue.float);
    let held_at = from_at.lerp(held_middle(shape, aspect), eased);
    let turn = from_turn
        .slerp(held_rotation(shape, cue.turn), eased)
        .normalize();
    // The flight into the player: on from where it is held, still turning, to the stomach.
    let flown = ease_in(cue.stow);
    let at = held_at.lerp(stomach(), flown);
    let size = 1.0 + (STOWED_SIZE - 1.0) * flown;
    let in_view = Mat4::from_translation(at)
        * Mat4::from_quat(turn)
        * Mat4::from_scale(Vec3::splat(size))
        * Mat4::from_translation(-middle);
    view.inverse() * in_view
}

/// How far the point where the cue's item looks up the lamps' shadows is moved toward the eye,
/// `float` of the way into view (`Globals::shadow_at_eye`): where the item lay it has its own
/// shadows, as in the world's picture, and held it has the eye's, along the curve of the pose.
pub fn cue_shadow_at_eye(float: f32) -> f32 {
    ease(float)
}

/// The ambient light that lights the item of the cue `float` of the way into view, in air whose own
/// ambient light is `zone`: the light of a lying item ([`lying_ambient`]) at 0 and at least
/// [`CUE_AMBIENT`] in each channel at 1, along the curve of the pose. The item is lit as it lay
/// when the cue takes it over from the world's picture, and the light rises as it floats in. In no
/// channel is it under the air's own.
pub fn cue_ambient(zone: Vec3, float: f32) -> Vec3 {
    let held = zone.max(Vec3::splat(CUE_AMBIENT));
    lying_ambient(zone).lerp(held, ease(float))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::items::item_mesh;
    use crate::ui::cue::NAME_TOP;
    use crate::world::atmosphere::{FOREST, RAVINE};

    const ASPECT: f32 = 16.0 / 9.0;
    /// The least gap between the lowest point of a held item and the top of its name's first line,
    /// in picture heights: the boots at their lowest turn come within 0.04 of the name's top.
    const NAME_GAP: f32 = 0.03;

    fn camera() -> Camera {
        Camera {
            eye: Vec3::new(4.0, 1.6, -9.0),
            yaw: 0.9,
            pitch: -0.2,
        }
    }

    /// The middle of the box of `shape`'s mesh.
    fn middle_of(shape: ItemShape) -> Vec3 {
        let bounds = item_mesh(shape).bounds().expect("not empty");
        (bounds.min + bounds.max) * 0.5
    }

    /// `shape` lying on the ground 1.7 m in front of `camera`, a little to the left.
    fn lying(camera: &Camera, shape: ItemShape, leaning: bool) -> ItemDraw {
        let ahead = camera.direction();
        let flat = Vec3::new(ahead.x, 0.0, ahead.z).normalize();
        let left = Vec3::new(flat.z, 0.0, -flat.x);
        ItemDraw {
            shape,
            position: Vec3::new(camera.eye.x, camera.eye.y - 1.6, camera.eye.z)
                + flat * 1.7
                + left * 0.3,
            yaw: 0.3,
            leaning,
        }
    }

    fn cue(item: ItemDraw, float: f32, turn: f32) -> CueDraw {
        CueDraw {
            item,
            float,
            turn,
            stow: 0.0,
        }
    }

    #[test]
    fn at_the_start_of_the_float_the_cue_is_the_item_where_it_lay() {
        let camera = camera();
        for shape in ItemShape::ALL {
            let mesh = item_mesh(shape);
            let middle = middle_of(shape);
            for leaning in [false, true] {
                let item = lying(&camera, shape, leaning);
                for aspect in [0.3, ASPECT] {
                    let model = cue_model(&camera, &cue(item, 0.0, 0.0), middle, aspect);
                    for vertex in &mesh.vertices {
                        let drawn = model.transform_point3(vertex.position());
                        let lay = item.model().transform_point3(vertex.position());
                        assert!(
                            (drawn - lay).length() < 1e-4,
                            "{shape:?} leaning {leaning}: {drawn} against {lay}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn at_the_end_of_the_float_the_middle_of_the_box_is_held_straight_ahead_a_little_high() {
        let camera = camera();
        for shape in ItemShape::ALL {
            let middle = middle_of(shape);
            let item = lying(&camera, shape, false);
            for aspect in [0.3, ASPECT] {
                for turn in [0.0, 1.0, 2.5, 6.0] {
                    let model = cue_model(&camera, &cue(item, 1.0, turn), middle, aspect);
                    let held = camera
                        .view()
                        .transform_point3(model.transform_point3(middle));
                    assert!(
                        (held - held_middle(shape, aspect)).length() < 1e-4,
                        "{shape:?} at a turn of {turn}: {held} against {}",
                        held_middle(shape, aspect)
                    );
                }
                let at = held_middle(shape, aspect);
                let height = 2.0 * -at.z * half_height_per_metre();
                assert_eq!(at.x, 0.0);
                assert!(
                    (at.y / height - HELD_RISE).abs() < 1e-5 && at.y > 0.0,
                    "{shape:?}: {} of the picture's height above the middle",
                    at.y / height
                );
            }
        }
    }

    /// Where a point of `shape`'s mesh is in the picture of a window of this `aspect`, in picture
    /// heights from the picture's middle (x across, y up: the picture is 1 high and `aspect` wide),
    /// when the item is held, `turn` radians into its turn.
    fn on_the_picture(shape: ItemShape, turn: f32, aspect: f32) -> impl Fn(Vec3) -> glam::Vec2 {
        let camera = camera();
        let model = cue_model(
            &camera,
            &cue(lying(&camera, shape, false), 1.0, turn),
            middle_of(shape),
            aspect,
        );
        let view_proj = camera.view_proj_between(aspect, 0.05, 8.0) * model;
        move |point| {
            let at = view_proj * point.extend(1.0);
            // The picture is 2 high in clip space, and `aspect` times as wide as high.
            glam::Vec2::new(at.x / at.w * aspect / 2.0, at.y / at.w / 2.0)
        }
    }

    /// How far the projected mesh of a held `shape` reaches in picture heights, the larger of its
    /// width and its height, and where its middle is above the picture's middle.
    fn held_extent(shape: ItemShape, turn: f32) -> (f32, f32) {
        let project = on_the_picture(shape, turn, ASPECT);
        let (mut low, mut high) = (glam::Vec2::splat(f32::MAX), glam::Vec2::splat(f32::MIN));
        for vertex in &item_mesh(shape).vertices {
            let at = project(vertex.position());
            low = low.min(at);
            high = high.max(at);
        }
        ((high - low).max_element(), (high.y + low.y) / 2.0)
    }

    /// How far apart the two ends of the longest side of the box of a held `shape` are in the
    /// picture, in picture heights.
    fn longest_side_in_the_picture(shape: ItemShape, turn: f32) -> f32 {
        let bounds = item_mesh(shape).bounds().expect("not empty");
        let size = bounds.size();
        let axis = if size.x >= size.y && size.x >= size.z {
            Vec3::X
        } else if size.y >= size.z {
            Vec3::Y
        } else {
            Vec3::Z
        };
        let half = axis * (size.dot(axis) / 2.0);
        let middle = (bounds.min + bounds.max) * 0.5;
        let project = on_the_picture(shape, turn, ASPECT);
        (project(middle - half) - project(middle + half)).length()
    }

    #[test]
    fn a_held_items_longest_side_covers_about_45_percent_of_the_pictures_height() {
        for shape in ItemShape::ALL {
            // The table the rule reads is the mesh's: the longest side of its box, to the cm.
            let size = item_mesh(shape).bounds().expect("not empty").size();
            assert!(
                (size.max_element() - shape.longest_side()).abs() < 0.005,
                "{shape:?}"
            );
            // The longest side itself, at the start of the turn, where it lies across the picture
            // but for the tip and the lean: 45 percent less what they take.
            let side = longest_side_in_the_picture(shape, 0.0);
            assert!(
                (0.40..=0.47).contains(&side),
                "{shape:?}: the longest side covers {side} of the picture's height"
            );
            // And everything of the item, seen from the front, is about as big: it reaches over
            // the rest of its box a little.
            let (share, above_middle) = held_extent(shape, 0.0);
            assert!(
                (0.38..=0.56).contains(&share),
                "{shape:?} covers {share} of the picture's height"
            );
            // Its middle is at the picture's middle or a little above it (the box's own middle is
            // held exactly, above; what is drawn can lean off it by a few hundredths).
            assert!(
                (-0.03..0.1).contains(&above_middle),
                "{shape:?}: its middle is {above_middle} of the height above the picture's"
            );
        }
        // A maul and a cap fill the view alike: the rule gives the maul the greater distance.
        assert!(held_distance(ItemShape::Maul, ASPECT) > held_distance(ItemShape::Hatchet, ASPECT));
        assert!(
            held_distance(ItemShape::Hatchet, ASPECT) > held_distance(ItemShape::HideCap, ASPECT)
        );
    }

    #[test]
    fn at_16_to_9_the_distance_is_the_heights_alone_and_none_is_held_at_a_limit() {
        let half = half_height_per_metre();
        for shape in ItemShape::ALL {
            let wanted = shape.longest_side() / (HELD_SHARE * 2.0 * half);
            let distance = held_distance(shape, ASPECT);
            assert!(
                (HELD_NEAREST..=HELD_FARTHEST).contains(&distance),
                "{shape:?}"
            );
            // The height's rule alone decides: the width's is far under it.
            assert_eq!(distance, wanted, "{shape:?}");
            let by_width = shape.footprint_diagonal() / (HELD_WIDTH_SHARE * 2.0 * half * ASPECT);
            assert!(by_width < 0.5 * distance, "{shape:?}: {by_width}");
        }
        // The distances the design gives, to the centimetre.
        for (shape, metres) in [
            (ItemShape::Hatchet, 1.33),
            (ItemShape::Maul, 2.28),
            (ItemShape::HideCap, 0.47),
            (ItemShape::PaddedCoat, 1.36),
            (ItemShape::WrappedBoots, 0.61),
            (ItemShape::HealingHerb, 0.56),
        ] {
            let distance = held_distance(shape, ASPECT);
            assert!((distance - metres).abs() < 0.005, "{shape:?}: {distance}");
        }
        // Any window as wide as that or wider gives the same distances.
        for aspect in [ASPECT, 2.0, 2.4, 3.6, 8.0] {
            for shape in ItemShape::ALL {
                assert_eq!(held_distance(shape, aspect), held_distance(shape, ASPECT));
            }
        }
    }

    #[test]
    fn a_narrow_window_holds_the_things_that_lie_flat_farther_off_and_never_nearer() {
        // The weapons stand tall: their width is small, and the height's distance stays.
        for aspect in [1.0, 0.75, 0.45, 0.3] {
            for shape in [ItemShape::Hatchet, ItemShape::Maul] {
                assert_eq!(
                    held_distance(shape, aspect),
                    held_distance(shape, ASPECT),
                    "{shape:?} at {aspect}"
                );
            }
        }
        // The four that lie flat reach sideways as they turn: the narrower the window, the farther.
        for shape in [
            ItemShape::HideCap,
            ItemShape::PaddedCoat,
            ItemShape::WrappedBoots,
            ItemShape::HealingHerb,
        ] {
            let mut last = held_distance(shape, ASPECT);
            for aspect in [1.5, 1.0, 0.75, 0.6, 0.45, 0.35, 0.3, 0.25, 0.2, 0.1, 0.01] {
                let distance = held_distance(shape, aspect);
                assert!(distance >= last, "{shape:?} is nearer at {aspect}");
                last = distance;
            }
            assert!(
                held_distance(shape, 0.45) > 1.2 * held_distance(shape, ASPECT),
                "{shape:?} is not held farther off in a window of 450 by 1000"
            );
            assert_eq!(held_distance(shape, 0.01), HELD_FARTHEST, "{shape:?}");
        }
        // A window of 450 by 1000, the picture 243 lines wide at 540 lines.
        assert!((held_distance(ItemShape::PaddedCoat, 0.45) - 1.76).abs() < 0.01);
        assert!((held_distance(ItemShape::WrappedBoots, 0.45) - 0.87).abs() < 0.01);
        // The coat is the widest, and the farthest holds it down to an aspect of about 0.227.
        assert!(held_distance(ItemShape::PaddedCoat, 0.23) < HELD_FARTHEST);
        assert_eq!(held_distance(ItemShape::PaddedCoat, 0.22), HELD_FARTHEST);
        // Where the width's rule starts to decide: the coat's under 0.58, the herb's under 0.69.
        let half = half_height_per_metre();
        for (shape, aspect) in [
            (ItemShape::PaddedCoat, 0.58),
            (ItemShape::HealingHerb, 0.69),
        ] {
            let by_height = shape.longest_side() / (HELD_SHARE * 2.0 * half);
            assert!(
                held_distance(shape, aspect + 0.01) <= by_height + 1e-4,
                "{shape:?}"
            );
            assert!(held_distance(shape, aspect - 0.01) > by_height, "{shape:?}");
        }
    }

    /// Whether every vertex of `shape`'s mesh is inside the picture of a window of this `aspect` at
    /// every turn of 5 degrees from 0 to 360.
    fn inside_the_picture_at_every_turn(shape: ItemShape, aspect: f32) -> Result<(), String> {
        let mesh = item_mesh(shape);
        for step in 0..72 {
            let turn = step as f32 * 5.0_f32.to_radians();
            let project = on_the_picture(shape, turn, aspect);
            for vertex in &mesh.vertices {
                let at = project(vertex.position());
                if at.x.abs() > aspect / 2.0 || at.y.abs() > 0.5 {
                    return Err(format!(
                        "{shape:?} at {aspect} and a turn of {step} x 5 degrees: {at} (the \
                         picture is {aspect} wide and 1 high)"
                    ));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn a_narrow_window_keeps_every_item_inside_the_pictures_width_down_to_an_aspect_of_0_3() {
        for aspect in [2.0, ASPECT, 1.0, 0.75, 0.6, 0.45, 0.35, 0.3] {
            for shape in ItemShape::ALL {
                inside_the_picture_at_every_turn(shape, aspect).unwrap();
            }
        }
    }

    #[test]
    fn below_the_aspect_the_farthest_serves_the_widest_item_leaves_the_pictures_sides() {
        // The coat is held at the farthest from 0.227 down, and then no longer fits its width.
        assert_eq!(held_distance(ItemShape::PaddedCoat, 0.1), HELD_FARTHEST);
        assert!(inside_the_picture_at_every_turn(ItemShape::PaddedCoat, 0.1).is_err());
        // Its height is the picture's own at any shape: the vertical angle of view is fixed.
        let project = on_the_picture(ItemShape::PaddedCoat, 0.0, 0.1);
        let mesh = item_mesh(ItemShape::PaddedCoat);
        assert!(
            mesh.vertices
                .iter()
                .all(|v| project(v.position()).y.abs() <= 0.5)
        );
    }

    #[test]
    fn the_room_under_the_held_item_is_the_names_at_every_turn_and_window_shape() {
        // The lowest point of the item at any turn of 5 degrees, in picture heights below the
        // picture's top, against where the name's first line starts.
        for aspect in [2.4, ASPECT, 1.0, 0.45, 0.3] {
            for shape in ItemShape::ALL {
                let mesh = item_mesh(shape);
                let mut lowest = f32::MAX;
                for step in 0..72 {
                    let project = on_the_picture(shape, step as f32 * 5.0_f32.to_radians(), aspect);
                    for vertex in &mesh.vertices {
                        lowest = lowest.min(project(vertex.position()).y);
                    }
                }
                let item_bottom = 0.5 - lowest;
                assert!(
                    item_bottom + NAME_GAP < NAME_TOP,
                    "{shape:?} at {aspect}: the item reaches {item_bottom} of the picture's height \
                     from the top, the name starts at {NAME_TOP}"
                );
            }
        }
    }

    #[test]
    fn the_farthest_item_is_before_the_fogs_start_and_inside_the_planes_at_every_turn() {
        // The narrowest windows hold every item at the farthest.
        let camera = camera();
        for shape in ItemShape::ALL {
            assert_eq!(held_distance(shape, 0.001), HELD_FARTHEST, "{shape:?}");
            let mesh = item_mesh(shape);
            for step in 0..72 {
                let turn = step as f32 * 5.0_f32.to_radians();
                let model = cue_model(
                    &camera,
                    &cue(lying(&camera, shape, false), 1.0, turn),
                    middle_of(shape),
                    0.001,
                );
                for vertex in &mesh.vertices {
                    let at = camera
                        .view()
                        .transform_point3(model.transform_point3(vertex.position()));
                    assert!(
                        at.length() <= RAVINE.fog_start.min(FOREST.fog_start),
                        "{shape:?} at a turn of {step} x 5 degrees reaches {} m, the fog starts at {} m",
                        at.length(),
                        RAVINE.fog_start.min(FOREST.fog_start)
                    );
                }
            }
        }
    }

    #[test]
    fn the_item_turns_about_its_own_vertical_axis_by_the_turn() {
        for shape in ItemShape::ALL {
            let start = held_rotation(shape, 0.0);
            for turn in [0.3, 1.0, 2.5] {
                let now = held_rotation(shape, turn);
                // The axis does not move: what is up in the item is up in the held pose, tipped
                // and leaned the same at every moment.
                assert!(
                    (now * Vec3::Y - start * Vec3::Y).length() < 1e-5,
                    "{shape:?} at a turn of {turn}"
                );
                // A thing off the axis goes round it by the turn: the item's x axis, seen along
                // the axis, has turned by the angle.
                let axis = start * Vec3::Y;
                let flat = |v: Vec3| (v - axis * v.dot(axis)).normalize();
                let angle = flat(start * Vec3::X).angle_between(flat(now * Vec3::X));
                assert!((angle - turn).abs() < 1e-4, "{shape:?}: {angle} for {turn}");
            }
        }
    }

    #[test]
    fn a_held_item_is_tipped_toward_the_viewer_and_leans_to_the_left() {
        for shape in ItemShape::ALL {
            let up = held_rotation(shape, 0.0) * Vec3::Y;
            assert!(up.y > 0.9, "{shape:?} stands up: {up}");
            assert!(up.x < -0.1, "{shape:?} leans to the left: {up}");
            assert!(up.z > 0.1, "{shape:?} is tipped toward the viewer: {up}");
        }
        // Everything but the weapons starts with its front (-z, the end of its longest side) to the
        // right, across the picture, and its flank to the viewer.
        for shape in ItemShape::ALL.into_iter().filter(|s| s.weapon().is_none()) {
            let front = held_rotation(shape, 0.0) * Vec3::NEG_Z;
            assert!(front.x > 0.8, "{shape:?}: {front}");
        }
    }

    #[test]
    fn the_float_eases_the_middle_along_a_straight_line_and_the_turn_is_the_shortest_arc() {
        let camera = camera();
        let shape = ItemShape::HideCap;
        let middle = middle_of(shape);
        let item = lying(&camera, shape, false);
        let at = |float: f32| {
            let model = cue_model(&camera, &cue(item, float, 0.0), middle, ASPECT);
            camera
                .view()
                .transform_point3(model.transform_point3(middle))
        };
        let (from, to) = (at(0.0), at(1.0));
        let line = to - from;
        let mut last = 0.0;
        for step in 1..=20 {
            let float = step as f32 / 20.0;
            let here = at(float);
            // On the line, and the share of the way it has gone is the ease of the float.
            let along = (here - from).dot(line) / line.length_squared();
            assert!(((here - from) - line * along).length() < 1e-4, "{float}");
            assert!((along - ease(float)).abs() < 1e-4, "{float}: {along}");
            assert!(along >= last, "it never goes back");
            last = along;
        }
        // Flat at both ends: it starts and stops gently.
        assert!(ease(0.1) < 0.1 && ease(0.9) > 0.9);
        assert_eq!((ease(0.0), ease(1.0)), (0.0, 1.0));
        // Its orientation goes by the shortest arc: halfway it is half the angle from each end.
        let from_turn = Quat::from_mat4(&(camera.view() * item.model())).normalize();
        let to_turn = held_rotation(shape, 0.0);
        let model = cue_model(&camera, &cue(item, 0.5, 0.0), middle, ASPECT);
        let half = Quat::from_mat4(&(camera.view() * model)).normalize();
        let (a, b) = (from_turn.angle_between(half), half.angle_between(to_turn));
        assert!((a - b).abs() < 1e-3, "{a} and {b}");
        assert!(a > 0.01 && a + b <= PI + 1e-3, "{a} and {b}");
    }

    #[test]
    fn the_flight_goes_from_the_held_place_to_the_stomach_slow_at_first_and_shrinking() {
        let camera = camera();
        let at = |shape: ItemShape, stow: f32| {
            let item = lying(&camera, shape, false);
            let flying = CueDraw {
                stow,
                ..cue(item, 1.0, 0.7)
            };
            let model = cue_model(&camera, &flying, middle_of(shape), ASPECT);
            let view = camera.view();
            (
                view.transform_point3(model.transform_point3(middle_of(shape))),
                // The item's size: how far two of its points are apart, in the camera's frame.
                (view * model).transform_vector3(Vec3::X).length(),
            )
        };
        for shape in ItemShape::ALL {
            let (from, full) = at(shape, 0.0);
            // It starts where it is held, at its own size.
            assert!(
                (from - held_middle(shape, ASPECT)).length() < 1e-4,
                "{shape:?}"
            );
            assert!((full - 1.0).abs() < 1e-4, "{shape:?}");
            // It ends at the stomach, ahead of the eye and well below it, small.
            let (to, small) = at(shape, 1.0);
            assert!((to - stomach()).length() < 1e-4, "{shape:?}: {to}");
            assert!((small - STOWED_SIZE).abs() < 1e-4, "{shape:?}: {small}");
            // On the way it keeps to the straight line, by the ease-in's share, and shrinks.
            let line = to - from;
            let (mut last_along, mut last_size) = (0.0, full);
            for step in 1..=20 {
                let stow = step as f32 / 20.0;
                let (here, size) = at(shape, stow);
                let along = (here - from).dot(line) / line.length_squared();
                assert!(
                    ((here - from) - line * along).length() < 1e-4,
                    "{shape:?} {stow}"
                );
                assert!(
                    (along - stow * stow).abs() < 1e-4,
                    "{shape:?} {stow}: {along}"
                );
                assert!(along >= last_along && size <= last_size, "{shape:?} {stow}");
                (last_along, last_size) = (along, size);
            }
        }
    }

    #[test]
    fn the_stomach_is_ahead_of_the_eye_and_far_under_the_pictures_bottom_edge() {
        let stomach = stomach();
        // Ahead of the eye: it never goes behind it, which would pass the item through the face.
        assert!(stomach.z < -0.1, "{stomach}");
        // Under the picture's bottom edge by a good margin, so the item is gone from the picture
        // before the end of its flight and not at the middle of it.
        let edge = half_height_per_metre() * -stomach.z;
        assert!(-stomach.y > 2.0 * edge, "{stomach}: the edge is at {edge}");
        // By four fifths of the flight the item's middle is already in the picture's lower half.
        for shape in ItemShape::ALL {
            let camera = camera();
            let model = cue_model(
                &camera,
                &CueDraw {
                    stow: 0.8,
                    ..cue(lying(&camera, shape, false), 1.0, 0.0)
                },
                middle_of(shape),
                ASPECT,
            );
            let at = camera
                .view()
                .transform_point3(model.transform_point3(middle_of(shape)));
            assert!(
                at.y < -half_height_per_metre() * -at.z * 0.5,
                "{shape:?} at four fifths of the flight is still {at}"
            );
        }
    }

    #[test]
    fn the_cue_starts_in_the_light_of_a_lying_item_and_ends_in_its_own() {
        let mid = RAVINE.ambient.lerp(FOREST.ambient, 0.5);
        for zone in [RAVINE.ambient, FOREST.ambient, mid] {
            // At 0 it is what a lying item has: no jump when the cue takes it over.
            assert_eq!(cue_ambient(zone, 0.0), lying_ambient(zone));
            // At 1 it is the cue's: at least the floor in each channel, and the air's own over it.
            assert_eq!(cue_ambient(zone, 1.0), zone.max(Vec3::splat(CUE_AMBIENT)));
            assert!(cue_ambient(zone, 1.0).min_element() >= CUE_AMBIENT);
            // Past the ends the light stays at them.
            assert_eq!(cue_ambient(zone, -0.5), cue_ambient(zone, 0.0));
            assert_eq!(cue_ambient(zone, 1.5), cue_ambient(zone, 1.0));
            // On the way it rises in every channel and never falls, and is never under the air's own.
            let mut last = cue_ambient(zone, 0.0);
            for step in 1..=40 {
                let now = cue_ambient(zone, step as f32 / 40.0);
                assert!(
                    now.cmpge(last).all(),
                    "it falls at {step}/40: {last} then {now}"
                );
                assert!(now.cmpge(zone).all(), "under the air's own at {step}/40");
                last = now;
            }
            assert!(cue_ambient(zone, 0.5).cmpgt(cue_ambient(zone, 0.0)).all());
        }
        // The light follows the pose's own curve: halfway in the float it is halfway up.
        let (from, to) = (
            cue_ambient(RAVINE.ambient, 0.0),
            cue_ambient(RAVINE.ambient, 1.0),
        );
        assert!((cue_ambient(RAVINE.ambient, 0.5) - (from + to) * 0.5).length() < 1e-5);
        // The floors are ordered: a held item is lit at least as much as a lying one.
        const { assert!(CUE_AMBIENT >= crate::render::creatures::LYING_AMBIENT) };
    }
}
