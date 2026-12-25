//! Each ship's step: its weapons and charge, its ability, its relics and the
//! copies and wrecks it leaves.

use super::*;

impl World {
    /// Fires the charged shot of the weapon in hand for nothing, as if charged to
    /// `charge`, leaving whatever charge the ship had as it was.
    pub(super) fn fire_at_once(&mut self, pilot: usize, charge: f32) {
        let player: &mut Player = &mut self.players[pilot];
        let kept: (f32, f32, f32, bool) =
            (player.charge.level, player.charge.rest, player.arms.ammo, player.charge.spare);
        player.charge.level = charge;
        player.charge.spare = false;
        self.release_charge(pilot);
        let player: &mut Player = &mut self.players[pilot];
        (player.charge.level, player.charge.rest, player.arms.ammo, player.charge.spare) = kept;
    }

    /// Counts down to what a ship does over again by itself: a lamprey's pulse, and
    /// a charged shot.
    fn step_repeats(&mut self, pilot: usize, dt: f32) {
        if let Some((charge, left)) = self.players[pilot].deja {
            self.players[pilot].deja = Some((charge, left - dt));
            if left <= dt {
                self.fire_at_once(pilot, charge);
                self.players[pilot].deja = None;
            }
        }
    }

    /// Switches between the ship's own weapon and the one carried besides it.
    pub(super) fn swap_weapon(&mut self, pilot: usize) {
        if self.players[pilot].arms.special.is_some() {
            self.players[pilot].arms.drawn = !self.players[pilot].arms.drawn;
            self.cue(Cue::Swap);
        }
    }

    pub(super) fn step_player(&mut self, pilot: usize, dt: f32, input: &PlayerInput, trail_due: bool) {
        let player: &mut Player = &mut self.players[pilot];
        player.shoot_cooldown -= dt;
        player.invulnerable = (player.invulnerable - dt).max(0.0);
        player.warp.ambush = (player.warp.ambush - dt).max(0.0);
        player.charge.rest = (player.charge.rest - dt).max(0.0);
        player.rush = (player.rush - dt).max(0.0);
        player.mouth.gulp = (player.mouth.gulp - dt * 4.0).max(0.0);
        player.warp.echo = (player.warp.echo - dt).max(0.0);
        player.warp.harvest = (player.warp.harvest - dt).max(0.0);
        player.mouth.gorged = (player.mouth.gorged - dt).max(0.0);
        player.warp.unseen.1 = (player.warp.unseen.1 - dt).max(0.0);
        player.scorched = (player.scorched - dt).max(0.0);
        player.rewind.wounds.retain_mut(|wound: &mut (f32, f32)| {
            wound.1 -= dt;
            wound.1 > 0.0
        });
        let resting: bool = player.rewind.rest > 0.0;
        player.rewind.rest = (player.rewind.rest - dt).max(0.0);
        if resting && player.rewind.rest == 0.0 {
            let above: Vec2 = player.pos - Vec2::Y * 40.0;
            let color: Rgb = self.ship_color(pilot);
            self.fx.spawn_popup(above, "REWIND READY".into(), color);
        }
        self.step_repeats(pilot, dt);
        let player: &mut Player = &mut self.players[pilot];

        if let Some(aim) = input.aim
            && (aim - player.pos).length_sq() > 1.0
        {
            player.facing = (aim.y - player.pos.y).atan2(aim.x - player.pos.x);
            player.sight = (aim - player.pos).length();
        }

        let dir: Vec2 = input.direction.normalise();
        self.players[pilot].thrust = dir;
        self.step_ability(pilot, dt, dir, input.ability);
        self.step_charge(pilot, dt, input.charge, trail_due);
        self.step_aegis(pilot, dt);
        self.step_drones(pilot, dt);

        let faster: f32 = match self.players[pilot].loadout.ship {
            _ if !self.players[pilot].ability.active => 1.0,
            Ship::Chrono | Ship::Lamprey => 1.0,
            Ship::Bulwark => GUARD_SPEED,
            _ => BOOST_SPEED,
        };
        let rushing: f32 = if self.players[pilot].rush > 0.0 {
            RUSH_SPEED
        } else {
            1.0
        };
        let speed: f32 =
            self.players[pilot].loadout.ship.stats().speed * faster * rushing * self.players[pilot].share(Flaw::Speed);
        self.step_boost_relics(pilot, trail_due);
        self.bend_shots(pilot, dt);
        let grip: f32 = if self.ruled_by(Rule::Ice) { ICE_GRIP } else { GRIP };
        self.players[pilot].vel = self.players[pilot].vel.lerp(dir * speed, (dt * grip).min(1.0));
        if input.shoot && self.players[pilot].shoot_cooldown <= 0.0 && !self.players[pilot].charging() {
            self.shoot(pilot);
        }

        let player: &mut Player = &mut self.players[pilot];
        let slide: Slide = self.arena.slide(player.pos, PLAYER_SIZE, player.vel * dt);
        player.pos = slide.pos;
        if slide.hit_x {
            player.vel.x *= -0.3;
        }
        if slide.hit_y {
            player.vel.y *= -0.3;
        }

        if trail_due && dir != Vec2::ZERO {
            self.exhaust(pilot, dir);
        }
    }

