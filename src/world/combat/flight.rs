//! How bullets fly: homing, bouncing, forking, dancing round their ship, coming
//! back to it, and pulling enemies along.

use super::*;

/// How far a homing bullet looks for a target.
const HOMING_RANGE: f32 = 420.0;

/// How fast an enemy wraith that chases the ships turns towards them, in
/// radians a second; how fast it speeds up, and how fast it goes at most.
const SEEK_TURN: f32 = 1.9;
const SEEK_ACCEL: f32 = 240.0;
const SEEK_TOP: f32 = 470.0;

/// How long a shot flies before it forks, how far apart its halves go, in radians,
/// and the share of its damage each does.
const FORK_TIME: f32 = 0.45;
const FORK_SPREAD: f32 = 0.35;
const FORK_DAMAGE: f32 = 0.75;

/// How wide a cut a lance leaves through rock, for how wide it is.
const SCAR_SHARE: f32 = 0.6;

impl World {
    /// Has the bullets that pull drag enemies along, singularities hardest of
    /// all as they slow to a halt.
    pub(super) fn step_wells(&mut self, dt: f32) {
        for well in self.bullets.iter_mut().filter(|b: &&mut Bullet| b.pull > 0.0) {
            let reach: f32 = if well.well {
                WELL_REACH * well.pull / WELL_PULL
            } else {
                GRAVITY_REACH
            };
            for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| !e.kind.is_boss()) {
                let gap: Vec2 = well.pos - enemy.pos;
                if gap.length() < reach {
                    enemy.vel += gap.normalise() * (well.pull * dt);
                }
            }
            if !well.well {
                continue;
            }

            well.vel *= (1.0 - WELL_DRAG * dt).max(0.0);
            let sparks: usize = (WELL_SPARKS * dt + self.rng.unit()) as usize;
            for _ in 0..sparks {
                let angle: f32 = self.rng.unit() * TAU;
                self.fx.spawn_inflow(well.pos, 120.0, angle, well.color());
            }
        }
    }

    pub(crate) fn step_bullets(&mut self, dt: f32, trail_due: bool) {
        let mut sparks: Vec<(Vec2, Vec2, Rgb)> = Vec::new();
        let mut scars: Vec<(Vec2, Vec2, f32)> = Vec::new();
        let mut ripples: Vec<(Vec2, Vec2, Rgb)> = Vec::new();
        let mut caught: Vec<usize> = Vec::new();
        let mut bites: Vec<(usize, usize)> = Vec::new();
        let mut moving_on: Vec<usize> = Vec::new();
        let mut driven: Vec<(usize, Vec2)> = Vec::new();
        let mut thrown: Vec<(Vec2, Rgb)> = Vec::new();
        let ships: Vec<Vec2> = self.players.iter().map(|p: &Player| p.pos).collect();
        let homes: Vec<Option<Vec2>> = self
            .players
            .iter()
            .map(|p: &Player| p.alive().then_some(p.pos))
            .collect();
        let on_map =
            |pos: Vec2| -> bool { (0.0..=ARENA_SIZE.x).contains(&pos.x) && (0.0..=ARENA_SIZE.y).contains(&pos.y) };

        let paces: Paces = self.paces();
        for (index, bullet) in self.bullets.iter_mut().enumerate() {
            let dt: f32 = if bullet.friendly { dt } else { dt * paces.at(bullet.pos) };
            if bullet.orbit > 0.0 {
                let owner: &Player = &self.players[bullet.owner.min(self.players.len() - 1)];
                bullet.destroyed |= !owner.alive();
                if Self::dance(bullet, (owner.pos, owner.facing, owner.sight), dt) {
                    thrown.push((bullet.pos, bullet.color()));
                }
                continue;
            }
            if bullet.grind > 0.0 {
                let on: Option<usize> = bullet
                    .struck
                    .last()
                    .and_then(|id: &u32| self.enemies.iter().position(|e: &Enemy| e.id == *id));
                let before: f32 = bullet.grind;
                bullet.grind = if on.is_some() {
                    (bullet.grind - dt).max(0.0)
                } else {
                    0.0
                };
                if let Some(target) = on {
                    bullet.pos = self.enemies[target].pos;
                    if (before / SAW_BITE).ceil() != (bullet.grind / SAW_BITE).ceil() {
                        bites.push((index, target));
                    }
                }
                if bullet.grind <= 0.0 {
                    moving_on.push(index);
                }
                continue;
            }
            let ahead: Vec2 = bullet.pos + bullet.vel * dt;
            let walled: bool = !bullet.ghost && self.arena.solid_at(ahead) && !self.arena.solid_at(bullet.pos);
            if walled && !bullet.returns && !bullet.back && bullet.weapon == WeaponType::Disc && !bullet.charged {
                bullet.back = true;
                bullet.homing = 0.0;
                bullet.struck.clear();
            }
            let halfway: bool = bullet.life < bullet.max_life / 2.0 || !on_map(ahead) || walled;
            if bullet.returns && halfway {
                bullet.returns = false;
                bullet.back = true;
                let ship: Vec2 = ships[bullet.owner.min(ships.len() - 1)];
                bullet.vel = (ship - bullet.pos).normalise() * bullet.vel.length();
                bullet.struck.clear();
            }
            if bullet.back {
                match homes[bullet.owner.min(homes.len() - 1)] {
                    Some(ship) if distance_to_segment(ship, bullet.pos, bullet.pos + bullet.vel * dt) < PLAYER_SIZE => {
                        bullet.destroyed = true;
                        if bullet.weapon == WeaponType::Disc && !bullet.charged {
                            caught.push(bullet.owner);
                        }
                    }
                    Some(ship) => {
                        bullet.vel = (ship - bullet.pos).normalise() * bullet.vel.length();
                        bullet.life += dt;
                    }
                    None => bullet.back = false,
                }
            }
            if bullet.friendly && bullet.homing > 0.0 {
                Self::home_in(bullet, &self.enemies, dt);
            }
            if bullet.seeks {
                let nearest: Option<Vec2> = homes.iter().flatten().copied().min_by(|a: &Vec2, b: &Vec2| {
                    (*a - bullet.pos).length_sq().total_cmp(&(*b - bullet.pos).length_sq())
                });
                if let Some(ship) = nearest {
                    let speed: f32 = (bullet.vel.length() + SEEK_ACCEL * dt).min(SEEK_TOP);
                    let (now, want): (f32, Vec2) = (bullet.vel.y.atan2(bullet.vel.x), ship - bullet.pos);
                    let off: f32 = (want.y.atan2(want.x) - now + PI).rem_euclid(TAU) - PI;
                    bullet.vel = from_angle(now + off.clamp(-SEEK_TURN * dt, SEEK_TURN * dt)) * speed;
                }
            }

            let from: Vec2 = bullet.pos;
            let to: Vec2 = from + bullet.vel * dt;
            bullet.life -= dt;

            if !bullet.ghost && self.arena.solid_at(to) && !self.arena.solid_at(from) {
                sparks.push((from, -bullet.vel.normalise(), bullet.color()));
                if bullet.weapon == WeaponType::Rivet && !bullet.charged && !bullet.back {
                    driven.push((bullet.owner, from));
                }
                if bullet.bounces > 0 {
                    bullet.bounces -= 1;
                    bullet.struck.clear();
                    let hit_x: bool = self.arena.solid_at(Vec2::new(to.x, from.y));
                    let hit_y: bool = self.arena.solid_at(Vec2::new(from.x, to.y));
                    let corner: bool = !hit_x && !hit_y;
                    if hit_x || corner {
                        bullet.vel.x = -bullet.vel.x;
                    }
                    if hit_y || corner {
                        bullet.vel.y = -bullet.vel.y;
                    }
                } else {
                    bullet.destroyed = true;
                }
            } else {
                bullet.pos = to;
                let (inside, was): (bool, bool) = (self.arena.solid_at(to), self.arena.solid_at(from));
                let lance: bool = bullet.charged && bullet.weapon == WeaponType::Railgun;
                if bullet.ghost && lance && (inside || was) {
                    scars.push((from, to, bullet.size * SCAR_SHARE));
                } else if bullet.ghost && inside != was {
                    ripples.push((if inside { to } else { from }, bullet.vel.normalise(), bullet.color()));
                }
            }

            if bullet.life <= 0.0 || !on_map(bullet.pos) {
                bullet.destroyed = true;
            }

            if trail_due && bullet.charged && !bullet.well {
                Self::shed_wake(bullet, &mut self.fx, &mut self.rng);
            } else if trail_due {
                let drift: Vec2 = Vec2::new(self.rng.signed(), self.rng.signed()) * 25.0;
                self.fx
                    .spawn_spark(bullet.pos, drift, bullet.color(), 0.25, bullet.spark_size());
            }
        }

        for (pos, back, color) in sparks {
            let seed: f32 = self.rng.unit() * 100.0;
            self.fx.spawn_spray(pos, back, color, seed);
        }
        for (from, to, width) in scars {
            self.fx.spawn_scar(from, to, width);
        }
        for (index, target) in bites {
            let bullet: &Bullet = &self.bullets[index];
            let (pilot, damage, from): (usize, f32, Vec2) =
                (bullet.owner.min(self.players.len() - 1), bullet.damage * SAW_SHARE, bullet.pos);
            let color: Rgb = bullet.color();
            self.damage_enemy((pilot, Some(WeaponType::Disc)), target, damage, from, Vec2::ZERO);
            self.burst(from, color, 4, 240.0, 0.2, 3.0);
        }
        for index in moving_on {
            self.next_hop(index);
        }
        if !thrown.is_empty() {
            self.cue(Cue::Shoot(WeaponType::Needle));
        }
        for (pos, color) in thrown {
            self.fx.spawn_ring(pos, 30.0, color);
            self.burst(pos, color, 8, 220.0, 0.3, 4.0);
        }
        for (owner, pos) in driven {
            self.drive_rivet(owner.min(self.players.len() - 1), pos, None);
        }
        for pilot in caught {
            self.players[pilot].shoot_cooldown = 0.0;
            self.caught.push(pilot);
            self.cue(Cue::DiscCatch);
        }
        for (pos, along, color) in ripples {
            self.fx.spawn_ripple(pos, along, color);
        }
        self.fork_bullets();
    }

    /// Turns a phase blade on round its ship, at `ship`, cutting whatever it has not
    /// yet this half turn; once its dance is over, throws it at what the ship aims
    /// at, `sight` away along `facing`, by then. Whether it just did.
    fn dance(blade: &mut Bullet, (ship, facing, sight): (Vec2, f32, f32), dt: f32) -> bool {
        let before: f32 = blade.orbit;
        blade.orbit = (blade.orbit - dt).max(0.0);
        let danced: f32 = DANCE_TIME - blade.orbit;
        let angle: f32 = blade.vel.y.atan2(blade.vel.x) - std::f32::consts::FRAC_PI_2 + DANCE_SPIN * dt;
        let out: Vec2 = from_angle(angle);
        blade.pos = ship + out * (DANCE_REACH * (danced / DANCE_OUT).min(1.0)).max(1.0);
        blade.vel = Vec2::new(-out.y, out.x) * (DANCE_SPIN * DANCE_REACH);
        let half: f32 = std::f32::consts::PI / DANCE_SPIN;
        if (before / half).ceil() != (blade.orbit / half).ceil() {
            blade.struck.clear();
        }
        if blade.orbit > 0.0 {
            return false;
        }
        let aim: Vec2 = ship + from_angle(facing) * sight.max(DANCE_AHEAD);
        blade.vel = (aim - blade.pos).normalise() * BLADE_SPEED;
        blade.struck.clear();
        true
    }

    /// How many shield discs of the ship `pilot` are out, which it has to catch
    /// before it throws another.
    pub(crate) fn discs_out(&self, pilot: usize) -> usize {
        self.bullets
            .iter()
            .filter(|b: &&Bullet| b.friendly && b.owner == pilot && b.weapon == WeaponType::Disc && !b.charged)
            .filter(|b: &&Bullet| !b.destroyed)
            .count()
    }

    /// Has the shield disc at `index`, having just hit a foe, grind it first if
    /// it is saw-edged, or go on to the next.
    pub(super) fn hop_disc(&mut self, index: usize) {
        let pilot: usize = self.bullets[index].owner.min(self.players.len() - 1);
        let saw: bool = self.players[pilot].loadout.has(Upgrade::SawEdge);
        self.cue(Cue::DiscHop);
        let disc: &mut Bullet = &mut self.bullets[index];
        disc.returns = false;
        disc.life = disc.max_life;
        if saw {
            disc.grind = SAW_TIME;
            return;
        }
        self.next_hop(index);
    }

    /// Sends the shield disc at `index` on to the nearest foe it has not hit yet
    /// close enough, if it has hops left, or back to its ship.
    fn next_hop(&mut self, index: usize) {
        let speed: f32 = WeaponType::Disc.stats().speed;
        let disc: &Bullet = &self.bullets[index];
        let next: Option<Vec2> = self
            .enemies
            .iter()
            .filter(|e: &&Enemy| !e.illusion && !e.barrier && !disc.struck.contains(&e.id))
            .map(|e: &Enemy| e.pos)
            .filter(|pos: &Vec2| (*pos - disc.pos).length() < DISC_REACH)
            .min_by(|a: &Vec2, b: &Vec2| (*a - disc.pos).length_sq().total_cmp(&(*b - disc.pos).length_sq()));
        let disc: &mut Bullet = &mut self.bullets[index];
        match next.filter(|_| disc.hops > 0) {
            Some(pos) => {
                disc.hops -= 1;
                disc.vel = (pos - disc.pos).normalise() * speed;
                disc.homing = DISC_HOMING;
            }
            None => {
                disc.back = true;
                disc.homing = 0.0;
                disc.vel = disc.vel.normalise() * speed;
            }
        }
    }

    /// Splits the shots that do so in flight, once they are well on their way.
    fn fork_bullets(&mut self) {
        let ripe = |b: &mut Bullet| -> bool { b.forks > 0 && b.max_life - b.life > FORK_TIME && !b.destroyed };
        let forking: Vec<Bullet> = self.bullets.extract_if(.., ripe).collect();

        for bullet in forking {
            let angle: f32 = bullet.vel.y.atan2(bullet.vel.x);
            let count: u32 = bullet.forks + 1;
            for i in 0..count {
                let turn: f32 = (i as f32 - (count - 1) as f32 / 2.0) * FORK_SPREAD;
                self.bullets.push(Bullet {
                    vel: from_angle(angle + turn) * bullet.vel.length(),
                    damage: bullet.damage * FORK_DAMAGE,
                    forks: 0,
                    ..bullet.clone()
                });
            }
        }
    }

    /// Leaves what a charged shot does to the space it crosses: rings spreading
    /// out, and sparks thrown to both sides like the wake of a ship.
    fn shed_wake(bullet: &Bullet, fx: &mut Effects, rng: &mut Rng) {
        let dir: Vec2 = bullet.vel.normalise();
        let side: Vec2 = Vec2::new(-dir.y, dir.x);
        let stern: Vec2 = bullet.pos - dir * (bullet.size * 0.8);
        fx.spawn_ring(stern, bullet.size * 0.9, bullet.color());

        for direction in [-1.0, 1.0] {
            let thrown: Vec2 = side * (direction * (70.0 + rng.unit() * 130.0)) - dir * (rng.unit() * 120.0);
            let color: Rgb = if rng.unit() < 0.4 {
                (255, 255, 255)
            } else {
                bullet.color()
            };
            fx.spawn_spark(stern, thrown, color, 0.45, 6.0);
        }
    }

    fn home_in(bullet: &mut Bullet, enemies: &[Enemy], dt: f32) {
        let target: Option<Vec2> = enemies
            .iter()
            .filter(|e: &&Enemy| !bullet.struck.contains(&e.id))
            .map(|e: &Enemy| e.pos - bullet.pos)
            .filter(|gap: &Vec2| gap.length() < HOMING_RANGE && gap.dot(bullet.vel) > 0.0)
            .min_by(|a: &Vec2, b: &Vec2| a.length_sq().total_cmp(&b.length_sq()));

        if let Some(gap) = target {
            let speed: f32 = bullet.vel.length();
            let turned: Vec2 = bullet.vel.lerp(gap.normalise() * speed, (dt * bullet.homing).min(1.0));
            if turned.length_sq() > 1.0 {
                bullet.vel = turned.normalise() * speed;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{
        arena::Arena,
        tests::{DT, add_enemy, empty_world, fly},
    };

    #[test]
    fn a_homing_shot_turns_towards_what_is_ahead_and_goes_on_past_what_it_missed() {
        let mut rng: Rng = Rng::new(1);
        let mut shot: Bullet = Bullet::new(WeaponType::Pulse, Vec2::ZERO, Vec2::X);
        shot.homing = 3.0;
        let ahead: Vec<Enemy> = vec![Enemy::new(1, EnemyKind::Skitter, Vec2::new(200.0, 80.0), 1, &mut rng)];
        let behind: Vec<Enemy> = vec![Enemy::new(2, EnemyKind::Skitter, Vec2::new(-60.0, 40.0), 1, &mut rng)];
        let before: Vec2 = shot.vel;

        World::home_in(&mut shot, &behind, DT);
        assert_eq!(shot.vel, before);
        World::home_in(&mut shot, &ahead, DT);
        assert!(shot.vel.y > 0.0 && (shot.vel.length() - before.length()).abs() < 1e-3);
    }

    /// A boss's wraith at `pos`, heading along `vel`.
    fn wraith(pos: Vec2, vel: Vec2) -> Bullet {
        Bullet {
            seeks: true,
            toughness: 2,
            ..Bullet::hostile(pos, vel, 10.0)
        }
    }

    #[test]
    fn a_wraith_speeds_up_but_cannot_turn_on_the_spot() {
        let mut world: World = empty_world();
        world.players[0].pos = Vec2::new(400.0, 400.0);
        world
            .bullets
            .push(wraith(Vec2::new(400.0, 200.0), Vec2::new(300.0, 0.0)));
        world.step_combat(DT, false);
        let vel: Vec2 = world.bullets[0].vel;
        assert!(vel.length() > 300.0);
        assert!(vel.y.atan2(vel.x).abs() <= SEEK_TURN * DT + 1e-4, "{vel:?}");
    }

    #[test]
    fn a_wraith_takes_three_shots_to_bring_down() {
        let mut world: World = empty_world();
        world.players[0].pos = Vec2::new(900.0, 900.0);
        world.bullets.push(wraith(Vec2::new(300.0, 300.0), Vec2::ZERO));
        for shot in 1..=3 {
            world
                .bullets
                .push(Bullet::new(WeaponType::Pulse, world.bullets[0].pos, Vec2::ZERO));
            world.step_combat(DT, false);
            let standing: bool = world.bullets.iter().any(|b: &Bullet| b.seeks);
            assert_eq!(standing, shot < 3, "shot {shot}");
        }
    }

    #[test]
    fn bullets_stop_at_walls_and_ricochet_once_upgraded() {
        for (bounces, survives) in [(0, false), (1, true)] {
            let mut world: World = empty_world();
            for _ in 0..bounces {
                world.players[0].loadout.grant(Upgrade::Rebound);
            }
            world.players[0].pos = Vec2::new(100.0, 190.0);
            world.shoot(0);
            fly(&mut world, 10);
            assert_eq!(!world.bullets.is_empty(), survives);
        }
    }

    #[test]
    fn the_fastest_bullet_never_skips_the_smallest_enemy() {
        for offset in 0..20 {
            let mut world: World = empty_world();
            world.players[0].pos = Vec2::new(100.0, 60.0);
            world.players[0].equip(WeaponType::Railgun);
            add_enemy(&mut world, EnemyKind::Spore, Vec2::new(400.0 + offset as f32 * 3.0, 60.0));
            world.shoot(0);
            for _ in 0..20 {
                world.step_combat(1.0 / 30.0, false);
                world.resolve_deaths();
            }
            assert!(world.enemies.is_empty(), "missed at offset {offset}");
        }
    }

    #[test]
    fn only_the_lance_goes_through_walls() {
        for (weapon, through) in [(WeaponType::Railgun, true), (WeaponType::Pulse, false)] {
            let mut world: World = empty_world();
            world.players[0].pos = Vec2::new(100.0, 190.0);
            world.players[0].equip(weapon);
            world.players[0].charge.level = 1.0;
            add_enemy(&mut world, EnemyKind::Skitter, Vec2::new(420.0, 190.0));
            world.release_charge(0);
            fly(&mut world, 60);
            assert_eq!(world.enemies.is_empty(), through, "{weapon:?}");
        }
    }

    #[test]
    fn a_singularity_drags_enemies_in() {
        let mut world: World = empty_world();
        world.players[0].pos = Vec2::new(100.0, 60.0);
        world.players[0].equip(WeaponType::Plasma);
        world.players[0].charge.level = 1.0;
        add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(300.0, 60.0));
        world.release_charge(0);
        world.step_combat(DT, false);
        assert!(world.enemies[0].vel.x < 0.0);
    }

    #[test]
    fn a_singularity_looks_the_same_at_any_frame_rate() {
        for rate in [30, 60, 144, 3000] {
            let mut world: World = empty_world();
            world.bullets.push(Bullet {
                well: true,
                pull: WELL_PULL,
                ..Bullet::new(WeaponType::Plasma, Vec2::new(100.0, 60.0), Vec2::ZERO)
            });
            for _ in 0..rate {
                world.step_wells(1.0 / rate as f32);
            }

            let sparks: usize = world.fx.particle_count();
            assert!(sparks.abs_diff(WELL_SPARKS as usize) < 150, "{sparks} at {rate} FPS");
        }
    }

    #[test]
    fn blades_that_dance_cut_all_around_their_ship_first_then_fly_where_it_aims_and_come_back() {
        let cut = |tricks: &[Upgrade]| -> (f32, f32, usize) {
            let mut world: World = empty_world();
            world.enemies.clear();
            world.arena = Arena::open();
            let ship: Vec2 = Vec2::new(900.0, 600.0);
            (world.players[0].pos, world.players[0].facing) = (ship, 0.0);
            world.players[0].arms.base = WeaponType::Needle;
            for trick in tricks {
                world.players[0].loadout.grant(*trick);
            }
            for spot in [Vec2::new(-72.0, 0.0), Vec2::new(0.0, 280.0)] {
                add_enemy(&mut world, EnemyKind::Behemoth, ship + spot);
                let foe: &mut Enemy = world.enemies.last_mut().unwrap();
                (foe.health, foe.max_health, foe.stun) = (1e6, 1e6, 99.0);
            }
            world
                .bullets
                .push(Bullet::hostile(ship - Vec2::X * 190.0, Vec2::X * 300.0, 5.0));
            world.players[0].charge.level = 1.0;
            world.release_charge(0);
            let blades: usize = world.bullets.iter().filter(|b: &&Bullet| b.friendly).count();
            world.players[0].facing = std::f32::consts::FRAC_PI_2;
            world.players[0].pos = ship + Vec2::X * 12.0;
            fly(&mut world, 1);
            world.players[0].pos = ship;
            fly(&mut world, (DANCE_TIME / DT) as usize - 2);
            let out: Vec2 = world
                .bullets
                .iter()
                .filter(|b: &&Bullet| b.orbit > 0.0)
                .map(|b: &Bullet| b.pos - ship)
                .fold(Vec2::ZERO, |sum: Vec2, gap: Vec2| sum + gap);
            assert!(out.length() < 1.0, "they keep apart evenly all round: {out:?}");
            let near: f32 = 1e6 - world.enemies[0].health;
            let early: f32 = 1e6 - world.enemies[1].health;
            fly(&mut world, 180);
            assert!(world.bullets.iter().all(|b: &Bullet| !b.friendly));
            (near, 1e6 - world.enemies[1].health - early, blades)
        };
        let (plain, dance): ((f32, f32, usize), (f32, f32, usize)) = (cut(&[]), cut(&[Upgrade::BladeDance]));
        assert_eq!((plain.0, plain.1, plain.2), (0.0, 0.0, dance.2));
        assert!(dance.0 > 0.0 && dance.1 > 0.0, "{dance:?}");
    }

    #[test]
    fn phase_blades_come_back_and_hit_on_the_way() {
        let mut world: World = empty_world();
        world.players[0].pos = Vec2::new(100.0, 60.0);
        world.players[0].arms.base = WeaponType::Needle;
        world.players[0].charge.level = 1.0;
        add_enemy(&mut world, EnemyKind::Warden, Vec2::new(300.0, 60.0));
        world.enemies[0].turn = PI;
        world.enemies[0].health = 100_000.0;
        world.release_charge(0);
        let start: f32 = world.enemies[0].health;
        let damage: f32 = world.bullets[1].damage;
        fly(&mut world, 70);
        assert!(start - world.enemies[0].health > damage * 1.5 || world.bullets.is_empty());
        assert!(world.bullets.iter().all(|b: &Bullet| !b.returns));
    }

    /// A world with a Sentinel at `(600, 600)` facing a line of tough, still foes
    /// 100 apart, holding `fusions`.
    fn disc_range(fusions: &[Upgrade]) -> World {
        let mut world: World = empty_world();
        world.enemies.clear();
        world.players[0].pos = Vec2::new(600.0, 600.0);
        world.players[0].facing = 0.0;
        world.players[0].arms.base = WeaponType::Disc;
        for fusion in fusions {
            world.players[0].loadout.grant(*fusion);
        }
        for k in 0..6 {
            add_enemy(
                &mut world,
                EnemyKind::Behemoth,
                Vec2::new(700.0 + 100.0 * k as f32, 600.0 + 20.0 * (k % 2) as f32),
            );
        }
        for enemy in &mut world.enemies {
            (enemy.health, enemy.max_health, enemy.stun) = (50_000.0, 50_000.0, 99.0);
        }
        world
    }

    fn hurt(world: &World) -> Vec<bool> {
        world.enemies.iter().map(|e: &Enemy| e.health < 50_000.0).collect()
    }

    #[test]
    fn a_shield_disc_goes_on_to_four_more_foes_and_back_to_be_caught_before_another() {
        let mut world: World = disc_range(&[]);
        world.shoot(0);
        assert_eq!(world.discs_out(0), 1);
        world.shoot(0);
        assert_eq!(world.discs_out(0), 1);
        let mut out: bool = true;
        for _ in 0..240 {
            fly(&mut world, 1);
            world.players[0].pos = Vec2::new(600.0, 600.0);
            for enemy in &mut world.enemies {
                enemy.vel = Vec2::ZERO;
            }
            out &= world.discs_out(0) > 0 || world.bullets.is_empty();
            if world.discs_out(0) == 0 {
                break;
            }
        }
        assert_eq!(hurt(&world), [true, true, true, true, true, false]);
        assert_eq!(world.discs_out(0), 0);
        assert!(out && world.players[0].shoot_cooldown <= 0.0);
    }

    #[test]
    fn a_saw_edged_disc_bites_a_foe_again_and_again_and_split_discs_fly_in_pairs() {
        let mut world: World = disc_range(&[Upgrade::SawEdge]);
        world.shoot(0);
        let mut bites: u32 = 0;
        let mut last: f32 = world.enemies[0].health;
        for _ in 0..30 {
            fly(&mut world, 1);
            bites += u32::from(world.enemies[0].health < last);
            last = world.enemies[0].health;
        }
        assert!(bites >= 3, "{bites}");

        let mut world: World = disc_range(&[Upgrade::SplitDisc]);
        world.shoot(0);
        assert_eq!(world.discs_out(0), 2);
        assert!(
            world
                .bullets
                .iter()
                .all(|b: &Bullet| b.size < WeaponType::Disc.stats().size)
        );
    }

    #[test]
    fn a_lance_leaves_a_glowing_cut_through_rock_and_a_phased_shot_ripples_its_face() {
        use crate::gfx::effects::Fx;

        let shoot = |weapon: WeaponType, phased: bool| -> Vec<Fx> {
            let mut world: World = empty_world();
            world.enemies.clear();
            world.fx.record();
            world.players[0].pos = Vec2::new(100.0, 190.0);
            world.players[0].facing = 0.0;
            world.players[0].arms.base = weapon;
            if phased {
                world.players[0].loadout.grant(Upgrade::Phased);
                world.shoot(0);
            } else {
                world.players[0].charge.level = 1.0;
                world.release_charge(0);
            }
            fly(&mut world, 30);
            world.fx.take_recorded()
        };
        let lance: Vec<Fx> = shoot(WeaponType::Railgun, false);
        assert!(lance.iter().filter(|f: &&Fx| matches!(f, Fx::Scar { .. })).count() > 3);
        assert!(!lance.iter().any(|f: &Fx| matches!(f, Fx::Ripple { .. })));

        let phased: Vec<Fx> = shoot(WeaponType::Echo, true);
        assert!(phased.iter().filter(|f: &&Fx| matches!(f, Fx::Ripple { .. })).count() >= 2);
        assert!(!phased.iter().any(|f: &Fx| matches!(f, Fx::Scar { .. })));
    }

    #[test]
    fn phase_blades_turn_back_at_a_wall_instead_of_going_through_it() {
        let mut world: World = empty_world();
        world.enemies.clear();
        world.players[0].pos = Vec2::new(100.0, 190.0);
        world.players[0].facing = 0.0;
        world.players[0].arms.base = WeaponType::Needle;
        world.players[0].charge.level = 1.0;
        world.release_charge(0);
        assert!(!world.bullets.is_empty());
        let mut came_back: bool = false;
        for _ in 0..90 {
            fly(&mut world, 1);
            world.players[0].pos = Vec2::new(100.0, 190.0);
            assert!(world.bullets.iter().all(|b: &Bullet| !world.arena.solid_at(b.pos)));
            came_back |= world.bullets.iter().any(|b: &Bullet| b.back);
        }
        assert!(came_back);
    }

    #[test]
    fn phase_blades_find_their_way_back_however_far_the_ship_warped() {
        let mut world: World = empty_world();
        world.players[0].pos = Vec2::new(300.0, 300.0);
        world.players[0].arms.base = WeaponType::Needle;
        world.players[0].charge.level = 1.0;
        world.release_charge(0);
        let blades: usize = world.bullets.len();
        assert!(blades > 0);

        fly(&mut world, 35);
        world.players[0].pos = Vec2::new(1700.0, 1000.0);
        for _ in 0..400 {
            if world.bullets.is_empty() {
                break;
            }
            fly(&mut world, 1);
            let ship: Vec2 = world.players[0].pos;
            for blade in world.bullets.iter().filter(|b: &&Bullet| b.back) {
                assert!(blade.vel.normalise().dot((ship - blade.pos).normalise()) > 0.99);
            }
        }
        assert!(world.bullets.is_empty(), "{} blades never came back", world.bullets.len());
    }
}
