//! How far what is drawn has come along, each thing only as fast as time runs where it
//! is.

use super::*;

/// What a thing is to the clocks: an enemy, a cloud of gas hanging on one, or
/// whatever stays put where it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Key {
    Enemy(u32),
    Cloud(u32),
    Spot(i32, i32),
}

impl Key {
    fn spot(pos: Vec2) -> Self {
        Self::Spot(pos.x.round() as i32, pos.y.round() as i32)
    }
}

/// How far what is drawn has come along, each thing only as fast as time runs
/// where it is: the time each enemy and each thing that stays put goes by, how
/// far each grain of dust falling into a boss's pull has fallen, and each speck
/// a black hole draws in.
#[derive(Default)]
pub struct Clocks {
    last:              f32,
    own:               Vec<(Key, f32)>,
    motes:             Vec<(u32, f32, Vec<f32>)>,
    pub(super) specks: Vec<f32>,
    pub(super) domes:  Vec<(Vec2, f32, f32)>,
}

impl Clocks {
    /// Moves every clock on by as far as the run has gone since last time.
    pub fn step(&mut self, world: &World) {
        let paces: Paces = world.paces();
        let dt: f32 = (world.time - self.last).clamp(0.0, 1.0);
        self.last = world.time;

        let mut keys: Vec<(Key, f32)> = world
            .enemies
            .iter()
            .chain(&world.husks)
            .map(|e: &Enemy| (Key::Enemy(e.id), paces.around(e)))
            .collect();
        keys.extend(
            world
                .fallout
                .clouds
                .iter()
                .map(|c: &Cloud| (Self::cloud(c), paces.at_big(c.pos))),
        );
        let spots = world
            .asteroids
            .iter()
            .map(|a: &Asteroid| a.pos)
            .chain(world.perils.mines.iter().copied())
            .chain(world.perils.hole);
        keys.extend(spots.map(|pos: Vec2| (Key::spot(pos), paces.at(pos))));
        self.own = keys
            .into_iter()
            .map(|(key, pace): (Key, f32)| {
                let was: f32 = self.of(key).unwrap_or(world.time - dt);
                (key, was + dt * pace)
            })
            .collect();

        self.step_motes(world, &paces);
        self.step_specks(world, &paces, dt);
        self.step_domes(world, dt);
    }

    pub(super) fn cloud(cloud: &Cloud) -> Key {
        if cloud.anchor == u32::MAX {
            Key::spot(cloud.pos)
        } else {
            Key::Cloud(cloud.anchor)
        }
    }

    pub(super) fn of(&self, key: Key) -> Option<f32> {
        self.own
            .iter()
            .find(|k: &&(Key, f32)| k.0 == key)
            .map(|k: &(Key, f32)| k.1)
    }

    /// The time gone by for `enemy`, or for the run if it has no clock yet.
    pub(super) fn enemy(&self, enemy: &Enemy, time: f32) -> f32 {
        self.of(Key::Enemy(enemy.id)).unwrap_or(time)
    }

    /// The time gone by at `pos`, for what stays put there.
    pub(super) fn at(&self, pos: Vec2, time: f32) -> f32 {
        self.of(Key::spot(pos)).unwrap_or(time)
    }

    /// Moves every grain falling into a pull on by as far as its pull has gone.
    fn step_motes(&mut self, world: &World, paces: &Paces) {
        let mut next: Vec<(u32, f32, Vec<f32>)> = Vec::new();
        for boss in &world.enemies {
            let Some(cast) = boss.cast.filter(|c: &Cast| c.attack == Attack::Pull) else {
                continue;
            };
            let fallen: f32 = pull_progress(cast.since_start(), cast.attack.timing().0);
            let (last, mut own): (f32, Vec<f32>) =
                match self.motes.iter().position(|m: &(u32, f32, Vec<f32>)| m.0 == boss.id) {
                    Some(k) if self.motes[k].1 <= fallen => {
                        let (_, last, own): (u32, f32, Vec<f32>) = self.motes.swap_remove(k);
                        (last, own)
                    }
                    _ => (fallen, vec![fallen; PULL_MOTES]),
                };
            for (i, own) in own.iter_mut().enumerate() {
                let (head, turn, _): (f32, f32, f32) = mote(i, *own);
                *own += (fallen - last) * paces.at(pull_spot(boss.pos, head.max(PULL_SPAN.0), turn));
            }
            next.push((boss.id, fallen, own));
        }
        self.motes = next;
    }

    /// Has the domes standing rise to push gas away, and those gone let it back
    /// little by little: where each is, how far it reaches and how far up it is.
    fn step_domes(&mut self, world: &World, dt: f32) {
        let mut next: Vec<(Vec2, f32, f32)> = Vec::new();
        for (pos, reach) in world.domes() {
            let was: f32 = self
                .domes
                .iter()
                .find(|d: &&(Vec2, f32, f32)| (d.0 - pos).length() < DOME_MATCH)
                .map_or(0.0, |d: &(Vec2, f32, f32)| d.2);
            next.push((pos, reach, (was + dt / DOME_RISE).min(1.0)));
        }
        for &(pos, reach, up) in &self.domes {
            if !next
                .iter()
                .any(|d: &(Vec2, f32, f32)| (d.0 - pos).length() < DOME_MATCH)
                && up > dt / DOME_FALL
            {
                next.push((pos, reach, up - dt / DOME_FALL));
            }
        }
        self.domes = next;
    }

    /// Moves every speck a black hole draws in on by `dt`.
    fn step_specks(&mut self, world: &World, paces: &Paces, dt: f32) {
        let Some(hole) = world.perils.hole else {
            self.specks.clear();
            return;
        };
        if self.specks.len() != HOLE_SPECKS {
            self.specks = vec![world.time * HOLE_FALL; HOLE_SPECKS];
        }
        for (i, own) in self.specks.iter_mut().enumerate() {
            *own += dt * HOLE_FALL * paces.at(hole + speck(i, *own).0);
        }
    }

