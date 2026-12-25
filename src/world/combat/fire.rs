//! What ships let off: plain and charged shots, those of their drones and copies,
//! lightning, and shots that fire again by themselves.

use super::*;

/// How hard a pulse laser's bolts turn once they seek, and how often they bounce
/// once they rebound.
const TRACKER_TURN: f32 = 3.5;
const REBOUNDS: u32 = 2;

/// How big a hammer's shells explode once they do, and how hard.
const QUAKE_BLAST: f32 = 75.0;
const QUAKE_DAMAGE: f32 = 18.0;

/// How many enemies a skewering needle goes through.
const SKEWER_PIERCE: u32 = 2;

/// How much bigger each power core makes shots.
const CORE_SIZE: f32 = 0.1;

/// The share of a pickup's ammo that a full charge takes.
const CHARGED_AMMO: f32 = 0.2;
/// How many more enemies a shot fired standing still goes through with an anchor.
const ANCHOR_PIERCE: u32 = 2;
/// How hard the copy beside a ship hits for what the ship does.
const WING_SHARE: f32 = 0.6;
/// How hard those of the copy a chrono leaves hit instead.
const COPY_SHARE: f32 = 0.5;

/// How many rivets a recall fans out, how far apart, and how far its magnet
/// reaches, with no charge and more for a full one.
const RECALL_FAN: u32 = 5;
const RECALL_SPREAD: f32 = 0.18;
const RECALL_REACH: (f32, f32) = (300.0, 450.0);

/// How many stretches make up a shockwave going all around its ship, and how far
/// from its middle they start.
const WAVE_AROUND: u32 = 36;
const WAVE_START: f32 = 40.0;

/// The color of what a grudge lets out.
const GRUDGE_COLOR: Rgb = (255, 90, 60);
/// The color of a shot fired again by itself.
const ECHO_TINT: Rgb = (170, 140, 255);

/// How long after a shot of an echo gun it fires again, and how hard, and how far
/// off its charged shot opens, at least and at most.
const ECHO_DELAY: f32 = 0.22;
const ECHO_SHARE: f32 = 0.45;
const DEBT_RANGE: (f32, f32) = (90.0, 460.0);

/// How long after a charged shot it fires again by itself.
const DEJA_VU: f32 = 0.7;

/// How far a storm strikes, and how many enemies.
const STORM_REACH: f32 = 520.0;
const STORM_TARGETS: usize = 10;

/// How far to each side the halves of a double shot leave.
const DOUBLE_SIDE: f32 = 8.0;

const DRONE_COOLDOWN: f32 = 0.7;
const DRONE_DAMAGE: f32 = 10.0;

/// `from` turned `share` of the way into `to`.
fn heated((r, g, b): Rgb, (to_r, to_g, to_b): Rgb, share: f32) -> Rgb {
    let mix = |from: u8, to: u8| -> u8 { (f32::from(from) + (f32::from(to) - f32::from(from)) * share) as u8 };
    (mix(r, to_r), mix(g, to_g), mix(b, to_b))
}

impl World {
    /// Where the player's drones are.
    pub fn drones(&self, pilot: usize) -> impl Iterator<Item = Vec2> + use<> {
        let (count, time, pos): (u32, f32, Vec2) = (
            self.players[pilot].loadout.rank(Upgrade::Drone),
            self.time,
            self.players[pilot].pos,
        );
        (0..count).map(move |i: u32| pos + from_angle(time * 2.0 + PI * i as f32) * 44.0)
    }

    pub(crate) fn step_drones(&mut self, pilot: usize, dt: f32) {
        self.players[pilot].drone_cooldown -= dt;
        if self.players[pilot].drone_cooldown > 0.0 {
            return;
        }

        self.players[pilot].drone_cooldown = DRONE_COOLDOWN;
        for pos in self.drones(pilot) {
            if let Some(index) = self.nearest_enemy(pos, 450.0, &[]) {
                let dir: Vec2 = (self.enemies[index].pos - pos).normalise();
                self.bullets.push(Bullet {
                    damage: DRONE_DAMAGE * self.damage_multiplier(pilot),
                    size: 6.0,
                    owner: pilot,
                    ..Bullet::new(WeaponType::Pulse, pos, dir)
                });
            }
        }
    }

    /// Where shots leave the ship, short of any wall it is pressed against.
    pub fn muzzle(&self, pilot: usize) -> Vec2 {
        self.arena
            .raycast(self.players[pilot].pos, from_angle(self.players[pilot].facing), MUZZLE)
    }

    /// How long the weapon in hand takes between shots, in seconds.
    pub fn cooldown(&self, pilot: usize) -> f32 {
        self.players[pilot].loadout.cooldown(self.players[pilot].weapon()) / self.players[pilot].share(Flaw::Rate)
    }

    /// A shot of the weapon in hand, with everything that bears on it.
    pub(crate) fn forge(&self, pilot: usize, pos: Vec2, dir: Vec2) -> Bullet {
        let mut bullet: Bullet = self.plain_shot(pilot, self.players[pilot].weapon(), pos, dir);
        bullet.damage *= self.players[pilot].share(Flaw::Power);
        bullet.blast_damage *= self.players[pilot].share(Flaw::Power);
        if let Some(Quirk { perk, .. }) = self.players[pilot].quirk() {
            perk.lend(&mut bullet);
        }
        let player: &Player = &self.players[pilot];
        if player.loadout.holds(Relic::Anchor) && player.thrust == Vec2::ZERO && !player.ability.active {
            bullet.pierce += ANCHOR_PIERCE;
        }
        bullet
    }

