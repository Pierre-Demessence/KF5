//! The air of each place: fog, sky, ambient light and motes, as a function of the distance along the
//! path. The ravine and the forest each have a set of numbers, and the sets are blended with a
//! smoothstep over the 30 m of the pass.
//!
//! The numbers are those of `docs/design/look.md` (a test keeps the two equal), tuned against the
//! pictures of `docs/design/references/target-look.md`. Colours are display values from 0 to 1
//! (D3: no sRGB step).
//!
//! **Fog distance is the distance to the eye**: the straight line from the eye to the surface, not
//! the depth along the view axis, which is shorter toward the sides of the picture. The level's
//! margin from the terrain's edge (AC6) assumes it, so a renderer that fogs by view depth shows
//! the edge at the sides of the picture; it must fog by the distance to the eye.

use glam::Vec3;

use super::path::LEN;
use super::rgb;
use crate::art::paint::smoothstep;

/// The numbers that make a place's air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Atmosphere {
    /// The colour distance fades to, and the colour of the sky at the horizon: one field, so that
    /// the sky and the fog can never differ.
    pub fog_colour: Vec3,
    /// The distance from the eye, in metres, where the fog starts to show.
    pub fog_start: f32,
    /// The distance from the eye where the fog is complete: everything there and beyond is the
    /// sky's colour in its own direction, which at and below the horizon is `fog_colour`, with as
    /// much of the clouds as `clouds_through_fog` says.
    pub fog_end: f32,
    /// The colour of the sky overhead; it eases to the horizon colour toward the horizon.
    pub sky_zenith: Vec3,
    /// Which clouds the sky shows: 0 the storm clouds of the ravine, 1 the pale clouds of the
    /// forest.
    pub cloud_mix: f32,
    /// The height of a ray (the y of a ray of length 1), from 0 at the horizon to 1 straight up,
    /// at which the sky has reached its zenith colour. A low number makes a sky that is pale
    /// almost down to the horizon (the forest's), a high one a sky that stays the fog's colour
    /// up the cliffs of the ravine.
    pub sky_ease: f32,
    /// How much of the clouds' texture shows on the sky: 1 as painted, less washes it out.
    pub cloud_contrast: f32,
    /// How much of the clouds shows in place of what the fog has swallowed: 1 all of it, so a far
    /// tree is gone into the sky (the ravine's), 0 none, so it stays a flat pale shape over the
    /// clouds (the forest's giants in the mist).
    pub clouds_through_fog: f32,
    /// The light the sky gives the ground before the point lights, as a multiplier of the colour
    /// of the texture and the vertex tint: 1 leaves them as painted, more brightens them.
    pub ambient: Vec3,
    /// How many motes drift in the air, from 0 (none) to 1 (the forest's full number).
    pub mote_density: f32,
}

impl Atmosphere {
    /// The colour of the sky at the horizon: always the fog's colour.
    pub fn horizon_colour(&self) -> Vec3 {
        self.fog_colour
    }

    /// The numbers `t` of the way from `self` to `other` (0 gives `self`, 1 gives `other`).
    pub fn lerp(&self, other: &Atmosphere, t: f32) -> Atmosphere {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Atmosphere {
            fog_colour: self.fog_colour.lerp(other.fog_colour, t),
            fog_start: mix(self.fog_start, other.fog_start),
            fog_end: mix(self.fog_end, other.fog_end),
            sky_zenith: self.sky_zenith.lerp(other.sky_zenith, t),
            cloud_mix: mix(self.cloud_mix, other.cloud_mix),
            sky_ease: mix(self.sky_ease, other.sky_ease),
            cloud_contrast: mix(self.cloud_contrast, other.cloud_contrast),
            clouds_through_fog: mix(self.clouds_through_fog, other.clouds_through_fog),
            ambient: self.ambient.lerp(other.ambient, t),
            mote_density: mix(self.mote_density, other.mote_density),
        }
    }
}

