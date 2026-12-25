//! How bright each patch of the map is, worked out from all there is on it that
//! shines, with rocks in the way of the brightest lights. It is drawn as two sheets
//! of rectangles over the map: one that darkens it, and one that colors it.

use std::f32::consts::TAU;

use redixel::prelude::{Blend, Color, Rect, Vec2};

use crate::{
    common::{BEAM_LENGTH, BLAST_RADIUS, PIXEL, Rgb, from_angle, opaque},
    foes::{
        boss::{Attack, CLOUD_RADIUS, ZONE_RADIUS},
        enemy::{Enemy, Mode},
        kind::{EnemyKind, EnemyStats},
    },
    gfx::render::DARKEST,
    run::sector::Rule,
    ships::device::{Device, DeviceKind},
    ui::{
        hud::{GOLD, GREEN, RED},
        view::Canvas,
    },
    world::{
        SLAM_RADIUS, Strike, World,
        arena::{Arena, CELL},
    },
};

/// How much light there is where nothing shines, and in a sector of darkness. It is
/// a share of the light, which looks brighter than it sounds: this is about two
/// thirds as bright on screen.
const AMBIENT: f32 = 0.42;
const AMBIENT_DARK: f32 = 1.0 - DARKEST;

/// What a ship lights up around it, and in a sector of darkness, where it is about
/// as far as there is to see.
const SHIP: Shine = Shine {
    reach: 420.0,
    power: 0.62,
    glow:  0.006,
};
const SHIP_DARK: Shine = Shine {
    reach: 315.0,
    power: 1.8,
    glow:  0.006,
};

/// How strong the light of whatever is about to hurt is: enough to show it in full
/// even where there is no other.
const LIT: f32 = 1.2;

/// How big a patch is, in arena units, a quarter of a cell, and the most of them
/// there are at a time: a view that would take more gets bigger ones.
const PATCH: f32 = 4.0 * PIXEL;
const MOST_PATCHES: usize = 32_768;

/// How far past the view light is worked out, for the camera to move before it is
/// again, and how long that is, in seconds: just under a frame at 60 a second, so
/// that there it never skips one.
const MARGIN: f32 = CELL;
const PACE: f32 = 1.0 / 70.0;

/// How many steps of brightness and of color there are.
const SHADES: f32 = 16.0;
const GLOWS: f32 = 32.0;

/// The most lights that rocks get in the way of, and how many ways each looks for
/// them.
const MOST_CASTING: usize = 6;
const RAYS: usize = 256;

/// How far into a rock light gets, how far past that it takes to fade, and how much
/// of it makes it round to the other side.
const RIM: f32 = 30.0;
const PENUMBRA: f32 = 18.0;
const LEAK: f32 = 0.3;

/// How far apart the lights along a beam or a line are.
const LINE_STEP: f32 = 120.0;

const ORANGE: Rgb = (255, 140, 50);
const PURPLE: Rgb = (140, 70, 255);
const SMOG: Rgb = (120, 170, 80);

/// How a light shines: how far, how much of the dark it takes away at its middle,
/// and how much it colors what is around it.
#[derive(Debug, Clone, Copy)]
pub struct Shine {
    pub reach: f32,
    pub power: f32,
    pub glow:  f32,
}

/// Something that shines. Rocks get in the way of it if it `casts` shadows.
#[derive(Debug, Clone, Copy)]
pub struct Lamp {
    pub pos:   Vec2,
    pub color: Color,
    pub shine: Shine,
    pub casts: bool,
}

/// The light on a patch, 1 or more showing all there is, and the color on it.
#[derive(Debug, Clone, Copy, Default)]
struct Patch {
    light: f32,
    glow:  [f32; 3],
}

/// The patches in view, `size` across each, in rows from the one that is `corner`
/// patches away from the corner of the map.
#[derive(Default)]
struct Grid {
    corner:  (i32, i32),
    columns: usize,
    rows:    usize,
    size:    f32,
    patches: Vec<Patch>,
}