    /// A shot of any `weapon`, with every upgrade that bears on it.
    pub(crate) fn plain_shot(&self, pilot: usize, weapon: WeaponType, pos: Vec2, dir: Vec2) -> Bullet {
        let plain: Bullet = Bullet::new(weapon, pos, dir);
        let has = |upgrade: Upgrade| -> bool { self.players[pilot].loadout.has(upgrade) };
        let multiplier: f32 = self.weapon_multiplier(pilot, weapon);
        let damage: f32 = plain.damage * multiplier;
        let split = |share: f32| -> Option<Split> {
            Some(Split {
                weapon,
                count: 3,
                damage: damage * share,
            })
        };

        let mut bullet: Bullet = Bullet {
            damage,
            owner: pilot,
            size: plain.size * (1.0 + CORE_SIZE * self.players[pilot].loadout.rank(Upgrade::PowerCore) as f32),
            blast_damage: plain.blast_damage * multiplier,
            ..plain
        };
        for fusion in weapon.fusions().into_iter().filter(|u: &Upgrade| has(*u)) {
            match fusion {
                Upgrade::Tracker => bullet.homing = TRACKER_TURN,
                Upgrade::Rebound => bullet.bounces = REBOUNDS,
                Upgrade::Quake => {
                    bullet.blast = QUAKE_BLAST;
                    bullet.blast_damage = QUAKE_DAMAGE * multiplier;
                }
                Upgrade::Concussion => bullet.stuns = true,
                Upgrade::Skewer => bullet.pierce = SKEWER_PIERCE,
                Upgrade::Venom => bullet.venom = true,
                Upgrade::MassDriver => {
                    let stats: WeaponStats = weapon.stats();
                    bullet.damage = damage * stats.pellets as f32 * 1.15;
                    bullet.size = 21.0;
                    bullet.life = 1.3;
                    bullet.max_life = bullet.life;
                    bullet.pierce = 1;
                }
                Upgrade::Molten => bullet.ignites = true,
                Upgrade::Cryo => {
                    bullet.ignites = has(Upgrade::ChainReaction);
                    bullet.chills = true;
                    bullet.tint = Some(CRYO_COLOR);
                }
                Upgrade::Cluster => bullet.split = split(0.4),
                Upgrade::Warhead => {
                    bullet.blast = 110.0;
                    bullet.blast_damage = 35.0 * multiplier;
                }
                Upgrade::Conductor => bullet.arcs = true,
                Upgrade::Stasis => bullet.stuns = true,
                Upgrade::Fission => bullet.split = split(0.5),
                Upgrade::Gravity | Upgrade::Hooked => bullet.pull = GRAVITY_PULL,
                Upgrade::SplitDisc => {
                    bullet.damage = damage * SPLIT_SHARE;
                    bullet.size *= SPLIT_SIZE;
                }
                Upgrade::HotRivets => bullet.ignites = true,
                Upgrade::LiveWire => bullet.arcs = true,
                Upgrade::Barbed => bullet.venom = true,
                Upgrade::Phased => {
                    bullet.ghost = true;
                    bullet.pierce += 1;
                }
                _ => {}
            }
        }
        bullet
    }

    pub(crate) fn shoot(&mut self, pilot: usize) {
        let weapon: WeaponType = self.players[pilot].weapon();
        if weapon == WeaponType::Disc && self.discs_out(pilot) > 0 {
            return;
        }
        let stats: WeaponStats = weapon.stats();
        let facing: Vec2 = from_angle(self.players[pilot].facing);
        let muzzle: Vec2 = self.muzzle(pilot);

        self.players[pilot].volley += 1;
        if weapon == WeaponType::Tongue {
            self.lash(pilot, None);
            self.players[pilot].shoot_cooldown = self.cooldown(pilot);
            self.cue(Cue::Shoot(weapon));
            return;
        }
        let doubled: bool = self.players[pilot]
            .loadout
            .double_every()
            .is_some_and(|every: u32| self.players[pilot].volley.is_multiple_of(every));
        if doubled {
            let side: Vec2 = Vec2::new(-facing.y, facing.x) * DOUBLE_SIDE;
            self.volley(pilot, weapon, muzzle + side);
            self.volley(pilot, weapon, muzzle - side);
        } else {
            self.volley(pilot, weapon, muzzle);
        }
        let (first, again): (usize, usize) = (self.bullets.len(), self.echoes.len());
        let wings: Vec<(Vec2, f32)> = self
            .wings
            .iter()
            .filter(|w: &&Decoy| w.owner == pilot)
            .map(|w: &Decoy| (w.pos, w.facing))
            .collect();
        let aim: f32 = self.players[pilot].facing;
        for (wing, way) in wings {
            self.players[pilot].facing = way;
            self.volley(pilot, weapon, wing + from_angle(way) * PLAYER_SIZE);
        }
        self.players[pilot].facing = aim;
        let share: f32 = if self.players[pilot].loadout.ship == Ship::Chrono {
            COPY_SHARE
        } else {
            WING_SHARE
        };
        let late = self.echoes[again..]
            .iter_mut()
            .map(|echo: &mut (f32, Bullet)| &mut echo.1);
        for bullet in self.bullets[first..].iter_mut().chain(late) {
            bullet.damage *= share;
            bullet.blast_damage *= share;
        }

        let rush: f32 = if self.players[pilot].ability.active && self.players[pilot].loadout.has(Upgrade::Afterburner) {
            1.4
        } else {
            1.0
        } * self.device_haste(pilot);
        self.players[pilot].shoot_cooldown = self.cooldown(pilot) / rush;
        self.players[pilot].vel -= facing * stats.recoil;
        let cost: f32 = self.players[pilot].loadout.ammo_per_shot();
        self.players[pilot].spend_ammo(cost);
        self.jolt(pilot, stats.recoil * 0.015);
        self.burst(muzzle, weapon.color(), 3, 110.0, 0.15, 8.0);
        self.cue(Cue::Shoot(weapon));
    }

