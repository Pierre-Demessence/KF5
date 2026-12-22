//! Models available in the viewer. An entry names a kind, so repeated props and seeded scatter
//! contribute one example each. A clip can be sampled at any game step without playing up to it.

use std::f32::consts::TAU;

use glam::{Mat4, Vec3};

use crate::actors::{kind_of, shape_of, stage_of};
use crate::art::creatures::{Act, Jolt, Rig};
use crate::art::humanoid::{Gear, Humanoid};
use crate::art::items::{ItemShape, item_mesh, swing_pose};
use crate::art::mesh::Mesh;
use crate::art::stranger::{BREATH_RATE, Gaze, Stranger, TURN_LIMIT};
use crate::art::walkers::{HUSK_CYCLE, WALKER_BREATH_RATE, WARDEN_CYCLE, Walk, Walker, WalkerKind};
use crate::game::combat::{SwingPhase, Weapon, blow_strength};
use crate::game::monsters;
use crate::game::texts::item_name;
use crate::game::tuning::{FLINCH_TIME, HIT_FLASH_TIME, HIT_JOLT_TIME, STEP};
use crate::world::World;
use crate::world::markers::{ItemKind, MonsterKind};
use crate::world::objects::{self, ObjectKind};
use crate::world::props::PropKind;

/// A mannequin with a weapon also wears the cap, coat and boots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Mawworm,
    Walker(WalkerKind),
    Mannequin(Option<Weapon>),
    Stranger,
    Item(ItemKind),
    Object(ObjectKind),
}

/// In display order, with the members of each category together.
pub const CATALOG: &[Model] = {
    use Model::*;
    use ObjectKind::*;
    use PropKind::*;
    &[
        Mawworm,
        Walker(WalkerKind::Husk),
        Walker(WalkerKind::Warden),
        Mannequin(None),
        Mannequin(Some(Weapon::Hatchet)),
        Mannequin(Some(Weapon::Maul)),
        Stranger,
        Object(Prop(Body)),
        Item(ItemKind::RustedHatchet),
        Item(ItemKind::GraveMaul),
        Item(ItemKind::HideCap),
        Item(ItemKind::PaddedCoat),
        Item(ItemKind::WrappedBoots),
        Item(ItemKind::HealingHerb),
        Object(Trunk),
        Object(Giant),
        Object(Prop(WeepingTree)),
        Object(Rock),
        Object(Prop(StrangerRock)),
        Object(Prop(RavineDoorway)),
        Object(Prop(Torch)),
        Object(Prop(Campfire)),
        Object(Prop(Waystone)),
        Object(Prop(StandingStone)),
        Object(Prop(GatePillar)),
        Object(Prop(GateWing)),
        Object(Prop(GateLintel)),
        Object(Prop(GateSlab)),
    ]
};

