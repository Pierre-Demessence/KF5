//! What the game puts in a frame beyond the camera: the monsters as their rigs' poses, the stranger
//! looking into his fire, the items lying in the world, the weapon in hand as its view-model pose and the item of the pickup cue.
//! The window and `--screenshot` both draw a game this way, so the mapping from the game's phases
//! to the art's acts and stages, and from its items to the art's shapes, lives here once.
//!
//! A monster's [`MonsterPhase`] becomes the art's [`Act`] with the progress the game gives
//! ([`MonsterView::progress`]), and the blow it took becomes a flash ([`MonsterView::flash`]) and
//! the art's [`Jolt`] ([`MonsterView::jolt_progress`] and the blow's strength); a swing's
//! [`SwingPhase`] becomes a [`SwingStage`] the same way (a weapon held readied is the art's held
//! pose, which has no progress). The pose also takes the play clock, which the sway and the
//! tremble of the art's curves follow. An item that lies in the world ([`Game::items_in_world`])
//! is drawn where it lies; the item of a cue ([`Game::item_cue`]) is not among them but floats
//! into view with the cue's progress, and the weapon in hand is not drawn while it does.
//!
//! Under the equipment screen the frame shows no world but the preview ([`equipment_frame`]): the
//! item shown and the mannequin wearing what is worn ([`gear_of`]), in the windows of the screen's
//! layout. Under the title it shows the misty forest with nothing in it, dimmed ([`title_frame`]).

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use crate::art::creatures::{Act, Jolt};
use crate::art::humanoid::Gear;
use crate::art::items::{ItemShape, SwingStage, WeaponKind, swing_pose};
use crate::art::stranger::Gaze;
use crate::art::trig::yaw_of;
use crate::game::combat::{SwingPhase, Weapon};
use crate::game::items::{CueView, Loadout, Slot, Worn};
use crate::game::monsters::MonsterPhase;
use crate::game::{Game, MonsterView, StrangerView, SwingView};
use crate::render::{
    Actors, Camera, CreatureDraw, CueDraw, Frame, ItemDraw, PictureSize, Preview, PreviewItem,
    Species, StrangerDraw, WeaponDraw,
};
use crate::ui::equipment::{self, EquipmentState};
use crate::world::World;
use crate::world::markers::{ItemKind, ItemSpawn, MonsterKind, Rest};
use crate::world::views::{self, View};

/// The art's act for a monster's phase, or `None` for a monster that is gone and is not drawn. A
/// walker on its way back is drawn as an alert one, its weapon up.
pub fn act_of(phase: MonsterPhase) -> Option<Act> {
    Some(match phase {
        MonsterPhase::Sleeping => Act::Sleep,
        MonsterPhase::Rising => Act::Rise,
        MonsterPhase::Alert | MonsterPhase::Returning => Act::Idle,
        MonsterPhase::Windup => Act::Windup,
        MonsterPhase::Strike => Act::Strike,
        MonsterPhase::Recovery => Act::Recover,
        MonsterPhase::Flinch => Act::Flinch,
        MonsterPhase::Sinking => Act::Sink,
        MonsterPhase::Dying => Act::Die,
        MonsterPhase::Gone => return None,
    })
}

/// The rig that draws a kind of monster.
pub fn species_of(kind: MonsterKind) -> Species {
    match kind {
        MonsterKind::Mawworm => Species::Mawworm,
        MonsterKind::Husk => Species::Husk,
        MonsterKind::HollowWarden => Species::Warden,
    }
}

/// The art's weapon for the game's.
pub fn kind_of(weapon: Weapon) -> WeaponKind {
    match weapon {
        Weapon::Hatchet => WeaponKind::Hatchet,
        Weapon::Maul => WeaponKind::Maul,
    }
}

/// The art's stage of a swing for the game's phase.
pub fn stage_of(phase: SwingPhase) -> SwingStage {
    match phase {
        SwingPhase::Idle => SwingStage::Rest,
        SwingPhase::Startup => SwingStage::Startup,
        SwingPhase::Held => SwingStage::Held,
        SwingPhase::Active => SwingStage::Active,
        SwingPhase::Return => SwingStage::Return,
    }
}