    /// Fires everything a single shot of `weapon` takes, from `muzzle`, or for a
    /// beam, which cuts whatever is right up against the ship, from its middle.
    fn volley(&mut self, pilot: usize, weapon: WeaponType, muzzle: Vec2) {
        let stats: WeaponStats = weapon.stats();
        if weapon == WeaponType::Ion {
            let extra: usize = if self.players[pilot].loadout.has(Upgrade::Relay) {
                3
            } else {
                0
            };
            self.arc(pilot, ARC_JUMPS + extra);
            return;
        }

        let single: bool = weapon == WeaponType::Scatter && self.players[pilot].loadout.has(Upgrade::MassDriver);
        let split: bool = weapon == WeaponType::Disc && self.players[pilot].loadout.has(Upgrade::SplitDisc);
        let (pellets, spread): (usize, f32) = match () {
            _ if single => (1, stats.spread),
            _ if split => (2, SPLIT_FAN),
            _ => (stats.pellets, stats.spread),
        };
        for i in 0..pellets {
            let fan: f32 = (i as f32 - (pellets - 1) as f32 / 2.0) * spread;
            let angle: f32 = self.players[pilot].facing + fan + self.rng.signed() * stats.jitter;
            let bullet: Bullet = self.forge(pilot, muzzle, from_angle(angle));
            if weapon == WeaponType::Echo {
                self.echo(&bullet, ECHO_SHARE, ECHO_DELAY);
            }
            self.bullets.push(bullet);
        }
    }

    /// Has `shot` fire again by itself after `delay`, doing `share` of what it does,
    /// and once more after as long again if its ship's shots reverberate.
    fn echo(&mut self, shot: &Bullet, share: f32, delay: f32) {
        let again: bool = self.players[shot.owner].loadout.has(Upgrade::Reverb);
        for k in 0..if again { 2 } else { 1 } {
            self.echoes.push((
                delay * (k + 1) as f32,
                Bullet {
                    damage: shot.damage * share,
                    blast_damage: shot.blast_damage * share,
                    tint: Some(ECHO_TINT),
                    ..shot.clone()
                },
            ));
        }
    }

    /// Fires the echoes that are due.
    pub(crate) fn step_echoes(&mut self, dt: f32) {
        for echo in &mut self.echoes {
            echo.0 -= dt;
        }
        let due: Vec<(f32, Bullet)> = self
            .echoes
            .extract_if(.., |echo: &mut (f32, Bullet)| echo.0 <= 0.0)
            .collect();
        for (_, shot) in due {
            self.fx.spawn_ring(shot.pos, 24.0, shot.color());
            self.bullets.push(shot);
        }
    }

    /// Where the nearest enemy in sight of `pos` is, at most `reach` away.
    pub(crate) fn sighted(&self, pos: Vec2, reach: f32) -> Option<Vec2> {
        self.enemies
            .iter()
            .filter(|e: &&Enemy| !e.illusion && (e.pos - pos).length() < reach)
            .filter(|e: &&Enemy| self.arena.clear_path(pos, e.pos, 4.0))
            .min_by(|a: &&Enemy, b: &&Enemy| (a.pos - pos).length_sq().total_cmp(&(b.pos - pos).length_sq()))
            .map(|e: &Enemy| e.pos)
    }

    /// Lightning from the ship to the nearest enemy ahead of it, and on from
    /// there, each jump in sight of the last.
    fn arc(&mut self, pilot: usize, jumps: usize) {
        let facing: Vec2 = from_angle(self.players[pilot].facing);
        let mut from: Vec2 = self.players[pilot].pos;
        let bolt: Bullet = self.forge(pilot, from, facing);
        let color: Rgb = bolt.color();
        let mut struck: Vec<u32> = self
            .enemies
            .iter()
            .filter(|e: &&Enemy| (e.pos - from).normalise().dot(facing) < 0.4)
            .map(|e: &Enemy| e.id)
            .collect();

        for jump in 0..jumps {
            let reach: f32 = if jump == 0 { ARC_REACH } else { ARC_JUMP };
            let target: Option<usize> = self
                .nearest_enemy(from, reach, &struck)
                .filter(|&i: &usize| self.arena.clear_path(from, self.enemies[i].pos, 4.0));
            let Some(index) = target else {
                if jump == 0 {
                    self.fx.spawn_beam(from, self.arena.raycast(from, facing, 120.0), color);
                }
                return;
            };

            let to: Vec2 = self.enemies[index].pos;
            if jump == 0 {
                struck.clear();
            }
            struck.push(self.enemies[index].id);
            self.fx.spawn_beam(from, to, color);
            bolt.afflict(&mut self.enemies[index]);
            self.damage_enemy((pilot, Some(bolt.weapon)), index, bolt.damage, from, Vec2::ZERO);
            from = to;
        }
    }

    /// Lightning from the ship to every enemy around, walls or not.
    pub(crate) fn storm(&mut self, pilot: usize, targets: usize, damage: f32) {
        let from: Vec2 = self.players[pilot].pos;
        let bolt: Bullet = self.forge(pilot, from, Vec2::ZERO);
        let mut struck: Vec<u32> = Vec::new();
        self.fx.spawn_ring(from, STORM_REACH, bolt.color());

        while struck.len() < targets
            && let Some(index) = self.nearest_enemy(from, STORM_REACH, &struck)
        {
            struck.push(self.enemies[index].id);
            self.fx.spawn_beam(from, self.enemies[index].pos, bolt.color());
            self.fx.spawn_beam(from, self.enemies[index].pos, (255, 255, 255));
            bolt.afflict(&mut self.enemies[index]);
            self.damage_enemy((pilot, Some(bolt.weapon)), index, damage, from, Vec2::ZERO);
        }
    }

