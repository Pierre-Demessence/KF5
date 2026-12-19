//! What a walker can do on the ground: the step rule that the game and the level share, and the
//! walk grid that checks the level can be walked.
//!
//! **The rule.** A walker (the player, a circle of [`PLAYER_RADIUS`]) goes from one point of the
//! ground to another when the ground between them rises or falls by at most [`STEP_HEIGHT`] and by
//! no more than [`MAX_SLOPE_DEGREES`] allows over the distance covered ([`can_step`]), and the
//! ground it lands on is itself under that slope ([`move_allowed`]). The game applies the same rule
//! with the treads over the terrain ([`move_allowed_on`]) to each move of a fixed step, 8 cm at the run speed; the two limits bind in different places: the slope
//! on short moves, the step height on long ones.
//!
//! **The grid.** [`WalkGrid`] cuts the level into cells of 0.5 m, twice the terrain's resolution.
//! A cell is walkable when the ground at its centre is under the slope limit and a walker standing
//! there overlaps no collider. A walker goes from a cell to the 8 around it when both are walkable
//! and the rule allows the step between their centres; a diagonal move also needs the two cells it
//! cuts across (no squeezing through the corner of a wall). The grid's moves are 0.5 m long, so
//! its step test is stricter than the game's, where a step is 8 cm: the grid does not climb a slope
//! over 42 degrees (over 32 degrees on a diagonal move) and the player climbs up to 45. That
//! changes no route of the level: its routes keep to floors that are under 10 degrees from a metre
//! inside the edge of the walkable ground, and every wall holds a band over 55 degrees at least
//! half a metre wide, which stops the player as it stops the grid (tests of the terrain and of the
//! whole level pin both).
//!
//! The grid exists for the tests of the level and not for the game: monsters walk straight at the
//! player and have no path-finding.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::Vec2;

use super::colliders::{Colliders, GateState};
use super::stairs::Stairs;
use super::terrain::{CELLS_X, CELLS_Z, Terrain};

/// The radius of the player, in metres: a circle on the ground.
pub const PLAYER_RADIUS: f32 = 0.35;
/// The most the ground may rise or fall in one step of a walker, in metres.
pub const STEP_HEIGHT: f32 = 0.45;
/// The steepest ground a walker climbs, in degrees from level.
pub const MAX_SLOPE_DEGREES: f32 = 45.0;

/// The rise per metre of the steepest ground a walker climbs: the tangent of [`MAX_SLOPE_DEGREES`],
/// written as a constant because `tan` is not exactly rounded and the tangent of 45 degrees is 1.
const STEEPEST_RISE: f32 = 1.0;

/// Whether a walker goes from ground to ground that is `rise` metres higher (or lower, when
/// negative) over a move of `run` metres across the plan: the rise stays within [`STEP_HEIGHT`] and
/// within the slope limit.
pub fn can_step(rise: f32, run: f32) -> bool {
    let rise = rise.abs();
    rise <= STEP_HEIGHT && rise <= run * STEEPEST_RISE
}

/// Whether a walker at `from` goes to `to` over the ground of `terrain` (the colliders are another
/// matter: [`Colliders::push_out`]). For moves of up to a cell, as the game's fixed steps are, and
/// on two conditions: the two ends pass [`can_step`], and the ground at `to` is itself under the
/// slope limit. The second is what makes a wall a wall: a move along its contour, or at a shallow
/// angle to it, rises by little, so the first alone lets a walker zigzag up a cliff in small
/// steps. The walk grid asks the same of the centre of a cell. A refused move leaves the walker
/// where it is: sliding along a wall is the caller's to do, by trying the parts of the move apart.
pub fn move_allowed(terrain: &Terrain, from: Vec2, to: Vec2) -> bool {
    let rise = terrain.height(to.x, to.y) - terrain.height(from.x, from.y);
    can_step(rise, (to - from).length()) && terrain.gradient(to.x, to.y).length() < STEEPEST_RISE
}

