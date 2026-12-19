//! The steps of the level: ground that rises in treads, which the terrain's grid of 1 m cannot
//! hold. A [`Stairs`] lists the treads; the height a walker stands at is the terrain's or the
//! highest tread over the point, whichever is higher ([`Stairs::height`]). The treads are drawn as
//! meshes by `art`, and a test holds the two to the same heights.

use glam::Vec2;

use super::colliders::OrientedBox;
use super::terrain::Terrain;

/// A tread: the rectangle it covers on the plan and how high its top is, in the terrain's own
/// heights, not above the ground beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub area: OrientedBox,
    pub top: f32,
}

/// Every tread of the level.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stairs {
    steps: Vec<Step>,
}

impl Stairs {
    pub fn new(steps: Vec<Step>) -> Stairs {
        Stairs { steps }
    }

    /// The treads.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The height of the ground a walker stands on at `p`: the terrain's, or the top of the
    /// highest tread that covers `p` when that is higher.
    pub fn height(&self, terrain: &Terrain, p: Vec2) -> f32 {
        self.steps
            .iter()
            .filter(|step| step.area.contains(p))
            .map(|step| step.top)
            .fold(terrain.height(p.x, p.y), f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_highest_tread_over_a_point_or_the_terrain_sets_the_height() {
        let terrain = Terrain::from_fn(|_, _| 10.0);
        let tread = |top: f32, along: f32| Step {
            area: OrientedBox::new(Vec2::new(100.0, 100.0), Vec2::new(1.0, along), Vec2::Y),
            top,
        };
        let stairs = Stairs::new(vec![tread(10.2, 0.5), tread(10.4, 0.25), tread(9.0, 3.0)]);
        let at = |z: f32| stairs.height(&terrain, Vec2::new(100.0, 100.0 + z));
        assert_eq!(at(0.0), 10.4, "the highest of three");
        assert_eq!(at(0.4), 10.2, "past the smaller");
        assert_eq!(at(2.0), 10.0, "a tread below the terrain does not lower it");
        assert_eq!(at(5.0), 10.0, "no tread");
        assert_eq!(Stairs::default().height(&terrain, Vec2::ZERO), 10.0);
    }
}