impl Grid {
    /// Covers a view `visible` big around `middle`, and [`MARGIN`] past it, with
    /// patches of nothing but `ambient` light. They stay put as the view moves.
    fn lay(&mut self, middle: Vec2, visible: Vec2, ambient: f32) {
        let half: Vec2 = visible / 2.0 + Vec2::splat(MARGIN);
        let across = |length: f32, size: f32| -> usize { (2.0 * length / size).ceil() as usize + 1 };
        self.size = PATCH;
        while across(half.x, self.size) * across(half.y, self.size) > MOST_PATCHES {
            self.size *= 2.0;
        }

        let corner: Vec2 = (middle - half) / self.size;
        self.corner = (corner.x.floor() as i32, corner.y.floor() as i32);
        self.columns = across(half.x, self.size);
        self.rows = across(half.y, self.size);
        self.patches.clear();
        self.patches.resize(
            self.columns * self.rows,
            Patch {
                light: ambient,
                glow:  [0.0; 3],
            },
        );
    }

    /// The top-left corner of a patch.
    fn corner_of(&self, column: usize, row: usize) -> Vec2 {
        Vec2::new((self.corner.0 + column as i32) as f32, (self.corner.1 + row as i32) as f32) * self.size
    }

    /// Adds the light of `lamp`, less where one of the `walls` is in its way.
    fn shine(&mut self, lamp: &Lamp, walls: Option<&[f32; RAYS]>) {
        let Shine { reach, power, glow } = lamp.shine;
        let span = |middle: f32, corner: i32, count: usize| -> std::ops::Range<usize> {
            let at =
                |edge: f32| -> usize { ((edge / self.size).floor() as i32 - corner).clamp(0, count as i32) as usize };
            at(middle - reach)..at(middle + reach + self.size)
        };
        let columns: std::ops::Range<usize> = span(lamp.pos.x, self.corner.0, self.columns);
        let rows: std::ops::Range<usize> = span(lamp.pos.y, self.corner.1, self.rows);

        for row in rows {
            for column in columns.clone() {
                let middle: Vec2 = self.corner_of(column, row) + Vec2::splat(self.size / 2.0);
                let gap: Vec2 = middle - lamp.pos;
                let near: f32 = 1.0 - gap.length_sq() / (reach * reach);
                if near <= 0.0 {
                    continue;
                }
                let lit: f32 = near * near * walls.map_or(1.0, |walls: &[f32; RAYS]| passed(walls, gap));
                let patch: &mut Patch = &mut self.patches[row * self.columns + column];
                patch.light += power * lit;
                for (sum, part) in patch.glow.iter_mut().zip([lamp.color.r, lamp.color.g, lamp.color.b]) {
                    *sum += part * glow * lit;
                }
            }
        }
    }

    /// Covers the patches with rectangles, one for each run of them in a row with
    /// the same `key`, in the `color` that goes with it, if any does.
    fn cover<K: PartialEq + Copy>(
        &self,
        sheet: &mut Vec<Rect>,
        key: impl Fn(&Patch) -> K,
        color: impl Fn(K) -> Option<Color>,
    ) {
        sheet.clear();
        for (row, patches) in self.patches.chunks(self.columns.max(1)).enumerate() {
            let mut start: usize = 0;
            for run in patches.chunk_by(|a: &Patch, b: &Patch| key(a) == key(b)) {
                if let Some(color) = color(key(&run[0])) {
                    let size: Vec2 = Vec2::new(run.len() as f32, 1.0) * self.size;
                    sheet.push(Rect::new(self.corner_of(start, row), size, color));
                }
                start += run.len();
            }
        }
    }
}

/// The light on the map as last worked out, to be drawn until it is again.
///
/// - `on`: whether there is any, set from the options.
#[derive(Default)]
pub struct Lightmap {
    pub on: bool,
    rest:   f32,
    middle: Vec2,
    seen:   Vec2,
    grid:   Grid,
    lamps:  Vec<Lamp>,
    shade:  Vec<Rect>,
    glow:   Vec<Rect>,
}

impl Lightmap {
    pub fn new() -> Self {
        Self {
            on: true,
            ..Self::default()
        }
    }