impl Model {
    pub fn name(self) -> &'static str {
        use ObjectKind::*;
        use PropKind::*;
        match self {
            Self::Mawworm => "Mawworm",
            Self::Walker(WalkerKind::Husk) => "Husk",
            Self::Walker(WalkerKind::Warden) => "Hollow Warden",
            Self::Mannequin(None) => "Mannequin",
            Self::Mannequin(Some(Weapon::Hatchet)) => "Clad with hatchet",
            Self::Mannequin(Some(Weapon::Maul)) => "Clad with maul",
            Self::Stranger => "Stranger",
            Self::Item(kind) => item_name(kind),
            Self::Object(kind) => match kind {
                Trunk => "Trunk",
                Giant => "Giant trunk",
                Rock => "Rock",
                Prop(WeepingTree) => "Weeping tree",
                Prop(StrangerRock) => "Stranger's rock",
                Prop(Body) => "Fallen traveller",
                Prop(RavineDoorway) => "Ravine doorway",
                Prop(Torch) => "Torch",
                Prop(Campfire) => "Campfire",
                Prop(Waystone) => "Waystone",
                Prop(StandingStone) => "Standing stone",
                Prop(GatePillar) => "Gate pillar",
                Prop(GateWing) => "Gate wing",
                Prop(GateLintel) => "Gate lintel",
                Prop(GateSlab) => "Gate slab",
            },
        }
    }

    pub fn category(self) -> &'static str {
        use ObjectKind::*;
        use PropKind::*;
        match self {
            Self::Mawworm | Self::Walker(_) => "Monsters",
            Self::Mannequin(_) | Self::Stranger | Self::Object(Prop(Body)) => "People",
            Self::Item(ItemKind::RustedHatchet | ItemKind::GraveMaul) => "Weapons",
            Self::Item(_) => "Items",
            Self::Object(Trunk | Giant | Rock | Prop(WeepingTree | StrangerRock)) => "Nature",
            Self::Object(Prop(GatePillar | GateWing | GateLintel | GateSlab)) => "Gate",
            Self::Object(_) => "Props",
        }
    }

    pub fn clips(self) -> &'static [Clip] {
        const HATCHET: [Clip; 6] = weapon_clips(Weapon::Hatchet);
        const MAUL: [Clip; 6] = weapon_clips(Weapon::Maul);
        const HUSK: [Clip; 12] = {
            const KIND: WalkerKind = WalkerKind::Husk;
            [
                Clip::Walker(KIND, Act::Idle, false),
                Clip::Walk(KIND),
                Clip::WalkerAttack(KIND, false),
                Clip::Walker(KIND, Act::Windup, false),
                Clip::Walker(KIND, Act::Strike, false),
                Clip::Walker(KIND, Act::Recover, false),
                Clip::WalkerJolt(KIND),
                Clip::Walker(KIND, Act::Flinch, false),
                Clip::Walker(KIND, Act::Die, false),
                Clip::Walker(KIND, Act::Sleep, false),
                Clip::Walker(KIND, Act::Rise, false),
                Clip::Walker(KIND, Act::Sink, false),
            ]
        };
        // The Warden never flinches, and only it sweeps.
        const WARDEN: [Clip; 12] = {
            const KIND: WalkerKind = WalkerKind::Warden;
            [
                Clip::Walker(KIND, Act::Idle, false),
                Clip::Walk(KIND),
                Clip::WalkerAttack(KIND, false),
                Clip::WalkerAttack(KIND, true),
                Clip::Walker(KIND, Act::Windup, false),
                Clip::Walker(KIND, Act::Strike, false),
                Clip::Walker(KIND, Act::Recover, false),
                Clip::WalkerJolt(KIND),
                Clip::Walker(KIND, Act::Die, false),
                Clip::Walker(KIND, Act::Sleep, false),
                Clip::Walker(KIND, Act::Rise, false),
                Clip::Walker(KIND, Act::Sink, false),
            ]
        };
        match self {
            Self::Mawworm => &[
                Clip::Act(Act::Idle),
                Clip::Attack,
                Clip::Act(Act::Windup),
                Clip::Act(Act::Strike),
                Clip::Act(Act::Recover),
                Clip::Jolt,
                Clip::Act(Act::Flinch),
                Clip::Act(Act::Die),
                Clip::Act(Act::Sleep),
                Clip::Act(Act::Rise),
                Clip::Act(Act::Sink),
            ],
            Self::Walker(WalkerKind::Husk) => &HUSK,
            Self::Walker(WalkerKind::Warden) => &WARDEN,
            Self::Stranger => &[Clip::Breath, Clip::Look],
            Self::Item(ItemKind::RustedHatchet) => &HATCHET,
            Self::Item(ItemKind::GraveMaul) => &MAUL,
            _ => &[],
        }
    }

    /// Build just the selected meshes. Keep the rig for its pivots and parents.
    pub fn build(self, world: &World) -> Subject {
        let mut rig = None;
        let mut stranger = None;
        let mut walker = None;
        let mut cutout = None;
        let mut meshes = match self {
            Self::Mawworm => {
                let worm = rig.insert(Rig::mawworm());
                worm.parts
                    .iter_mut()
                    .map(|p| std::mem::take(&mut p.mesh))
                    .collect()
            }
            Self::Walker(kind) => {
                let it = walker.insert(Walker::new(kind));
                it.parts
                    .iter_mut()
                    .map(|p| std::mem::take(&mut p.mesh))
                    .collect()
            }
            Self::Mannequin(weapon) => {
                let gear = match weapon {
                    None => Gear::NONE,
                    Some(weapon) => Gear {
                        weapon: Some(match weapon {
                            Weapon::Hatchet => ItemShape::Hatchet,
                            Weapon::Maul => ItemShape::Maul,
                        }),
                        head: Some(ItemShape::HideCap),
                        body: Some(ItemShape::PaddedCoat),
                        legs: Some(ItemShape::WrappedBoots),
                    },
                };
                let figure = Humanoid::mannequin();
                figure
                    .parts
                    .into_iter()
                    .map(|p| p.mesh)
                    .chain(
                        figure
                            .pieces
                            .into_iter()
                            .filter(|p| gear.shows(p.item))
                            .map(|p| p.mesh),
                    )
                    .collect()
            }
            Self::Stranger => {
                let him = stranger.insert(Stranger::new());
                him.parts
                    .iter_mut()
                    .map(|p| std::mem::take(&mut p.mesh))
                    .collect()
            }
            Self::Item(kind) => vec![item_mesh(shape_of(kind))],
            Self::Object(kind) => {
                let parts = objects::sample(world, kind);
                if !parts.cutout.is_empty() {
                    cutout = Some(parts.cutout);
                }
                vec![parts.opaque]
            }
        };
        let opaque_count = meshes.len();
        meshes.extend(cutout);
        Subject {
            meshes,
            opaque_count,
            rig,
            stranger,
            walker,
            model: self,
        }
    }
}

