//! What every pass of the picture reads once per frame, as one uniform: the camera, the air at the
//! eye, the nearest point lights and the size of each ground texture. Pure: [`Environment`] works
//! the numbers out on the CPU, so a test can read them without a GPU.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::camera::{Camera, FOV_Y_DEGREES};
use super::shadows::{cube_of, rise_of};
use crate::art::terrain::{UV_METRES, tile_metres};
use crate::art::textures::TextureId;
use crate::world::World;
use crate::world::atmosphere::{Atmosphere, atmosphere_at_s};
use crate::world::lights::Lights;
use crate::world::path::Path;

/// How many point lights one frame uses: the nearest to the eye (the level has seven).
pub const MAX_LIGHTS: usize = 8;

/// How many layers of the texture array the ground mixes: the first six (`TextureId`: cliff rock,
/// ravine ground, red dirt, moss rock, forest floor, path dirt).
pub const GROUND_LAYERS: usize = 6;

/// How a light's flicker swings, in radians a second. The two rates share no factor, so the sum
/// of the two sines does not repeat; the fast one is a torch's flutter and the slow one its
/// breathing.
const FLICKER_FAST: f32 = 17.0;
const FLICKER_SLOW: f32 = 4.3;
/// How far each following light's sines are turned from the one before, in radians: the golden
/// angle, so that no two lights flicker together and no count of lights lines up again.
const FLICKER_PHASE: f32 = 2.399_963;

/// One point light as the shader reads it. `#[repr(C)]` and mirrored by `struct Light` in
/// `shaders/common.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct LightSlot {
    pub position: [f32; 3],
    /// The distance, in metres, beyond which it lights nothing.
    pub reach: f32,
    /// Its colour, in display values, times its strength at this moment, the flicker included.
    pub colour: [f32; 3],
    /// How much the way a surface faces counts, from 0 to 1 (`world::lights::Light::facing`).
    pub facing: f32,
    /// How far above `position` the light's shadow map is taken from (`ShadowView::eye`).
    pub rise: f32,
    /// The map's near plane (`world::lights::Light::stand`).
    pub stand: f32,
    /// The number of the light's cube, -1 for a light with no shadows.
    pub map: i32,
    /// What brings the slot to 48 bytes, the next multiple of 16.
    pub padding: f32,
}

impl LightSlot {
    /// A slot that lights nothing: black, with a reach that is not 0 so that the shader never
    /// divides by it.
    pub const OFF: LightSlot = LightSlot {
        position: [0.0; 3],
        reach: 1.0,
        colour: [0.0; 3],
        facing: 0.0,
        rise: 0.0,
        stand: 0.0,
        map: -1,
        padding: 0.0,
    };
}

/// What the shaders of the picture read once per frame. `#[repr(C)]` and mirrored by
/// `struct Globals` in `shaders/common.wgsl`; `the_globals_match_the_shader_struct` compares the
/// two field by field. A column of a matrix and a `vec3` followed by a scalar share 16 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Globals {
    /// World to clip space, column by column.
    pub view_proj: [[f32; 4]; 4],
    /// The three columns that turn a point of the picture, `(x, y, 1)` with x and y from -1 to 1
    /// and y up, into the direction of its ray: the camera's right scaled by the half-width of
    /// the view, its up scaled by the half-height, and the way it looks. The fourth value of a
    /// column is unused.
    pub sky_basis: [[f32; 4]; 3],
    pub eye: [f32; 3],
    /// Seconds of the play clock.
    pub time: f32,
    pub fog_colour: [f32; 3],
    pub fog_start: f32,
    pub sky_zenith: [f32; 3],
    pub fog_end: f32,
    pub ambient: [f32; 3],
    pub cloud_mix: f32,
    /// See `Atmosphere::sky_ease` and `Atmosphere::cloud_contrast`.
    pub sky_ease: f32,
    pub cloud_contrast: f32,
    /// How far the point whose shadows are looked up is moved from a surface toward the eye, from
    /// 0 (the world) to 1 (the eye itself): what is held may lie inside a wall.
    pub shadow_at_eye: f32,
    /// See `Atmosphere::clouds_through_fog`.
    pub clouds_through_fog: f32,
    /// How many times a ground texture repeats in one unit of the ground's uv, for each of the
    /// [`GROUND_LAYERS`] layers (the last two values are unused).
    pub ground_scales: [[f32; 4]; 2],
    pub lights: [LightSlot; MAX_LIGHTS],
}