    /// Works the light out again for a view `visible` big around `middle`, if it has
    /// been long enough or the view went past what it was worked out for.
    pub fn step(&mut self, world: &World, (middle, visible): (Vec2, Vec2), dt: f32) {
        if !self.on {
            return;
        }
        self.rest -= dt;
        let moved: Vec2 = (middle - self.middle).abs();
        let covered: bool = moved.x < MARGIN && moved.y < MARGIN && visible == self.seen;
        if self.rest > 0.0 && covered {
            return;
        }
        self.rest = PACE;
        self.middle = middle;
        self.seen = visible;

        let dark: bool = world.ruled_by(Rule::Darkness);
        self.grid
            .lay(middle, visible, if dark { AMBIENT_DARK } else { AMBIENT });
        self.lamps.clear();
        gather(world, dark, &mut self.lamps);

        let mut casting: usize = 0;
        for lamp in &self.lamps {
            let casts: bool = lamp.casts && casting < MOST_CASTING && !world.arena.solid_at(lamp.pos);
            if casts {
                casting += 1;
                self.grid.shine(lamp, Some(&walls(&world.arena, lamp)));
            } else {
                self.grid.shine(lamp, None);
            }
        }

        self.grid.cover(
            &mut self.shade,
            |p: &Patch| step_of(p.light, SHADES),
            |step: u8| {
                let light: f32 = amount_of(step, SHADES);
                (light < 1.0).then(|| Color::BLACK.with_alpha(1.0 - light))
            },
        );
        self.grid.cover(
            &mut self.glow,
            |p: &Patch| p.glow.map(|part: f32| step_of(part, GLOWS)),
            |steps: [u8; 3]| {
                let [r, g, b]: [f32; 3] = steps.map(|step: u8| amount_of(step, GLOWS));
                (steps != [0; 3]).then(|| Color::rgb(r, g, b))
            },
        );
    }

    /// Darkens and colors what is already drawn of the map.
    pub fn draw(&self, canvas: &mut Canvas) {
        canvas.rects(&self.shade);
        canvas.blend(Blend::Additive);
        canvas.rects(&self.glow);
        canvas.blend(Blend::Alpha);
    }
}

/// Which of so many `steps` an `amount` of light is, from none to 1. They are closer
/// together in the dark, where eyes tell them apart better.
fn step_of(amount: f32, steps: f32) -> u8 {
    (amount.clamp(0.0, 1.0).sqrt() * steps + 0.5) as u8
}

/// How much light one of so many `steps` is.
fn amount_of(step: u8, steps: f32) -> f32 {
    (f32::from(step) / steps).powi(2)
}

/// How far the light of `lamp` goes each way before it meets a rock.
fn walls(arena: &Arena, lamp: &Lamp) -> [f32; RAYS] {
    std::array::from_fn(|i: usize| {
        let dir: Vec2 = from_angle(TAU * i as f32 / RAYS as f32);
        (arena.raycast(lamp.pos, dir, lamp.shine.reach) - lamp.pos).length()
    })
}

/// How much of a light gets to what is `gap` away from it, past its `walls`.
fn passed(walls: &[f32; RAYS], gap: Vec2) -> f32 {
    let turn: f32 = gap.y.atan2(gap.x).rem_euclid(TAU) / TAU;
    let wall: f32 = walls[(turn * RAYS as f32).round() as usize % RAYS];
    let hidden: f32 = ((gap.length() - wall - RIM) / PENUMBRA).clamp(0.0, 1.0);
    1.0 - (1.0 - LEAK) * hidden
}