/// One animation or a complete attack assembled from its phases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clip {
    Act(Act),
    Attack,
    Jolt,
    /// The stranger sits and breathes, looking ahead or from one side to the other.
    Breath,
    Look,
    Stage(Weapon, SwingPhase),
    Swing(Weapon),
    /// A walker's clips: the walk on the spot; one act, or an attack whole, the sweep when the
    /// flag is set; and a blow that does not stop it.
    Walk(WalkerKind),
    Walker(WalkerKind, Act, bool),
    WalkerAttack(WalkerKind, bool),
    WalkerJolt(WalkerKind),
}

/// The seconds of a walker's windup, strike and recovery, of the sweep's when `sweep` is set.
fn attack_times(kind: WalkerKind, sweep: bool) -> [f32; 3] {
    match (kind, sweep) {
        (WalkerKind::Husk, _) => [0.9, 0.25, 1.2],
        (WalkerKind::Warden, false) => [1.2, 0.3, 1.4],
        (WalkerKind::Warden, true) => [0.9, 0.3, 1.0],
    }
}

/// How long a walker takes to bring its weapon up (`Rise`) or to lower it (`Sink`), in seconds.
const WALKER_RAISE: f32 = 0.5;

/// How long a walker takes to fall dead and sink, in seconds.
const WALKER_FALL: f32 = 1.5;

/// The metres in a cycle of a walker's walk and the metres it goes in a second.
fn walk_of(kind: WalkerKind) -> (f32, f32) {
    match kind {
        WalkerKind::Husk => (HUSK_CYCLE, 1.6),
        WalkerKind::Warden => (WARDEN_CYCLE, 1.3),
    }
}

const fn weapon_clips(weapon: Weapon) -> [Clip; 6] {
    [
        Clip::Swing(weapon),
        Clip::Stage(weapon, SwingPhase::Startup),
        Clip::Stage(weapon, SwingPhase::Held),
        Clip::Stage(weapon, SwingPhase::Active),
        Clip::Stage(weapon, SwingPhase::Return),
        Clip::Stage(weapon, SwingPhase::Idle),
    ]
}