/// [`move_allowed`] on ground with treads over it (`stairs`): the terrain keeps its slope rule, and
/// the walker's whole rise, tread included, keeps within [`STEP_HEIGHT`]. A tread's riser is
/// steeper than the slope limit, by design: the rule is on the terrain under it, so a walker
/// climbs stairs a step of at most [`STEP_HEIGHT`] at a time and a tread that is higher than that
/// is a wall.
pub fn move_allowed_on(terrain: &Terrain, stairs: &Stairs, from: Vec2, to: Vec2) -> bool {
    let rise = terrain.height(to.x, to.y) - terrain.height(from.x, from.y);
    let climb = stairs.height(terrain, to) - stairs.height(terrain, from);
    can_step(rise, (to - from).length())
        && climb.abs() <= STEP_HEIGHT
        && terrain.gradient(to.x, to.y).length() < STEEPEST_RISE
}

/// The side of a cell of the walk grid, in metres.
pub const CELL: f32 = 0.5;
/// The cells along x and along z.
pub const COLUMNS: usize = CELLS_X * 2;
pub const ROWS: usize = CELLS_Z * 2;

/// The costs of a straight and a diagonal move, in millimetres.
const STRAIGHT: u32 = 500;
const DIAGONAL: u32 = 707;

/// The 8 moves of a walker on the grid: columns, rows and cost.
const MOVES: [(isize, isize, u32); 8] = [
    (1, 0, STRAIGHT),
    (-1, 0, STRAIGHT),
    (0, 1, STRAIGHT),
    (0, -1, STRAIGHT),
    (1, 1, DIAGONAL),
    (1, -1, DIAGONAL),
    (-1, 1, DIAGONAL),
    (-1, -1, DIAGONAL),
];

/// The cell that holds the point, or `None` outside the level.
fn cell_of(p: Vec2) -> Option<(usize, usize)> {
    if p.x < 0.0 || p.y < 0.0 {
        return None;
    }
    let (ix, iz) = ((p.x / CELL) as usize, (p.y / CELL) as usize);
    (ix < COLUMNS && iz < ROWS).then_some((ix, iz))
}

/// The middle of cell `(ix, iz)`.
fn centre_of(ix: usize, iz: usize) -> Vec2 {
    Vec2::new((ix as f32 + 0.5) * CELL, (iz as f32 + 0.5) * CELL)
}

/// The cells, as `(ix, iz)`, that hold the box from `low` to `high` (held inside the level), and
/// so every cell whose centre is in the box.
fn cells_in(low: Vec2, high: Vec2) -> impl Iterator<Item = (usize, usize)> {
    let column = |x: f32| ((x / CELL).floor().max(0.0) as usize).min(COLUMNS - 1);
    let row = |z: f32| ((z / CELL).floor().max(0.0) as usize).min(ROWS - 1);
    let (x0, x1, z0, z1) = (column(low.x), column(high.x), row(low.y), row(high.y));
    (z0..=z1).flat_map(move |iz| (x0..=x1).map(move |ix| (ix, iz)))
}

/// The walkable cells of the level with the ground's height at each centre.
#[derive(Clone)]
pub struct WalkGrid {
    walkable: Vec<bool>,
    heights: Vec<f32>,
}

impl WalkGrid {
    /// Marks the cells a walker of [`PLAYER_RADIUS`] can stand on. The gate's slab blocks the
    /// doorway only when `gate` is [`GateState::Shut`].
    pub fn new(terrain: &Terrain, colliders: &Colliders, gate: GateState) -> WalkGrid {
        let mut walkable = vec![false; COLUMNS * ROWS];
        let mut heights = vec![0.0; COLUMNS * ROWS];
        for iz in 0..ROWS {
            for ix in 0..COLUMNS {
                let c = centre_of(ix, iz);
                let i = iz * COLUMNS + ix;
                heights[i] = terrain.height(c.x, c.y);
                walkable[i] = terrain.gradient(c.x, c.y).length() < STEEPEST_RISE;
            }
        }
        // Each collider blocks the cells near it: going through the colliders once is much
        // cheaper than asking every cell about all of them.
        let reach = Vec2::splat(PLAYER_RADIUS);
        for circle in colliders.circles() {
            let around = Vec2::splat(circle.radius) + reach;
            for (ix, iz) in cells_in(circle.centre - around, circle.centre + around) {
                if circle.overlaps(centre_of(ix, iz), PLAYER_RADIUS) {
                    walkable[iz * COLUMNS + ix] = false;
                }
            }
        }
        let slab = (gate == GateState::Shut).then(|| colliders.slab());
        for shape in colliders.boxes().iter().chain(slab) {
            let (low, high) = shape.bounds();
            for (ix, iz) in cells_in(low - reach, high + reach) {
                if shape.overlaps(centre_of(ix, iz), PLAYER_RADIUS) {
                    walkable[iz * COLUMNS + ix] = false;
                }
            }
        }
        WalkGrid { walkable, heights }
    }