/// The ravine: near-black fog and sky at the horizon, dark storm clouds above, dim light, no motes.
pub const RAVINE: Atmosphere = Atmosphere {
    fog_colour: rgb(0x101511),
    fog_start: 4.0,
    fog_end: 60.0,
    sky_zenith: rgb(0x444442),
    cloud_mix: 0.0,
    sky_ease: 0.6,
    cloud_contrast: 0.8,
    clouds_through_fog: 1.0,
    ambient: Vec3::new(0.80, 0.83, 0.80),
    mote_density: 0.0,
};

/// The forest: pale grey-green fog that is also the sky at the horizon, a pale blue-grey sky, a
/// brighter ground and drifting motes.
pub const FOREST: Atmosphere = Atmosphere {
    fog_colour: rgb(0x4f5658),
    fog_start: 4.0,
    fog_end: 75.0,
    sky_zenith: rgb(0x647484),
    cloud_mix: 1.0,
    sky_ease: 0.35,
    cloud_contrast: 0.35,
    clouds_through_fog: 0.0,
    ambient: Vec3::new(1.30, 1.34, 1.30),
    mote_density: 1.0,
};

/// The pass: the air is the ravine's up to this distance along the path and the forest's from
/// [`BLEND_TO_S`] on, and blends between over the 30 m.
pub const BLEND_FROM_S: f32 = 95.0;
pub const BLEND_TO_S: f32 = 125.0;

/// How much of the forest, from 0 to 1, the place at distance `s` along the path is: 0 in the
/// ravine, 1 in the forest, a smoothstep across the pass. The terrain's texture mix and the
/// atmosphere both follow it.
pub fn forest_weight(s: f32) -> f32 {
    smoothstep(BLEND_FROM_S, BLEND_TO_S, s.clamp(0.0, LEN))
}

/// The air at distance `s` along the path.
pub fn atmosphere_at_s(s: f32) -> Atmosphere {
    RAVINE.lerp(&FOREST, forest_weight(s))
}

