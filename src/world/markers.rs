//! The spawn markers: where the player wakes, where the stranger sits, where each item lies, where
//! each monster stands (and the loop the second husk walks), where the waystones stand and wake
//! the player, and where the gate's doorway, slab and step-in trigger are. They are data: the game
//! of `src/game/` turns them into things. They never depend on the world's seed.
//!
//! Every position carries the ground's height as `y`. A yaw is the direction something faces (0
//! north, clockwise), as in `props.rs`.

use glam::{Vec2, Vec3};

use super::colliders::OrientedBox;
use super::layout::{
    GATE_S, HERB_GROVE, HERB_RAVINE, HUSK_1, HUSK_LOOP, STRANGER_S, Side, Spot, TRAVELLER, WARDEN,
    WAYSTONE_1, WAYSTONE_2, WORM_1, WORM_2, Walkable,
};
use super::path::{Frame, Path};
use super::props::{Prop, PropKind};
use super::terrain::Terrain;
use crate::art::trig::yaw_of;

/// The things the player takes (`docs/design/gameplay.md`, Items and equipment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    RustedHatchet,
    GraveMaul,
    HideCap,
    PaddedCoat,
    WrappedBoots,
    HealingHerb,
}

/// The monsters (`docs/design/gameplay.md`, Monsters).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonsterKind {
    /// The pale worm in a burrow, rooted.
    Mawworm,
    /// The walking dead with a club.
    Husk,
    /// The guardian in rusted plate before the gate.
    HollowWarden,
}

impl MonsterKind {
    /// The radius of the circle the monster is, in metres: the one number the game and the level
    /// share for where a monster may stand.
    pub const fn radius(self) -> f32 {
        match self {
            MonsterKind::Mawworm => 0.6,
            MonsterKind::Husk => 0.4,
            MonsterKind::HollowWarden => 0.7,
        }
    }
}

/// The radius of an item lying on the ground, in metres: how close to a solid thing it may lie.
pub const ITEM_RADIUS: f32 = 0.3;

/// A place to stand and a direction to face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub position: Vec3,
    pub yaw: f32,
}

/// How an item lies in the world, for the mesh that shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rest {
    /// On the ground, its top toward the item's yaw.
    Flat,
    /// Its foot at the item's place, at the foot of the cliff where the yaw faces the bank (the ramp
    /// at the cliff's foot), its top resting on the bank.
    Leaning,
}

/// An item lying at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemSpawn {
    pub kind: ItemKind,
    /// Where it lies, on the ground (the foot of a leaning item).
    pub position: Vec3,
    /// The direction its top points (0 north, clockwise); for a leaning item, toward the bank it
    /// leans on.
    pub yaw: f32,
    pub rest: Rest,
}

/// A monster's post and what it does there.
#[derive(Clone, Debug, PartialEq)]
pub struct MonsterSpawn {
    pub kind: MonsterKind,
    /// Where it stands, sleeps or starts.
    pub post: Vec3,
    /// The direction it faces at its post.
    pub yaw: f32,
    /// A closed loop it walks round, as the points in order (the last joins the first); empty for
    /// a monster that stays at its post.
    pub patrol: Vec<Vec3>,
}

/// A waystone: the statue the player touches, and where the player wakes after touching it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaystoneSpawn {
    /// The statue's middle: the player touches it from within 2 m.
    pub statue: Vec3,
    /// In front of the statue, on the path side, facing along the path.
    pub respawn: Placement,
}

/// The gate at the path's end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateSpawn {
    /// The middle of the doorway, on the ground.
    pub doorway: Vec3,
    /// The unit direction of travel into the doorway: the path's heading at its end.
    pub into: Vec2,
    /// The direction the gate's front faces: back toward the player arriving (`into` reversed).
    pub yaw: f32,
    /// The slab in the doorway: solid while the guardian lives, sunk when it dies.
    pub slab: OrientedBox,
    /// The place just inside the doorway where stepping in ends the game: only the open gate
    /// leads to it.
    pub trigger: OrientedBox,
    /// A place in the courtyard in front of the slab, 2 m from it, where the player stands.
    pub approach: Vec3,
}

/// Every marker of the level.
#[derive(Clone, Debug, PartialEq)]
pub struct Markers {
    /// Where the player wakes: the path's start, facing north (yaw 0).
    pub start: Placement,
    /// The stranger sits here, on his rock, facing his fire.
    pub stranger: Placement,
    /// The way from the stranger to who talks to him, along the ground, of length 1: between his
    /// fire and the path, so that the fire is not in between.
    pub visit: Vec2,
    /// Every item: the hatchet, the two herbs and the four things of the traveller, in this order.
    pub items: Vec<ItemSpawn>,
    /// Every monster, in order along the path.
    pub monsters: Vec<MonsterSpawn>,
    /// The first and the second waystone.
    pub waystones: [WaystoneSpawn; 2],
    pub gate: GateSpawn,
}