/// How `monster` is drawn `alpha` of the way between the last two steps, or `None` for one that is
/// gone: where it stands, faces and is in its walk at that moment, its act and the progress of it,
/// and the flash and the jolt of the last blow it took (none for a monster that took none).
pub fn creature_draw(monster: &MonsterView, alpha: f32) -> Option<CreatureDraw> {
    Some(CreatureDraw {
        species: species_of(monster.kind),
        position: monster.position_at(alpha),
        yaw: monster.yaw_at(alpha),
        act: act_of(monster.phase)?,
        progress: monster.progress(alpha),
        stride: monster.stride_at(alpha),
        gait: monster.gait_at(alpha),
        sweep: monster.sweep,
        flash: monster.flash(alpha),
        jolt: Jolt {
            progress: monster.jolt_progress(alpha),
            strength: monster.blow_strength,
        },
    })
}

/// The weapon in hand at `time` seconds of the play clock, `alpha` of the way between the last two
/// steps, the walk's bob being `bob` metres: `None` with no weapon in hand. A held weapon has no
/// phase length and no progress: the play clock alone moves it (its tremble).
pub fn weapon_draw(swing: &SwingView, alpha: f32, time: f32, bob: f32) -> Option<WeaponDraw> {
    let kind = kind_of(swing.weapon?);
    Some(WeaponDraw {
        kind,
        pose: swing_pose(
            kind,
            stage_of(swing.phase),
            swing.progress(alpha),
            time,
            bob,
        ),
    })
}

/// The art's item for the game's.
pub fn shape_of(kind: ItemKind) -> ItemShape {
    match kind {
        ItemKind::RustedHatchet => ItemShape::Hatchet,
        ItemKind::GraveMaul => ItemShape::Maul,
        ItemKind::HideCap => ItemShape::HideCap,
        ItemKind::PaddedCoat => ItemShape::PaddedCoat,
        ItemKind::WrappedBoots => ItemShape::WrappedBoots,
        ItemKind::HealingHerb => ItemShape::HealingHerb,
    }
}

/// How an item that lies at `spawn` is drawn.
pub fn item_draw(spawn: &ItemSpawn) -> ItemDraw {
    ItemDraw {
        shape: shape_of(spawn.kind),
        position: spawn.position,
        yaw: spawn.yaw,
        leaning: spawn.rest == Rest::Leaning,
    }
}

/// How the item of `cue` is drawn `alpha` of the way between the last two steps: where it lay, and
/// how far it has floated, turned and flown into the player (the cue's own progress, which goes on
/// between the steps while the rest of the game stands still).
pub fn cue_draw(cue: &CueView, alpha: f32) -> CueDraw {
    let progress = cue.progress(alpha);
    CueDraw {
        item: item_draw(&cue.item),
        float: progress.float,
        turn: progress.turn,
        stow: progress.stow,
    }
}

/// The share of the way toward his fire, as far as his neck goes, that the stranger's face turns when
/// he looks into it: his eyes do the rest.
const FIRE_SHARE: f32 = 0.6;

/// How the stranger is drawn: looking into his fire, or at the player as far as he heeds it.
pub fn stranger_draw(stranger: &StrangerView) -> StrangerDraw {
    let fire = Gaze::AHEAD.toward(gaze_at(stranger, stranger.fire), FIRE_SHARE);
    StrangerDraw {
        position: stranger.position,
        yaw: stranger.yaw,
        gaze: fire.toward(gaze_at(stranger, stranger.visitor), stranger.heed),
    }
}

/// The gaze that takes the stranger's face toward `point`, as far as his neck can.
fn gaze_at(stranger: &StrangerView, point: Vec3) -> Gaze {
    let to = point - stranger.eyes();
    let plan = Vec2::new(to.x, to.z);
    let half_turn = |angle: f32| (angle + PI).rem_euclid(TAU) - PI;
    Gaze {
        turn: half_turn(yaw_of(plan) - stranger.yaw),
        // The angle of a slope is the yaw of a line that goes as far east as the slope rises.
        tilt: half_turn(yaw_of(Vec2::new(to.y, -plan.length()))),
    }
    .limited()
}

/// The monsters, the stranger, the items, the weapon and the cue of `game` as a frame draws them.
pub fn actors(game: &Game, alpha: f32, time: f32) -> Actors {
    let cue = game.item_cue().map(|cue| cue_draw(&cue, alpha));
    Actors {
        creatures: game
            .monsters()
            .iter()
            .filter_map(|monster| creature_draw(monster, alpha))
            .collect(),
        stranger: Some(stranger_draw(&game.stranger(alpha))),
        items: game.items_in_world().iter().map(item_draw).collect(),
        // The item of a cue is in the view in place of the weapon, which comes back when it ends.
        weapon: weapon_draw(&game.swing_view(), alpha, time, game.bob(alpha))
            .filter(|_| cue.is_none()),
        cue,
        gate_sunk: game.gate_sunk(alpha),
    }
}