    /// Fires the charged shot. The weapon in hand decides what it is, and the
    /// charge how big and strong: damage grows faster than the time spent on
    /// it, and jumps at the end, so that charging longer always pays. Whatever
    /// the weapon has been fused with goes for this shot too.
    pub(crate) fn release_charge(&mut self, pilot: usize) {
        let charge: f32 = self.players[pilot].charge.level;
        let again: bool = charge >= 1.0 && std::mem::take(&mut self.players[pilot].charge.spare);
        self.players[pilot].charge.level = if again { 1.0 } else { 0.0 };
        self.players[pilot].charge.rest = if again {
            0.0
        } else {
            self.players[pilot].loadout.charge_rest() * charge
        };
        let growth: f32 = if charge >= 1.0 { CHARGE_FULL_BONUS } else { charge };
        let weapon: WeaponType = self.players[pilot].weapon();
        let charged: f32 = self.players[pilot].loadout.charged_bonus() * self.might(pilot);
        let multiplier: f32 =
            (self.weapon_multiplier(pilot, weapon) + charged) * self.players[pilot].share(Flaw::Power);
        let each: f32 = growth * multiplier;
        let spite: f32 = if weapon == WeaponType::Hammer && self.players[pilot].loadout.has(Upgrade::Grudge) {
            1.0 + std::mem::take(&mut self.players[pilot].grudge)
        } else {
            1.0
        };
        let power: f32 = each * charge * spite;
        let count = |full: u32| -> u32 { (full as f32 * charge).ceil() as u32 };
        let (pos, facing): (Vec2, f32) = (self.muzzle(pilot), self.players[pilot].facing);
        let graviton: bool = self.players[pilot].loadout.holds(Relic::Graviton);
        if graviton {
            self.bullets.push(Bullet {
                vel: from_angle(facing) * (GRAVITON_AHEAD * WELL_DRAG),
                size: 30.0,
                well: true,
                pull: WELL_PULL,
                life: GRAVITON_LIFE,
                max_life: GRAVITON_LIFE,
                damage: 0.0,
                charged: false,
                ..Bullet::new(WeaponType::Plasma, pos, Vec2::ZERO)
            });
        }
        let has = |upgrade: Upgrade| -> bool { self.players[pilot].loadout.has(upgrade) };
        let extra = |upgrade: Upgrade, amount: u32| -> u32 { if has(upgrade) { amount } else { 0 } };
        let (slugs, relays, blades): (bool, u32, u32) =
            (has(Upgrade::MassDriver), extra(Upgrade::Relay, 3), extra(Upgrade::Skewer, 2));
        let wider: f32 = if has(Upgrade::Gravity) { 1.5 } else { 1.0 };
        let fission: bool = has(Upgrade::Fission);
        let mut plain: Bullet = Bullet {
            charged: true,
            ..self.forge(pilot, pos, from_angle(facing))
        };
        if graviton {
            let ((r, g, b), (wr, wg, wb)): (Rgb, Rgb) = (plain.color(), WeaponType::Plasma.color());
            plain.tint = Some((r / 2 + wr / 2, g / 2 + wg / 2, b / 2 + wb / 2));
        }
        let towards = |angle: f32| -> Vec2 { from_angle(facing + angle) };
        let fanned = |i: u32, count: u32, spread: f32| -> f32 { (i as f32 - (count - 1) as f32 / 2.0) * spread };

        match weapon {
            WeaponType::Pulse => self.bullets.push(Bullet {
                size: 18.0 + 24.0 * charge,
                damage: 110.0 * power,
                pierce: count(3),
                blast: 40.0 + 60.0 * charge,
                blast_damage: 60.0 * power,
                hops: extra(Upgrade::SplitComet, 1),
                ..plain
            }),
            WeaponType::Hammer => {
                let around: bool = has(Upgrade::FullCircle);
                let shells: u32 = if around { WAVE_AROUND } else { count(9) };
                for i in 0..shells {
                    let (way, from): (Vec2, Vec2) = if around {
                        let way: Vec2 = towards(TAU * i as f32 / shells as f32);
                        (way, self.players[pilot].pos + way * WAVE_START)
                    } else {
                        (towards(fanned(i, shells, 0.15)), plain.pos)
                    };
                    self.bullets.push(Bullet {
                        pos: from,
                        vel: way * 620.0,
                        size: 30.0,
                        damage: 32.0 * power,
                        life: 0.55,
                        max_life: 0.55,
                        pierce: 99,
                        blast: plain.blast * 0.6,
                        blast_damage: plain.blast_damage * 0.5,
                        tint: if spite > 1.05 {
                            Some(heated(plain.color(), GRUDGE_COLOR, spite - 1.0))
                        } else {
                            plain.tint
                        },
                        ..plain.clone()
                    });
                }
            }
            WeaponType::Needle => {
                let blades: u32 = count(3) + blades;
                let dances: bool = has(Upgrade::BladeDance);
                let ship: Vec2 = self.players[pilot].pos;
                for i in 0..blades {
                    let round: Vec2 = towards(TAU * i as f32 / blades as f32);
                    self.bullets.push(Bullet {
                        pos: if dances { ship + round } else { plain.pos },
                        orbit: if dances { DANCE_TIME } else { 0.0 },
                        vel: if dances {
                            Vec2::new(-round.y, round.x) * BLADE_SPEED
                        } else {
                            towards(fanned(i, blades, 0.24)) * BLADE_SPEED
                        },
                        size: 24.0,
                        damage: 27.0 * power,
                        life: 1.0,
                        max_life: 1.0,
                        pierce: 99,
                        returns: true,
                        ..plain.clone()
                    });
                }
            }
            WeaponType::Scatter => {
                let pellets: u32 = count(if slugs { 8 } else { 32 });
                for i in 0..pellets {
                    self.bullets.push(Bullet {
                        vel: towards(TAU * i as f32 / pellets as f32) * plain.vel.length(),
                        damage: if slugs { 80.0 } else { 22.0 } * each,
                        life: 0.6,
                        max_life: 0.6,
                        charged: false,
                        ..plain.clone()
                    });
                }
            }
            WeaponType::Flare => self.bullets.push(Bullet {
                vel: from_angle(facing) * 430.0,
                size: 18.0 + 15.0 * charge,
                damage: 50.0 * power,
                life: 0.9,
                max_life: 0.9,
                blast: 40.0 + 60.0 * charge,
                blast_damage: 45.0 * power,
                split: Some(Split {
                    weapon,
                    count: count(18),
                    damage: weapon.stats().damage * multiplier,
                }),
                ..plain
            }),
            WeaponType::Missiles => {
                let missiles: u32 = count(10);
                for i in 0..missiles {
                    self.bullets.push(Bullet {
                        vel: towards(fanned(i, missiles, 0.28)) * plain.vel.length(),
                        damage: 32.0 * each,
                        blast_damage: plain.blast_damage * 0.6,
                        charged: false,
                        ..plain.clone()
                    });
                }
            }
            WeaponType::Railgun => self.bullets.push(Bullet {
                size: 12.0 + 18.0 * charge,
                damage: 240.0 * power,
                pierce: 99,
                ghost: true,
                life: 1.2,
                ..plain
            }),
            WeaponType::Plasma => self.bullets.push(Bullet {
                vel: from_angle(facing) * 420.0,
                size: 18.0 + 21.0 * charge,
                well: true,
                pull: WELL_PULL * wider,
                split: fission.then_some(Split {
                    weapon,
                    count: 3,
                    damage: 40.0 * power,
                }),
                life: 0.8 + 1.2 * charge,
                blast: 60.0 + 100.0 * charge,
                blast_damage: 110.0 * power,
                ..plain
            }),
            WeaponType::Ion => self.storm(pilot, (count(STORM_TARGETS as u32) + relays) as usize, 65.0 * each),
            WeaponType::Disc => self.raise_mirror(pilot, charge),
            WeaponType::Rivet => {
                for i in 0..RECALL_FAN {
                    self.bullets.push(Bullet {
                        vel: towards(fanned(i, RECALL_FAN, RECALL_SPREAD)) * plain.vel.length(),
                        damage: 30.0 * power,
                        charged: false,
                        ..plain.clone()
                    });
                }
                let (least, more): (f32, f32) = RECALL_REACH;
                self.recall_rivets(pilot, least + more * charge, 14.0 * power);
            }
            WeaponType::Tongue => self.lash(pilot, Some(charge)),
            WeaponType::Echo => {
                let speed: f32 = 560.0;
                let range: f32 = self.players[pilot].sight.clamp(DEBT_RANGE.0, DEBT_RANGE.1);
                self.bullets.push(Bullet {
                    vel: from_angle(facing) * speed,
                    size: 15.0 + 9.0 * charge,
                    damage: 24.0 * power,
                    blast: charge,
                    blast_damage: 45.0 * power,
                    life: range / speed,
                    max_life: range / speed,
                    ..plain
                });
            }
        }

        let color: Rgb = weapon.color();
        self.players[pilot].vel -= from_angle(facing) * (350.0 * charge);
        self.jolt(pilot, 4.0 + 8.0 * charge);
        self.fx.spawn_ring(pos, 50.0 + 60.0 * charge, color);
        if spite > 1.05 {
            let above: Vec2 = self.players[pilot].pos + Vec2::Y * 50.0;
            self.fx.spawn_popup(above, format!("GRUDGE X{spite:.1}"), GRUDGE_COLOR);
            self.fx
                .spawn_wave(self.players[pilot].pos, 130.0 * spite, 0.4, GRUDGE_COLOR);
            self.fx.spawn_glare(0.25 * (spite - 1.0));
            self.jolt(pilot, 8.0 * (spite - 1.0));
        }
        if again {
            self.fx.spawn_popup(self.players[pilot].pos, "ONE MORE!".into(), color);
        }
        if charge >= 1.0 {
            self.fx
                .spawn_popup(self.players[pilot].pos - Vec2::Y * 60.0, weapon.charged_name().into(), color);
        }
        self.players[pilot].shoot_cooldown = weapon.stats().cooldown;
        self.players[pilot].spend_ammo(weapon.stats().ammo * CHARGED_AMMO * charge);
        self.burst(pos, color, 24, 320.0, 0.4, 8.0);
        self.cue(match weapon {
            WeaponType::Disc => Cue::Mirror,
            WeaponType::Rivet => Cue::Magnet,
            WeaponType::Tongue => Cue::Hook,
            _ => Cue::ChargedShot,
        });
        let player: &mut Player = &mut self.players[pilot];
        if player.loadout.holds(Relic::DejaVu) && player.deja.is_none() {
            player.deja = Some((charge, DEJA_VU));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        common::VENOM_LIMIT,
        run::deck::{Card, Tuning},
        ships::quirk::Perk,
        world::{
            arena::Arena,
            tests::{DT, add_enemy, empty_world, fly},
        },
    };

    #[test]
    fn shots_never_start_inside_a_wall() {
        let mut world: World = empty_world();
        for step in 0..64 {
            world.players[0].facing = TAU * step as f32 / 64.0;
            world.players[0].pos = Vec2::new(179.0, 190.0);
            assert!(!world.arena.solid_at(world.muzzle(0)), "facing {}", world.players[0].facing);
        }
    }

    /// A shield disc's charged shot, its mirror, only sends back what comes at it.
    #[test]
    fn every_weapon_kills_with_plain_and_charged_shots() {
        for weapon in WeaponType::ALL {
            let mirror: bool = weapon == WeaponType::Disc;
            for charged in [false, true].into_iter().filter(|&c: &bool| !(c && mirror)) {
                let mut world: World = empty_world();
                world.players[0].pos = Vec2::new(100.0, 60.0);
                add_enemy(&mut world, EnemyKind::Skitter, Vec2::new(220.0, 60.0));

                for _ in 0..40 {
                    world.players[0].equip(weapon);
                    if charged {
                        world.players[0].charge.level = 1.0;
                        world.release_charge(0);
                    } else {
                        world.shoot(0);
                    }
                    fly(&mut world, 20);
                }
                fly(&mut world, 200);
                assert!(world.enemies.is_empty(), "{weapon:?}, charged: {charged}");
            }
        }
    }

    fn after_one_shot(weapon: WeaponType, fusion: Option<Upgrade>, kinds: &[(EnemyKind, Vec2)]) -> World {
        let mut world: World = empty_world();
        world.players[0].pos = Vec2::new(100.0, 60.0);
        world.players[0].equip(weapon);
        if let Some(fusion) = fusion {
            world.players[0].loadout.grant(fusion);
        }
        for &(kind, pos) in kinds {
            add_enemy(&mut world, kind, pos);
        }
        world.shoot(0);
        world
    }

    #[test]
    fn ammo_runs_out_and_the_pulse_never_does() {
        let mut world: World = empty_world();
        world.players[0].equip(WeaponType::Railgun);
        for _ in 0..WeaponType::Railgun.stats().ammo as u32 {
            assert_eq!(world.players[0].weapon(), WeaponType::Railgun);
            world.shoot(0);
        }
        assert_eq!(world.players[0].weapon(), WeaponType::Pulse);
        assert_eq!(world.players[0].arms.special, None);

        for _ in 0..1000 {
            world.shoot(0);
        }
        assert_eq!(world.players[0].weapon(), WeaponType::Pulse);
    }

    #[test]
    fn a_hypercycle_fires_faster_on_the_same_ammo() {
        let mut world: World = empty_world();
        world.players[0].equip(WeaponType::Missiles);
        world.shoot(0);
        let (plain_rest, plain_ammo): (f32, f32) = (world.players[0].shoot_cooldown, world.players[0].arms.ammo);

        world.players[0].loadout.grant(Upgrade::Hypercycle);
        world.players[0].equip(WeaponType::Missiles);
        world.shoot(0);
        let full: f32 = WeaponType::Missiles.stats().ammo;
        let per_second = |rest: f32, ammo: f32| -> f32 { (full - ammo) / rest };
        assert!(world.players[0].shoot_cooldown < plain_rest);
        assert!(
            (per_second(world.players[0].shoot_cooldown, world.players[0].arms.ammo)
                - per_second(plain_rest, plain_ammo))
            .abs()
                < 0.01
        );
    }

    #[test]
    fn pulse_fusions_seek_and_rebound() {
        let seeker: World = after_one_shot(WeaponType::Pulse, Some(Upgrade::Tracker), &[]);
        assert!(seeker.bullets[0].homing > 0.0);
        let rebound: World = after_one_shot(WeaponType::Pulse, Some(Upgrade::Rebound), &[]);
        assert_eq!(rebound.bullets[0].bounces, REBOUNDS);
    }

    #[test]
    fn scatter_fusions_merge_or_burn() {
        let plain: World = after_one_shot(WeaponType::Scatter, None, &[]);
        let slug: World = after_one_shot(WeaponType::Scatter, Some(Upgrade::MassDriver), &[]);
        assert_eq!(slug.bullets.len(), 1);
        assert!(slug.bullets[0].damage > plain.bullets.iter().map(|b: &Bullet| b.damage).sum::<f32>());
        assert!(slug.bullets[0].life > plain.bullets[0].life);

        let target: [(EnemyKind, Vec2); 1] = [(EnemyKind::Behemoth, Vec2::new(180.0, 60.0))];
        let mut molten: World = after_one_shot(WeaponType::Scatter, Some(Upgrade::Molten), &target);
        fly(&mut molten, 20);
        assert!(molten.enemies[0].burn > 0.0);
    }

    #[test]
    fn flare_fusions_freeze_or_explode() {
        let target: [(EnemyKind, Vec2); 2] = [
            (EnemyKind::Behemoth, Vec2::new(180.0, 60.0)),
            (EnemyKind::Behemoth, Vec2::new(250.0, 60.0)),
        ];
        let mut cryo: World = after_one_shot(WeaponType::Flare, Some(Upgrade::Cryo), &target);
        fly(&mut cryo, 20);
        assert!(cryo.enemies[0].chill > 0.0 && cryo.enemies[0].burn <= 0.0);

        let mut chained: World = after_one_shot(WeaponType::Flare, Some(Upgrade::ChainReaction), &target);
        fly(&mut chained, 20);
        chained.enemies[0].health = 0.0;
        chained.resolve_deaths();
        assert_eq!(chained.enemies.len(), 1);
        assert!(chained.enemies[0].health < 200.0);
    }

    #[test]
    fn homing_fusions_split_or_explode() {
        let target: [(EnemyKind, Vec2); 2] = [
            (EnemyKind::Behemoth, Vec2::new(200.0, 60.0)),
            (EnemyKind::Behemoth, Vec2::new(270.0, 60.0)),
        ];
        for fusion in [Upgrade::Cluster, Upgrade::Warhead] {
            let mut world: World = after_one_shot(WeaponType::Missiles, Some(fusion), &target);
            fly(&mut world, 90);
            assert!(world.enemies[1].health < 200.0, "{fusion:?} never reached the one behind");
        }
    }

    #[test]
    fn railgun_fusions_arc_or_reload() {
        let target: [(EnemyKind, Vec2); 2] = [
            (EnemyKind::Behemoth, Vec2::new(220.0, 60.0)),
            (EnemyKind::Behemoth, Vec2::new(220.0, 180.0)),
        ];
        let mut arc: World = after_one_shot(WeaponType::Railgun, Some(Upgrade::Conductor), &target);
        fly(&mut arc, 30);
        assert!(arc.enemies[1].health < 200.0);

        let weak: [(EnemyKind, Vec2); 1] = [(EnemyKind::Spore, Vec2::new(220.0, 60.0))];
        let mut reclaim: World = after_one_shot(WeaponType::Railgun, Some(Upgrade::Recycler), &weak);
        let before: f32 = reclaim.players[0].arms.ammo;
        fly(&mut reclaim, 30);
        assert!(reclaim.players[0].arms.ammo > before);
        assert!(reclaim.players[0].arms.ammo <= WeaponType::Railgun.stats().ammo);
    }

    #[test]
    fn plasma_fusions_split_or_drag() {
        let target: [(EnemyKind, Vec2); 1] = [(EnemyKind::Behemoth, Vec2::new(220.0, 60.0))];
        let mut fission: World = after_one_shot(WeaponType::Plasma, Some(Upgrade::Fission), &target);
        let mut most: usize = 0;
        for _ in 0..60 {
            fly(&mut fission, 1);
            most = most.max(fission.bullets.len());
        }
        assert_eq!(most, 3);

        let aside: [(EnemyKind, Vec2); 1] = [(EnemyKind::Behemoth, Vec2::new(220.0, 150.0))];
        let mut gravity: World = after_one_shot(WeaponType::Plasma, Some(Upgrade::Gravity), &aside);
        fly(&mut gravity, 12);
        assert!(gravity.enemies[0].vel.y < 0.0);
    }

    #[test]
    fn ion_fusions_freeze_or_jump_farther() {
        let crowd: Vec<(EnemyKind, Vec2)> = (0..6)
            .map(|i: i32| (EnemyKind::Behemoth, Vec2::new(200.0 + i as f32 * 60.0, 60.0)))
            .collect();
        let struck = |world: &World| -> usize { world.enemies.iter().filter(|e: &&Enemy| e.health < 200.0).count() };

        let plain: World = after_one_shot(WeaponType::Ion, None, &crowd);
        let relay: World = after_one_shot(WeaponType::Ion, Some(Upgrade::Relay), &crowd);
        assert_eq!((struck(&plain), struck(&relay)), (3, 6));

        let stasis: World = after_one_shot(WeaponType::Ion, Some(Upgrade::Stasis), &crowd);
        assert!(stasis.enemies[0].stun > 0.0);
    }

    /// A shield disc's fusions change its mirror only in what it sends back, as
    /// the mirror's own tests show.
    #[test]
    fn every_fusion_changes_the_charged_shot_too() {
        let outcome = |weapon: WeaponType, fusion: Option<Upgrade>| -> String {
            let mut world: World = empty_world();
            world.players[0].pos = Vec2::new(100.0, 60.0);
            for i in 0..10 {
                let kind: EnemyKind = if i % 2 == 0 {
                    EnemyKind::Spore
                } else {
                    EnemyKind::Behemoth
                };
                add_enemy(
                    &mut world,
                    kind,
                    Vec2::new(190.0 + i as f32 * 45.0, 60.0 + (i % 3) as f32 * 40.0),
                );
            }
            for i in 0..12 {
                add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(250.0 + i as f32 * 25.0, 180.0));
            }
            if let Some(fusion) = fusion {
                world.players[0].loadout.grant(fusion);
            }
            if WeaponType::PICKUPS.contains(&weapon) {
                world.players[0].arms.special = Some(weapon);
                world.players[0].arms.drawn = true;
                world.players[0].arms.ammo = weapon.stats().ammo;
            } else {
                world.players[0].arms.base = weapon;
            }
            let mut seen: String = String::new();
            for step in 0..420 {
                if step % 210 == 0 {
                    world.players[0].facing = if step == 0 { 0.0 } else { -PI / 2.0 };
                    world.players[0].charge.level = 1.0;
                    world.release_charge(0);
                }
                fly(&mut world, 1);
                world.step_devices(DT);
                let health: f32 = world.enemies.iter().map(|e: &Enemy| e.health).sum();
                let held: f32 = world
                    .enemies
                    .iter()
                    .map(|e: &Enemy| e.stun + e.chill + 2.0 * e.burn + e.venom + e.vel.length())
                    .sum();
                let shots: usize = world.bullets.len() + world.echoes.len();
                seen += &format!("{shots} {health} {held} {}\n", world.players[0].arms.ammo);
            }
            seen
        };

        for weapon in WeaponType::ALL
            .into_iter()
            .filter(|&w: &WeaponType| w != WeaponType::Disc)
        {
            for fusion in weapon.fusions() {
                assert!(outcome(weapon, Some(fusion)) != outcome(weapon, None), "{fusion:?}");
            }
        }
    }

