//! The eight named views: where a camera stands and which way it looks to show a place of the level,
//! as `--screenshot --view NAME` draws it and as the checks of the renderer compare it. Six are a
//! table row that says where the eye stands (a distance along the path and an offset to its right),
//! what it is a view of, and how it is turned and tilted; the eye is then [`EYE_HEIGHT`] above the
//! ground there. The other two follow what the markers put in the level: [`ITEM_GET`] stands before
//! the Rusted Hatchet and [`TALK`] before the stranger. Pure data: `tests/world_map.rs` draws each as an arrow on
//! the map from the same data.

use glam::{Vec2, Vec3};

use super::World;
use super::layout::{DOORWAY_S, GATE_S, STRANGER_S, Spot, WEEPING_TREE, WORM_1};
use super::markers::ItemKind;
use crate::art::trig::{forward_of, yaw_of};

/// How high the eye is above the ground, in metres (`docs/design/gameplay.md`, Moving).
pub const EYE_HEIGHT: f32 = 1.6;

/// The names of the views, in the order of the path (the item's view stands at the item's place).
pub const NAMES: [&str; 8] = [
    "ravine-start",
    STRANGER,
    TALK,
    ITEM_GET,
    MONSTER,
    FIGHT,
    "forest-clearing",
    GATE,
];

/// The view of the stranger, the view of the conversation with him, the view of the first worm risen
/// and alert, the view of the swing that lands on it, and the view of the item cue of the Rusted
/// Hatchet. Each is where the player stands and looks in a moment of the game that `crate::script`
/// plays; the table or the marker gives the place and the way, and the game gives the rest.
pub const STRANGER: &str = "ravine-stranger";
pub const TALK: &str = "stranger";
pub const MONSTER: &str = "ravine-monster";
pub const FIGHT: &str = "ravine-fight";
pub const ITEM_GET: &str = "item-get";
/// The view of the guardian's ring and the gate, with the monsters at their posts.
pub const GATE: &str = "forest-gate";

/// How far from the Rusted Hatchet's foot the player stands in [`ITEM_GET`], in metres: in reach of
/// the action key (2.0 m), with room to see the whole of the item lying there.
pub const ITEM_GET_DISTANCE: f32 = 1.7;
/// How far down [`ITEM_GET`] looks, in degrees: the cliff's foot, with the bank over the hatchet,
/// fills the picture behind the item that floats up.
const ITEM_GET_PITCH: f32 = -10.0;

/// How far from the middle of the stranger's rock the player stands in [`TALK`], in metres: in reach
/// of the action key, which finds his head (it leans 0.85 m out from there), with room to see him.
pub const TALK_DISTANCE: f32 = 2.3;

/// The view `--screenshot` draws when none is named: the ravine as the references frame it at the
/// start.
pub const DEFAULT: &str = NAMES[0];

/// A camera: an eye, a yaw (0 looks north and grows clockwise) and a pitch (0 is level, positive
/// looks up), both in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub name: &'static str,
    pub eye: Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

/// How a view is authored.
struct Spec {
    name: &'static str,
    /// Where the eye stands.
    from: Spot,
    /// What the view is of: the place it looks toward.
    subject: Spot,
    /// How far to the right of the subject the view is turned, in degrees (negative: to the left),
    /// so that the subject need not stand in the middle of the picture.
    turn: f32,
    /// How far up the view is tilted, in degrees (negative: down).
    pitch: f32,
}

/// The views. Each is found by drawing it and looking, beside the reference picture it is framed
/// on (`docs/design/references/`).
const SPECS: [Spec; 6] = [
    // From the first stretch of the ravine to the stone doorway at the foot of the west cliff,
    // with the red patch of ground in front of it and the storm sky above (`02-ravine-torches.png`).
    Spec {
        name: NAMES[0],
        from: Spot::new(13.0, 1.0),
        subject: Spot::new(DOORWAY_S, -8.2),
        turn: 25.0,
        pitch: 0.0,
    },
    // The stranger on his rock by the fire, seen from the path before him, with the cliff and the
    // hatchet that leans on it behind (`03-dialogue-start.png`, `05-item-by-cliff.png`).
    Spec {
        name: STRANGER,
        from: Spot::new(13.1, 3.7),
        subject: Spot::new(STRANGER_S, 6.9),
        turn: 0.0,
        pitch: -8.0,
    },
    // The first worm risen and alert in its alcove, seen from the floor 6.7 m from its post, the
    // cliff close on the right, as `09-ravine-monster.png` frames a monster in a ravine. The game
    // wakes it (it sleeps until the player is within 7 m).
    Spec {
        name: MONSTER,
        from: Spot::new(45.0, 0.5),
        subject: WORM_1,
        turn: 0.0,
        pitch: -4.0,
    },
    // The player close to the same worm, 3.3 m from its post: inside the 7 m that wakes it, and
    // outside the 3.0 m where it strikes, so it stays alert, its mouth turned to the player; a
    // swing is in progress (`10-first-person-fight.png`).
    Spec {
        name: FIGHT,
        from: Spot::new(47.7, 2.7),
        subject: WORM_1,
        turn: 0.0,
        pitch: -2.0,
    },
    // The weeping grove seen from the lane before it: giant trunks fading into the mist, the thin
    // weeping tree, the mossy banks (`01-forest-mist.png`).
    Spec {
        name: "forest-clearing",
        from: Spot::new(146.0, 0.0),
        subject: WEEPING_TREE,
        turn: 0.0,
        pitch: 0.0,
    },
    // The guardian's ring and the gate with its two torches, from the ring's entry.
    Spec {
        name: GATE,
        from: Spot::new(279.0, 0.0),
        subject: Spot::new(GATE_S, 0.0),
        turn: 0.0,
        pitch: 0.0,
    },
];