/// The frame of `lines` lines that shows `game` `alpha` of the way between its last two steps at
/// `time` seconds of the play clock: the player's view, the monsters, the items, the weapon or the
/// item of the cue, the fade and the flashes, and the dim of a conversation. The dim of a game that
/// is not playing is the window's.
pub fn frame_of(game: &Game, lines: u32, alpha: f32, time: f32) -> Frame {
    let pose = game.pose(alpha);
    Frame {
        time,
        dim: game.scene_light(alpha),
        fade: 1.0 - game.fade(),
        hurt: game.hurt_flash(),
        touch: game.touch_flash(),
        actors: actors(game, alpha, time),
        ..Frame::new(
            Camera {
                eye: pose.eye,
                yaw: pose.yaw,
                pitch: pose.pitch,
            },
            lines,
        )
    }
}

/// What the mannequin wears: the art's shape of each worn item.
pub fn gear_of(worn: &Worn) -> Gear {
    let shape = |slot: Slot| worn.item(slot).map(shape_of);
    Gear {
        weapon: shape(Slot::Weapon),
        head: shape(Slot::Head),
        body: shape(Slot::Body),
        legs: shape(Slot::Legs),
    }
}

/// The frame of `lines` lines under the equipment screen of `state`, on an overlay of `overlay`'s
/// size: the item shown, turned by `turn` radians, in the layout's item window, and the mannequin
/// wearing what `loadout` wears in its figure window (`ui::equipment::layout`). The camera is any:
/// a preview does not read it.
pub fn equipment_frame(
    loadout: &Loadout,
    state: &EquipmentState,
    overlay: PictureSize,
    lines: u32,
    turn: f32,
) -> Frame {
    let layout = equipment::layout(overlay);
    Frame {
        preview: Some(Preview {
            item: state.shown.map(|shown| PreviewItem {
                shape: shape_of(shown.item),
                turn,
            }),
            gear: gear_of(loadout.worn()),
            item_window: layout.item_window(overlay),
            figure_window: layout.figure_window(overlay),
        }),
        ..Frame::new(
            Camera {
                eye: Vec3::ZERO,
                yaw: 0.0,
                pitch: 0.0,
            },
            lines,
        )
    }
}

/// How bright the picture is under the title: the misty forest at 60 % of its light, which keeps
/// its mist and puts its palest part, the sky, under the pale name (`docs/design/look.md`).
pub const TITLE_DIM: f32 = 0.6;

/// The view the title shows: the forest clearing, which has the mist, the pale sky and the motes
/// that the references' forest has.
pub fn title_view(world: &World) -> View {
    views::named(world, TITLE_VIEW).expect("the forest clearing is one of the views")
}

/// The name of [`title_view`].
const TITLE_VIEW: &str = "forest-clearing";