    #[test]
    fn a_mastered_weapon_is_fused_both_ways() {
        let forged = |weapon: WeaponType| -> Bullet {
            let mut world: World = empty_world();
            world.players[0].loadout.play(Card::Mastery(weapon));
            world.plain_shot(0, weapon, Vec2::ZERO, Vec2::X)
        };
        let pulse: Bullet = forged(WeaponType::Pulse);
        assert!(pulse.homing > 0.0 && pulse.bounces > 0);
        let hammer: Bullet = forged(WeaponType::Hammer);
        assert!(hammer.blast > 0.0 && hammer.stuns);
        let needle: Bullet = forged(WeaponType::Needle);
        assert!(needle.venom && needle.pierce > 0);
        let scatter: Bullet = forged(WeaponType::Scatter);
        assert!(scatter.ignites && scatter.size > 20.0);
        let flare: Bullet = forged(WeaponType::Flare);
        assert!(flare.ignites && flare.chills);
        let missile: Bullet = forged(WeaponType::Missiles);
        assert!(missile.split.is_some() && missile.blast > 0.0);
        let plasma: Bullet = forged(WeaponType::Plasma);
        assert!(plasma.split.is_some() && plasma.pull > 0.0);
    }

    #[test]
    fn tuning_raises_plain_and_charged_damage() {
        let damage = |tuned: bool, charged: bool| -> f32 {
            let mut world: World = empty_world();
            if tuned {
                world.players[0]
                    .loadout
                    .play(Card::Tune(WeaponType::Pulse, Tuning::Damage));
            }
            if charged {
                world.players[0].charge.level = 1.0;
                world.release_charge(0);
            } else {
                world.shoot(0);
            }
            world.bullets[0].damage
        };
        for charged in [false, true] {
            assert!((damage(true, charged) / damage(false, charged) - 1.25).abs() < 0.001);
        }
    }