/// Finds all there is in `world` that shines. In the `dark`, enemies do not, so as
/// not to give themselves away.
fn gather(world: &World, dark: bool, lamps: &mut Vec<Lamp>) {
    for (pilot, player) in world.players.iter().enumerate() {
        if player.alive() {
            lamps.push(Lamp {
                pos:   player.pos,
                color: opaque(world.ship_color(pilot)),
                shine: if dark { SHIP_DARK } else { SHIP },
                casts: true,
            });
        }
    }
    world.fx.shine(lamps);

    let mut put = |pos: Vec2, color: Rgb, (reach, power, glow): (f32, f32, f32)| {
        lamps.push(Lamp {
            pos,
            color: opaque(color),
            shine: Shine { reach, power, glow },
            casts: false,
        });
    };
    for (pilot, player) in world.players.iter().enumerate() {
        if player.alive() {
            let color: Rgb = player.weapon().color();
            put(
                world.muzzle(pilot),
                color,
                (150.0, 0.6 * player.charge.level, 0.03 * player.charge.level),
            );
        } else if !player.absent {
            put(player.pos, world.ship_color(pilot), (130.0, LIT, 0.02));
        }
    }
    for enemy in &world.enemies {
        if !dark && !enemy.airborne() {
            put_enemy(enemy, &mut put);
        }
        put_attacks(enemy, dark, &mut put);
    }
    for bullet in &world.bullets {
        let reach: f32 = 40.0 + 2.0 * bullet.size + 0.4 * bullet.blast;
        put(bullet.pos, bullet.color(), (reach, 0.4, 0.02));
    }

    for portal in &world.portals {
        put(portal.pos, portal.kind.stats().color, (110.0, LIT, 0.03));
    }
    for asteroid in &world.asteroids {
        put(asteroid.pos, ORANGE, (BLAST_RADIUS, LIT, 0.02));
        put(asteroid.in_flight(), ORANGE, (120.0, 0.8, 0.04));
    }
    for hazard in &world.hazards {
        let color: Rgb = match hazard.strike {
            Strike::Bolt => (180, 215, 255),
            Strike::Rift => PURPLE,
            Strike::Exhaust => ORANGE,
        };
        put(hazard.pos, color, (hazard.radius * 1.4, LIT, 0.02));
    }
    for mine in &world.perils.mines {
        put(*mine, RED, (60.0, LIT, 0.02));
    }
    for zone in &world.fallout.zones {
        put(*zone, GREEN, (ZONE_RADIUS * 1.5, LIT, 0.02));
    }
    for cloud in &world.fallout.clouds {
        put(cloud.pos, SMOG, (CLOUD_RADIUS * 1.2, LIT, 0.01));
    }
    for shell in &world.fallout.shells {
        put(shell.to, SMOG, (90.0, LIT, 0.01));
    }
    for &(from, front) in &world.fallout.sweeps {
        let count: usize = (TAU * front / LINE_STEP).ceil() as usize;
        for i in 0..count {
            let dir: Vec2 = from_angle(TAU * i as f32 / count as f32);
            put(from + dir * front, ORANGE, (150.0, 0.7, 0.03));
        }
    }

    for pickup in &world.pickups {
        put(pickup.pos, pickup.color(), (90.0, LIT, 0.02));
    }
    for &(pos, left, _) in &world.embers {
        put(pos, ORANGE, (80.0, 0.6 * left, 0.02 * left));
    }
    for revival in &world.revivals {
        put(revival.pos, EnemyKind::Twin.stats().color, (110.0, LIT, 0.02));
    }
    for device in &world.devices {
        put_device(device, world.ship_color(device.owner), &mut put);
    }
    if let Some(beacon) = &world.objective.beacon {
        put(beacon.pos, GOLD, (220.0, LIT, 0.02));
    }
    if let Some(hole) = world.perils.hole {
        put(hole, PURPLE, (320.0, 0.6, 0.02));
    }
}

/// Lights up an enemy, just enough to tell it from the dark.
fn put_enemy(enemy: &Enemy, put: &mut impl FnMut(Vec2, Rgb, (f32, f32, f32))) {
    let stats: EnemyStats = enemy.kind.stats();
    let power: f32 = if enemy.kind.is_boss() { 0.6 } else { 0.35 };
    put(enemy.pos, stats.color, (stats.size * 2.4, power, 0.008));
}

/// Lights up what an enemy is about to do, or is doing.
fn put_attacks(enemy: &Enemy, dark: bool, put: &mut impl FnMut(Vec2, Rgb, (f32, f32, f32))) {
    let stats: EnemyStats = enemy.kind.stats();
    let mut line = |from: Vec2, dir: Vec2, length: f32, color: Rgb, shine: (f32, f32, f32)| {
        for i in 0..=(length / LINE_STEP) as usize {
            put(from + dir * (i as f32 * LINE_STEP), color, shine);
        }
    };

    if enemy.fuse.is_some() {
        line(enemy.pos, Vec2::ZERO, 0.0, ORANGE, (120.0, LIT, 0.03));
    }
    if let Some(cast) = enemy.cast {
        let charge: f32 = cast.charge();
        line(
            enemy.pos,
            Vec2::ZERO,
            0.0,
            stats.color,
            (stats.size * 4.0, LIT * charge, 0.03 * charge),
        );
        if cast.attack == Attack::Slam {
            line(enemy.mark, Vec2::ZERO, 0.0, RED, (SLAM_RADIUS * 1.4, LIT, 0.02));
        }
        let length: f32 = cast.jet_length();
        if length > 0.0 {
            for (nozzle, angle) in enemy.jets() {
                line(nozzle, from_angle(angle), length, stats.color, (130.0, 0.8, 0.03));
            }
        }
    }
    for off in enemy.beams() {
        let dir: Vec2 = from_angle(enemy.turn + off);
        line(enemy.pos, dir, BEAM_LENGTH, stats.color, (110.0, LIT, 0.015));
    }
    if matches!(enemy.mode, Mode::Windup(_)) && !dark {
        let reach: f32 = if enemy.kind == EnemyKind::Gazer { 900.0 } else { 320.0 };
        line(enemy.pos, enemy.aim, reach, RED, (90.0, LIT, 0.01));
    }
}

