//! What the game puts in a frame beyond the camera: the monsters as their rigs' poses and the weapon
//! in hand as its view-model pose. The window and `--screenshot` both draw a game this way, so the
//! mapping from the game's phases to the art's acts and stages lives here once.
//!
//! A monster's [`MonsterPhase`] becomes the art's [`Act`] with the progress the game gives
//! ([`MonsterView::progress`]); a swing's [`SwingPhase`] becomes a [`SwingStage`] the same way. The
//! pose also takes the play clock, which the sway and the tremble of the art's curves follow.

use crate::art::creatures::Act;
use crate::art::items::{SwingStage, WeaponKind, swing_pose};
use crate::game::combat::{SwingPhase, Weapon};
use crate::game::monsters::MonsterPhase;
use crate::game::{Game, MonsterView, SwingView};
use crate::render::{Actors, Camera, CreatureDraw, Frame, Species, WeaponDraw};
use crate::world::markers::MonsterKind;

/// The art's act for a monster's phase, or `None` for a monster that is gone and is not drawn.
pub fn act_of(phase: MonsterPhase) -> Option<Act> {
    Some(match phase {
        MonsterPhase::Sleeping => Act::Sleep,
        MonsterPhase::Rising => Act::Rise,
        MonsterPhase::Alert => Act::Idle,
        MonsterPhase::Windup => Act::Windup,
        MonsterPhase::Strike => Act::Strike,
        MonsterPhase::Recovery => Act::Recover,
        MonsterPhase::Flinch => Act::Flinch,
        MonsterPhase::Sinking => Act::Sink,
        MonsterPhase::Dying => Act::Die,
        MonsterPhase::Gone => return None,
    })
}

/// The rig that draws a kind of monster, or `None` for a kind with no rig yet.
pub fn species_of(kind: MonsterKind) -> Option<Species> {
    match kind {
        MonsterKind::Mawworm => Some(Species::Mawworm),
        MonsterKind::Husk | MonsterKind::HollowWarden => None,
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
        SwingPhase::Active => SwingStage::Active,
        SwingPhase::Return => SwingStage::Return,
    }
}

/// How `monster` is drawn `alpha` of the way between the last two steps, or `None` for one that is
/// gone or has no rig.
pub fn creature_draw(monster: &MonsterView, alpha: f32) -> Option<CreatureDraw> {
    Some(CreatureDraw {
        species: species_of(monster.kind)?,
        position: monster.position,
        yaw: monster.yaw,
        act: act_of(monster.phase)?,
        progress: monster.progress(alpha),
    })
}

/// The weapon in hand at `time` seconds of the play clock, `alpha` of the way between the last two
/// steps, the walk's bob being `bob` metres: `None` with no weapon in hand.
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

/// The monsters and the weapon of `game` as a frame draws them.
pub fn actors(game: &Game, alpha: f32, time: f32) -> Actors {
    Actors {
        creatures: game
            .monsters()
            .iter()
            .filter_map(|monster| creature_draw(monster, alpha))
            .collect(),
        weapon: weapon_draw(&game.swing_view(), alpha, time, game.bob(alpha)),
    }
}

/// The frame of `lines` lines that shows `game` `alpha` of the way between its last two steps at
/// `time` seconds of the play clock: the player's view, the monsters, the weapon and the fade and
/// the flashes. Not dimmed: the dim is the window's (a game that is not playing).
pub fn frame_of(game: &Game, lines: u32, alpha: f32, time: f32) -> Frame {
    let pose = game.pose(alpha);
    Frame {
        time,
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

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::*;
    use crate::game::tuning::STEP;

    #[test]
    fn every_phase_has_the_act_of_the_same_name_and_a_gone_monster_has_none() {
        let phases = [
            (MonsterPhase::Sleeping, Act::Sleep),
            (MonsterPhase::Rising, Act::Rise),
            (MonsterPhase::Alert, Act::Idle),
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
            phase,
            elapsed,
            length,
            health_fraction: 1.0,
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
    fn a_gone_monster_and_a_kind_with_no_rig_are_not_drawn() {
        assert_eq!(
            creature_draw(&worm(MonsterPhase::Gone, 0.0, 0.0), 1.0),
            None
        );
        let husk = MonsterView {
            kind: MonsterKind::Husk,
            ..worm(MonsterPhase::Alert, 0.0, 0.0)
        };
        assert_eq!(creature_draw(&husk, 1.0), None);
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
}