    #[test]
    fn hammers_throw_enemies_back_and_needles_poison_more_and_more() {
        let shoved = |weapon: WeaponType| -> f32 {
            let mut world: World = after_one_shot(weapon, None, &[(EnemyKind::Behemoth, Vec2::new(180.0, 60.0))]);
            fly(&mut world, 15);
            world.enemies[0].vel.x
        };
        assert!(shoved(WeaponType::Hammer) > 2.0 * shoved(WeaponType::Pulse));
        assert!(shoved(WeaponType::Needle) < shoved(WeaponType::Pulse));

        let target: [(EnemyKind, Vec2); 1] = [(EnemyKind::Behemoth, Vec2::new(180.0, 60.0))];
        let mut venom: World = after_one_shot(WeaponType::Needle, Some(Upgrade::Venom), &target);
        fly(&mut venom, 15);
        let once: f32 = venom.enemies[0].venom;
        venom.shoot(0);
        fly(&mut venom, 15);
        assert!(once > 0.0 && venom.enemies[0].venom > once);
        assert!(venom.enemies[0].venom <= VENOM_LIMIT);
    }

    #[test]
    fn a_full_circle_sends_one_shockwave_all_around_the_ship_as_strong_as_ever() {
        let wave = |tricks: &[Upgrade]| -> (f32, Vec<bool>, bool) {
            let mut world: World = empty_world();
            world.enemies.clear();
            world.arena = Arena::open();
            let ship: Vec2 = Vec2::new(900.0, 600.0);
            (world.players[0].pos, world.players[0].facing) = (ship, 0.0);
            world.players[0].arms.base = WeaponType::Hammer;
            for trick in tricks {
                world.players[0].loadout.grant(*trick);
            }
            for k in 0..16 {
                let way: Vec2 = from_angle(TAU * (k as f32 + 0.3) / 16.0);
                add_enemy(&mut world, EnemyKind::Behemoth, ship + way * 300.0);
                let foe: &mut Enemy = world.enemies.last_mut().unwrap();
                (foe.health, foe.max_health, foe.stun) = (1e6, 1e6, 99.0);
            }
            world.players[0].charge.level = 1.0;
            world.release_charge(0);
            let strong: f32 = world.bullets[0].damage;
            fly(&mut world, 40);
            let hit: Vec<bool> = world.enemies.iter().map(|e: &Enemy| e.health < e.max_health).collect();
            (strong, hit, world.echoes.is_empty() && world.bullets.is_empty())
        };
        let (plain, ahead, _): (f32, Vec<bool>, bool) = wave(&[]);
        let (round, all, over): (f32, Vec<bool>, bool) = wave(&[Upgrade::FullCircle]);
        assert!(ahead[0] && !ahead[8] && all.iter().all(|hit: &bool| *hit));
        assert!(plain == round && over);
    }