    /// Whether a walker can stand at `p`: its cell is walkable.
    pub fn is_walkable(&self, p: Vec2) -> bool {
        cell_of(p).is_some_and(|(ix, iz)| self.walkable[iz * COLUMNS + ix])
    }

    /// How many cells are walkable.
    pub fn walkable_cells(&self) -> usize {
        self.walkable.iter().filter(|&&w| w).count()
    }

    /// The shortest routes from `start` to every cell it reaches (Dijkstra over the 8 moves, a
    /// straight move 0.5 m and a diagonal one 0.5 times the square root of 2). Empty when the
    /// start's cell is not walkable.
    pub fn reachable_from(&self, start: Vec2) -> Reach {
        let mut distance = vec![u32::MAX; COLUMNS * ROWS];
        let Some((sx, sz)) = cell_of(start) else {
            return Reach { distance };
        };
        let first = sz * COLUMNS + sx;
        if !self.walkable[first] {
            return Reach { distance };
        }
        distance[first] = 0;
        let mut queue = BinaryHeap::new();
        queue.push(Reverse((0u32, first as u32)));
        while let Some(Reverse((here, i))) = queue.pop() {
            let i = i as usize;
            if here > distance[i] {
                continue;
            }
            let (ix, iz) = ((i % COLUMNS) as isize, (i / COLUMNS) as isize);
            for (dx, dz, cost) in MOVES {
                let (nx, nz) = (ix + dx, iz + dz);
                if nx < 0 || nz < 0 || nx >= COLUMNS as isize || nz >= ROWS as isize {
                    continue;
                }
                let j = nz as usize * COLUMNS + nx as usize;
                if !self.walkable[j] {
                    continue;
                }
                if dx != 0 && dz != 0 {
                    // A diagonal needs the two cells it cuts across.
                    let across_x = iz as usize * COLUMNS + nx as usize;
                    let across_z = nz as usize * COLUMNS + ix as usize;
                    if !self.walkable[across_x] || !self.walkable[across_z] {
                        continue;
                    }
                }
                if !can_step(self.heights[j] - self.heights[i], cost as f32 / 1000.0) {
                    continue;
                }
                let next = here + cost;
                if next < distance[j] {
                    distance[j] = next;
                    queue.push(Reverse((next, j as u32)));
                }
            }
        }
        Reach { distance }
    }
}

/// The result of a search: the length of the shortest route from the start to each cell.
#[derive(Clone)]
pub struct Reach {
    /// In millimetres; `u32::MAX` for a cell the start does not reach.
    distance: Vec<u32>,
}

impl Reach {
    /// The length in metres of the shortest route to the cell that holds `p`, or `None` when the
    /// start does not reach it.
    pub fn distance_to(&self, p: Vec2) -> Option<f32> {
        let (ix, iz) = cell_of(p)?;
        let d = self.distance[iz * COLUMNS + ix];
        (d != u32::MAX).then(|| d as f32 / 1000.0)
    }

    /// Whether the start reaches the cell that holds `p`.
    pub fn reaches(&self, p: Vec2) -> bool {
        self.distance_to(p).is_some()
    }

    /// The length of the shortest route to any reached cell whose centre is within `radius` of `p`
    /// (the way to a statue that a walker touches from beside it), or `None` when there is none.
    pub fn distance_near(&self, p: Vec2, radius: f32) -> Option<f32> {
        let around = Vec2::splat(radius);
        cells_in(p - around, p + around)
            .filter(|&(ix, iz)| (centre_of(ix, iz) - p).length() <= radius)
            .map(|(ix, iz)| self.distance[iz * COLUMNS + ix])
            .filter(|&d| d != u32::MAX)
            .min()
            .map(|d| d as f32 / 1000.0)
    }