    /// How far each grain falling into `boss` has come, if it is pulling.
    pub(super) fn motes_of(&self, boss: &Enemy) -> Option<&[f32]> {
        self.motes
            .iter()
            .find(|m: &&(u32, f32, Vec<f32>)| m.0 == boss.id)
            .map(|m: &(u32, f32, Vec<f32>)| m.2.as_slice())
    }
}

/// Where speck `i` falling into a black hole is, from the hole, `fallen` falls
/// in, and how far through its fall.
pub(super) fn speck(i: usize, fallen: f32) -> (Vec2, f32) {
    let own: f32 = i as f32 * 0.618;
    let fallen: f32 = (fallen + own).fract();
    let away: f32 = HOLE_CORE + HOLE_REACH * (1.0 - fallen).powi(2);
    (from_angle(own * TAU * 5.0 + fallen * 4.5) * away, fallen)
}

/// How far a dome may have moved since the last frame to be the same one, how
/// long it takes to push gas away once up, and to let it back once down.
const DOME_MATCH: f32 = 8.0;
const DOME_RISE: f32 = 0.25;
const DOME_FALL: f32 = 1.0;

/// Where grain `i` of a pull's dust is once it has come `fallen` falls: how far
/// from the boss its head is, which way, and how far through its fall.
pub(super) fn mote(i: usize, fallen: f32) -> (f32, f32, f32) {
    let scatter = |k: f32| -> f32 { ((i as f32 * 12.9898 + k * 78.233).sin() * 43_758.547).fract().abs() };
    let (horizon, reach): (f32, f32) = PULL_SPAN;
    let sink: f32 = horizon - PULL_STRETCH.1;
    let turn: f32 = (i as f32 + scatter(1.0)) / PULL_MOTES as f32 * TAU + fallen * PULL_TURN;
    let phase: f32 = (scatter(2.0) + fallen).fract();
    (sink + (reach - sink) * (1.0 - phase * phase), turn, phase)
}

/// The spot on a pull's spiral `radius` from its middle, turned by `turn`.
pub(super) fn pull_spot(middle: Vec2, radius: f32, turn: f32) -> Vec2 {
    middle + from_angle(turn + PULL_SPIRAL * (PULL_SPAN.1 / radius).ln()) * radius
}

/// How far dust falling into a boss's pull has come, in falls, `elapsed` into
/// it: slowly through the warning `lead`, then picking up smoothly.
pub(super) fn pull_progress(elapsed: f32, lead: f32) -> f32 {
    let (slow, fast): (f32, f32) = PULL_PACE;
    let past: f32 = (elapsed - lead).max(0.0) / PULL_RAMP;
    let ramped: f32 = if past < 1.0 {
        PULL_RAMP * (past.powi(3) - past.powi(4) / 2.0)
    } else {
        (elapsed - lead) - PULL_RAMP / 2.0
    };
    slow * elapsed + (fast - slow) * ramped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        foes::kind::EnemyKind,
        ships::device::{Device, DeviceKind},
        world::tests::{add_enemy, empty_world},
    };

    #[test]
    fn dust_falling_into_a_pull_slows_where_time_does_from_the_moment_it_does() {
        let mut world: World = empty_world();
        add_enemy(&mut world, EnemyKind::Overlord, Vec2::new(900.0, 600.0));
        world.enemies.retain(|e: &Enemy| e.kind == EnemyKind::Overlord);
        let boss: &mut Enemy = &mut world.enemies[0];
        let mut cast: Cast = Cast::new(Attack::Pull, 0.0);
        cast.left = 0.2;
        boss.cast = Some(cast);
        let mut motes: Clocks = Clocks::default();
        motes.step(&world);
        let start: Vec<f32> = motes.motes[0].2.clone();

        let field: Device = Device::new(DeviceKind::Field, (Vec2::new(900.0, 300.0), 0.0), (250.0, 3.0), 0);
        world.devices.push(field);
        world.enemies[0].cast.as_mut().unwrap().left = 0.0;
        motes.step(&world);
        let gone: f32 = motes.motes[0].1 - start[0];
        let moved: Vec<f32> = motes.motes[0]
            .2
            .iter()
            .zip(&start)
            .map(|(now, then): (&f32, &f32)| now - then)
            .collect();
        assert!(gone > 0.0);
        assert!(moved.iter().any(|m: &f32| (m - gone).abs() < 1e-5));
        assert!(moved.iter().any(|m: &f32| *m < gone * 0.5));
    }

    #[test]
    fn what_is_drawn_in_a_field_goes_by_slower_and_the_rest_keeps_time() {
        let mut world: World = empty_world();
        add_enemy(&mut world, EnemyKind::Skitter, Vec2::new(300.0, 300.0));
        add_enemy(&mut world, EnemyKind::Skitter, Vec2::new(1500.0, 900.0));
        let (inside, outside): (Enemy, Enemy) = (world.enemies[0].clone(), world.enemies[1].clone());
        let field: Device = Device::new(DeviceKind::Field, (inside.pos, 0.0), (200.0, 3.0), 0);
        world.devices.push(field);
        let mut clocks: Clocks = Clocks::default();
        clocks.step(&world);
        let start: f32 = world.time;
        world.time += 0.5;
        clocks.step(&world);
        assert!((clocks.enemy(&outside, 0.0) - world.time).abs() < 1e-4);
        assert!(clocks.enemy(&inside, 0.0) - start < 0.5 * 0.5);
    }
}