impl Clip {
    pub fn name(self) -> &'static str {
        match self {
            Self::Act(Act::Idle) | Self::Walker(_, Act::Idle, _) => "Idle",
            Self::Walk(_) => "Walk",
            Self::Attack | Self::WalkerAttack(_, false) => "Full attack",
            Self::WalkerAttack(_, true) => "Full sweep",
            Self::Act(Act::Windup) | Self::Walker(_, Act::Windup, _) => "Windup",
            Self::Act(Act::Strike) | Self::Walker(_, Act::Strike, _) => "Strike",
            Self::Act(Act::Recover) | Self::Walker(_, Act::Recover, _) => "Recover",
            Self::Jolt | Self::WalkerJolt(_) => "Jolt",
            Self::Act(Act::Flinch) | Self::Walker(_, Act::Flinch, _) => "Flinch",
            Self::Act(Act::Die) | Self::Walker(_, Act::Die, _) => "Die",
            Self::Act(Act::Sleep) => "Sleep",
            Self::Walker(_, Act::Sleep, _) => "Unaware",
            Self::Act(Act::Rise) | Self::Walker(_, Act::Rise, _) => "Rise",
            Self::Act(Act::Sink) | Self::Walker(_, Act::Sink, _) => "Sink",
            Self::Breath => "Sit",
            Self::Look => "Look round",
            Self::Swing(_) => "Full swing",
            Self::Stage(_, SwingPhase::Startup) => "Ready",
            Self::Stage(_, SwingPhase::Held) => "Held",
            Self::Stage(_, SwingPhase::Active) => "Strike",
            Self::Stage(_, SwingPhase::Return) => "Return",
            Self::Stage(_, SwingPhase::Idle) => "Rest",
        }
    }

    /// Time limits for actions come from combat (the walkers' from the tables above). Idle and
    /// rest run for one period of the art's sway, the worm's sleep holds the buried pose for a
    /// second, and a walk runs for one cycle.
    fn seconds(self) -> f32 {
        const WORM: &monsters::MonsterStats = monsters::stats(MonsterKind::Mawworm).unwrap();
        match self {
            Self::Act(Act::Idle) => 1.0 / crate::art::creatures::SWAY_RATE,
            Self::Act(Act::Sleep) => 1.0,
            Self::Act(Act::Rise) => WORM.rise,
            Self::Act(Act::Windup) => WORM.windup,
            Self::Act(Act::Strike) => WORM.strike,
            Self::Act(Act::Recover) => WORM.recovery,
            Self::Act(Act::Flinch) => FLINCH_TIME,
            Self::Act(Act::Sink) => WORM.sink,
            Self::Act(Act::Die) => WORM.fall,
            Self::Jolt | Self::WalkerJolt(_) => HIT_JOLT_TIME,
            Self::Walk(kind) => {
                let (cycle, speed) = walk_of(kind);
                cycle / speed
            }
            Self::Walker(kind, act, sweep) => {
                let [windup, strike, recovery] = attack_times(kind, sweep);
                match act {
                    Act::Windup => windup,
                    Act::Strike => strike,
                    Act::Recover => recovery,
                    Act::Flinch => FLINCH_TIME,
                    Act::Die => WALKER_FALL,
                    Act::Rise | Act::Sink => WALKER_RAISE,
                    _ => 1.0 / WALKER_BREATH_RATE,
                }
            }
            Self::Breath | Self::Look => 1.0 / BREATH_RATE,
            // The resting weapon sways once in 200 steps. A hold has no time limit.
            Self::Stage(_, SwingPhase::Idle) => 200.0 * STEP,
            Self::Stage(_, SwingPhase::Held) => 2.0,
            Self::Stage(w, SwingPhase::Startup) => w.stats().startup,
            Self::Stage(w, SwingPhase::Active) => w.stats().active,
            Self::Stage(w, SwingPhase::Return) => w.stats().ret,
            Self::Attack | Self::Swing(_) | Self::WalkerAttack(..) => {
                self.phases().iter().map(|p| p.seconds()).sum()
            }
        }
    }

    fn phases(self) -> [Self; 3] {
        match self {
            Self::Attack => [Act::Windup, Act::Strike, Act::Recover].map(Self::Act),
            Self::Swing(w) => [SwingPhase::Startup, SwingPhase::Active, SwingPhase::Return]
                .map(|s| Self::Stage(w, s)),
            Self::WalkerAttack(kind, sweep) => {
                [Act::Windup, Act::Strike, Act::Recover].map(|a| Self::Walker(kind, a, sweep))
            }
            _ => unreachable!("only a complete attack has multiple phases"),
        }
    }

    /// Last frame, inclusive. Sampling frame zero gives the start and the last gives the end.
    pub fn frames(self) -> u32 {
        (self.seconds() / STEP).ceil() as u32
    }

    /// Keep a single clock through an attack so sway and tremble continue across the joins.
    fn sample(self, frame: u32) -> (Self, f32, f32) {
        let time = if frame >= self.frames() {
            self.seconds()
        } else {
            frame as f32 * STEP
        };
        let mut phase = self;
        let mut elapsed = time;
        if matches!(self, Self::Attack | Self::Swing(_) | Self::WalkerAttack(..)) {
            for (i, next) in self.phases().into_iter().enumerate() {
                phase = next;
                if i == 2 || elapsed <= phase.seconds() {
                    break;
                }
                elapsed -= phase.seconds();
            }
        }
        (phase, (elapsed / phase.seconds()).min(1.0), time)
    }

    /// A half-power hit jolts a monster, a full-power one makes it flinch.
    fn strength(self) -> f32 {
        match self {
            Self::Jolt | Self::WalkerJolt(_) => blow_strength(0.5, false),
            Self::Act(Act::Flinch) | Self::Walker(_, Act::Flinch, _) => blow_strength(1.0, false),
            _ => 0.0,
        }
    }

    pub fn flash(self, frame: u32) -> f32 {
        self.strength() * (1.0 - frame as f32 * STEP / HIT_FLASH_TIME).max(0.0)
    }
}