/// The frame of `lines` lines under the title: `view` with nothing moving in it but the motes, the
/// flames and the clouds, which follow `time` seconds of the title's own clock, dimmed.
pub fn title_frame(view: &View, lines: u32, time: f32) -> Frame {
    Frame {
        time,
        dim: TITLE_DIM,
        ..Frame::new(Camera::from(*view), lines)
    }
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::art::trig::forward_of;
    use crate::game::fixture::first;
    use crate::game::items::Loadout;
    use crate::game::test_support::{act, attack, idle, put_monster, stepped};
    use crate::game::tuning::STEP;
    use crate::game::{Event, Start};
    use crate::world::World;
    use crate::world::markers::Placement;

    #[test]
    fn the_title_shows_the_forest_clearing_dimmed_with_nothing_moving_in_it() {
        let world = first();
        let view = title_view(world);
        assert_eq!(view.name, "forest-clearing");
        let frame = title_frame(&view, 540, 2.5);
        assert_eq!(frame.camera, Camera::from(view));
        assert_eq!((frame.time, frame.dim, frame.fade), (2.5, TITLE_DIM, 1.0));
        assert_eq!(
            (frame.hurt, frame.touch, frame.preview.as_ref()),
            (0.0, 0.0, None)
        );
        assert_eq!(frame.actors, Actors::default());
        assert!(
            (0.4..1.0).contains(&TITLE_DIM),
            "dimmed, yet the mist is seen"
        );
    }

    #[test]
    fn every_phase_has_the_act_of_the_same_name_and_a_gone_monster_has_none() {
        let phases = [
            (MonsterPhase::Sleeping, Act::Sleep),
            (MonsterPhase::Rising, Act::Rise),
            (MonsterPhase::Alert, Act::Idle),
            (MonsterPhase::Returning, Act::Idle),
            (MonsterPhase::Windup, Act::Windup),
            (MonsterPhase::Strike, Act::Strike),
            (MonsterPhase::Recovery, Act::Recover),
            (MonsterPhase::Flinch, Act::Flinch),
            (MonsterPhase::Sinking, Act::Sink),
            (MonsterPhase::Dying, Act::Die),
        ];
        for (phase, act) in phases {
            assert_eq!(act_of(phase), Some(act), "{phase:?}");
        }
        assert_eq!(act_of(MonsterPhase::Gone), None);
        // Every act of the art is the act of some phase: none is left undrawn.
        for act in Act::ALL {
            assert!(phases.iter().any(|(_, a)| *a == act), "{act:?}");
        }
    }

    #[test]
    fn every_swing_phase_has_its_stage_and_every_weapon_its_kind() {
        assert_eq!(stage_of(SwingPhase::Idle), SwingStage::Rest);
        assert_eq!(stage_of(SwingPhase::Startup), SwingStage::Startup);
        assert_eq!(stage_of(SwingPhase::Held), SwingStage::Held);
        assert_eq!(stage_of(SwingPhase::Active), SwingStage::Active);
        assert_eq!(stage_of(SwingPhase::Return), SwingStage::Return);
        assert_eq!(kind_of(Weapon::Hatchet), WeaponKind::Hatchet);
        assert_eq!(kind_of(Weapon::Maul), WeaponKind::Maul);
    }

    fn worm(phase: MonsterPhase, elapsed: f32, length: f32) -> MonsterView {
        MonsterView {
            kind: MonsterKind::Mawworm,
            position: Vec3::new(1.0, 2.0, 3.0),
            yaw: 0.5,
            previous_position: Vec3::new(1.0, 2.0, 3.0),
            previous_yaw: 0.5,
            stride: 0.0,
            previous_stride: 0.0,
            gait: 0.0,
            previous_gait: 0.0,
            sweep: false,
            phase,
            elapsed,
            length,
            health_fraction: 1.0,
            since_blow: f32::INFINITY,
            blow_strength: 0.0,
            frozen: false,
        }
    }

    #[test]
    fn a_monsters_progress_is_the_games_between_the_last_two_steps() {
        let view = worm(MonsterPhase::Windup, 0.4, 0.8);
        let at_last = creature_draw(&view, 1.0).expect("drawn");
        assert_eq!((at_last.act, at_last.progress), (Act::Windup, 0.5));
        let before = creature_draw(&view, 0.0).expect("drawn");
        assert!(
            (before.progress - (0.4 - STEP) / 0.8).abs() < 1e-6,
            "{}",
            before.progress
        );
        assert_eq!(at_last.position, view.position);
        assert_eq!(at_last.yaw, view.yaw);
        // A phase with no length has no progress.
        assert_eq!(
            creature_draw(&worm(MonsterPhase::Alert, 3.0, 0.0), 0.5)
                .expect("drawn")
                .progress,
            0.0
        );
    }

    #[test]
    fn a_monster_that_took_a_blow_is_drawn_with_its_flash_and_its_jolt_between_the_last_two_steps()
    {
        let hit = MonsterView {
            since_blow: 4.0 * STEP,
            blow_strength: 0.75,
            ..worm(MonsterPhase::Alert, 3.0, 0.0)
        };
        for alpha in [0.0, 0.5, 1.0] {
            let draw = creature_draw(&hit, alpha).expect("drawn");
            assert_eq!(draw.flash, hit.flash(alpha), "alpha {alpha}");
            let jolt = Jolt {
                progress: hit.jolt_progress(alpha),
                strength: 0.75,
            };
            assert_eq!(draw.jolt, jolt, "alpha {alpha}");
        }
        // The picture between two steps goes on: the flash falls and the jolt goes on.
        let (before, last) = (
            creature_draw(&hit, 0.0).expect("drawn"),
            creature_draw(&hit, 1.0).expect("drawn"),
        );
        assert!(before.flash > last.flash && last.flash > 0.0);
        assert!(before.jolt.progress < last.jolt.progress);
        // A frozen view (a hit-stop, a cue) shows the last step at any alpha.
        let frozen = MonsterView {
            frozen: true,
            ..hit
        };
        assert_eq!(creature_draw(&frozen, 0.0), creature_draw(&hit, 1.0));
    }

    #[test]
    fn a_monster_that_took_no_blow_is_drawn_with_no_flash_and_no_jolt() {
        for phase in [
            MonsterPhase::Sleeping,
            MonsterPhase::Alert,
            MonsterPhase::Strike,
            MonsterPhase::Dying,
        ] {
            for alpha in [0.0, 0.5, 1.0] {
                let draw = creature_draw(&worm(phase, 0.3, 1.0), alpha).expect("drawn");
                assert_eq!(draw.flash, 0.0, "{phase:?}, alpha {alpha}");
                assert_eq!(draw.jolt.strength, 0.0, "{phase:?}, alpha {alpha}");
            }
        }
    }

    #[test]
    fn a_blow_the_game_lands_is_in_the_frame_for_the_monster_it_struck_alone() {
        let world = first();
        let mut game = Game::new(
            world,
            Start::Ravine,
            Loadout::default().with_weapon(Some(Weapon::Hatchet)),
        );
        put_monster(&mut game, 0, 1.5);
        let strikes = |game: &Game| {
            let creatures = actors(game, 1.0, 0.0).creatures;
            (creatures[0], creatures[1])
        };
        let (struck, other) = strikes(&game);
        assert_eq!((struck.flash, struck.jolt.strength), (0.0, 0.0));
        assert_eq!((other.flash, other.jolt.strength), (0.0, 0.0));
        stepped(&mut game, world, attack());
        for _ in 0..200 {
            let events = stepped(&mut game, world, idle());
            if events
                .iter()
                .any(|event| matches!(event, Event::Hit { .. }))
            {
                break;
            }
        }
        let (struck, other) = strikes(&game);
        assert!(struck.flash > 0.0, "the worm that was struck flashes");
        assert_eq!(struck.jolt.strength, game.monsters()[0].blow_strength);
        assert!(struck.jolt.strength > 0.0);
        assert_eq!(
            (other.flash, other.jolt.strength),
            (0.0, 0.0),
            "the other does not"
        );
    }

    #[test]
    fn a_gone_monster_is_not_drawn_and_each_kind_is_drawn_as_its_species() {
        assert_eq!(
            creature_draw(&worm(MonsterPhase::Gone, 0.0, 0.0), 1.0),
            None
        );
        for (kind, species) in [
            (MonsterKind::Mawworm, Species::Mawworm),
            (MonsterKind::Husk, Species::Husk),
            (MonsterKind::HollowWarden, Species::Warden),
        ] {
            let view = MonsterView {
                kind,
                ..worm(MonsterPhase::Alert, 0.0, 0.0)
            };
            assert_eq!(creature_draw(&view, 1.0).expect("drawn").species, species);
        }
    }

    #[test]
    fn a_walker_is_drawn_between_where_it_stood_at_the_last_two_steps_and_still_when_frozen() {
        let walking = MonsterView {
            kind: MonsterKind::Husk,
            previous_position: Vec3::new(0.0, 0.0, 0.0),
            position: Vec3::new(0.0, 0.0, -0.02),
            // The short way across the half turn.
            previous_yaw: PI - 0.01,
            yaw: -PI + 0.01,
            previous_stride: 1.00,
            stride: 1.02,
            previous_gait: 0.5,
            gait: 0.6,
            sweep: true,
            ..worm(MonsterPhase::Returning, 0.0, 0.0)
        };
        let half = creature_draw(&walking, 0.5).expect("drawn");
        assert!((half.position.z + 0.01).abs() < 1e-6, "{}", half.position);
        assert!((half.yaw.abs() - PI).abs() < 1e-5, "{}", half.yaw);
        assert!((half.stride - 1.01).abs() < 1e-6, "{}", half.stride);
        assert!((half.gait - 0.55).abs() < 1e-6, "{}", half.gait);
        assert!(half.sweep);
        let last = creature_draw(&walking, 1.0).expect("drawn");
        assert_eq!(last.position, walking.position);
        assert!((last.yaw - walking.yaw).abs() < 1e-5);
        let frozen = MonsterView {
            frozen: true,
            ..walking
        };
        assert_eq!(creature_draw(&frozen, 0.0), Some(last));
    }

    fn swing(weapon: Option<Weapon>, phase: SwingPhase, elapsed: f32, length: f32) -> SwingView {
        SwingView {
            weapon,
            phase,
            elapsed,
            length,
            power: 1.0,
            frozen: false,
        }
    }

    #[test]
    fn no_weapon_draws_nothing_and_a_weapon_is_drawn_at_its_stage() {
        assert_eq!(
            weapon_draw(&swing(None, SwingPhase::Idle, 0.0, 0.0), 1.0, 0.0, 0.0),
            None
        );
        let rest = weapon_draw(
            &swing(Some(Weapon::Hatchet), SwingPhase::Idle, 0.0, 0.0),
            1.0,
            0.0,
            0.0,
        )
        .expect("drawn");
        assert_eq!(rest.kind, WeaponKind::Hatchet);
        assert_eq!(
            rest.pose,
            swing_pose(WeaponKind::Hatchet, SwingStage::Rest, 0.0, 0.0, 0.0)
        );
        let active = weapon_draw(
            &swing(Some(Weapon::Maul), SwingPhase::Active, 0.15, 0.30),
            1.0,
            2.0,
            0.01,
        )
        .expect("drawn");
        assert_eq!(
            active.pose,
            swing_pose(WeaponKind::Maul, SwingStage::Active, 0.5, 2.0, 0.01)
        );
    }

    #[test]
    fn a_frozen_swing_is_drawn_where_it_stands_whatever_the_alpha() {
        let mut frozen = swing(Some(Weapon::Hatchet), SwingPhase::Active, 0.06, 0.12);
        frozen.frozen = true;
        let a = weapon_draw(&frozen, 0.0, 0.0, 0.0).expect("drawn");
        let b = weapon_draw(&frozen, 1.0, 0.0, 0.0).expect("drawn");
        assert_eq!(a, b);
    }

    #[test]
    fn a_held_weapon_is_drawn_in_the_held_pose_at_any_alpha_where_the_startup_ends_and_the_strike_starts()
     {
        for weapon in Weapon::ALL {
            let kind = kind_of(weapon);
            let stats = weapon.stats();
            let held = swing(Some(weapon), SwingPhase::Held, 0.0, 0.0);
            let wanted = weapon_draw(&held, 1.0, 2.0, 0.01).expect("drawn");
            assert_eq!(
                wanted.pose,
                swing_pose(kind, SwingStage::Held, 0.0, 2.0, 0.01)
            );
            for alpha in [0.0, 0.5] {
                let drawn = weapon_draw(&held, alpha, 2.0, 0.01).expect("drawn");
                assert_eq!(drawn, wanted, "{weapon:?} at {alpha}");
            }
            // The startup's last step and the strike's first are drawn where the held weapon is.
            let ending = swing(
                Some(weapon),
                SwingPhase::Startup,
                stats.startup,
                stats.startup,
            );
            let striking = swing(Some(weapon), SwingPhase::Active, 0.0, stats.active);
            for other in [ending, striking] {
                let drawn = weapon_draw(&other, 1.0, 2.0, 0.01).expect("drawn");
                assert!(
                    (drawn.pose.position - wanted.pose.position).length() < 1e-5,
                    "{weapon:?}: {:?} against the held pose",
                    other.phase
                );
            }
            let starting = swing(Some(weapon), SwingPhase::Startup, 0.0, stats.startup);
            let start = weapon_draw(&starting, 1.0, 2.0, 0.01).expect("drawn");
            assert_ne!(wanted, start, "{weapon:?}: readied, not at rest");
            // The clock alone moves it: the tremble.
            let later = weapon_draw(&held, 1.0, 2.1, 0.01).expect("drawn");
            assert_ne!(later, wanted, "{weapon:?} trembles");
        }
    }

    /// The art's strike crosses the middle of the view at its `crossing` share of the active part
    /// (a test in `art::items` holds that); the game lands the blow at its impact time, so the two
    /// agree when the share is that time over the active time.
    #[test]
    fn the_arts_crossing_share_is_the_games_impact_time_over_its_active_time() {
        for weapon in Weapon::ALL {
            let stats = weapon.stats();
            let share = stats.impact / stats.active;
            assert!(
                (kind_of(weapon).crossing() - share).abs() < 1e-6,
                "{weapon:?}: the art crosses at {} of the active part, the game lands the blow at \
                 {share}",
                kind_of(weapon).crossing()
            );
        }
    }

    /// Where `local`, a point of the weapon's frame, is on a 16:9 picture of 540 lines when the
    /// weapon is posed by `draw`, in pixels from the middle.
    fn on_screen(draw: &WeaponDraw, local: Vec3) -> glam::Vec2 {
        use crate::render::FOV_Y_DEGREES;
        let at = draw.pose.matrix().transform_point3(local);
        let half = (FOV_Y_DEGREES / 2.0).to_radians().tan();
        // From -1 to 1 across and up the picture, then to its half-sizes, 480 and 270 pixels.
        glam::Vec2::new(at.x / (half * 16.0 / 9.0), at.y / half) / -at.z
            * glam::Vec2::new(480.0, 270.0)
    }

    #[test]
    fn a_released_weapon_is_seen_moving_within_two_steps() {
        use crate::art::items::weapon_mesh;
        for weapon in Weapon::ALL {
            let kind = kind_of(weapon);
            let active = weapon.stats().active;
            let bounds = weapon_mesh(kind).bounds().expect("a mesh");
            let head = Vec3::new(bounds.max.x, bounds.max.y, 0.0);
            let at = |elapsed: f32| {
                let view = swing(Some(weapon), SwingPhase::Active, elapsed, active);
                on_screen(&weapon_draw(&view, 1.0, 2.0, 0.0).expect("drawn"), head)
            };
            let released = at(0.0);
            let moved = |steps: f32| (at(steps * STEP) - released).length();
            assert!(
                moved(1.0) > 3.0,
                "{weapon:?}: {} px after a step",
                moved(1.0)
            );
            assert!(
                moved(2.0) > 12.0,
                "{weapon:?}: {} px after two steps",
                moved(2.0)
            );
        }
    }

    // ---- The items and the cue

    const KINDS: [(ItemKind, ItemShape); 6] = [
        (ItemKind::RustedHatchet, ItemShape::Hatchet),
        (ItemKind::GraveMaul, ItemShape::Maul),
        (ItemKind::HideCap, ItemShape::HideCap),
        (ItemKind::PaddedCoat, ItemShape::PaddedCoat),
        (ItemKind::WrappedBoots, ItemShape::WrappedBoots),
        (ItemKind::HealingHerb, ItemShape::HealingHerb),
    ];

    #[test]
    fn every_kind_of_item_has_the_shape_of_the_same_name_and_every_shape_is_one_kind() {
        for (kind, shape) in KINDS {
            assert_eq!(shape_of(kind), shape, "{kind:?}");
        }
        for shape in ItemShape::ALL {
            assert_eq!(
                KINDS.iter().filter(|(_, s)| *s == shape).count(),
                1,
                "{shape:?}"
            );
        }
        // The weapons' shapes are the weapons the game's weapons map to.
        assert_eq!(
            shape_of(ItemKind::RustedHatchet).weapon(),
            Some(kind_of(Weapon::Hatchet))
        );
        assert_eq!(
            shape_of(ItemKind::GraveMaul).weapon(),
            Some(kind_of(Weapon::Maul))
        );
    }

    /// A game with the player 1.5 m in front of the Rusted Hatchet, looking at it, with `loadout`
    /// taken.
    fn at_the_hatchet(world: &World, loadout: Loadout) -> Game {
        let hatchet = hatchet_of(world);
        let ahead = forward_of(hatchet.yaw);
        let feet = hatchet.position - Vec3::new(ahead.x, 0.0, ahead.y) * 1.5;
        Game::placed(
            world,
            Placement {
                position: feet,
                yaw: hatchet.yaw,
            },
            world.markers.start,
            loadout,
        )
    }

    fn hatchet_of(world: &World) -> ItemSpawn {
        *world
            .markers
            .items
            .iter()
            .find(|item| item.kind == ItemKind::RustedHatchet)
            .expect("the level has the hatchet")
    }

    #[test]
    fn a_game_with_nothing_taken_draws_every_item_of_the_level_where_it_lies() {
        let world = first();
        let game = Game::placed(
            world,
            world.markers.start,
            world.markers.start,
            Loadout::default(),
        );
        let drawn = actors(&game, 1.0, 0.0);
        assert_eq!(drawn.items.len(), world.markers.items.len());
        for (draw, spawn) in drawn.items.iter().zip(&world.markers.items) {
            assert_eq!(draw.shape, shape_of(spawn.kind));
            assert_eq!((draw.position, draw.yaw), (spawn.position, spawn.yaw));
            assert_eq!(
                draw.leaning,
                spawn.rest == Rest::Leaning,
                "{:?}",
                spawn.kind
            );
            assert_eq!(*draw, item_draw(spawn));
        }
        // Only the hatchet leans.
        assert_eq!(drawn.items.iter().filter(|item| item.leaning).count(), 1);
        assert_eq!(drawn.cue, None);
    }

    #[test]
    fn an_item_that_is_in_the_pack_is_not_drawn_lying() {
        let world = first();
        let loadout = Loadout::default().with_weapon(Some(Weapon::Maul));
        let game = Game::placed(world, world.markers.start, world.markers.start, loadout);
        let drawn = actors(&game, 1.0, 0.0);
        assert_eq!(drawn.items.len(), world.markers.items.len() - 1);
        assert!(drawn.items.iter().all(|item| item.shape != ItemShape::Maul));
    }

    #[test]
    fn a_cue_draws_its_item_once_not_lying_and_not_the_weapon_and_the_item_stays_taken() {
        let world = first();
        let hatchet = hatchet_of(world);
        let loadout = Loadout::default().with_weapon(Some(Weapon::Maul));
        let mut game = at_the_hatchet(world, loadout);
        let before = actors(&game, 1.0, 0.0);
        assert!(before.weapon.is_some(), "the maul is in hand");
        assert!(
            before
                .items
                .iter()
                .any(|item| item.shape == ItemShape::Hatchet)
        );
        assert_eq!(before.cue, None);

        // The action key begins the cue: the hatchet floats, and no longer lies.
        game.update(world, &act());
        let during = actors(&game, 1.0, 0.0);
        let cue = during.cue.expect("the cue draws the hatchet");
        assert_eq!(cue.item, item_draw(&hatchet), "it floats from where it lay");
        assert_eq!(
            (cue.float, cue.turn),
            (0.0, 0.0),
            "at the start of its float"
        );
        assert_eq!(during.items.len(), before.items.len() - 1);
        assert!(
            during
                .items
                .iter()
                .all(|item| item.shape != ItemShape::Hatchet)
        );
        assert_eq!(during.weapon, None, "the weapon is not drawn during a cue");

        // Part-way, the cue has floated and not turned; later it turns.
        for _ in 0..30 {
            game.update(world, &idle());
        }
        let floating = actors(&game, 1.0, 0.0);
        let cue = floating.cue.expect("still going");
        assert!(
            cue.float > 0.0 && cue.float < 1.0 && cue.turn == 0.0,
            "{cue:?}"
        );
        assert_eq!(floating.weapon, None);
        for _ in 0..60 {
            game.update(world, &idle());
        }
        let turning = actors(&game, 1.0, 0.0).cue.expect("still going");
        assert!(turning.float == 1.0 && turning.turn > 0.0, "{turning:?}");
        assert_eq!(turning.stow, 0.0, "it is held");
        // After the held 2.9 s it flies into the player, and goes on turning.
        for _ in 0..100 {
            game.update(world, &idle());
        }
        let flying = actors(&game, 1.0, 0.0).cue.expect("still going");
        assert!(
            flying.stow > 0.0 && flying.stow < 1.0 && flying.turn > turning.turn,
            "{flying:?}"
        );

        // When it ends the item is in the pack: in neither list, and the weapon is back.
        for _ in 0..200 {
            game.update(world, &idle());
        }
        let after = actors(&game, 1.0, 0.0);
        assert_eq!(after.cue, None);
        assert!(
            after
                .items
                .iter()
                .all(|item| item.shape != ItemShape::Hatchet)
        );
        assert_eq!(after.items.len(), before.items.len() - 1);
        assert_eq!(
            after.weapon.map(|weapon| weapon.kind),
            Some(WeaponKind::Maul),
            "the weapon in hand comes back"
        );
        // It never comes back: not by acting again where it lay, not as time goes on.
        game.update(world, &act());
        for _ in 0..120 {
            game.update(world, &idle());
        }
        let later = actors(&game, 1.0, 0.0);
        assert_eq!(later.cue, None);
        assert!(
            later
                .items
                .iter()
                .all(|item| item.shape != ItemShape::Hatchet)
        );
    }

    #[test]
    fn the_cue_turns_forty_degrees_a_second_once_it_has_floated_and_floats_in_seven_tenths() {
        let spawn = hatchet_of(first());
        let at = |elapsed: f32, alpha: f32| {
            cue_draw(
                &CueView {
                    item: spawn,
                    elapsed,
                    stow: None,
                },
                alpha,
            )
        };
        let half = at(0.35, 1.0);
        assert!(
            (half.float - 0.5).abs() < 1e-5 && half.turn == 0.0,
            "{half:?}"
        );
        let held = at(0.7, 1.0);
        assert_eq!((held.float, held.turn), (1.0, 0.0));
        let turning = at(1.7, 1.0);
        assert_eq!(turning.float, 1.0);
        assert!(
            (turning.turn - 40.0_f32.to_radians()).abs() < 1e-4,
            "{} rad after a second",
            turning.turn
        );
        // Between two steps the cue goes on by the share of the step that has gone by.
        let before = at(1.7, 0.0);
        assert!(
            (turning.turn - before.turn - 40.0_f32.to_radians() * STEP).abs() < 1e-4,
            "{} and {}",
            before.turn,
            turning.turn
        );
        // And what it lies as is the item's, wherever it is in the cue.
        assert_eq!(turning.item, item_draw(&spawn));
    }
}