    #[test]
    fn overclocking_doubles_every_so_many_shots() {
        let mut world: World = empty_world();
        for _ in 0..5 {
            world.players[0].loadout.grant(Upgrade::Overclock);
        }
        let every: u32 = world.players[0].loadout.double_every().unwrap_or_default();
        for shot in 1..=12 {
            let before: usize = world.bullets.len();
            world.shoot(0);
            let fired: usize = world.bullets.len() - before;
            assert_eq!(fired, if shot % every == 0 { 2 } else { 1 });
        }
    }

    #[test]
    fn circumstances_raise_damage() {
        let mut world: World = empty_world();
        for upgrade in [Upgrade::Meltdown, Upgrade::Overdrive, Upgrade::Ambush] {
            world.players[0].loadout.grant(upgrade);
        }
        assert_eq!(world.damage_multiplier(0), 1.0);

        world.players[0].health = 10.0;
        assert_eq!(world.damage_multiplier(0), 1.6);
        world.players[0].charge.level = 1.0;
        assert!((world.damage_multiplier(0) - 2.0).abs() < 0.001);
        world.players[0].warp.ambush = 1.0;
        assert!((world.damage_multiplier(0) - 2.15).abs() < 0.001);
    }

    #[test]
    fn a_twin_cell_fires_a_full_charge_twice() {
        let mut world: World = empty_world();
        world.players[0].loadout.grant(Upgrade::TwinCell);
        world.fill_charge(0);
        world.release_charge(0);
        assert_eq!(world.players[0].charge.level, 1.0);
        world.release_charge(0);
        assert_eq!(world.players[0].charge.level, 0.0);
    }