impl Spec {
    fn view(&self, world: &World) -> View {
        let at = self.from.position(&world.path);
        let eye = world.terrain.ground(at.x, at.y) + Vec3::Y * EYE_HEIGHT;
        let to_subject: Vec2 = self.subject.position(&world.path) - at;
        View {
            name: self.name,
            eye,
            yaw: yaw_of(to_subject) + self.turn.to_radians(),
            pitch: self.pitch.to_radians(),
        }
    }
}

/// The view of the item cue: [`ITEM_GET_DISTANCE`] before the Rusted Hatchet's foot, on the side the
/// walker comes from, looking at it. The hatchet's yaw faces the bank it leans on, so the eye stands
/// back along it.
fn item_get(world: &World) -> View {
    let hatchet = world
        .markers
        .items
        .iter()
        .find(|item| item.kind == ItemKind::RustedHatchet)
        .expect("the level has the Rusted Hatchet");
    let foot = Vec2::new(hatchet.position.x, hatchet.position.z);
    let at = foot - forward_of(hatchet.yaw) * ITEM_GET_DISTANCE;
    View {
        name: ITEM_GET,
        eye: world.terrain.ground(at.x, at.y) + Vec3::Y * EYE_HEIGHT,
        yaw: hatchet.yaw,
        pitch: ITEM_GET_PITCH.to_radians(),
    }
}

/// The view of the conversation: [`TALK_DISTANCE`] from the stranger, beside his fire, looking at
/// him. The game turns it to his face as he talks.
fn talk(world: &World) -> View {
    let stranger = world.markers.stranger;
    let visit = world.markers.visit;
    let at = Vec2::new(stranger.position.x, stranger.position.z) + visit * TALK_DISTANCE;
    View {
        name: TALK,
        eye: world.terrain.ground(at.x, at.y) + Vec3::Y * EYE_HEIGHT,
        yaw: yaw_of(-visit),
        pitch: 0.0,
    }
}

/// Every view, in the order of [`NAMES`].
pub fn all(world: &World) -> [View; 8] {
    NAMES.map(|name| named(world, name).expect("every name has a view"))
}

