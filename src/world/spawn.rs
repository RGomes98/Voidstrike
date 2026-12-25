//! Where enemies come from: the spots they come in at, their portals, the
//! pillars, eggs and pylons bosses call up, and asteroids.

use super::*;

impl World {
    /// A random open cell, neither on top of a ship nor far from the action.
    /// Somewhere close all around a ship, for an ambush, or else anywhere free.
    fn ambush_spot(&mut self) -> Vec2 {
        let Some(pilot) = self.random_ship() else {
            return self.free_spot();
        };
        let ship: Vec2 = self.players[pilot].pos;
        for _ in 0..12 {
            let spot: Vec2 = ship + from_angle(self.rng.unit() * TAU) * AMBUSH_RING;
            let edge: Vec2 = crate::common::ARENA_SIZE;
            let inside: bool = (0.0..edge.x).contains(&spot.x) && (0.0..edge.y).contains(&spot.y);
            if inside && !self.arena.blocked(spot, CELL) {
                return spot;
            }
        }
        self.free_spot()
    }

    pub(super) fn free_spot(&mut self) -> Vec2 {
        let ship: Vec2 = self.random_ship().map_or_else(center, |i: usize| self.players[i].pos);
        let ships: Vec<Vec2> = self.ships();
        let spots: Vec<Vec2> = self
            .arena
            .cells(false)
            .filter(|cell: &Vec2| (SPAWN_MIN_DISTANCE..SPAWN_MAX_DISTANCE).contains(&(*cell - ship).length()))
            .filter(|cell: &Vec2| ships.iter().all(|s: &Vec2| (*cell - *s).length() >= SPAWN_MIN_DISTANCE))
            .collect();
        if spots.is_empty() {
            center()
        } else {
            spots[self.rng.index(spots.len())]
        }
    }

    /// A random open cell within `reach` of `pos`, if there is one.
    pub(super) fn spot_around(&mut self, pos: Vec2, reach: (f32, f32)) -> Option<Vec2> {
        let spots: Vec<Vec2> = self
            .arena
            .cells(false)
            .filter(|cell: &Vec2| (reach.0..reach.1).contains(&(*cell - pos).length()))
            .collect();
        (!spots.is_empty()).then(|| spots[self.rng.index(spots.len())])
    }

    pub(super) fn step_spawns(&mut self, dt: f32, trail_due: bool) {
        self.arrivals.spawn_timer -= dt;
        if self.arrivals.spawn_timer <= 0.0
            && self.enemies.len() + self.portals.len() < self.max_alive()
            && let Some(kind) = self.arrivals.queue.pop()
        {
            self.arrivals.spawn_timer = if self.event == WaveEvent::Swarm {
                SPAWN_INTERVAL / 2.0
            } else {
                SPAWN_INTERVAL
            };
            self.open_portal(kind);
            self.cue(Cue::Portal);
        }

        let paces: Paces = self.paces();
        for portal in &mut self.portals {
            portal.timer -= dt * paces.at(portal.pos);
            if trail_due {
                let angle: f32 = self.rng.unit() * TAU;
                self.fx.spawn_inflow(portal.pos, 70.0, angle, portal.kind.stats().color);
            }
        }

        while let Some(index) = self.portals.iter().position(|p: &Portal| p.timer <= 0.0) {
            let portal: Portal = self.portals.swap_remove(index);
            let color: Rgb = portal.kind.stats().color;
            self.burst(portal.pos, color, 18, 220.0, 0.4, 6.0);
            self.fx.spawn_ring(portal.pos, 60.0, color);
            self.spawn(portal.kind, portal.pos);
        }
    }

    /// How many enemies may be around at once.
    pub(super) fn max_alive(&self) -> usize {
        let extra: usize = if self.ruled_by(Rule::Swarm) { SWARM_EXTRA } else { 0 };
        self.event.max_alive(self.wave) + extra
    }

    pub(super) fn open_portal(&mut self, kind: EnemyKind) {
        let pos: Vec2 = match self.event {
            WaveEvent::Ambush => self.ambush_spot(),
            _ => self.free_spot(),
        };
        self.portals.push(Portal {
            pos,
            kind,
            timer: SPAWN_WARNING,
        });
    }