    /// Has a boosting vanguard leave fire behind, and wipe out the shots it flies
    /// through, if relics say so.
    fn step_boost_relics(&mut self, pilot: usize, trail_due: bool) {
        let player: &Player = &self.players[pilot];
        if !player.ability.active || player.loadout.ship != Ship::Vanguard {
            return;
        }
        let pos: Vec2 = player.pos;
        if trail_due && player.loadout.holds(Relic::CometTrail) {
            self.embers.push((pos, EMBER_LIFE, pilot));
        }
        if player.loadout.holds(Relic::Slipstream) {
            let wiped: Vec<Bullet> = self
                .bullets
                .extract_if(.., |b: &mut Bullet| {
                    !b.friendly && !b.charged && (b.pos - pos).length() < SLIPSTREAM_REACH
                })
                .collect();
            for bullet in wiped {
                self.fx
                    .spawn_spark(bullet.pos, bullet.vel * -0.3, self.ship_color(pilot), 0.3, 5.0);
            }
        }
    }

    /// Turns the enemy shots around a ship a little away from it, or into its
    /// shield, if relics say so.
    pub(super) fn bend_shots(&mut self, pilot: usize, dt: f32) {
        let player: &Player = &self.players[pilot];
        let draws: bool = player.ability.active && player.loadout.holds(Relic::LightningRod);
        let (reach, turn): (f32, f32) = match draws {
            true => (ROD_REACH, ROD_TURN),
            false if player.loadout.holds(Relic::Lodestone) => (LODESTONE_REACH, -LODESTONE_TURN),
            false => return,
        };
        let pos: Vec2 = player.pos;
        for bullet in self.bullets.iter_mut().filter(|b: &&mut Bullet| !b.friendly) {
            let gap: Vec2 = pos - bullet.pos;
            let ahead: f32 = bullet.vel.x * gap.x + bullet.vel.y * gap.y;
            if gap.length() > reach || (ahead <= 0.0 && !draws) {
                continue;
            }
            let across: f32 = bullet.vel.x * gap.y - bullet.vel.y * gap.x;
            let side: f32 = if across < 0.0 { -1.0 } else { 1.0 };
            let most: f32 = if draws { across.abs().atan2(ahead) } else { PI };
            let angle: f32 = bullet.vel.y.atan2(bullet.vel.x) + side * (turn * dt).min(most);
            bullet.vel = from_angle(angle) * bullet.vel.length();
        }
    }

    /// Flies the copies of ships beside them until they fade, but for those of a
    /// chrono, which stay where it left them, aiming at what it does.
    pub(super) fn step_wings(&mut self, dt: f32) {
        for wing in &mut self.wings {
            let leader: &Player = &self.players[wing.owner];
            let dir: Vec2 = from_angle(leader.facing);
            if leader.loadout.ship == Ship::Chrono {
                let aim: Vec2 = leader.pos + dir * leader.sight.max(COPY_SIGHT);
                wing.facing = (aim.y - wing.pos.y).atan2(aim.x - wing.pos.x);
                wing.timer = if leader.alive() { wing.timer - dt } else { 0.0 };
                continue;
            }
            let place: Vec2 = leader.pos + Vec2::new(-dir.y, dir.x) * WING_SIDE - dir * 18.0;
            wing.pos = wing.pos.lerp(place, (dt * 9.0).min(1.0));
            wing.facing = leader.facing;
            wing.timer = if leader.alive() { wing.timer - dt } else { 0.0 };
        }
        self.wings.retain(|w: &Decoy| w.timer > 0.0);
    }

    /// Where the rock circling a ship is, if it has one.
    pub fn satellite(&self, pilot: usize) -> Option<Vec2> {
        let player: &Player = &self.players[pilot];
        let circled: bool = player.alive() && player.loadout.holds(Relic::Satellite);
        circled.then(|| player.pos + from_angle(self.time * SATELLITE_SPIN) * SATELLITE_ORBIT)
    }