/// Lights up what a ship's ability set up.
fn put_device(device: &Device, color: Rgb, put: &mut impl FnMut(Vec2, Rgb, (f32, f32, f32))) {
    let shine: (f32, f32, f32) = match device.kind {
        DeviceKind::Dome | DeviceKind::Field => (device.reach * 1.3, 0.8, 0.012),
        DeviceKind::Turret | DeviceKind::Debt => (90.0, 0.6, 0.015),
    };
    put(device.pos, color, shine);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        common::{ARENA_SIZE, Rng, VIEW_SIZE},
        run::sector::{Sector, Voyage},
        world::{Hazard, tests::empty_world},
    };

    fn lit(world: &World, visible: Vec2) -> Lightmap {
        let mut map: Lightmap = Lightmap::new();
        map.step(world, (ARENA_SIZE / 2.0, visible), 1.0);
        map
    }

    /// How bright it is at `pos`.
    fn light_at(map: &Lightmap, pos: Vec2) -> f32 {
        let grid: &Grid = &map.grid;
        let at: Vec2 = pos / grid.size;
        let column: usize = (at.x.floor() as i32 - grid.corner.0) as usize;
        let row: usize = (at.y.floor() as i32 - grid.corner.1) as usize;
        grid.patches[row * grid.columns + column].light
    }

    #[test]
    fn a_rock_keeps_the_light_of_a_ship_from_what_is_behind_it() {
        let mut world: World = empty_world();
        world.arena = Arena::with_walls(&[(28, 14), (28, 15), (29, 14), (29, 15)]);
        let ship: Vec2 = ARENA_SIZE / 2.0 - Vec2::X * 60.0;
        world.players[0].pos = ship;

        let map: Lightmap = lit(&world, VIEW_SIZE);
        let away: Vec2 = Vec2::X * 270.0;
        assert!(light_at(&map, ship + away) < light_at(&map, ship - away) - 0.05);
        assert!(light_at(&map, ship) > light_at(&map, ship - away));
    }

    #[test]
    fn whatever_is_about_to_hit_shows_in_full_even_in_the_dark() {
        let spot: Vec2 = ARENA_SIZE / 2.0 + Vec2::new(480.0, 240.0);
        for dark in [false, true] {
            let mut world: World = empty_world();
            if dark {
                world.voyage = Some(Voyage::new(Sector {
                    rules: vec![Rule::Darkness],
                    ..Sector::first(&mut Rng::new(5))
                }));
            }
            world.hazards.push(Hazard {
                pos:    spot,
                timer:  0.5,
                lead:   1.0,
                radius: 80.0,
                damage: (10.0, 10.0),
                strike: Strike::Bolt,
            });
            assert!(light_at(&lit(&world, VIEW_SIZE), spot) >= 1.0, "dark: {dark}");
        }
    }

    #[test]
    fn light_never_takes_more_than_so_many_patches_however_big_the_window() {
        let world: World = empty_world();
        for visible in [
            VIEW_SIZE,
            VIEW_SIZE * 1.5,
            Vec2::new(2400.0, 3600.0),
            Vec2::new(9000.0, 1300.0),
        ] {
            let map: Lightmap = lit(&world, visible);
            assert!(map.grid.patches.len() <= MOST_PATCHES, "{visible:?}");
            assert!(map.shade.len() + map.glow.len() <= 2 * MOST_PATCHES);
            let covered: Vec2 = Vec2::new(map.grid.columns as f32, map.grid.rows as f32) * map.grid.size;
            assert!(covered.x >= visible.x && covered.y >= visible.y);
        }
    }

    #[test]
    fn steps_of_light_go_from_none_to_all_of_it() {
        assert_eq!(amount_of(step_of(0.0, SHADES), SHADES), 0.0);
        assert_eq!(amount_of(step_of(3.0, SHADES), SHADES), 1.0);
        assert!((amount_of(step_of(AMBIENT, SHADES), SHADES) - AMBIENT).abs() < 0.05);
    }
}
