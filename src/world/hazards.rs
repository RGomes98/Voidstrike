//! What the map does on its own: its rules, black holes, mines, storms and
//! the warnings before a hazard lands, and the pickups lying about.

use super::*;

impl World {
    /// Runs whatever the sector is known for.
    pub(super) fn step_rules(&mut self, dt: f32) {
        if self.wave_clearing() {
            return;
        }
        self.step_hole(dt);
        if self.ruled_by(Rule::Mines) || !self.perils.mines.is_empty() {
            self.step_mines(dt);
        }
        if self.ruled_by(Rule::Storm) {
            self.step_storm(dt);
        }
    }

    /// Pulls everything but bosses, what is stuck and enemies behind walls into the
    /// black hole, and grinds down whatever gets there. An enemy pulled through a wall
    /// would be pinned to it for good.
    fn step_hole(&mut self, dt: f32) {
        let Some(hole) = self.perils.hole else { return };
        let pull = |pos: Vec2| -> Vec2 {
            let gap: Vec2 = hole - pos;
            let near: f32 = (1.0 - gap.length() / HOLE_REACH).max(0.0);
            gap.normalise() * (HOLE_PULL * near.sqrt()).min(gap.length() / dt.max(0.001))
        };
        let inside = |pos: Vec2| -> bool { (pos - hole).length() < HOLE_CORE };

        let paces: Paces = self.paces();
        for player in self.players.iter_mut().filter(|p: &&mut Player| p.alive()) {
            let drawn: Vec2 = pull(player.pos) * (dt * paces.at_big(player.pos));
            player.pos = self.arena.slide(player.pos, PLAYER_SIZE, drawn).pos;
        }
        for enemy in &mut self.enemies {
            let shielded: bool = !self.arena.clear_path(enemy.pos, hole, enemy.kind.stats().size);
            if enemy.kind.is_boss() || enemy.kind.is_rooted() || shielded {
                continue;
            }
            let close: bool = (hole - enemy.pos).length() < HOLE_GRASP;
            let drawn: Vec2 = pull(enemy.pos);
            let most: f32 = enemy.kind.stats().speed * HOLE_LEEWAY;
            let eased: f32 = if close {
                1.0
            } else {
                (most / drawn.length().max(1.0)).min(1.0)
            };
            enemy.shift(&self.arena, drawn * (eased * dt * paces.at(enemy.pos)));
            if inside(enemy.pos) {
                enemy.hurt(enemy.max_health * HOLE_GRIND * dt, hole);
            }
        }
        for bullet in &mut self.bullets {
            bullet.vel += pull(bullet.pos) * (2.0 * dt);
            bullet.destroyed |= inside(bullet.pos);
        }
        for pilot in 0..self.players.len() {
            if inside(self.players[pilot].pos) {
                self.scorch(pilot, HOLE_DAMAGE, paces.at_big(self.players[pilot].pos));
            }
        }
    }

    /// Puts a mine somewhere out of every ship's way, if there is room for it.
    pub(super) fn lay_mine(&mut self) {
        let Some(ship) = self.random_ship() else { return };
        let Some(spot) = self.spot_around(self.players[ship].pos, (SPAWN_MIN_DISTANCE, f32::MAX)) else {
            return;
        };
        let clear: bool = self
            .ships()
            .iter()
            .all(|s: &Vec2| (*s - spot).length() >= SPAWN_MIN_DISTANCE);
        if clear
            && self
                .perils
                .mines
                .iter()
                .all(|m: &Vec2| (*m - spot).length() > 2.0 * CELL)
        {
            self.perils.mines.push(spot);
        }
    }

    /// Sets off the mines something runs into, and lays others in their place.
    fn step_mines(&mut self, dt: f32) {
        self.perils.mine_timer -= dt;
        if self.perils.mine_timer <= 0.0 && self.ruled_by(Rule::Mines) {
            self.perils.mine_timer = MINE_INTERVAL;
            if self.perils.mines.len() < MINES {
                self.lay_mine();
            }
        }

        let ships: Vec<Vec2> = self.ships();
        let bullets: &mut Vec<Bullet> = &mut self.bullets;
        let touched = |mine: &mut Vec2| -> bool {
            let shot: Option<&mut Bullet> = bullets
                .iter_mut()
                .find(|b: &&mut Bullet| !b.well && squares_overlap(b.pos, b.size, *mine, MINE_SIZE));
            let hit: bool = shot.is_some();
            if let Some(bullet) = shot {
                bullet.destroyed |= bullet.pierce == 0;
            }
            hit || ships
                .iter()
                .any(|s: &Vec2| squares_overlap(*s, PLAYER_SIZE, *mine, MINE_SIZE))
        };
        let spent: Vec<Vec2> = self.perils.mines.extract_if(.., touched).collect();
        for mine in spent {
            self.set_off(mine);
        }
    }