/// How much of the fog's colour a surface at `distance` metres from the eye shows, from 0 to 1:
/// nothing up to the fog's start, all of it from its end on, and a smoothstep between, so no
/// colour steps.
pub fn fog_blend(distance: f32, atmosphere: &Atmosphere) -> f32 {
    smoothstep(atmosphere.fog_start, atmosphere.fog_end, distance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{look_colour, look_rows};

    fn same(a: Vec3, b: Vec3) -> bool {
        (a - b).abs().max_element() < 1e-6
    }

    #[test]
    fn the_two_places_hold_the_numbers_of_the_look_document() {
        let rows = look_rows("Air");
        assert_eq!(rows.len(), 2);
        for (place, atmosphere) in [("ravine", RAVINE), ("forest", FOREST)] {
            let row = rows
                .iter()
                .find(|row| row[0] == place)
                .unwrap_or_else(|| panic!("a row for the {place}"));
            let number = |cell: usize| row[cell].parse::<f32>().expect("a number");
            assert!(same(atmosphere.fog_colour, look_colour(&row[1])), "{place}");
            assert_eq!(atmosphere.fog_start, number(2), "{place}");
            assert_eq!(atmosphere.fog_end, number(3), "{place}");
            assert!(same(atmosphere.sky_zenith, look_colour(&row[4])), "{place}");
            assert_eq!(atmosphere.sky_ease, number(5), "{place}");
            assert_eq!(atmosphere.cloud_contrast, number(6), "{place}");
            let ambient: Vec<f32> = row[7]
                .split_whitespace()
                .map(|n| n.parse().expect("a number"))
                .collect();
            let ambient = Vec3::new(ambient[0], ambient[1], ambient[2]);
            assert!(same(atmosphere.ambient, ambient), "{place}");
            assert_eq!(atmosphere.mote_density, number(8), "{place}");
            assert_eq!(atmosphere.clouds_through_fog, number(9), "{place}");
        }
        assert_eq!((RAVINE.cloud_mix, FOREST.cloud_mix), (0.0, 1.0));
        assert!(same(rgb(0xff8000), Vec3::new(1.0, 128.0 / 255.0, 0.0)));
    }

    #[test]
    fn the_air_is_the_ravines_before_the_pass_and_the_forests_after_it() {
        for s in [0.0, 40.0, 94.9, 95.0] {
            assert_eq!(atmosphere_at_s(s), RAVINE, "{s}");
        }
        for s in [125.0, 125.1, 200.0, 330.0] {
            assert_eq!(atmosphere_at_s(s), FOREST, "{s}");
        }
        let middle = atmosphere_at_s(110.0);
        assert!(middle.fog_end > RAVINE.fog_end && middle.fog_end < FOREST.fog_end);
        assert!(middle.cloud_mix > 0.0 && middle.cloud_mix < 1.0);
        assert_eq!(
            forest_weight(110.0),
            0.5,
            "the middle of the pass is half way"
        );
    }

    #[test]
    fn the_horizon_is_the_fog_colour_at_every_distance_along_the_path() {
        for k in 0..=660 {
            let a = atmosphere_at_s(k as f32 * 0.5);
            assert_eq!(a.horizon_colour(), a.fog_colour);
        }
    }

    #[test]
    fn the_zone_blend_is_continuous_over_its_30_metres() {
        // A step of a centimetre moves every number by far less than a visible amount: the fog's
        // end, the largest change (30 m over the 30 m of the pass, at most 1.5 times as fast in the
        // middle of a smoothstep), by under 2 cm.
        let mut previous = atmosphere_at_s(0.0);
        for k in 1..=33_000 {
            let now = atmosphere_at_s(k as f32 * 0.01);
            assert!((now.fog_end - previous.fog_end).abs() < 0.02);
            assert!((now.fog_start - previous.fog_start).abs() < 0.01);
            assert!((now.fog_colour - previous.fog_colour).abs().max_element() < 0.002);
            assert!((now.sky_zenith - previous.sky_zenith).abs().max_element() < 0.002);
            assert!((now.cloud_mix - previous.cloud_mix).abs() < 0.01);
            assert!((now.sky_ease - previous.sky_ease).abs() < 0.01);
            assert!((now.cloud_contrast - previous.cloud_contrast).abs() < 0.01);
            assert!((now.clouds_through_fog - previous.clouds_through_fog).abs() < 0.01);
            assert!((now.mote_density - previous.mote_density).abs() < 0.01);
            previous = now;
        }
        // And it is monotone: the forest only grows along the pass.
        let weights: Vec<f32> = (950..=1250)
            .map(|k| forest_weight(k as f32 * 0.1))
            .collect();
        assert!(weights.windows(2).all(|pair| pair[0] <= pair[1]));
    }

    #[test]
    fn the_fog_blend_is_0_before_the_start_and_exactly_1_at_the_end_and_beyond() {
        // At several places along the path, the pass included.
        for s in [0.0, 60.0, 96.0, 105.0, 110.0, 118.0, 124.0, 200.0, 330.0] {
            let a = atmosphere_at_s(s);
            assert_eq!(fog_blend(0.0, &a), 0.0, "{s}");
            assert_eq!(fog_blend(a.fog_start, &a), 0.0, "{s}");
            assert_eq!(fog_blend(a.fog_start - 1.0, &a), 0.0, "{s}");
            assert_eq!(fog_blend(a.fog_end, &a), 1.0, "exactly 1 at the end at {s}");
            assert_eq!(fog_blend(a.fog_end + 0.001, &a), 1.0, "{s}");
            assert_eq!(fog_blend(300.0, &a), 1.0, "{s}");
            assert_eq!(fog_blend(f32::MAX, &a), 1.0, "{s}");
            let middle = fog_blend((a.fog_start + a.fog_end) / 2.0, &a);
            assert!((middle - 0.5).abs() < 1e-5, "{s}: {middle}");
        }
    }

    #[test]
    fn the_fog_blend_rises_smoothly_with_no_steps() {
        for atmosphere in [RAVINE, FOREST, atmosphere_at_s(110.0)] {
            let mut previous = 0.0;
            for k in 0..=6000 {
                let blend = fog_blend(k as f32 * 0.05, &atmosphere);
                assert!(blend >= previous, "the blend never falls");
                assert!(
                    blend - previous < 0.01,
                    "a step of {} at {} m",
                    blend - previous,
                    k as f32 * 0.05
                );
                previous = blend;
            }
        }
    }
}
