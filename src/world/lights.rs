//! The point lights of the level: the flame of each of the four torches and of the campfire, and
//! a faint cool glow at each waystone. They are data: the renderer picks the few nearest the
//! camera and lights the ground and the props with them.
//!
//! A light has a colour, a strength that multiplies it, a reach, the distance beyond which it
//! lights nothing, how much the way a surface faces counts, and a flicker: the share of its
//! strength it swings by from moment to moment (the renderer picks the swing; a light's number in
//! [`Lights::all`] can seed its phase so that no two flicker together). A light that burns in a flame also has the flame's height, which the renderer draws as a sprite.

use glam::Vec3;

use super::props::{Prop, PropKind};
use super::rgb;

/// A point light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Where the light is, in metres: for a light that burns in a flame, the flame's foot.
    pub position: Vec3,
    /// Its colour, in display values from 0 to 1.
    pub colour: Vec3,
    /// What the colour is multiplied by at the light's own place, before the flicker: above 1, a
    /// light of short reach is bright beside its flame and gone a few metres out.
    pub strength: f32,
    /// The distance, in metres, beyond which it lights nothing.
    pub reach: f32,
    /// How much the way a surface faces counts, from 0 to 1: at 1 the light falls only on what is
    /// turned toward it, and at 0 it glows on every side of what is near.
    pub facing: f32,
    /// How much of its strength it swings by, from 0 (steady) to 1.
    pub flicker: f32,
    /// How tall the flame the light burns in is, in metres; 0 for a light with no flame.
    pub flame_height: f32,
    /// How far from the flame a thing starts to cast a shadow, in metres, so that the light's own
    /// stand (a torch's cup, a campfire's stones and logs) throws none; 0 for a light whose
    /// shadows are not drawn.
    pub stand: f32,
}

/// A torch: the flame's colour of `docs/design/references/target-look.md`. Strong with a short
/// reach, so that it makes a warm patch on the stone beside it and leaves the rest dark.
const TORCH: Light = Light {
    position: Vec3::ZERO,
    colour: rgb(0xd3a260),
    strength: 4.0,
    reach: 4.5,
    facing: 1.0,
    flicker: 0.07,
    flame_height: 0.22,
    // The cup is right under the flame and would black out all the ground below; the wall beside
    // a torch is 0.65 m away.
    stand: 0.35,
};

/// A campfire: warmer than a torch, with a taller flame low on the ground, and the one that
/// flickers most. It burns low, so the ground round it is nearly edge-on to it and would get almost
/// nothing if facing were all that counted.
const CAMPFIRE: Light = Light {
    position: Vec3::ZERO,
    colour: rgb(0xe38d3a),
    strength: 1.7,
    reach: 9.0,
    facing: 0.6,
    flicker: 0.18,
    flame_height: 0.45,
    // Its own stones and logs.
    stand: 0.5,
};

/// The glow of a waystone: cool and faint, nearly steady, so the statue reads as a place to go to.
/// The light sits inside the statue, which glows on every side.
const WAYSTONE: Light = Light {
    position: Vec3::ZERO,
    colour: rgb(0x6f9ec9),
    strength: 1.0,
    reach: 5.0,
    facing: 0.0,
    flicker: 0.04,
    flame_height: 0.0,
    // The light sits inside the statue, which would block all of it, and it is a glow, not a flame.
    stand: 0.0,
};

/// How high above its prop's ground point each light sits, in metres: at the foot of the flame,
/// on the torch's cup and low among the campfire's logs, so that the flame burns through them, and
/// at the middle of the statue. The torch's is public: its mesh's cup tops out at it
/// (`objects.rs`).
pub const TORCH_AT: f32 = 1.7;
const CAMPFIRE_AT: f32 = 0.2;
const WAYSTONE_AT: f32 = 1.6;

/// Every light of the level, in the order of the props they belong to.
#[derive(Clone, Debug, PartialEq)]
pub struct Lights {
    lights: Vec<Light>,
}

impl Lights {
    /// The lights of the torches, the campfire and the waystones among `props`.
    pub fn build(props: &[Prop]) -> Lights {
        let lights = props
            .iter()
            .filter_map(|prop| {
                let (light, height) = match prop.kind {
                    PropKind::Torch => (TORCH, TORCH_AT),
                    PropKind::Campfire => (CAMPFIRE, CAMPFIRE_AT),
                    PropKind::Waystone => (WAYSTONE, WAYSTONE_AT),
                    _ => return None,
                };
                Some(Light {
                    position: prop.position + Vec3::Y * height,
                    ..light
                })
            })
            .collect();
        Lights { lights }
    }