impl Markers {
    /// Every marker as a point of the ground plan: the start, the stranger, each item, each
    /// monster's post and the points of its loop, each waystone's statue and respawn point, and the
    /// gate's doorway, approach and trigger.
    pub fn points(&self) -> Vec<Vec2> {
        let plan = |v: Vec3| Vec2::new(v.x, v.z);
        let mut points = vec![plan(self.start.position), plan(self.stranger.position)];
        points.extend(self.items.iter().map(|item| plan(item.position)));
        for monster in &self.monsters {
            points.push(plan(monster.post));
            points.extend(monster.patrol.iter().map(|&p| plan(p)));
        }
        for stone in &self.waystones {
            points.push(plan(stone.statue));
            points.push(plan(stone.respawn.position));
        }
        points.push(plan(self.gate.doorway));
        points.push(plan(self.gate.approach));
        points.push(self.gate.trigger.centre);
        points
    }
}

/// How far inside the end of the ravine's floor the hatchet's foot is, in metres: 0.1 m short of
/// the bank at the cliff's foot, which its top rests on (`LEAN` in `art::items` is the angle at which
/// it does, a test of `world::objects` holds the two to the terrain).
const HATCHET_FROM_EDGE: f32 = 0.1;
/// How far from the traveller's middle each of his things lies, in metres, along his body (toward
/// his head, toward his feet) or across it. The body is 2 m long and 1.4 m wide, so a thing lies
/// clear of it and the longer ones lie further out: the maul (1.3 m) beyond his head, the coat
/// (0.8 m) beyond his feet, the cap and the boots by his sides. A test of `world::objects` measures
/// the gaps on the meshes.
const MAUL_AHEAD: f32 = 1.65;
const COAT_BEHIND: f32 = 1.8;
const BY_THE_SIDE: f32 = 1.1;
/// How far in front of its statue the respawn point of a waystone is.
const RESPAWN_AHEAD: f32 = 2.3;
/// The trigger inside the gate: where its middle is behind the doorway, and its half size.
const TRIGGER_AT: f32 = 1.9;
const TRIGGER_HALF: Vec2 = Vec2::new(1.3, 0.9);
/// How far in front of the doorway the approach point is.
const APPROACH_BEHIND: f32 = 2.0;

/// The eight points of the second husk's loop, in the frame of the path at its middle (`u` along
/// the path, `v` to its right): an octagon of radius 5 m round the middle, so it crosses the path
/// twice.
const HUSK_LOOP_POINTS: [(f32, f32); 8] = [
    (0.0, -5.0),
    (3.5, -3.5),
    (5.0, 0.0),
    (3.5, 3.5),
    (0.0, 5.0),
    (-3.5, 3.5),
    (-5.0, 0.0),
    (-3.5, -3.5),
];