/// Meshes in pose order. Any after the opaque parts are static cutouts.
pub struct Subject {
    pub meshes: Vec<Mesh>,
    pub opaque_count: usize,
    rig: Option<Rig>,
    stranger: Option<Stranger>,
    walker: Option<Walker>,
    model: Model,
}

impl Subject {
    /// One matrix per mesh. The swing curves use the player's camera space, so turn them
    /// half a circle to put the player on the same side as the other models' fronts (-z).
    pub fn pose(&self, clip: Option<Clip>, frame: u32) -> Vec<Mat4> {
        if let Some(stranger) = &self.stranger {
            // His meshes are made standing, so he is posed even with no clip.
            let (clip, progress, time) = clip.unwrap_or(Clip::Breath).sample(frame);
            let turn = match clip {
                Clip::Look => TURN_LIMIT * (TAU * progress).sin(),
                _ => 0.0,
            };
            return stranger.pose(Gaze { turn, tilt: 0.0 }, time);
        }
        if let Some(walker) = &self.walker {
            // Its meshes are made standing too.
            return self.walker_pose(walker, clip, frame);
        }
        if let Some(clip) = clip.filter(|c| self.model.clips().contains(c)) {
            let (phase, progress, time) = clip.sample(frame);
            match (phase, &self.rig) {
                (Clip::Act(act), Some(rig)) => return rig.pose(act, progress, time),
                (Clip::Jolt, Some(rig)) => {
                    let jolt = Jolt {
                        progress,
                        strength: clip.strength(),
                    };
                    return rig.pose_with_jolt(Act::Idle, 0.0, time, jolt);
                }
                (Clip::Stage(w, phase), None) => {
                    // A hold has no progress: its clock alone moves it.
                    let pose = swing_pose(kind_of(w), stage_of(phase), progress, time, 0.0);
                    let turn = Mat4::from_scale(Vec3::new(-1.0, 1.0, -1.0));
                    return vec![turn * pose.matrix()];
                }
                _ => {}
            }
        }
        vec![Mat4::IDENTITY; self.meshes.len()]
    }