/// The factor a light's strength is multiplied by `time` seconds in: 1 plus or minus up to `amount`
/// (the light's own `flicker`), by a smooth swing of two sines at unrelated rates, shifted by the
/// light's `index` so that no two lights flicker together. Never negative.
pub fn flicker(index: usize, amount: f32, time: f32) -> f32 {
    let shift = index as f32 * FLICKER_PHASE;
    let swing = 0.6 * (FLICKER_FAST * time + shift).sin()
        + 0.4 * (FLICKER_SLOW * time + 2.0 * shift + 1.3).sin();
    (1.0 + amount * swing).max(0.0)
}

/// The numbers of the level that the uniform needs, kept by the renderer: where the air changes
/// along the path, and the lights.
pub struct Environment {
    path: Path,
    lights: Lights,
    ground_scales: [[f32; 4]; 2],
}

impl Environment {
    pub fn new(world: &World) -> Environment {
        let mut ground_scales = [[1.0; 4]; 2];
        for (layer, texture) in TextureId::ALL.iter().take(GROUND_LAYERS).enumerate() {
            ground_scales[layer / 4][layer % 4] = UV_METRES / tile_metres(*texture);
        }
        Environment {
            path: world.path.clone(),
            lights: world.lights.clone(),
            ground_scales,
        }
    }

    /// The uniform of a frame seen from `camera` in a window of this `aspect` ratio, `time` seconds
    /// into the play clock: the air of the place the eye is in and the lights nearest to it.
    pub fn globals(&self, camera: &Camera, aspect: f32, time: f32) -> Globals {
        let eye = camera.eye;
        let air = self.air(eye);
        Globals {
            view_proj: camera.view_proj(aspect).to_cols_array_2d(),
            sky_basis: sky_basis(camera, aspect),
            eye: eye.to_array(),
            time,
            fog_colour: air.fog_colour.to_array(),
            fog_start: air.fog_start,
            sky_zenith: air.sky_zenith.to_array(),
            fog_end: air.fog_end,
            ambient: air.ambient.to_array(),
            cloud_mix: air.cloud_mix,
            sky_ease: air.sky_ease,
            cloud_contrast: air.cloud_contrast,
            shadow_at_eye: 0.0,
            clouds_through_fog: air.clouds_through_fog,
            ground_scales: self.ground_scales,
            lights: self.light_slots(eye, time),
        }
    }

    /// The air of the place the eye is in.
    pub fn air(&self, eye: Vec3) -> Atmosphere {
        atmosphere_at_s(self.path.project(eye.x, eye.z).s)
    }

    /// The lights nearest `eye`, nearest first, each at its strength `time` seconds in; the slots
    /// the level has no light for are off.
    fn light_slots(&self, eye: Vec3, time: f32) -> [LightSlot; MAX_LIGHTS] {
        let mut slots = [LightSlot::OFF; MAX_LIGHTS];
        for (slot, light) in slots.iter_mut().zip(self.lights.nearest(eye, MAX_LIGHTS)) {
            // A light's number in the level's list seeds its phase, so it flickers the same way
            // whichever lights are near.
            let all = self.lights.all();
            let index = all
                .iter()
                .position(|other| *other == light)
                .expect("a nearest light is one of the level's");
            *slot = LightSlot {
                position: light.position.to_array(),
                reach: light.reach,
                colour: (light.colour * (light.strength * flicker(index, light.flicker, time)))
                    .to_array(),
                facing: light.facing,
                rise: rise_of(&light),
                stand: light.stand,
                map: cube_of(all, index).map_or(-1, |cube| cube as i32),
                padding: 0.0,
            };
        }
        slots
    }
}