    /// Every reached cell: the centre and the length of the shortest route to it.
    pub fn cells(&self) -> impl Iterator<Item = (Vec2, f32)> + '_ {
        self.distance
            .iter()
            .enumerate()
            .filter(|&(_, &d)| d != u32::MAX)
            .map(|(i, &d)| (centre_of(i % COLUMNS, i / COLUMNS), d as f32 / 1000.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::colliders::{Circle, OrientedBox};

    #[test]
    fn the_steepest_rise_is_the_tangent_of_the_slope_limit() {
        assert!((MAX_SLOPE_DEGREES.to_radians().tan() - STEEPEST_RISE).abs() < 1e-6);
    }

    #[test]
    fn a_walker_climbs_a_tread_of_a_step_height_or_less_and_a_higher_one_is_a_wall() {
        use crate::world::stairs::{Stairs, Step};
        let terrain = flat();
        let tread = |top: f32, x: f32| Step {
            area: OrientedBox::from_yaw(Vec2::new(x, 100.0), Vec2::new(0.5, 3.0), 0.0),
            top,
        };
        // A low tread, then one 0.5 m above the ground and a tall one 0.8 m above it.
        let stairs = Stairs::new(vec![
            tread(0.2, 100.0),
            tread(0.5, 101.0),
            tread(0.8, 102.0),
        ]);
        let at = |x: f32| Vec2::new(x, 100.0);
        let allowed = |a: f32, b: f32| move_allowed_on(&terrain, &stairs, at(a), at(b));
        assert!(
            allowed(99.0, 100.0),
            "up a 0.2 m riser, which the slope rule alone refuses"
        );
        assert!(allowed(100.0, 99.0), "down it again");
        assert!(allowed(100.0, 101.0), "up a second riser of 0.3 m");
        assert!(!allowed(99.0, 101.0), "0.5 m from the ground is a wall");
        assert!(allowed(101.0, 102.0), "up a third riser of 0.3 m");
        assert!(!allowed(99.0, 102.0), "0.8 m from the ground is a wall");
        assert!(!allowed(102.0, 99.0), "and a drop of 0.8 m is refused");
        assert!(allowed(0.0, 1.0), "plain ground is as it was");
    }

    #[test]
    fn a_tread_does_not_let_a_walker_climb_a_steep_terrain() {
        use crate::world::stairs::{Stairs, Step};
        let terrain = Terrain::from_fn(|x, _| (x - 100.0).max(0.0) * 3.0);
        let stairs = Stairs::new(vec![Step {
            area: OrientedBox::from_yaw(Vec2::new(0.0, 0.0), Vec2::new(0.5, 0.5), 0.0),
            top: 0.2,
        }]);
        assert!(!move_allowed_on(
            &terrain,
            &stairs,
            Vec2::new(100.0, 50.0),
            Vec2::new(100.08, 50.0)
        ));
        assert!(!move_allowed_on(
            &terrain,
            &stairs,
            Vec2::new(110.0, 50.0),
            Vec2::new(110.08, 50.0)
        ));
    }

    fn flat() -> Terrain {
        Terrain::from_fn(|_, _| 0.0)
    }

    fn nothing() -> Colliders {
        Colliders::new(Vec::new(), Vec::new(), slab())
    }

    fn slab() -> OrientedBox {
        OrientedBox::from_yaw(Vec2::new(100.0, 50.0), Vec2::new(1.65, 0.3), 0.0)
    }

    #[test]
    fn the_step_rule_binds_by_the_slope_on_short_moves_and_by_the_step_on_long_ones() {
        assert!(can_step(0.0, 0.08));
        assert!(can_step(0.07, 0.08), "a slope of 41 degrees");
        assert!(!can_step(0.09, 0.08), "a slope of 48 degrees");
        assert!(can_step(-0.07, 0.08), "falling is the same as rising");
        assert!(!can_step(-0.09, 0.08));
        assert!(can_step(0.44, 1.0), "a step under the step height");
        assert!(
            !can_step(0.46, 1.0),
            "over the step height though the slope is gentle"
        );
        assert!(!can_step(-0.46, 5.0));
    }

    #[test]
    fn a_move_over_the_terrain_follows_the_rule() {
        let ramp = Terrain::from_fn(|x, _| (x - 100.0).max(0.0) * 0.5);
        assert!(move_allowed(
            &ramp,
            Vec2::new(50.0, 50.0),
            Vec2::new(50.08, 50.0)
        ));
        assert!(
            move_allowed(&ramp, Vec2::new(110.0, 50.0), Vec2::new(110.08, 50.0)),
            "a gentle rise"
        );
        let wall = Terrain::from_fn(|x, _| (x - 100.0).max(0.0) * 2.0);
        assert!(
            !move_allowed(&wall, Vec2::new(110.0, 50.0), Vec2::new(110.08, 50.0)),
            "a wall"
        );
    }

    #[test]
    fn ground_over_the_slope_limit_is_not_walked_on_from_any_direction() {
        // A wall that rises 2 m per metre toward +x from x = 100, and the same wall at 0.5.
        let wall = Terrain::from_fn(|x, _| (x - 100.0).max(0.0) * 2.0);
        let ramp = Terrain::from_fn(|x, _| (x - 100.0).max(0.0) * 0.5);
        let on_it = Vec2::new(110.0, 50.0);
        // Along the contour nothing is gained, and a shallow diagonal gains a little less per metre
        // than the limit: the two ends pass `can_step`, and a walker could zigzag up by them.
        let along = Vec2::new(0.0, 0.08);
        let diagonal = Vec2::new(0.04, 0.07);
        assert!(can_step(0.0, along.length()));
        assert!(can_step(0.04 * 2.0, diagonal.length()));
        assert!(!move_allowed(&wall, on_it, on_it + along), "along the wall");
        assert!(
            !move_allowed(&wall, on_it, on_it + diagonal),
            "a shallow angle up it"
        );
        assert!(move_allowed(&ramp, on_it, on_it + along));
        assert!(move_allowed(&ramp, on_it, on_it + diagonal));
        // Leaving steep ground for gentle ground is not climbing it.
        assert!(move_allowed(
            &wall,
            Vec2::new(100.02, 50.0),
            Vec2::new(99.96, 50.0)
        ));
    }

    #[test]
    fn on_flat_ground_a_route_is_the_octile_distance() {
        let grid = WalkGrid::new(&flat(), &nothing(), GateState::Open);
        let reach = grid.reachable_from(Vec2::new(10.25, 10.25));
        let straight = reach.distance_to(Vec2::new(20.25, 10.25)).unwrap();
        assert!((straight - 10.0).abs() < 1e-3, "{straight}");
        let diagonal = reach.distance_to(Vec2::new(20.25, 20.25)).unwrap();
        assert!(
            (diagonal - 10.0 * std::f32::consts::SQRT_2).abs() < 0.02,
            "{diagonal}"
        );
        let bent = reach.distance_to(Vec2::new(20.25, 15.25)).unwrap();
        assert!(
            (bent - (5.0 + 5.0 * std::f32::consts::SQRT_2)).abs() < 0.02,
            "{bent}"
        );
        assert!(
            reach.reaches(Vec2::new(479.9, 399.9)),
            "the whole level is one flat area"
        );
        assert_eq!(
            reach.distance_to(Vec2::new(-1.0, 5.0)),
            None,
            "outside the level"
        );
        assert_eq!(reach.distance_to(Vec2::new(480.0, 5.0)), None);
    }

    #[test]
    fn a_steep_bank_blocks_and_a_gentle_one_does_not() {
        let terrain = Terrain::from_fn(|x, _| {
            if x < 100.0 {
                0.0
            } else if x < 130.0 {
                (x - 100.0) * 0.6
            } else {
                18.0 + (x - 130.0) * 2.0
            }
        });
        let grid = WalkGrid::new(&terrain, &nothing(), GateState::Open);
        let reach = grid.reachable_from(Vec2::new(50.25, 50.25));
        assert!(reach.reaches(Vec2::new(120.25, 50.25)), "31 degrees climbs");
        assert!(
            !reach.reaches(Vec2::new(140.25, 50.25)),
            "63 degrees does not"
        );
        assert!(!grid.is_walkable(Vec2::new(140.25, 50.25)));
    }

    #[test]
    fn a_ledge_over_the_step_height_blocks_though_the_slope_is_gentle() {
        let ledge = Terrain::from_fn(|x, _| if x < 100.0 { 0.0 } else { 3.0 });
        let grid = WalkGrid::new(&ledge, &nothing(), GateState::Open);
        // Between the two samples the ground rises 3 m in a metre: a wall.
        let reach = grid.reachable_from(Vec2::new(50.25, 50.25));
        assert!(!reach.reaches(Vec2::new(110.25, 50.25)));
        let stair = Terrain::from_fn(|x, _| if x < 100.0 { 0.0 } else { 0.4 });
        let grid = WalkGrid::new(&stair, &nothing(), GateState::Open);
        assert!(
            grid.reachable_from(Vec2::new(50.25, 50.25))
                .reaches(Vec2::new(110.25, 50.25))
        );
    }

    #[test]
    fn a_collider_blocks_with_the_walkers_radius_and_a_route_goes_round_it() {
        let colliders = Colliders::new(
            vec![Circle {
                centre: Vec2::new(30.0, 10.25),
                radius: 2.0,
            }],
            Vec::new(),
            slab(),
        );
        let grid = WalkGrid::new(&flat(), &colliders, GateState::Open);
        assert!(!grid.is_walkable(Vec2::new(30.0, 10.25)));
        assert!(
            !grid.is_walkable(Vec2::new(30.0, 12.2)),
            "inside the circle grown by the walker"
        );
        assert!(grid.is_walkable(Vec2::new(30.0, 12.6)), "just clear of it");
        let reach = grid.reachable_from(Vec2::new(10.25, 10.25));
        let round = reach.distance_to(Vec2::new(50.25, 10.25)).unwrap();
        assert!(
            round > 40.0 + 0.5 && round < 46.0,
            "a short way round: {round}"
        );
        assert_eq!(reach.distance_to(Vec2::new(30.0, 10.25)), None);
    }

    #[test]
    fn the_slab_shuts_the_doorway_only_while_the_gate_is_shut() {
        // A wall along z = 50 with the doorway, 3.2 m wide, at x = 100.
        let colliders = Colliders::new(
            Vec::new(),
            vec![
                OrientedBox::from_yaw(Vec2::new(49.2, 50.0), Vec2::new(49.2, 1.0), 0.0),
                OrientedBox::from_yaw(Vec2::new(290.8, 50.0), Vec2::new(189.2, 1.0), 0.0),
            ],
            slab(),
        );
        let (outside, inside) = (Vec2::new(100.25, 70.25), Vec2::new(100.25, 30.25));
        let shut = WalkGrid::new(&flat(), &colliders, GateState::Shut).reachable_from(outside);
        assert!(!shut.reaches(inside), "the slab is in the doorway");
        let open = WalkGrid::new(&flat(), &colliders, GateState::Open).reachable_from(outside);
        let through = open
            .distance_to(inside)
            .expect("the open doorway is a way in");
        assert!((through - 40.0).abs() < 0.6, "straight through: {through}");
    }

    #[test]
    fn a_start_on_a_blocked_cell_reaches_nothing_and_near_finds_the_closest_way() {
        let colliders = Colliders::new(
            vec![Circle {
                centre: Vec2::new(30.0, 30.0),
                radius: 1.0,
            }],
            Vec::new(),
            slab(),
        );
        let grid = WalkGrid::new(&flat(), &colliders, GateState::Open);
        assert_eq!(
            grid.reachable_from(Vec2::new(30.0, 30.0)).cells().count(),
            0
        );
        let reach = grid.reachable_from(Vec2::new(20.25, 30.25));
        assert_eq!(
            reach.distance_to(Vec2::new(30.0, 30.0)),
            None,
            "inside the statue"
        );
        let near = reach.distance_near(Vec2::new(30.0, 30.0), 2.0).unwrap();
        assert!(
            near < 10.0 && near > 7.0,
            "the way to the statue's side: {near}"
        );
        assert_eq!(reach.distance_near(Vec2::new(30.0, 30.0), 0.2), None);
        let all = reach.cells().count();
        assert!(all > 700_000, "{all} cells reached");
        assert_eq!(
            all + grid.walkable.iter().filter(|w| !**w).count(),
            COLUMNS * ROWS
        );
    }

    #[test]
    fn the_grid_counts_its_walkable_cells() {
        let grid = WalkGrid::new(&flat(), &nothing(), GateState::Open);
        assert_eq!(grid.walkable_cells(), COLUMNS * ROWS);
    }
}