    pub(super) fn spawn(&mut self, kind: EnemyKind, pos: Vec2) {
        let mut enemy: Enemy = Enemy::new(self.next_id, kind, pos, self.wave, &mut self.rng);
        let common: bool = !kind.is_boss() && !kind.is_rooted();
        if self.event == WaveEvent::Elite || (common && self.rng.unit() < elite_chance(self.wave)) {
            enemy.promote();
        }
        if common && self.ruled_by(Rule::Swarm) {
            enemy.sicken(SWARM_HEALTH);
        }
        enemy.hasten(FRENZY * self.mutated(Mutation::Frenzy));
        enemy.sicken(1.0 + CREW_HEALTH * self.extra_ships());
        if kind.is_boss() && self.guard.is_some() {
            enemy.guard = self.guard;
        }
        if kind.is_boss() {
            let rules: Vec<Rule> = self.rules().to_vec();
            enemy.attacks = boss::draft(kind, enemy.guard, (self.wild(), &rules), &mut self.rng);
            enemy.sicken(boss_health(self.wild(), self.wave, enemy.attacks.len()));
        }

        let pylons: usize = if kind == EnemyKind::Nemesis {
            FINAL_PYLONS
        } else {
            PYLONS
        };
        let guarded: bool = enemy.needs_pylons();
        self.next_id += 1;
        self.enemies.push(enemy);
        if guarded {
            self.raise_pylons(pylons);
        }
        let twins: usize = self
            .enemies
            .iter()
            .filter(|e: &&Enemy| e.kind == EnemyKind::Twin)
            .count();
        if kind == EnemyKind::Twin && twins == 1 {
            self.spawn(kind, pos + Vec2::X * TWIN_APART);
        }
    }

    /// Puts up the pylons that make a boss untouchable.
    pub(super) fn raise_pylons(&mut self, count: usize) {
        for _ in 0..count {
            let pos: Vec2 = self.free_spot();
            self.burst(pos, EnemyKind::Pylon.stats().color, 24, 260.0, 0.6, 8.0);
            self.spawn(EnemyKind::Pylon, pos);
        }
        self.count_wards();
    }

    /// Lays eggs around a hive at `pos`, as many as it can look after.
    pub(super) fn lay_eggs(&mut self, pos: Vec2, count: u32) {
        let laid: u32 = self
            .enemies
            .iter()
            .filter(|e: &&Enemy| e.kind == EnemyKind::Egg)
            .count() as u32;
        for _ in 0..count.min(MAX_EGGS.saturating_sub(laid)) {
            if let Some(spot) = self.spot_around(pos, EGG_REACH) {
                self.fx.spawn_beam(pos, spot, EnemyKind::Egg.stats().color);
                self.spawn(EnemyKind::Egg, spot);
            }
        }
    }

    /// Tells the bosses how much there is to protect them.
    pub(super) fn count_wards(&mut self) {
        let wards: u32 = self
            .enemies
            .iter()
            .filter(|e: &&Enemy| e.kind.is_rooted() && !e.barrier)
            .count() as u32;
        for boss in self.enemies.iter_mut().filter(|e: &&mut Enemy| e.kind.is_boss()) {
            boss.wards = wards;
        }
    }

    pub(super) fn step_asteroids(&mut self, dt: f32, trail_due: bool) {
        self.arrivals.asteroid_timer -= dt;
        let fighting: bool = !self.wave_clearing();
        if self.event == WaveEvent::Asteroids && fighting && self.arrivals.asteroid_timer <= 0.0 {
            self.arrivals.asteroid_timer = ASTEROID_INTERVAL;
            let away: Vec2 = Vec2::new(self.rng.signed(), self.rng.signed()) * 380.0;
            let ship: Vec2 = self.random_ship().map_or_else(center, |i: usize| self.players[i].pos);
            self.asteroids.push(Asteroid {
                pos:   ship + away,
                timer: ASTEROID_WARNING,
            });
        }

        let paces: Paces = self.paces();
        for asteroid in &mut self.asteroids {
            asteroid.timer -= dt * paces.at(asteroid.pos);
            if trail_due {
                let scatter: Vec2 = Vec2::new(self.rng.signed(), self.rng.signed());
                let start: Vec2 = asteroid.in_flight() + Asteroid::TRAIL * 30.0 + scatter * 12.0;
                let drift: Vec2 = Asteroid::TRAIL * 90.0 + scatter * 70.0;
                self.fx.spawn_spark(start, drift, EXHAUST_COLOR, 0.7, 7.0);
            }
        }
        while let Some(index) = self.asteroids.iter().position(|m: &Asteroid| m.timer <= 0.0) {
            let asteroid: Asteroid = self.asteroids.swap_remove(index);
            self.blasts.push(Blast {
                pos:           asteroid.pos,
                radius:        BLAST_RADIUS * 0.8,
                enemy_damage:  BURSTER_ENEMY_DAMAGE,
                player_damage: ASTEROID_DAMAGE,
                color:         (190, 130, 90),
                owner:         None,
                burn:          Burn::Meteor,
                weapon:        None,
                heavy:         false,
            });
        }
    }
}