    /// The walker's pose in `clip` at `frame`: alert and still when the clip is none of its own.
    fn walker_pose(&self, walker: &Walker, clip: Option<Clip>, frame: u32) -> Vec<Mat4> {
        let clip = clip
            .filter(|c| self.model.clips().contains(c))
            .unwrap_or(Clip::Walker(walker.kind, Act::Idle, false));
        let (phase, progress, time) = clip.sample(frame);
        let still =
            |act, progress, sweep, jolt| walker.pose(act, progress, time, Walk::NONE, sweep, jolt);
        match phase {
            Clip::Walker(_, act, sweep) => still(act, progress, sweep, Jolt::NONE),
            Clip::WalkerJolt(_) => {
                let strength = clip.strength();
                still(Act::Idle, 0.0, false, Jolt { progress, strength })
            }
            Clip::Walk(kind) => {
                let walk = Walk {
                    stride: walk_of(kind).1 * time,
                    gait: 1.0,
                };
                walker.pose(Act::Idle, 0.0, time, walk, false, Jolt::NONE)
            }
            _ => unreachable!("the clips of a walker are its own"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::strokes::has_glyphs;
    use crate::world::meshes::fixture::first;

    #[test]
    fn catalog_covers_the_level_and_the_rigs_with_unique_readable_names() {
        let level = first();
        for row in level.objects.stats() {
            assert!(CATALOG.contains(&Model::Object(row.kind)), "{:?}", row.kind);
        }
        for item in &level.world.markers.items {
            assert!(CATALOG.contains(&Model::Item(item.kind)));
        }
        for act in Act::ALL {
            assert!(Model::Mawworm.clips().contains(&Clip::Act(act)));
        }
        for w in Weapon::ALL {
            let item = Model::Item(match w {
                Weapon::Hatchet => ItemKind::RustedHatchet,
                Weapon::Maul => ItemKind::GraveMaul,
            });
            assert!(item.clips().contains(&Clip::Stage(w, SwingPhase::Held)));
            for stage in crate::art::items::SwingStage::ALL {
                assert!(item.clips().iter().any(|clip| {
                    matches!(*clip, Clip::Stage(weapon, phase) if weapon == w && stage_of(phase) == stage)
                }));
            }
        }
        for (i, model) in CATALOG.iter().enumerate() {
            assert!(has_glyphs(model.name()) && has_glyphs(model.category()));
            assert!(
                CATALOG[..i]
                    .iter()
                    .all(|other| other.name() != model.name())
            );
            for clip in model.clips() {
                assert!(has_glyphs(clip.name()) && clip.frames() > 0);
            }
        }
    }

    #[test]
    fn each_walker_has_a_clip_for_what_it_does_and_every_clip_moves_it() {
        let level = first();
        for kind in [WalkerKind::Husk, WalkerKind::Warden] {
            let model = Model::Walker(kind);
            assert!(CATALOG.contains(&model));
            let clips = model.clips();
            let mut acts = vec![Act::Sleep, Act::Idle, Act::Windup, Act::Strike, Act::Die];
            acts.extend([Act::Recover, Act::Rise, Act::Sink]);
            if kind == WalkerKind::Husk {
                acts.push(Act::Flinch);
            }
            for act in acts {
                assert!(clips.contains(&Clip::Walker(kind, act, false)), "{act:?}");
            }
            assert!(clips.contains(&Clip::Walk(kind)));
            assert_eq!(
                clips.contains(&Clip::WalkerAttack(kind, true)),
                kind == WalkerKind::Warden
            );
            let subject = model.build(&level.world);
            for &clip in clips {
                let start = subject.pose(Some(clip), 0);
                assert_eq!(start.len(), subject.meshes.len());
                let middle = subject.pose(Some(clip), clip.frames() / 2);
                assert_ne!(start, middle, "{kind:?} {clip:?} did not move");
            }
        }
    }

    #[test]
    fn the_viewer_shows_the_same_objects_as_the_world_before_placement() {
        let level = first();
        for &model in CATALOG {
            let subject = model.build(&level.world);
            for mesh in &subject.meshes {
                assert!(!mesh.is_empty() && mesh.validate().is_ok(), "{model:?}");
            }
            if let Model::Object(kind) = model {
                if kind == ObjectKind::Prop(PropKind::GateSlab) {
                    assert_eq!(subject.meshes[0], level.objects.slab.mesh);
                    continue;
                }
                let object = level.objects.items.iter().find(|o| o.kind == kind).unwrap();
                let mut meshes = subject.meshes;
                for mesh in &mut meshes {
                    mesh.rotate_yaw(object.yaw).translate(object.position);
                }
                assert_eq!(meshes[0], object.parts.opaque);
                assert_eq!(
                    meshes.get(subject.opaque_count),
                    (!object.parts.cutout.is_empty()).then_some(&object.parts.cutout)
                );
            }
        }
    }

    #[test]
    fn seeking_through_an_attack_preserves_the_clock_across_the_phases() {
        let worm = Model::Mawworm.build(&first().world);
        let frame = Clip::Act(Act::Windup).frames() + Clip::Act(Act::Strike).frames() / 2;
        let time = frame as f32 * STEP;
        let expected = Rig::mawworm().pose(Act::Strike, 0.5, time);
        let actual = worm.pose(Some(Clip::Attack), frame);
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(m, target)| m.abs_diff_eq(target, 1e-5))
        );

        for clip in [
            Clip::Attack,
            Clip::Swing(Weapon::Hatchet),
            Clip::Swing(Weapon::Maul),
        ] {
            let (phase, progress, _) = clip.sample(clip.frames());
            assert_eq!(phase, clip.phases()[2]);
            assert!((progress - 1.0).abs() < 1e-5);
        }
        for clip in [Clip::Jolt, Clip::Act(Act::Flinch)] {
            assert!(clip.flash(0) > 0.0);
            assert_eq!(clip.flash(clip.frames()), 0.0);
        }
    }
}