    /// The same lights casting no shadows: what the checks of the shadows measure against.
    pub fn without_shadows(&self) -> Lights {
        let lights = self
            .lights
            .iter()
            .map(|&light| Light {
                stand: 0.0,
                ..light
            })
            .collect();
        Lights { lights }
    }

    /// Every light.
    pub fn all(&self) -> &[Light] {
        &self.lights
    }

    /// The `n` lights nearest `position`, nearest first (a tie keeps the order of [`Lights::all`]);
    /// fewer when the level has fewer. The distance is to the light's own position, whatever its
    /// reach.
    pub fn nearest(&self, position: Vec3, n: usize) -> Vec<Light> {
        let mut order: Vec<(f32, usize)> = self
            .lights
            .iter()
            .enumerate()
            .map(|(k, light)| (light.position.distance_squared(position), k))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        order
            .into_iter()
            .take(n)
            .map(|(_, k)| self.lights[k])
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{layout::Walkable, look_colour, look_rows, path, props, terrain};

    fn lights() -> (Vec<Prop>, Lights) {
        let path = path::built();
        let props = props::build(path, terrain::built(), &Walkable::new(path));
        let lights = Lights::build(&props);
        (props, lights)
    }

    #[test]
    fn the_three_kinds_of_light_hold_the_numbers_of_the_look_document() {
        let rows = look_rows("Light");
        assert_eq!(rows.len(), 3);
        for (name, light) in [
            ("torch", TORCH),
            ("campfire", CAMPFIRE),
            ("waystone", WAYSTONE),
        ] {
            let row = rows
                .iter()
                .find(|row| row[0] == name)
                .unwrap_or_else(|| panic!("a row for the {name}"));
            let number = |cell: usize| row[cell].parse::<f32>().expect("a number");
            assert_eq!(light.colour, look_colour(&row[1]), "{name}");
            assert_eq!(light.strength, number(2), "{name}");
            assert_eq!(light.reach, number(3), "{name}");
            assert_eq!(light.facing, number(4), "{name}");
            assert_eq!(light.flicker, number(5), "{name}");
            assert_eq!(light.flame_height, number(6), "{name}");
            assert_eq!(light.stand, number(7), "{name}");
        }
    }

    #[test]
    fn there_is_a_light_for_each_torch_the_campfire_and_each_waystone() {
        let (props, lights) = lights();
        let count = |kind| props.iter().filter(|p| p.kind == kind).count();
        assert_eq!(count(PropKind::Torch), 4);
        assert_eq!(lights.all().len(), 4 + 1 + 2);
        let warm = lights
            .all()
            .iter()
            .filter(|l| l.colour.x > l.colour.z)
            .count();
        let cool = lights.all().len() - warm;
        assert_eq!((warm, cool), (5, 2), "five flames and two glows");
        let flames = lights.all().iter().filter(|l| l.flame_height > 0.0).count();
        assert_eq!(flames, warm, "the warm lights are the ones with a flame");
    }

    #[test]
    fn a_light_sits_above_its_prop_and_has_a_positive_reach() {
        let (props, lights) = lights();
        let lit: Vec<&Prop> = props
            .iter()
            .filter(|p| {
                matches!(
                    p.kind,
                    PropKind::Torch | PropKind::Campfire | PropKind::Waystone
                )
            })
            .collect();
        for (light, prop) in lights.all().iter().zip(lit) {
            assert_eq!(
                (light.position.x, light.position.z),
                (prop.position.x, prop.position.z)
            );
            let above = light.position.y - prop.position.y;
            assert!(above > 0.0 && above < 2.0, "{:?}: {above}", prop.kind);
            assert!(light.strength > 0.0 && light.reach > 0.0);
            assert!((0.0..=1.0).contains(&light.flicker) && (0.0..=1.0).contains(&light.facing));
            assert!(light.colour.max_element() <= 1.0 && light.colour.min_element() >= 0.0);
        }
    }

    #[test]
    fn the_nearest_lights_come_nearest_first_and_never_more_than_there_are() {
        let (_, lights) = lights();
        let from = lights.all()[0].position + Vec3::new(0.5, 0.0, 0.0);
        let near = lights.nearest(from, 3);
        assert_eq!(near.len(), 3);
        assert_eq!(near[0], lights.all()[0]);
        let distances: Vec<f32> = near.iter().map(|l| l.position.distance(from)).collect();
        assert!(distances.windows(2).all(|d| d[0] <= d[1]), "{distances:?}");
        // The third is no nearer than any light that was left out.
        let rest = lights
            .all()
            .iter()
            .filter(|l| !near.contains(l))
            .map(|l| l.position.distance(from));
        assert!(rest.into_iter().all(|d| d >= distances[2]));
        assert_eq!(lights.nearest(from, 99).len(), 7);
        assert!(lights.nearest(from, 0).is_empty());
    }
}