    pub(super) fn set_off(&mut self, mine: Vec2) {
        self.blasts.push(Blast {
            pos:           mine,
            radius:        BLAST_RADIUS,
            enemy_damage:  MINE_DAMAGE.1 * toughness(self.wave),
            player_damage: MINE_DAMAGE.0,
            color:         EXHAUST_COLOR,
            owner:         None,
            burn:          Burn::Fire,
            weapon:        None,
            heavy:         false,
        });
    }

    /// Calls lightning down, half of it where the ship is headed.
    fn step_storm(&mut self, dt: f32) {
        self.perils.storm_timer -= dt;
        if self.perils.storm_timer > 0.0 {
            return;
        }

        self.perils.storm_timer = STORM_INTERVAL;
        let Some(ship) = self.random_ship() else { return };
        let jitter: Vec2 = Vec2::new(self.rng.signed(), self.rng.signed()) * 60.0;
        let away: Vec2 = from_angle(self.rng.unit() * TAU) * (150.0 + 350.0 * self.rng.unit());
        let (pos, vel): (Vec2, Vec2) = (self.players[ship].pos, self.players[ship].vel);
        for pos in [pos + vel * 0.4 + jitter, pos + away] {
            self.hazards.push(Hazard {
                pos,
                timer: STORM_WARNING,
                lead: STORM_WARNING,
                radius: STORM_RADIUS,
                damage: (STORM_DAMAGE.0, STORM_DAMAGE.1 * toughness(self.wave)),
                strike: Strike::Bolt,
            });
        }
    }

    pub(super) fn step_hazards(&mut self, dt: f32) {
        let paces: Paces = self.paces();
        for hazard in &mut self.hazards {
            hazard.timer -= dt * paces.at(hazard.pos);
        }

        let due: Vec<Hazard> = self.hazards.extract_if(.., |h: &mut Hazard| h.timer <= 0.0).collect();
        for hazard in due {
            let (color, burn): (Rgb, Burn) = match hazard.strike {
                Strike::Bolt => (BOLT_COLOR, Burn::Fire),
                Strike::Exhaust => (EXHAUST_COLOR, Burn::Fire),
                Strike::Rift => (RIFT_COLOR, Burn::Rift),
            };
            match hazard.strike {
                Strike::Bolt => self.fx.spawn_strike(hazard.pos, color),
                Strike::Rift => {
                    let big: f32 = hazard.radius / RIFT_RADIUS;
                    self.fx.add_shake(6.0 * big);
                }
                Strike::Exhaust => {}
            }
            self.blasts.push(Blast {
                pos: hazard.pos,
                radius: hazard.radius,
                enemy_damage: hazard.damage.1,
                player_damage: hazard.damage.0,
                color,
                owner: None,
                burn,
                weapon: None,
                heavy: hazard.strike == Strike::Rift,
            });
        }
    }

    /// The next weapon to appear. Those the player has invested in come up more.
    pub(super) fn pick_weapon(&mut self) -> WeaponType {
        let mut pool: Vec<WeaponType> = Vec::new();
        for weapon in WeaponType::PICKUPS {
            let odds: usize = if self.players.iter().any(|p: &Player| p.loadout.invested_in(weapon)) {
                3
            } else {
                1
            };
            pool.extend(std::iter::repeat_n(weapon, odds));
        }
        pool[self.rng.index(pool.len())]
    }

    /// What is odd about the next one of `weapon`. There is nothing odd about those
    /// in known space.
    pub(super) fn pick_quirk(&mut self, weapon: WeaponType) -> Option<Quirk> {
        self.voyage.as_ref()?;
        let usual: Bullet = self.plain_shot(0, weapon, Vec2::ZERO, Vec2::X);
        Quirk::random(&usual, &mut self.rng)
    }