/// The view called `name`, or `None` when there is no such view.
pub fn named(world: &World, name: &str) -> Option<View> {
    if name == ITEM_GET {
        return Some(item_get(world));
    }
    if name == TALK {
        return Some(talk(world));
    }
    SPECS
        .iter()
        .find(|spec| spec.name == name)
        .map(|spec| spec.view(world))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::colliders::GateState;
    use crate::world::meshes::fixture::first;
    use crate::world::terrain::{DEPTH, WIDTH};

    fn plan(v: Vec3) -> Vec2 {
        Vec2::new(v.x, v.z)
    }

    #[test]
    fn the_table_and_the_two_other_views_name_the_eight_once_each_and_find_each_by_name() {
        let world = &first().world;
        let views = all(world);
        for (view, name) in views.iter().zip(NAMES) {
            assert_eq!(view.name, name);
            assert_eq!(named(world, name), Some(*view));
        }
        assert_eq!(named(world, "nowhere"), None);
        assert_eq!(named(world, ""), None);
        assert_eq!(named(world, "Ravine-Start"), None, "the names are exact");
        for (k, a) in NAMES.iter().enumerate() {
            assert!(NAMES[k + 1..].iter().all(|b| a != b), "{a} twice");
        }
        // Every row of the table is one of the names; the item's view and the conversation's are not
        // rows.
        assert_eq!(NAMES.len(), SPECS.len() + 2);
        for spec in &SPECS {
            assert!(NAMES.contains(&spec.name), "{}", spec.name);
            assert!(spec.name != ITEM_GET && spec.name != TALK);
        }
    }

    #[test]
    fn the_conversations_view_stands_beside_the_strangers_fire_and_looks_at_him() {
        let world = &first().world;
        let view = named(world, TALK).expect("the view exists");
        let stranger = world.markers.stranger;
        let to_him = plan(stranger.position) - plan(view.eye);
        assert!((to_him.length() - TALK_DISTANCE).abs() < 1e-3);
        assert!(forward_of(view.yaw).dot(to_him.normalize()) > 0.9999);
        assert!(world.markers.visit.dot(-to_him.normalize()) > 0.9999);
    }

    #[test]
    fn the_item_view_stands_in_front_of_the_hatchet_in_reach_and_looks_at_it() {
        for level in crate::world::meshes::fixture::levels() {
            let world = &level.world;
            let view = named(world, ITEM_GET).expect("the item view exists");
            let hatchet = world
                .markers
                .items
                .iter()
                .find(|item| item.kind == ItemKind::RustedHatchet)
                .expect("the hatchet");
            let to_foot = plan(hatchet.position) - plan(view.eye);
            // Within the action key's reach and not on top of the item.
            assert!(
                (to_foot.length() - ITEM_GET_DISTANCE).abs() < 1e-3,
                "{} m from the hatchet",
                to_foot.length()
            );
            assert!(to_foot.length() < 2.0, "within the reach of the action key");
            // It looks straight at it, and the hatchet's top points the way the view looks.
            let ahead = forward_of(view.yaw);
            assert!(ahead.dot(to_foot.normalize()) > 0.9999);
            assert_eq!(view.yaw, hatchet.yaw);
            assert!(view.pitch < 0.0, "a little down, at the foot of the cliff");
        }
    }

    #[test]
    fn every_eye_is_1_6_m_above_the_ground_at_its_place() {
        let world = &first().world;
        for view in all(world) {
            let ground = world.terrain.height(view.eye.x, view.eye.z);
            assert!(
                (view.eye.y - ground - 1.6).abs() < 1e-4,
                "{}: the eye is {} m above the ground",
                view.name,
                view.eye.y - ground
            );
        }
        assert_eq!(EYE_HEIGHT, 1.6);
    }

    #[test]
    fn every_eye_is_inside_the_level_on_walkable_ground_and_in_no_solid_thing() {
        let world = &first().world;
        let grid = world.walk_grid(GateState::Shut);
        for view in all(world) {
            let at = plan(view.eye);
            assert!(
                (0.0..=WIDTH).contains(&at.x) && (0.0..=DEPTH).contains(&at.y),
                "{} is off the level at {at}",
                view.name
            );
            assert!(
                world.walkable.sd_at(&world.path, at) < 0.0,
                "{} stands off the walkable ground",
                view.name
            );
            assert!(
                grid.is_walkable(at),
                "{} stands where a walker cannot",
                view.name
            );
        }
    }

    #[test]
    fn a_views_yaw_looks_toward_its_subject() {
        let world = &first().world;
        // The table's six rows: the item view looks at the hatchet by its own rule (its test).
        for spec in &SPECS {
            let view = &named(world, spec.name).expect("every row has a view");
            let subject = spec.subject.position(&world.path);
            let ahead = forward_of(view.yaw);
            let to_subject = (subject - plan(view.eye)).normalize();
            // The angle between two unit vectors from the cross product and the dot product: the
            // arc cosine of a dot near 1 is only good to 0.02 degrees in `f32`.
            let angle = ahead
                .perp_dot(to_subject)
                .abs()
                .atan2(ahead.dot(to_subject))
                .to_degrees();
            assert!(
                (angle - spec.turn.abs()).abs() < 0.01,
                "{}: the subject is {angle} degrees off the way the view looks",
                view.name
            );
            // Within the picture of a 4:3 window, the narrowest shape the game is drawn in, which
            // sees 40 degrees to each side at a vertical angle of view of 65.
            assert!(angle < 35.0, "{}: {angle}", view.name);
            assert!(
                (subject - plan(view.eye)).length() > 2.0,
                "{} is too close to its subject",
                view.name
            );
        }
    }

    #[test]
    fn every_view_looks_nearly_level() {
        let world = &first().world;
        for view in all(world) {
            assert!(view.yaw.is_finite() && view.pitch.is_finite());
            assert!(
                view.pitch.to_degrees().abs() <= 15.0,
                "{} looks {} degrees up",
                view.name,
                view.pitch.to_degrees()
            );
        }
    }

    #[test]
    fn the_views_are_the_same_for_every_seed() {
        // The ground and the path do not depend on the seed, so neither do the views.
        let levels = crate::world::meshes::fixture::levels();
        assert_eq!(all(&levels[0].world), all(&levels[1].world));
    }

    #[test]
    fn the_views_stand_in_the_order_of_the_path() {
        let world = &first().world;
        let along: Vec<f32> = all(world)
            .iter()
            .map(|view| world.path.project(view.eye.x, view.eye.z).s)
            .collect();
        assert!(along.windows(2).all(|pair| pair[0] < pair[1]), "{along:?}");
    }
}