/// The columns of [`Globals::sky_basis`] for `camera` in a window of this `aspect` ratio. A matrix
/// would be the inverse of the projection; WGSL has no inverse, and the basis is simple.
fn sky_basis(camera: &Camera, aspect: f32) -> [[f32; 4]; 3] {
    let forward = camera.direction();
    // The camera's right is horizontal: east when it looks north.
    let right = Vec3::new(camera.yaw.cos(), 0.0, camera.yaw.sin());
    let up = right.cross(forward);
    let half_height = (FOV_Y_DEGREES / 2.0).to_radians().tan();
    [right * (half_height * aspect), up * half_height, forward].map(|v| [v.x, v.y, v.z, 0.0])
}

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use super::super::layout::wgsl_struct_layout;
    use super::*;
    use crate::world::atmosphere::{FOREST, RAVINE};
    use crate::world::meshes::fixture::first;
    use crate::world::views;

    /// The WGSL every shader of the picture starts with: the uniform below, the texture array and
    /// its sampler (group 0), the fog and the point lights.
    const COMMON_WGSL: &str = include_str!("shaders/common.wgsl");

    fn environment() -> (&'static World, Environment) {
        let world = &first().world;
        (world, Environment::new(world))
    }

    fn ravine_start(world: &World) -> Camera {
        Camera::from(views::named(world, "ravine-start").expect("the view exists"))
    }

    #[test]
    fn the_globals_match_the_shader_struct_field_by_field() {
        let layout = wgsl_struct_layout(COMMON_WGSL, "Globals");
        assert_eq!(size_of::<Globals>(), layout.size);
        assert_eq!(size_of::<Globals>(), 608);
        let rust = [
            ("view_proj", offset_of!(Globals, view_proj)),
            ("sky_basis", offset_of!(Globals, sky_basis)),
            ("eye", offset_of!(Globals, eye)),
            ("time", offset_of!(Globals, time)),
            ("fog_colour", offset_of!(Globals, fog_colour)),
            ("fog_start", offset_of!(Globals, fog_start)),
            ("sky_zenith", offset_of!(Globals, sky_zenith)),
            ("fog_end", offset_of!(Globals, fog_end)),
            ("ambient", offset_of!(Globals, ambient)),
            ("cloud_mix", offset_of!(Globals, cloud_mix)),
            ("sky_ease", offset_of!(Globals, sky_ease)),
            ("cloud_contrast", offset_of!(Globals, cloud_contrast)),
            ("shadow_at_eye", offset_of!(Globals, shadow_at_eye)),
            (
                "clouds_through_fog",
                offset_of!(Globals, clouds_through_fog),
            ),
            ("ground_scales", offset_of!(Globals, ground_scales)),
            ("lights", offset_of!(Globals, lights)),
        ];
        let wgsl: Vec<(&str, usize)> = layout
            .fields
            .iter()
            .map(|(name, offset)| (name.as_str(), *offset))
            .collect();
        assert_eq!(wgsl, rust);
    }

    #[test]
    fn a_light_slot_matches_the_shader_struct_field_by_field() {
        let layout = wgsl_struct_layout(COMMON_WGSL, "Light");
        assert_eq!(size_of::<LightSlot>(), layout.size);
        assert_eq!(size_of::<LightSlot>(), 48);
        let rust = [
            ("position", offset_of!(LightSlot, position)),
            ("reach", offset_of!(LightSlot, reach)),
            ("colour", offset_of!(LightSlot, colour)),
            ("facing", offset_of!(LightSlot, facing)),
            ("rise", offset_of!(LightSlot, rise)),
            ("stand", offset_of!(LightSlot, stand)),
            ("map", offset_of!(LightSlot, map)),
        ];
        let wgsl: Vec<(&str, usize)> = layout
            .fields
            .iter()
            .map(|(name, offset)| (name.as_str(), *offset))
            .collect();
        assert_eq!(wgsl, rust);
    }

    #[test]
    fn the_shader_has_as_many_light_slots_as_the_uniform() {
        assert!(COMMON_WGSL.contains(&format!("lights: array<Light, {MAX_LIGHTS}>")));
        assert!(COMMON_WGSL.contains(&format!("const LIGHT_SLOTS: u32 = {MAX_LIGHTS}u;")));
    }

    #[test]
    fn a_lights_flicker_stays_within_its_swing_and_is_never_negative() {
        for index in 0..8 {
            for amount in [0.04, 0.22, 0.30, 1.0] {
                for step in 0..2000 {
                    let time = step as f32 * 0.037;
                    let factor = flicker(index, amount, time);
                    assert!(factor >= 0.0, "{index} {amount} {time}: {factor}");
                    assert!(
                        (factor - 1.0).abs() <= amount + 1e-6,
                        "{index} {amount} {time}: {factor}"
                    );
                }
            }
        }
        // More than a whole swing is still not negative.
        assert!(flicker(3, 2.5, 1.7) >= 0.0);
        assert!((0..2000).any(|step| flicker(0, 2.5, step as f32 * 0.037) == 0.0));
    }

    #[test]
    fn a_lights_flicker_uses_its_swing_and_a_steady_light_does_not_move() {
        let factors: Vec<f32> = (0..4000)
            .map(|step| flicker(2, 0.30, step as f32 * 0.01))
            .collect();
        let low = factors.iter().copied().fold(f32::MAX, f32::min);
        let high = factors.iter().copied().fold(f32::MIN, f32::max);
        assert!(low < 0.75 && high > 1.25, "{low} {high}");
        for step in 0..100 {
            assert_eq!(flicker(5, 0.0, step as f32 * 0.7), 1.0);
        }
    }

    #[test]
    fn the_flicker_changes_with_time_and_differs_between_lights() {
        assert_ne!(flicker(0, 0.3, 0.0), flicker(0, 0.3, 0.5));
        for time in [0.0, 0.31, 1.7, 9.2] {
            let factors: Vec<f32> = (0..7).map(|index| flicker(index, 0.3, time)).collect();
            for (a, first) in factors.iter().enumerate() {
                for second in &factors[a + 1..] {
                    assert!(
                        (first - second).abs() > 1e-4,
                        "two lights flicker together at {time}: {factors:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_flicker_is_the_same_whichever_frame_asks() {
        assert_eq!(flicker(4, 0.22, 12.5), flicker(4, 0.22, 12.5));
    }

    #[test]
    fn the_ground_is_scaled_per_layer_by_the_table_of_the_art_code_and_the_rest_by_one() {
        let (_, environment) = environment();
        let scales = environment.ground_scales;
        for (layer, id) in TextureId::ALL.iter().take(GROUND_LAYERS).enumerate() {
            assert_eq!(
                scales[layer / 4][layer % 4],
                UV_METRES / tile_metres(*id),
                "{}",
                id.name()
            );
        }
        assert_eq!((scales[1][2], scales[1][3]), (1.0, 1.0));
        // A layer with a bigger tile repeats less often: the cliff rock's 12 m against the path
        // dirt's 4 m.
        assert!(scales[0][0] < scales[1][1]);
    }

    #[test]
    fn the_air_is_the_places_the_eye_is_in() {
        let (world, environment) = environment();
        let mut camera = ravine_start(world);
        let globals = environment.globals(&camera, 16.0 / 9.0, 0.0);
        assert_eq!(globals.fog_colour, RAVINE.fog_colour.to_array());
        assert_eq!(globals.sky_zenith, RAVINE.sky_zenith.to_array());
        assert_eq!(globals.ambient, RAVINE.ambient.to_array());
        assert_eq!(
            (globals.fog_start, globals.fog_end, globals.cloud_mix),
            (RAVINE.fog_start, RAVINE.fog_end, RAVINE.cloud_mix)
        );
        assert_eq!(
            (globals.sky_ease, globals.cloud_contrast),
            (RAVINE.sky_ease, RAVINE.cloud_contrast)
        );

        camera.eye = views::named(world, "forest-clearing")
            .expect("the view exists")
            .eye;
        let globals = environment.globals(&camera, 16.0 / 9.0, 0.0);
        assert_eq!(globals.fog_colour, FOREST.fog_colour.to_array());
        assert_eq!(globals.sky_zenith, FOREST.sky_zenith.to_array());
        assert_eq!(globals.cloud_mix, 1.0);
        assert_eq!(globals.fog_end, FOREST.fog_end);
        assert_eq!(
            (globals.sky_ease, globals.cloud_contrast),
            (FOREST.sky_ease, FOREST.cloud_contrast)
        );
    }

    #[test]
    fn the_uniform_carries_the_cameras_matrix_eye_and_time() {
        let (world, environment) = environment();
        let camera = ravine_start(world);
        let globals = environment.globals(&camera, 16.0 / 9.0, 3.5);
        assert_eq!(
            globals.view_proj,
            camera.view_proj(16.0 / 9.0).to_cols_array_2d()
        );
        assert_eq!(globals.eye, camera.eye.to_array());
        assert_eq!(globals.time, 3.5);
    }

    #[test]
    fn the_nearest_lights_fill_the_slots_nearest_first_and_the_rest_are_off() {
        let (world, environment) = environment();
        let lights = world.lights.all();
        assert_eq!(lights.len(), 7);
        let torch = lights[0];
        let mut camera = ravine_start(world);
        camera.eye = torch.position + Vec3::new(0.0, -1.0, 1.0);
        let globals = environment.globals(&camera, 16.0 / 9.0, 0.0);
        let first = globals.lights[0];
        assert_eq!(first.position, torch.position.to_array());
        assert_eq!(first.reach, torch.reach);
        assert_eq!(first.facing, torch.facing);
        let distances: Vec<f32> = globals.lights[..7]
            .iter()
            .map(|slot| (Vec3::from_array(slot.position) - camera.eye).length())
            .collect();
        assert!(distances.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(globals.lights[7], LightSlot::OFF);
        assert_eq!(globals.lights[7].colour, [0.0; 3]);
        assert!(globals.lights[7].reach > 0.0);
    }

    #[test]
    fn a_slots_colour_is_the_lights_times_its_strength_and_the_flicker_of_its_number() {
        let (world, environment) = environment();
        let lights = world.lights.all();
        // The campfire, the last torch and a waystone, from the middle of the level, whichever
        // order they come in the slots.
        let camera = ravine_start(world);
        for time in [0.0, 2.2] {
            let globals = environment.globals(&camera, 16.0 / 9.0, time);
            for slot in &globals.lights[..7] {
                let index = lights
                    .iter()
                    .position(|light| light.position.to_array() == slot.position)
                    .expect("a slot holds a light of the level");
                let light = lights[index];
                let now = light.strength * flicker(index, light.flicker, time);
                assert_eq!(
                    slot.colour,
                    (light.colour * now).to_array(),
                    "light {index} at {time}"
                );
            }
        }
    }

    #[test]
    fn the_sky_basis_turns_a_point_of_the_picture_into_the_direction_of_its_ray() {
        // For points of the world in front of cameras of every direction, the point's place in
        // the picture (from the projection) and the basis give back the direction of the point.
        let aspect = 21.0 / 9.0;
        for (yaw, pitch) in [
            (0.0, 0.0),
            (1.0, 0.3),
            (-2.5, -0.4),
            (4.0, 0.9),
            (2.2, -1.1),
        ] {
            let camera = Camera {
                eye: Vec3::new(10.0, 3.0, -4.0),
                yaw,
                pitch,
            };
            let basis = sky_basis(&camera, aspect);
            let [right, up, forward] = basis.map(|c| Vec3::new(c[0], c[1], c[2]));
            let view_proj = camera.view_proj(aspect);
            for offset in [
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(1.0, 0.5, 0.0),
                Vec3::new(-0.7, -0.3, 0.2),
                Vec3::new(0.3, 0.8, -0.1),
            ] {
                // A point 50 m along the camera's direction, moved a little off it.
                let point = camera.eye + camera.direction() * 50.0 + offset * 20.0;
                let clip = view_proj * point.extend(1.0);
                assert!(clip.w > 0.0);
                let (x, y) = (clip.x / clip.w, clip.y / clip.w);
                assert!(x.abs() < 1.0 && y.abs() < 1.0, "{x} {y}");
                let ray = (right * x + up * y + forward).normalize();
                let wanted = (point - camera.eye).normalize();
                assert!(
                    (ray - wanted).length() < 1e-4,
                    "yaw {yaw} pitch {pitch}: {ray} against {wanted}"
                );
            }
            assert!((forward.length() - 1.0).abs() < 1e-5);
            assert!(right.dot(forward).abs() < 1e-5 && up.dot(forward).abs() < 1e-5);
            assert!((basis[0][3], basis[1][3], basis[2][3]) == (0.0, 0.0, 0.0));
        }
    }
}