    /// Hurts and shoves aside whatever the rocks circling ships touch.
    pub(super) fn step_satellites(&mut self, dt: f32) {
        for pilot in 0..self.players.len() {
            let Some(rock) = self.satellite(pilot) else { continue };
            let damage: f32 = SATELLITE_DAMAGE * self.damage_multiplier(pilot) * dt;
            let mut dealt: f32 = 0.0;
            for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| !e.illusion) {
                let gap: Vec2 = enemy.pos - rock;
                if gap.length() > SATELLITE_SIZE + enemy.kind.stats().size / 2.0 {
                    continue;
                }
                let before: f32 = enemy.health.max(0.0);
                if enemy.hurt(damage, rock) {
                    enemy.flash = 0.05;
                    enemy.slayer = pilot;
                    dealt += before - enemy.health.max(0.0);
                }
                if !enemy.kind.is_boss() {
                    enemy.vel += gap.normalise() * (SATELLITE_PUSH * dt);
                }
            }
            self.credit(pilot, None, dealt);
        }
    }

    /// Stops every enemy but bosses for a ship low on hull, once a wave.
    pub(super) fn turn_hourglass(&mut self, pilot: usize) {
        let player: &mut Player = &mut self.players[pilot];
        let low: bool = player.alive() && player.health < player.loadout.max_health() * HOURGLASS_HULL;
        if !low || !player.hourglass || !player.loadout.holds(Relic::Hourglass) {
            return;
        }
        player.hourglass = false;
        let pos: Vec2 = player.pos;
        for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| !e.kind.is_boss()) {
            enemy.stun = enemy.stun.max(HOURGLASS_TIME);
        }
        self.fx.spawn_wave(pos, HOURGLASS_WAVE, 0.7, HOURGLASS_COLOR);
        self.fx
            .spawn_popup(pos - Vec2::Y * 50.0, "HOURGLASS!".into(), HOURGLASS_COLOR);
    }

    /// Burns whatever stands in fire left by a boost, and the fire out.
    pub(super) fn step_embers(&mut self, dt: f32) {
        for ember in &mut self.embers {
            ember.1 -= dt;
        }
        self.embers.retain(|e: &(Vec2, f32, usize)| e.1 > 0.0);
        let mut burnt: Vec<(usize, f32)> = Vec::new();
        for &(pos, _, owner) in &self.embers {
            let damage: f32 = EMBER_DAMAGE * self.might(owner) * dt;
            for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| !e.illusion) {
                if (enemy.pos - pos).length() < EMBER_REACH + enemy.kind.stats().size / 2.0 {
                    let before: f32 = enemy.health.max(0.0);
                    if enemy.hurt(damage, pos) {
                        enemy.slayer = owner;
                        enemy.burn = enemy.burn.max(0.5);
                        burnt.push((owner, before - enemy.health.max(0.0)));
                    }
                }
            }
        }
        for (owner, dealt) in burnt {
            self.credit(owner, None, dealt);
        }
    }

    /// Hurts whatever comes between two allies bound by a tether.
    pub(super) fn step_tethers(&mut self, dt: f32) {
        let mut bound: Vec<(usize, Vec2, Vec2)> = Vec::new();
        for (a, b) in self.tethers() {
            let holder: usize = if self.players[a].loadout.holds(Relic::TetherLink) {
                a
            } else {
                b
            };
            bound.push((holder, self.players[a].pos, self.players[b].pos));
        }
        let mut hurt: Vec<(usize, f32)> = Vec::new();
        for (holder, from, to) in bound {
            let damage: f32 = TETHER_DAMAGE * self.might(holder) * dt;
            for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| !e.illusion) {
                let reach: f32 = TETHER_WIDTH + enemy.kind.stats().size / 2.0;
                if distance_to_segment(enemy.pos, from, to) < reach {
                    let before: f32 = enemy.health.max(0.0);
                    if enemy.hurt(damage, from) {
                        enemy.slayer = holder;
                        hurt.push((holder, before - enemy.health.max(0.0)));
                    }
                }
            }
        }
        for (holder, dealt) in hurt {
            self.credit(holder, None, dealt);
        }
    }

    /// The pairs of ships bound by a tether: close enough, and one of them
    /// holding it.
    pub fn tethers(&self) -> Vec<(usize, usize)> {
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for a in 0..self.players.len() {
            for b in (a + 1)..self.players.len() {
                let (pa, pb): (&Player, &Player) = (&self.players[a], &self.players[b]);
                let holds: bool = pa.loadout.holds(Relic::TetherLink) || pb.loadout.holds(Relic::TetherLink);
                if holds && pa.alive() && pb.alive() && (pa.pos - pb.pos).length() < TETHER_RANGE {
                    pairs.push((a, b));
                }
            }
        }
        pairs
    }

    /// Lets a wreck come back once an ally has stayed by it for long enough.
    pub(super) fn step_wreck(&mut self, pilot: usize, dt: f32) {
        let pos: Vec2 = self.players[pilot].pos;
        let tended: bool = (0..self.players.len()).any(|i: usize| {
            i != pilot && self.players[i].alive() && (self.players[i].pos - pos).length() < REVIVE_RADIUS
        });
        let wreck: &mut Player = &mut self.players[pilot];
        wreck.vel = Vec2::ZERO;
        wreck.revive = if tended {
            wreck.revive + dt
        } else {
            (wreck.revive - dt).max(0.0)
        };
        if wreck.revive >= REVIVE_TIME {
            self.raise(pilot);
        }
    }

    /// Leaves on a crew member's own copy of the run the trails that the host
    /// does not send, from what there is to see: engine flames, charging shots,
    /// the wakes of bullets, singularities, portals, falling asteroids, and burning,
    /// poisoned or charging enemies. Charged shots' rings do come from the host.
    pub(crate) fn shed_trails(&mut self, dt: f32) {
        for well in self.bullets.iter().filter(|b: &&Bullet| b.well) {
            let sparks: usize = (crate::world::combat::WELL_SPARKS * dt + self.rng.unit()) as usize;
            for _ in 0..sparks {
                let angle: f32 = self.rng.unit() * TAU;
                self.fx.spawn_inflow(well.pos, 120.0, angle, well.color());
            }
        }

        self.trail_timer -= dt;
        if self.trail_timer > 0.0 {
            return;
        }
        self.trail_timer = TRAIL_INTERVAL;

        for pilot in 0..self.players.len() {
            let player: &Player = &self.players[pilot];
            if !player.alive() {
                continue;
            }
            let (thrust, charging): (Vec2, bool) = (player.thrust, player.charging());
            let (pos, color): (Vec2, Rgb) = (player.pos, player.weapon().color());
            if thrust != Vec2::ZERO {
                self.exhaust(pilot, thrust);
            }
            if charging {
                let angle: f32 = self.rng.unit() * TAU;
                self.fx.spawn_inflow(pos, 60.0, angle, color);
            }
        }

        for bullet in self.bullets.iter().filter(|b: &&Bullet| !b.well) {
            let side: f32 = self.rng.signed();
            let drift: Vec2 = Vec2::new(side, self.rng.signed()) * 25.0;
            if bullet.charged {
                let dir: Vec2 = bullet.vel.normalise();
                let stern: Vec2 = bullet.pos - dir * (bullet.size * 0.8);
                let thrown: Vec2 = Vec2::new(-dir.y, dir.x) * (side * 200.0) - dir * 60.0;
                self.fx.spawn_spark(stern, thrown, bullet.color(), 0.45, 6.0);
            } else {
                self.fx
                    .spawn_spark(bullet.pos, drift, bullet.color(), 0.25, bullet.spark_size());
            }
        }

        for portal in &self.portals {
            let angle: f32 = self.rng.unit() * TAU;
            self.fx.spawn_inflow(portal.pos, 70.0, angle, portal.kind.stats().color);
        }
        for asteroid in &self.asteroids {
            let scatter: Vec2 = Vec2::new(self.rng.signed(), self.rng.signed());
            let start: Vec2 = asteroid.in_flight() + Asteroid::TRAIL * 30.0 + scatter * 12.0;
            let drift: Vec2 = Asteroid::TRAIL * 90.0 + scatter * 70.0;
            self.fx.spawn_spark(start, drift, EXHAUST_COLOR, 0.7, 7.0);
        }
        for enemy in &self.enemies {
            if enemy.venom_time > 0.0 && enemy.venom > 0.0 {
                let drift: Vec2 = Vec2::new(self.rng.signed(), self.rng.signed()) * 50.0;
                self.fx.spawn_spark(enemy.pos, drift, VENOM_COLOR, 0.4, 6.0);
            }
            if enemy.burn > 0.0 || matches!(enemy.mode, Mode::Rush(_)) {
                let drift: Vec2 = Vec2::new(self.rng.signed() * 40.0, -60.0);
                self.fx.spawn_spark(enemy.pos, drift, EXHAUST_COLOR, 0.4, 8.0);
            }
        }
    }

    /// Shakes the screen of the pilot of `pilot`'s ship alone, by `amount`.
    pub(crate) fn jolt(&mut self, pilot: usize, amount: f32) {
        let player: &mut Player = &mut self.players[pilot];
        player.jolt = player.jolt.max(amount);
    }

    /// Brings a wreck back with a share of its hull, untouchable for a moment.
    pub(super) fn raise(&mut self, pilot: usize) {
        let pos: Vec2 = self.players[pilot].pos;
        for i in 0..self.players.len() {
            let near: bool = (self.players[i].pos - pos).length() < REVIVE_RADIUS;
            if i != pilot && near && self.players[i].alive() {
                self.players[i].stats.rescued.push(pilot as u8);
            }
        }
        let player: &mut Player = &mut self.players[pilot];
        player.health = player.loadout.max_health() * REVIVE_HEALTH;
        player.invulnerable = REVIVE_GRACE;
        player.revive = 0.0;
        let (pos, color): (Vec2, Rgb) = (player.pos, self.ship_color(pilot));
        self.fx.spawn_ring(pos, 160.0, color);
        self.burst(pos, color, 40, 300.0, 0.6, 8.0);
        self.cue(Cue::Heal);
    }

    /// How far along a wreck is to being brought back, from 0 to 1.
    pub fn revival(&self, pilot: usize) -> f32 {
        (self.players[pilot].revive / REVIVE_TIME).clamp(0.0, 1.0)
    }

    /// Leaves engine flames behind the ship, and after-images while boosting.
    fn exhaust(&mut self, pilot: usize, dir: Vec2) {
        let player: &Player = &self.players[pilot];
        let jitter: Vec2 = Vec2::new(self.rng.signed(), self.rng.signed()) * 50.0;
        let dashing: bool = player.ability.active && !matches!(player.loadout.ship, Ship::Chrono | Ship::Lamprey);
        let (color, speed): (Rgb, f32) = if dashing {
            (self.players[pilot].loadout.ship.stats().color, 320.0)
        } else {
            (EXHAUST_COLOR, 160.0)
        };
        self.fx
            .spawn_spark(player.pos - dir * 18.0, -dir * speed + jitter, color, 0.3, 7.0);

        if dashing {
            self.fx.spawn_afterimage(player.pos, player.facing);
        }
    }

    /// Runs whatever the space bar does on this ship. They all draw on the same
    /// energy, which comes back a moment after.
    fn step_ability(&mut self, pilot: usize, dt: f32, dir: Vec2, held: bool) {
        let pressed: bool = held && !self.players[pilot].ability.held;
        self.players[pilot].ability.held = held;

        match self.players[pilot].loadout.ship {
            Ship::Vanguard => {
                self.hold_ability(pilot, dt, held && (dir != Vec2::ZERO || self.players[pilot].riding), dir)
            }
            Ship::Bulwark => {
                self.hold_ability(pilot, dt, held, dir);
                if self.players[pilot].ability.active {
                    self.guard(pilot, dt);
                }
            }
            Ship::Phantom => {
                let free: bool = self.players[pilot].warp.echo > 0.0;
                if pressed && (free || self.players[pilot].ability.energy >= self.players[pilot].loadout.warp_cost()) {
                    self.warp(pilot, dir);
                }
            }
            Ship::Chrono | Ship::Lamprey => self.hold_ability(pilot, dt, held, dir),
            Ship::Sentinel | Ship::Engineer if pressed => self.invoke(pilot),
            Ship::Sentinel | Ship::Engineer => {}
        }

        if self
            .devices
            .iter()
            .any(|d: &Device| d.kind == DeviceKind::Dome && d.owner == pilot)
        {
            self.players[pilot].ability.delay = BOOST_DELAY;
        }
        self.players[pilot].ability.delay -= dt;
        if self.players[pilot].ability.delay <= 0.0 {
            self.players[pilot].ability.energy =
                (self.players[pilot].ability.energy + self.players[pilot].loadout.energy_regen() * dt).min(1.0);
        }
    }

    /// Spends energy for as long as an ability is held down.
    fn hold_ability(&mut self, pilot: usize, dt: f32, wanted: bool, dir: Vec2) {
        if wanted && !self.players[pilot].ability.active && self.players[pilot].ability.energy >= BOOST_MINIMUM {
            self.players[pilot].ability.active = true;
            match self.players[pilot].loadout.ship {
                Ship::Vanguard => self.start_boost(pilot, dir),
                Ship::Chrono => self.open_field(pilot),
                Ship::Lamprey => self.open_maw(pilot),
                _ => {
                    self.fx
                        .spawn_ring(self.players[pilot].pos, GUARD_RADIUS * 1.5, self.ship_color(pilot));
                    self.cue(Cue::Guard);
                }
            }
        }

        let player: &mut Player = &mut self.players[pilot];
        let before: bool = player.ability.active;
        player.ability.active &= wanted && player.ability.energy > 0.0;
        let ended: bool = before && !player.ability.active;
        if player.ability.active {
            player.ability.energy = (player.ability.energy - player.loadout.energy_drain() * dt).max(0.0);
            player.ability.delay = BOOST_DELAY;
        }
        if player.ability.active && player.loadout.has(Upgrade::HotCore) {
            self.warm_charge(pilot, dt);
        }
        if ended {
            self.end_ability(pilot);
        }
    }

    /// Charges the shot of a ship boosting with a hot core, as holding the
    /// trigger would.
    fn warm_charge(&mut self, pilot: usize, dt: f32) {
        let player: &mut Player = &mut self.players[pilot];
        if player.charge.level >= 1.0 || player.charge.rest > 0.0 {
            return;
        }
        let gain: f32 = dt / player.loadout.charge_time();
        player.charge.level += gain;
        player.charge.kept += gain;
        if player.charge.level >= 1.0 {
            player.charge.spent = true;
            self.fill_charge(pilot);
        }
    }

    /// What a ship learnt to do as its boost ends or its shield drops.
    fn end_ability(&mut self, pilot: usize) {
        let (pos, color): (Vec2, Rgb) = (self.players[pilot].pos, self.ship_color(pilot));
        if self.players[pilot].loadout.has(Upgrade::Broadside) {
            let weapon: WeaponType = self.players[pilot].weapon();
            self.volley_round(pilot, (weapon, BROADSIDE_SHOTS), BROADSIDE_SHARE);
            self.fx.spawn_ring(pos, 90.0, color);
        }
        if self.players[pilot].loadout.has(Upgrade::Repulsor) {
            for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| !e.kind.is_boss()) {
                let gap: Vec2 = enemy.pos - pos;
                if gap.length() < REPULSOR_REACH {
                    enemy.vel += gap.normalise() * REPULSOR_PUSH;
                }
            }
            self.fx.spawn_wave(pos, REPULSOR_REACH, 0.45, color);
            self.jolt(pilot, 6.0);
        }
    }

    /// Fires `count` shots of `weapon` all round a ship, each doing `share` of its
    /// usual damage.
    fn volley_round(&mut self, pilot: usize, (weapon, count): (WeaponType, usize), share: f32) {
        let pos: Vec2 = self.players[pilot].pos;
        for i in 0..count {
            let dir: Vec2 = from_angle(self.players[pilot].facing + TAU * i as f32 / count as f32);
            let mut shot: Bullet = self.plain_shot(pilot, weapon, pos + dir * PLAYER_SIZE, dir);
            shot.damage *= share;
            self.bullets.push(shot);
        }
    }

    /// Has whatever was rammed and sent flying hit what it flies into, once.
    pub(super) fn step_hurled(&mut self, dt: f32) {
        if self.hurled.is_empty() {
            return;
        }
        let might: Vec<f32> = (0..self.players.len())
            .map(|pilot: usize| HURL_DAMAGE * self.damage_multiplier(pilot))
            .collect();
        let mut landed: Vec<(usize, f32)> = Vec::new();
        for (id, left, pilot) in &mut self.hurled {
            *left -= dt;
            let Some(flying) = self.enemies.iter().find(|e: &&Enemy| e.id == *id) else {
                *left = 0.0;
                continue;
            };
            let (pos, size): (Vec2, f32) = (flying.pos, flying.kind.stats().size);
            for other in self
                .enemies
                .iter_mut()
                .filter(|e: &&mut Enemy| e.id != *id && !e.illusion)
            {
                let gap: Vec2 = other.pos - pos;
                if gap.length() > (size + other.kind.stats().size) / 2.0 + HURL_REACH || *left <= 0.0 {
                    continue;
                }
                let before: f32 = other.health.max(0.0);
                if other.hurt(might[*pilot], pos) {
                    other.flash = 0.1;
                    other.slayer = *pilot;
                    other.vel += gap.normalise() * 300.0;
                    landed.push((*pilot, before - other.health.max(0.0)));
                    self.fx.spawn_ring(other.pos, 50.0, (255, 220, 160));
                    *left = 0.0;
                }
            }
        }
        self.hurled.retain(|h: &(u32, f32, usize)| h.1 > 0.0);
        for (pilot, dealt) in landed {
            self.credit(pilot, None, dealt);
        }
    }

    /// The comet of the ship `pilot` closest to it and within `reach`, not one of
    /// the smaller ones it let go of: where it is, how fast it goes, and how long
    /// ago it was fired.
    fn own_comet(&self, pilot: usize, reach: f32) -> Option<(Vec2, Vec2, f32)> {
        let pos: Vec2 = self.players[pilot].pos;
        let own = |b: &&Bullet| -> bool {
            b.friendly && b.owner == pilot && b.charged && b.weapon == WeaponType::Pulse && !b.destroyed
        };
        let biggest: f32 = self
            .bullets
            .iter()
            .filter(own)
            .map(|b: &Bullet| b.size)
            .fold(0.0, f32::max);
        self.bullets
            .iter()
            .filter(own)
            .filter(|b: &&Bullet| b.size > biggest * 0.9 && (b.pos - pos).length() < reach)
            .min_by(|a: &&Bullet, b: &&Bullet| (a.pos - pos).length_sq().total_cmp(&(b.pos - pos).length_sq()))
            .map(|b: &Bullet| (b.pos, b.vel, b.max_life - b.life))
    }

    /// Has a ship that just started boosting jump on the back of the comet it just
    /// fired, if it did and can.
    fn mount_comet(&mut self, pilot: usize) {
        let fresh = |comet: &(Vec2, Vec2, f32)| -> bool { comet.2 < RIDE_WINDOW };
        if !self.players[pilot].loadout.has(Upgrade::CometRider) {
            return;
        }
        let Some((at, _, _)) = self.own_comet(pilot, RIDE_REACH).filter(fresh) else {
            return;
        };
        self.players[pilot].riding = true;
        let (pos, color): (Vec2, Rgb) = (self.players[pilot].pos, WeaponType::Pulse.color());
        self.fx.spawn_warp(pos, at, self.players[pilot].facing);
        self.fx.spawn_ring(at, 70.0, color);
        self.fx.spawn_popup(at - Vec2::Y * 50.0, "RIDE IT!".into(), color);
        self.jolt(pilot, 6.0);
    }

    /// Carries every ship riding a comet along with it, untouchable, until it
    /// bursts or the ship lets go, which throws it on ahead.
    pub(super) fn step_riders(&mut self, dt: f32) {
        for pilot in 0..self.players.len() {
            if !self.players[pilot].riding {
                continue;
            }
            let held: bool = self.players[pilot].ability.active && self.players[pilot].alive();
            let comet: Option<(Vec2, Vec2, f32)> = self.own_comet(pilot, RIDE_REACH).filter(|_| held);
            let Some((at, vel, _)) = comet else {
                let player: &mut Player = &mut self.players[pilot];
                player.riding = false;
                player.invulnerable = player.invulnerable.max(RIDE_GRACE);
                let pos: Vec2 = player.pos;
                self.fx.spawn_ring(pos, 80.0, WeaponType::Pulse.color());
                self.burst(pos, WeaponType::Pulse.color(), 18, 300.0, 0.4, 6.0);
                continue;
            };
            let player: &mut Player = &mut self.players[pilot];
            let gap: Vec2 = at - player.pos;
            let step: Vec2 = gap.normalise() * gap.length().min(RIDE_CATCH * dt);
            player.pos = self.arena.slide(player.pos, PLAYER_SIZE, step).pos;
            player.vel = vel * RIDE_KEPT;
            player.invulnerable = player.invulnerable.max(2.0 * dt);
            let (pos, back): (Vec2, Vec2) = (player.pos, vel.normalise() * -1.0);
            let side: Vec2 = Vec2::new(-back.y, back.x) * (self.rng.signed() * 18.0);
            self.fx
                .spawn_spark(pos + side, back * 260.0, WeaponType::Pulse.color(), 0.3, 5.0);
        }
    }

    fn start_boost(&mut self, pilot: usize, dir: Vec2) {
        let player: &mut Player = &mut self.players[pilot];
        let dodges: bool = player.ability.energy >= DODGE_MINIMUM;
        if dodges {
            player.invulnerable = player.invulnerable.max(DODGE_TIME);
        }
        player.ability.energy -= BOOST_START;
        player.vel += dir * BOOST_KICK;

        let color: Rgb = self.ship_color(pilot);
        self.jolt(pilot, 4.0);
        self.burst(self.players[pilot].pos, color, 15, 250.0, 0.4, 6.0);
        self.cue(Cue::Boost);

        if self.players[pilot].loadout.holds(Relic::Wingman) {
            self.wings.retain(|w: &Decoy| w.owner != pilot);
            self.wings.push(Decoy {
                pos:    self.players[pilot].pos,
                facing: self.players[pilot].facing,
                timer:  WING_TIME,
                owner:  pilot,
            });
        }

        self.mount_comet(pilot);

        let nova: u32 = self.players[pilot].loadout.rank(Upgrade::Nova);
        if nova > 0 && dodges {
            self.blasts.push(Blast {
                pos: self.players[pilot].pos,
                radius: BLAST_RADIUS,
                enemy_damage: NOVA_DAMAGE * nova as f32 * self.might(pilot),
                player_damage: 0.0,
                color,
                owner: Some(pilot),
                burn: Burn::Fire,
                weapon: None,
                heavy: false,
            });
        }
    }

    /// Rams whatever the shield touches and takes bullets out of the air,
    /// sending them back where they came from if it can.
    fn guard(&mut self, pilot: usize, dt: f32) {
        let pos: Vec2 = self.players[pilot].pos;
        let damage: f32 = RAM_DAMAGE
            * (self.damage_multiplier(pilot) + self.players[pilot].loadout.ram_bonus() * self.might(pilot))
            * dt;
        let mut rammed: f32 = 0.0;
        let shocks: bool = self.players[pilot].loadout.holds(Relic::Shockplate);
        let hurls: bool = self.players[pilot].loadout.has(Upgrade::WreckingBall);
        let cover: f32 = if self.players[pilot].loadout.holds(Relic::Bastion) {
            GUARD_RADIUS * BASTION_REACH
        } else {
            GUARD_RADIUS
        };
        for enemy in &mut self.enemies {
            let gap: Vec2 = enemy.pos - pos;
            if gap.length() < GUARD_RADIUS + enemy.kind.stats().size / 2.0 {
                let before: f32 = enemy.health.max(0.0);
                if enemy.hurt(damage, pos) {
                    enemy.flash = 0.05;
                    enemy.slayer = pilot;
                    if shocks {
                        enemy.freeze();
                    }
                    rammed += before - enemy.health.max(0.0);
                }
                if !enemy.kind.is_boss() {
                    enemy.vel += gap.normalise() * (2600.0 * dt);
                    if hurls && enemy.stun <= 0.0 && !self.hurled.iter().any(|h: &(u32, f32, usize)| h.0 == enemy.id) {
                        enemy.vel += gap.normalise() * HURL_PUSH;
                        self.hurled.push((enemy.id, HURL_TIME, pilot));
                    }
                }
            }
        }
        self.credit(pilot, None, rammed);

        let reflects: bool = self.players[pilot].loadout.has(Upgrade::Mirror);
        let color: Rgb = self.ship_color(pilot);
        let mut caught: Vec<Vec2> = Vec::new();
        let mut held: f32 = 0.0;
        for bullet in self.bullets.iter_mut().filter(|b: &&mut Bullet| !b.friendly) {
            if (bullet.pos - pos).length() > cover {
                continue;
            }

            caught.push(bullet.pos);
            held += bullet.damage;
            if reflects {
                bullet.friendly = true;
                bullet.owner = pilot;
                bullet.vel = (bullet.pos - pos).normalise() * bullet.vel.length() * 1.3;
                bullet.damage *= 3.0;
                bullet.tint = Some(color);
            } else {
                bullet.destroyed = true;
            }
        }
        let player: &mut Player = &mut self.players[pilot];
        if player.loadout.has(Upgrade::Grudge) {
            player.grudge = (player.grudge + held / GRUDGE_FULL).min(1.0);
        }
        if player.loadout.has(Upgrade::Absorber) {
            player.ability.energy = (player.ability.energy + ABSORBED * caught.len() as f32).min(1.0);
        }
        let soaks: bool = self.players[pilot].loadout.has(Upgrade::Grudge);
        for spot in caught {
            if soaks {
                self.fx.spawn_wisp(spot, pos, (255, 90, 60));
            }
            self.burst(spot, color, 6, 160.0, 0.3, 5.0);
            self.cue(Cue::Blocked);
        }
    }

    /// Warps along `dir`, or ahead if there is none, to the farthest spot
    /// that is not inside a rock.
    pub(super) fn warp(&mut self, pilot: usize, dir: Vec2) {
        let from: Vec2 = self.players[pilot].pos;
        let dir: Vec2 = if dir == Vec2::ZERO {
            from_angle(self.players[pilot].facing)
        } else {
            dir
        };
        let landing: Option<Vec2> = (1..=20)
            .rev()
            .map(|i: i32| from + dir * (WARP_DISTANCE * i as f32 / 20.0))
            .find(|spot: &Vec2| !self.arena.blocked(*spot, PLAYER_SIZE));
        let Some(to) = landing else { return };

        let color: Rgb = self.ship_color(pilot);
        let untouchable: f32 = if self.players[pilot].loadout.has(Upgrade::PhaseShift) {
            PHASE_SHIFT_TIME
        } else {
            WARP_TIME
        };
        self.fx.spawn_warp(from, to, self.players[pilot].facing);
        for spot in [from, to] {
            self.fx.spawn_ring(spot, 60.0, color);
            self.burst(spot, color, 16, 240.0, 0.4, 6.0);
        }

        let decoy: u32 = self.players[pilot].loadout.rank(Upgrade::Decoy);
        if decoy > 0 {
            self.decoys.push(Decoy {
                pos:    from,
                facing: self.players[pilot].facing,
                timer:  DECOY_FUSE,
                owner:  pilot,
            });
        }

        if self.players[pilot].loadout.holds(Relic::Rift) {
            self.tear(pilot, from, to);
        }
        if self.players[pilot].loadout.holds(Relic::Undertow) {
            for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| !e.kind.is_boss()) {
                if (enemy.pos - from).length() < UNDERTOW_REACH {
                    enemy.vel += (to - from) * UNDERTOW_PULL;
                    self.fx.spawn_wisp(enemy.pos, to, color);
                }
            }
        }
        let player: &mut Player = &mut self.players[pilot];
        player.pos = to;
        if player.warp.echo > 0.0 {
            player.warp.echo = 0.0;
        } else {
            player.ability.energy -= player.loadout.warp_cost();
            if player.loadout.holds(Relic::Echo) {
                player.warp.echo = ECHO_WINDOW;
            }
        }
        player.ability.delay = BOOST_DELAY;
        player.invulnerable = player.invulnerable.max(untouchable);
        player.warp.harvest = HARVEST_WINDOW;
        if player.loadout.has(Upgrade::Blackout) {
            player.warp.unseen = (from, UNSEEN_TIME);
        }
        if player.loadout.has(Upgrade::ColdJump) {
            player.charge.rest = 0.0;
        }
        if player.loadout.has(Upgrade::Ambush) {
            player.warp.ambush = AMBUSH_TIME;
        }
        if player.loadout.has(Upgrade::NeedleStorm) {
            self.volley_round(pilot, (WeaponType::Needle, STORM_NEEDLES), 1.0);
        }
        self.cue(Cue::Warp);
    }

    /// Sends lightning from a ship just hit into the nearest enemy.
    pub(super) fn zap(&mut self, pilot: usize) {
        let from: Vec2 = self.players[pilot].pos;
        let nearest: Option<usize> = (0..self.enemies.len())
            .filter(|&i: &usize| !self.enemies[i].illusion && (self.enemies[i].pos - from).length() < VOLTAIC_REACH)
            .min_by(|&a: &usize, &b: &usize| {
                let gap = |i: usize| -> f32 { (self.enemies[i].pos - from).length_sq() };
                gap(a).total_cmp(&gap(b))
            });
        let Some(index) = nearest else { return };
        let damage: f32 = VOLTAIC_DAMAGE * self.damage_multiplier(pilot);
        let enemy: &mut Enemy = &mut self.enemies[index];
        let before: f32 = enemy.health.max(0.0);
        if enemy.hurt(damage, from) {
            enemy.flash = 0.08;
            enemy.slayer = pilot;
        }
        let (to, dealt): (Vec2, f32) = (self.enemies[index].pos, before - self.enemies[index].health.max(0.0));
        self.credit(pilot, None, dealt);
        self.fx.spawn_beam(from, to, (190, 220, 255));
        self.cue(Cue::Hit);
    }

    /// Hurts whatever lies on the way a phantom warped along.
    fn tear(&mut self, pilot: usize, from: Vec2, to: Vec2) {
        let damage: f32 = RIFT_HURT * self.damage_multiplier(pilot);
        let mut dealt: f32 = 0.0;
        for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| !e.illusion) {
            let reach: f32 = RIFT_WIDTH + enemy.kind.stats().size / 2.0;
            if distance_to_segment(enemy.pos, from, to) < reach {
                let before: f32 = enemy.health.max(0.0);
                if enemy.hurt(damage, from) {
                    enemy.flash = 0.08;
                    enemy.slayer = pilot;
                    dealt += before - enemy.health.max(0.0);
                }
            }
        }
        self.credit(pilot, None, dealt);
        self.fx.spawn_beam(from, to, self.ship_color(pilot));
    }

    pub(super) fn step_decoys(&mut self, dt: f32) {
        for decoy in &mut self.decoys {
            decoy.timer -= dt;
        }
        while let Some(index) = self.decoys.iter().position(|e: &Decoy| e.timer <= 0.0) {
            let decoy: Decoy = self.decoys.swap_remove(index);
            self.blasts.push(Blast {
                pos:           decoy.pos,
                radius:        BLAST_RADIUS,
                enemy_damage:  DECOY_DAMAGE
                    * self.players[decoy.owner].loadout.rank(Upgrade::Decoy) as f32
                    * self.might(decoy.owner),
                player_damage: 0.0,
                color:         self.ship_color(decoy.owner),
                owner:         Some(decoy.owner),
                burn:          Burn::Fire,
                weapon:        None,
                heavy:         false,
            });
        }
    }

    /// Holding the trigger charges a shot and letting go fires it, the stronger
    /// the longer it was held. Held until full, the shot keeps instead, and
    /// fires at the next press. A tap fires nothing, whatever kills have charged.
    fn step_charge(&mut self, pilot: usize, dt: f32, held: bool, trail_due: bool) {
        let pressed: bool = held && !self.players[pilot].charge.held;
        let released: bool = !held && self.players[pilot].charge.held;
        self.players[pilot].charge.held = held;

        if pressed {
            self.players[pilot].charge.kept = self.players[pilot].charge.level;
            self.players[pilot].charge.spent = self.players[pilot].charge.level >= 1.0;
            if self.players[pilot].charge.spent && self.players[pilot].charge.rest <= 0.0 {
                self.release_charge(pilot);
            }
        }

        if released && !self.players[pilot].charge.spent {
            if self.players[pilot].charge.level - self.players[pilot].charge.kept >= CHARGE_MINIMUM {
                self.release_charge(pilot);
            } else {
                self.players[pilot].charge.level = self.players[pilot].charge.kept;
            }
        }

        if !self.players[pilot].charging() {
            return;
        }
        self.players[pilot].charge.level =
            (self.players[pilot].charge.level + dt / self.players[pilot].loadout.charge_time()).min(1.0);
        if trail_due {
            let angle: f32 = self.rng.unit() * TAU;
            let color: Rgb = self.players[pilot].weapon().color();
            self.fx.spawn_inflow(self.players[pilot].pos, 60.0, angle, color);
        }
        if self.players[pilot].charge.level >= 1.0 {
            self.players[pilot].charge.spent = true;
            self.fill_charge(pilot);
        }
    }

    /// Leaves a full charge in store.
    pub(crate) fn fill_charge(&mut self, pilot: usize) {
        let color: Rgb = self.players[pilot].weapon().color();
        self.players[pilot].charge.level = 1.0;
        self.players[pilot].charge.spare = self.players[pilot].loadout.has(Upgrade::TwinCell);
        self.fx.spawn_ring(self.players[pilot].pos, 60.0, color);
        self.fx.spawn_popup(self.players[pilot].pos, "READY!".into(), color);
        self.cue(Cue::ChargeReady);
    }

    fn step_aegis(&mut self, pilot: usize, dt: f32) {
        if self.players[pilot].aegis.up || self.players[pilot].loadout.aegis_time().is_none() {
            return;
        }

        self.players[pilot].aegis.timer -= dt;
        if self.players[pilot].aegis.timer <= 0.0 {
            self.players[pilot].aegis.up = true;
            self.fx
                .spawn_ring(self.players[pilot].pos, 50.0, self.ship_color(pilot));
        }
    }
}