    fn with_quirk(weapon: WeaponType, perk: Perk, flaw: Flaw) -> World {
        let mut world: World = empty_world();
        world.players[0].equip(weapon);
        world.players[0].arms.quirk = Some(Quirk { perk, flaw });
        world
    }

    #[test]
    fn quirks_change_every_kind_of_shot_for_better_and_worse() {
        let mut usual: World = empty_world();
        usual.players[0].equip(WeaponType::Railgun);
        let shot: Bullet = usual.forge(0, Vec2::ZERO, Vec2::X);

        let cold: World = with_quirk(WeaponType::Railgun, Perk::Freezing, Flaw::Power);
        let odd: Bullet = cold.forge(0, Vec2::ZERO, Vec2::X);
        assert!(odd.chills && !shot.chills && odd.damage < shot.damage);
        assert_ne!(odd.color(), shot.color());
        assert_eq!(cold.cooldown(0), usual.cooldown(0));

        let mut slow: World = with_quirk(WeaponType::Railgun, Perk::Freezing, Flaw::Rate);
        assert_eq!(slow.forge(0, Vec2::ZERO, Vec2::X).damage, shot.damage);
        assert!(slow.cooldown(0) > usual.cooldown(0));
        slow.players[0].arms.drawn = false;
        assert!(!slow.forge(0, Vec2::ZERO, Vec2::X).chills && slow.players[0].arms.quirk.is_some());

        let mut spent: World = with_quirk(WeaponType::Railgun, Perk::Freezing, Flaw::Rate);
        spent.players[0].spend_ammo(f32::MAX);
        assert!(spent.players[0].arms.quirk.is_none());

        let mut ion: World = with_quirk(WeaponType::Ion, Perk::Venomous, Flaw::Rate);
        let ahead: Vec2 = ion.players[0].pos + Vec2::X * 100.0;
        add_enemy(&mut ion, EnemyKind::Behemoth, ahead);
        ion.players[0].facing = 0.0;
        ion.shoot(0);
        assert!(ion.enemies[0].venom > 0.0);

        let mut charged: World = with_quirk(WeaponType::Scatter, Perk::Ricochet, Flaw::Power);
        charged.players[0].charge.level = 1.0;
        charged.release_charge(0);
        assert!(charged.bullets.iter().all(|b: &Bullet| b.bounces > 0));
    }
}