    /// How many shots the weapon carried besides the ship's own holds.
    pub fn room(&self, pilot: usize) -> f32 {
        let left: f32 = self.players[pilot]
            .arms
            .quirk
            .map_or(1.0, |quirk: Quirk| quirk.share(Flaw::Ammo));
        self.players[pilot]
            .arms
            .special
            .map_or(0.0, |weapon: WeaponType| self.players[pilot].loadout.ammo(weapon) * left)
    }

    pub(super) fn step_pickups(&mut self, dt: f32) {
        self.arrivals.weapon_timer -= dt;
        let lying: bool = self
            .pickups
            .iter()
            .any(|p: &Pickup| matches!(p.kind, PickupKind::Weapon(_)));
        let due: bool = self.arrivals.weapon_timer <= 0.0;
        if due {
            self.arrivals.weapon_timer = WEAPON_PICKUP_INTERVAL;
        }
        if due && !lying {
            let weapon: WeaponType = self.pick_weapon();
            let quirk: Option<Quirk> = self.pick_quirk(weapon);
            let pos: Vec2 = self.free_spot();
            self.burst(pos, weapon.color(), 20, 150.0, 0.5, 4.0);
            self.pickups.push(Pickup {
                pos,
                kind: PickupKind::Weapon(weapon),
                life: WEAPON_PICKUP_LIFE,
                quirk,
            });
        }

        let tractors: Vec<(Vec2, f32)> = self
            .players
            .iter()
            .filter(|p: &&Player| p.alive())
            .map(|p: &Player| (p.pos, p.loadout.tractor_range()))
            .collect();
        for pickup in &mut self.pickups {
            pickup.life -= dt;
            let pull: Option<Vec2> = tractors
                .iter()
                .map(|&(pos, reach): &(Vec2, f32)| (pos - pickup.pos, reach))
                .filter(|&(gap, reach): &(Vec2, f32)| gap.length() < reach)
                .map(|(gap, _): (Vec2, f32)| gap)
                .min_by(|a: &Vec2, b: &Vec2| a.length_sq().total_cmp(&b.length_sq()));
            if let Some(gap) = pull {
                pickup.pos += gap.normalise() * (360.0 * dt).min(gap.length());
            }
        }
        self.pickups.retain(|p: &Pickup| p.life > 0.0);

        for pilot in 0..self.players.len() {
            let ship: Vec2 = self.players[pilot].pos;
            let touching = |p: &Pickup| -> bool { squares_overlap(p.pos, PICKUP_SIZE, ship, PLAYER_SIZE) };
            while self.players[pilot].alive()
                && let Some(index) = self.pickups.iter().position(touching)
            {
                let pickup: Pickup = self.pickups.swap_remove(index);
                self.collect(pilot, &pickup);
            }
        }
    }

    pub(super) fn collect(&mut self, pilot: usize, pickup: &Pickup) {
        let color: Rgb = pickup.color();
        match pickup.kind {
            PickupKind::Heal => {
                self.heal(pilot, HEAL_AMOUNT);
                self.fx.spawn_popup(pickup.pos, format!("+{HEAL_AMOUNT}"), color);
                self.cue(Cue::Heal);
            }
            PickupKind::Weapon(weapon) => {
                self.players[pilot].equip(weapon);
                self.players[pilot].arms.quirk = pickup.quirk;
                self.players[pilot].arms.ammo = self.room(pilot);
                self.players[pilot].shoot_cooldown = 0.0;
                let name: String = match pickup.quirk {
                    Some(quirk) => format!("{} {}", quirk.perk.name(), weapon.name()),
                    None => weapon.name().into(),
                };
                self.fx.spawn_popup(pickup.pos, name, color);
                self.cue(Cue::Pickup);
            }
        }

        self.burst(pickup.pos, color, 30, 350.0, 0.6, 8.0);
        self.fx.spawn_ring(pickup.pos, 60.0, color);
        if self.players[pilot].loadout.holds(Relic::ScrapShield) {
            self.players[pilot].aegis.up = true;
        }
        if matches!(pickup.kind, PickupKind::Weapon(_)) && self.players[pilot].loadout.holds(Relic::HairTrigger) {
            self.fire_at_once(pilot, 1.0);
        }
    }
}