/// Builds the markers. The gate's slab is the box of the slab among `props`.
pub fn build(path: &Path, terrain: &Terrain, walkable: &Walkable, props: &[Prop]) -> Markers {
    let ground = |p: Vec2| terrain.ground(p.x, p.y);
    let facing_path = |s: f32, lateral: f32| {
        let at = path.at(s);
        if lateral >= 0.0 {
            -at.right()
        } else {
            at.right()
        }
    };

    let start = path.at(0.0);
    let prop_of = |kind: PropKind| {
        props
            .iter()
            .find(|p| p.kind == kind)
            .unwrap_or_else(|| panic!("the props have no {kind:?}"))
    };
    let sitting = prop_of(PropKind::StrangerRock).plan();
    let to_fire = (prop_of(PropKind::Campfire).plan() - sitting).normalize();
    let to_path = -path.at(STRANGER_S).right();

    // 4 m behind him along the cliff, the way the player walks on. Its foot is at the cliff's foot, its top toward the cliff
    // (the right of the path).
    let hatchet_s = STRANGER_S + 4.0;
    let hatchet_at = path.at(hatchet_s);
    let hatchet =
        hatchet_at.offset(walkable.edge(path, hatchet_s, Side::Right) - HATCHET_FROM_EDGE);

    // A herb lies in the open with its top along the path.
    let in_the_open = |spot: Spot| ItemSpawn {
        kind: ItemKind::HealingHerb,
        position: ground(spot.position(path)),
        yaw: path.at(spot.s).yaw,
        rest: Rest::Flat,
    };

    // The traveller's things lie flat round the body, each clear of it with its top away from it.
    let body = path.at(TRAVELLER.s);
    let body_at = body.offset(TRAVELLER.lateral);
    let round_body = |kind, along: f32, across: f32| {
        let away = body.forward * along + body.right() * across;
        ItemSpawn {
            kind,
            position: ground(body_at + away),
            yaw: yaw_of(away.normalize()),
            rest: Rest::Flat,
        }
    };

    let loop_frame: Frame = path.at(HUSK_LOOP.s).frame();
    let patrol: Vec<Vec3> = HUSK_LOOP_POINTS
        .iter()
        .map(|&(u, v)| ground(loop_frame.to_world(u, v)))
        .collect();
    let first_leg = loop_frame.to_world(HUSK_LOOP_POINTS[1].0, HUSK_LOOP_POINTS[1].1)
        - loop_frame.to_world(HUSK_LOOP_POINTS[0].0, HUSK_LOOP_POINTS[0].1);

    let gate = path.at(GATE_S).frame();
    let slab = prop_of(PropKind::GateSlab);
    let slab_box = OrientedBox::new(slab.plan(), super::props::SLAB_HALF, -gate.forward);

    Markers {
        start: Placement {
            position: ground(start.position),
            yaw: start.yaw,
        },
        stranger: Placement {
            position: ground(sitting),
            yaw: yaw_of(to_fire),
        },
        visit: (to_fire + to_path).normalize(),
        items: vec![
            ItemSpawn {
                kind: ItemKind::RustedHatchet,
                position: ground(hatchet),
                yaw: yaw_of(hatchet_at.right()),
                rest: Rest::Leaning,
            },
            in_the_open(HERB_RAVINE),
            in_the_open(HERB_GROVE),
            round_body(ItemKind::GraveMaul, MAUL_AHEAD, 0.0),
            round_body(ItemKind::HideCap, 0.0, BY_THE_SIDE),
            round_body(ItemKind::PaddedCoat, -COAT_BEHIND, 0.0),
            round_body(ItemKind::WrappedBoots, 0.0, -BY_THE_SIDE),
        ],
        monsters: vec![
            MonsterSpawn {
                kind: MonsterKind::Mawworm,
                post: ground(WORM_1.position(path)),
                yaw: yaw_of(facing_path(WORM_1.s, WORM_1.lateral)),
                patrol: Vec::new(),
            },
            MonsterSpawn {
                kind: MonsterKind::Mawworm,
                post: ground(WORM_2.position(path)),
                yaw: yaw_of(facing_path(WORM_2.s, WORM_2.lateral)),
                patrol: Vec::new(),
            },
            MonsterSpawn {
                kind: MonsterKind::Husk,
                post: ground(HUSK_1.position(path)),
                yaw: yaw_of(facing_path(HUSK_1.s, HUSK_1.lateral)),
                patrol: Vec::new(),
            },
            MonsterSpawn {
                kind: MonsterKind::Husk,
                post: patrol[0],
                yaw: yaw_of(first_leg.normalize()),
                patrol,
            },
            MonsterSpawn {
                kind: MonsterKind::HollowWarden,
                post: ground(WARDEN.position(path)),
                yaw: yaw_of(-gate.forward),
                patrol: Vec::new(),
            },
        ],
        waystones: [WAYSTONE_1, WAYSTONE_2].map(|spot| {
            let at = path.at(spot.s);
            let statue = spot.position(path);
            let in_front = statue + facing_path(spot.s, spot.lateral) * RESPAWN_AHEAD;
            WaystoneSpawn {
                statue: ground(statue),
                respawn: Placement {
                    position: ground(in_front),
                    yaw: at.yaw,
                },
            }
        }),
        gate: GateSpawn {
            doorway: ground(gate.origin),
            into: gate.forward,
            yaw: yaw_of(-gate.forward),
            slab: slab_box,
            trigger: OrientedBox::new(gate.to_world(TRIGGER_AT, 0.0), TRIGGER_HALF, -gate.forward),
            approach: ground(gate.to_world(-APPROACH_BEHIND, 0.0)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{path, props, terrain};

    fn markers() -> Markers {
        let path = path::built();
        let terrain = terrain::built();
        let walkable = Walkable::new(path);
        let props = props::build(path, terrain, &walkable);
        build(path, terrain, &walkable, &props)
    }

    fn plan(v: Vec3) -> Vec2 {
        Vec2::new(v.x, v.z)
    }

    fn items_of(markers: &Markers, kind: ItemKind) -> Vec<Vec2> {
        markers
            .items
            .iter()
            .filter(|i| i.kind == kind)
            .map(|i| plan(i.position))
            .collect()
    }

    #[test]
    fn a_monsters_radius_is_the_one_of_gameplay_md() {
        assert_eq!(MonsterKind::Mawworm.radius(), 0.6);
        assert_eq!(MonsterKind::Husk.radius(), 0.4);
        assert_eq!(MonsterKind::HollowWarden.radius(), 0.7);
    }

    #[test]
    fn the_player_wakes_at_the_start_of_the_path_facing_north() {
        let markers = markers();
        assert_eq!(plan(markers.start.position), path::built().at(0.0).position);
        assert_eq!(markers.start.yaw, 0.0);
        assert_eq!(
            markers.start.position.y,
            terrain::built().height(255.0, 325.0)
        );
    }

    #[test]
    fn the_level_holds_every_item_of_the_table_once_and_two_herbs() {
        let markers = markers();
        for kind in [
            ItemKind::RustedHatchet,
            ItemKind::GraveMaul,
            ItemKind::HideCap,
            ItemKind::PaddedCoat,
            ItemKind::WrappedBoots,
        ] {
            assert_eq!(items_of(&markers, kind).len(), 1, "{kind:?}");
        }
        assert_eq!(items_of(&markers, ItemKind::HealingHerb).len(), 2);
        assert_eq!(markers.items.len(), 7);
    }

    fn item_of(markers: &Markers, kind: ItemKind) -> ItemSpawn {
        *markers
            .items
            .iter()
            .find(|i| i.kind == kind)
            .expect("the level holds the item")
    }

    #[test]
    fn the_stranger_faces_his_fire_and_who_talks_to_him_stands_clear_of_it() {
        let world = &crate::world::meshes::fixture::first().world;
        let markers = &world.markers;
        let him = plan(markers.stranger.position);
        let fire = world
            .props
            .iter()
            .find(|p| p.kind == PropKind::Campfire)
            .expect("his fire")
            .plan();
        let ahead = forward(markers.stranger.yaw);
        assert!(ahead.dot((fire - him).normalize()) > 0.9999);
        // On the path's side of the fire, and near enough to his front for his head to turn to.
        let to_path = -world.path.at(STRANGER_S).right();
        assert!(markers.visit.dot(to_path) > 0.5);
        assert!(markers.visit.dot(ahead) > 0.7);
        for metres in [2.3, 3.0] {
            let apart = (him + markers.visit * metres - fire).length();
            assert!(apart > 0.5 + 0.35 + 0.3, "{apart} m from the fire");
        }
    }

    #[test]
    fn the_hatchet_leans_on_the_cliff_four_metres_behind_the_stranger() {
        let path = path::built();
        let markers = markers();
        let hatchet = item_of(&markers, ItemKind::RustedHatchet);
        let apart = (plan(hatchet.position) - plan(markers.stranger.position)).length();
        assert!((apart - 4.0).abs() < 0.5, "{apart} m");
        let away = (plan(hatchet.position) - plan(markers.stranger.position)).normalize();
        assert!(
            forward(markers.stranger.yaw).dot(away) < -0.8,
            "at his back"
        );
        // Its foot is at the end of the ravine's floor, its top toward the cliff, which is on the
        // right of the path there.
        assert_eq!(hatchet.rest, Rest::Leaning);
        let sd = Walkable::new(path).sd_at(path, plan(hatchet.position));
        assert!((-0.2..0.0).contains(&sd), "{sd} m from the floor's end");
        let here = path.project(hatchet.position.x, hatchet.position.z);
        assert!(forward(hatchet.yaw).dot(path.at(here.s).right()) > 0.999);
    }

    #[test]
    fn the_hatchet_alone_leans_and_the_herbs_lie_flat_with_their_top_along_the_path() {
        let path = path::built();
        let markers = markers();
        for item in &markers.items {
            let leaning = item.kind == ItemKind::RustedHatchet;
            assert_eq!(item.rest == Rest::Leaning, leaning, "{:?}", item.kind);
        }
        for item in markers
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::HealingHerb)
        {
            let here = path.project(item.position.x, item.position.z);
            assert!(forward(item.yaw).dot(path.at(here.s).forward) > 0.999);
        }
    }

    #[test]
    fn the_travellers_four_things_lie_round_the_body_at_their_own_distances_and_apart() {
        let markers = markers();
        let body = path::built().at(250.0).offset(-4.5);
        let things: Vec<(Vec2, f32)> = [
            (ItemKind::GraveMaul, MAUL_AHEAD),
            (ItemKind::HideCap, BY_THE_SIDE),
            (ItemKind::PaddedCoat, COAT_BEHIND),
            (ItemKind::WrappedBoots, BY_THE_SIDE),
        ]
        .iter()
        .map(|&(k, distance)| (items_of(&markers, k)[0], distance))
        .collect();
        for (k, (thing, distance)) in things.iter().enumerate() {
            assert!(((*thing - body).length() - distance).abs() < 0.01, "{k}");
            for (other, _) in &things[k + 1..] {
                assert!(
                    (*thing - *other).length() >= 0.6 + ITEM_RADIUS,
                    "each can be taken alone"
                );
            }
        }
    }

    #[test]
    fn each_of_the_travellers_things_points_its_top_away_from_the_body() {
        let markers = markers();
        let body = path::built().at(250.0).offset(-4.5);
        for kind in [
            ItemKind::GraveMaul,
            ItemKind::HideCap,
            ItemKind::PaddedCoat,
            ItemKind::WrappedBoots,
        ] {
            let item = item_of(&markers, kind);
            let away = (plan(item.position) - body).normalize();
            assert!(forward(item.yaw).dot(away) > 0.999, "{kind:?}");
        }
    }

    #[test]
    fn there_are_five_monsters_and_the_second_husk_walks_a_loop_across_the_path() {
        let markers = markers();
        let kinds: Vec<_> = markers.monsters.iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds,
            [
                MonsterKind::Mawworm,
                MonsterKind::Mawworm,
                MonsterKind::Husk,
                MonsterKind::Husk,
                MonsterKind::HollowWarden
            ]
        );
        for monster in markers.monsters.iter().filter(|m| m.patrol.is_empty()) {
            assert_eq!(
                monster.post.y,
                terrain::built().height(monster.post.x, monster.post.z)
            );
        }
        let walker = &markers.monsters[3];
        assert_eq!(walker.patrol.len(), 8);
        assert_eq!(walker.post, walker.patrol[0], "it starts on its loop");
        let path = path::built();
        let sides: Vec<f32> = walker
            .patrol
            .iter()
            .map(|p| path.project(p.x, p.z).lateral)
            .collect();
        assert!(
            sides.iter().any(|&l| l < -3.0) && sides.iter().any(|&l| l > 3.0),
            "it crosses the path: {sides:?}"
        );
        // A loop: every leg is about as long as the next and none is a jump.
        for k in 0..walker.patrol.len() {
            let leg = (plan(walker.patrol[(k + 1) % 8]) - plan(walker.patrol[k])).length();
            assert!((3.0..5.0).contains(&leg), "leg {k}: {leg}");
        }
    }

    #[test]
    fn a_waystones_respawn_point_is_in_front_of_it_facing_along_the_path() {
        let path = path::built();
        let markers = markers();
        for (stone, s) in markers.waystones.iter().zip([125.0, 280.0]) {
            let apart = (plan(stone.respawn.position) - plan(stone.statue)).length();
            assert!((apart - RESPAWN_AHEAD).abs() < 0.01, "{apart}");
            let here = path.project(stone.statue.x, stone.statue.z);
            let there = path.project(stone.respawn.position.x, stone.respawn.position.z);
            assert!(
                there.distance < here.distance,
                "nearer the path than the statue"
            );
            assert!(
                (stone.respawn.yaw - path.at(here.s).yaw).abs() < 1e-5,
                "faces along the path"
            );
            assert!((here.s - s).abs() < 1.0);
        }
    }

    #[test]
    fn the_gate_has_a_slab_in_the_doorway_and_a_trigger_just_behind_it() {
        let path = path::built();
        let gate = markers().gate;
        let end = path.at(330.0);
        assert!((plan(gate.doorway) - end.position).length() < 1e-4);
        assert_eq!(gate.into, end.forward);
        assert!(forward(gate.yaw).dot(end.forward) < -0.999);
        assert!((gate.slab.centre - end.position).length() < 1e-4);
        assert_eq!(gate.slab.half, props::SLAB_HALF);
        let (u, v) = end.frame().to_local(gate.trigger.centre);
        assert!((u - TRIGGER_AT).abs() < 1e-4 && v.abs() < 1e-4);
        assert!(
            u - TRIGGER_HALF.y > props::SLAB_HALF.y,
            "the trigger starts behind the slab"
        );
        let (u, _) = end.frame().to_local(plan(gate.approach));
        assert!((u + APPROACH_BEHIND).abs() < 1e-4, "in front of the slab");
    }

    fn forward(yaw: f32) -> Vec2 {
        crate::art::trig::forward_of(yaw)
    }
}
