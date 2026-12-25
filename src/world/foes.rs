//! The enemies' step: how they move and strike, the moves bosses make, and what
//! comes of a kill.

use super::*;

impl World {
    pub(super) fn step_enemies(&mut self, dt: f32, trail_due: bool) {
        let ships: Vec<(Vec2, bool)> = self
            .players
            .iter()
            .map(|p: &Player| {
                (
                    p.pos,
                    p.alive() && p.mouth.leech.is_none() && !(p.loadout.ship == Ship::Bulwark && p.ability.active),
                )
            })
            .collect();
        let flying: Vec<bool> = self.players.iter().map(Player::alive).collect();
        let unseen: Vec<(Vec2, f32)> = self.players.iter().map(|p: &Player| p.warp.unseen).collect();
        let maws: Vec<(Vec2, f32)> = (0..self.players.len())
            .filter(|&pilot: &usize| self.players[pilot].mouth.maw > 0.0)
            .map(|pilot: usize| (self.players[pilot].pos, self.maw_reach(pilot)))
            .collect();
        let beacon: Option<Vec2> = self.objective.beacon.as_ref().map(|b: &Beacon| b.pos);
        let mut contact: Vec<(f32, f32)> = vec![(0.0, 1.0); self.players.len()];
        let paces: Paces = self.paces();
        let domes: Vec<(Vec2, f32)> = self.domes();
        let shields: Vec<(Vec2, f32)> = self.shields();
        let mut summons: Vec<EnemyKind> = Vec::new();
        let mut healers: Vec<Vec2> = Vec::new();
        let mut clutches: Vec<(Vec2, u32)> = Vec::new();
        let mut mimics: Vec<(Vec2, Vec2)> = Vec::new();
        let mut crashes: Vec<Vec2> = Vec::new();
        let mut rams: Vec<(Vec2, Vec2, bool)> = Vec::new();
        let mut landings: Vec<Vec2> = Vec::new();
        let mut ailing: Vec<(usize, f32)> = Vec::new();
        let mut moves: Vec<Move> = Vec::new();
        let mut pillars: Vec<Vec2> = Vec::new();
        let mut copies: Vec<(EnemyKind, Vec2)> = Vec::new();
        let mut shot: bool = false;
        let mut sniped: bool = false;
        self.count_wards();
        let regrowth: f32 = REGROWTH * self.mutated(Mutation::Regrowth);
        let forks: u32 = self.mutated(Mutation::Forking) as u32;

        for enemy in &mut self.enemies {
            let stats: EnemyStats = enemy.kind.stats();
            let fooled: f32 = if enemy.kind.is_boss() { UNSEEN_BOSS } else { 0.0 };
            let target: Vec2 = (0..ships.len())
                .filter(|&i: &usize| flying[i])
                .map(|i: usize| if unseen[i].1 > fooled { unseen[i].0 } else { ships[i].0 })
                .chain(beacon)
                .min_by(|a: &Vec2, b: &Vec2| (*a - enemy.pos).length_sq().total_cmp(&(*b - enemy.pos).length_sq()))
                .unwrap_or(enemy.pos);
            let pace: f32 = paces.around(enemy);
            let before: Vec2 = enemy.pos;
            let mut intent: Intent = enemy.step(dt * pace, target, &self.arena, &self.flow);
            if let Some(&dome) = domes.iter().find(|&&dome: &&(Vec2, f32)| enemy.ram_dome(before, dome)) {
                rams.push((dome.0, enemy.pos, enemy.kind.is_boss()));
                intent.crashed |= enemy.kind.is_boss();
            }
            if intent.struck == Some(Attack::Slam)
                && domes
                    .iter()
                    .any(|&(at, reach): &(Vec2, f32)| (enemy.pos - at).length() < reach)
            {
                intent.shots.clear();
            }
            if intent.landed {
                landings.push(enemy.pos);
            }
            enemy.linger(dt, &paces);
            summons.extend(intent.summons);
            sniped |= enemy.kind == EnemyKind::Gazer && !intent.shots.is_empty();
            shot |= !intent.shots.is_empty();
            if intent.heals {
                healers.push(enemy.pos);
            }
            if intent.eggs > 0 {
                clutches.push((enemy.pos, intent.eggs));
            }
            if intent.mimics {
                mimics.push((enemy.pos, enemy.aim));
            }
            if intent.crashed {
                crashes.push(enemy.pos);
            }
            for (pos, vel) in intent.volleys {
                self.bullets.push(Bullet::hostile(pos, vel, stats.shot_damage));
            }
            for vel in intent.seekers {
                self.bullets.push(Bullet {
                    seeks: true,
                    toughness: SEEKER_TOUGHNESS,
                    size: ENEMY_BULLET_SIZE * 1.8,
                    life: 7.0,
                    max_life: 7.0,
                    tint: Some(crate::world::combat::SEEKER_COLOR),
                    ..Bullet::hostile(enemy.pos, vel, stats.shot_damage * 1.5)
                });
            }
            if intent.begun.is_some() || intent.struck.is_some() {
                moves.push((enemy.id, enemy.pos, enemy.mark, intent.begun, intent.struck));
            }
            self.perils.mines.extend(intent.mines);
            pillars.extend(intent.pillars);
            for _ in 0..intent.clones {
                copies.push((enemy.kind, enemy.pos));
            }
            let damage: f32 = if enemy.illusion { 0.0 } else { stats.shot_damage };
            for vel in intent.shots {
                self.bullets.push(Bullet {
                    forks: if enemy.kind.is_boss() { 0 } else { forks },
                    ..Bullet::hostile(enemy.pos, vel, damage)
                });
            }

            let eaten: f32 = if enemy.venom_time > 0.0 { enemy.venom } else { 0.0 };
            enemy.venom = eaten;
            let burning: f32 = if enemy.burn > 0.0 { BURN_DAMAGE } else { 0.0 };
            let before: f32 = enemy.health.max(0.0);
            if enemy.hurt((burning + eaten) * dt, enemy.pos) {
                ailing.push((enemy.slayer, before - enemy.health.max(0.0)));
            }
            enemy.regrow(regrowth, dt);
            if trail_due && eaten > 0.0 {
                let drift: Vec2 = Vec2::new(self.rng.signed(), self.rng.signed()) * 50.0;
                self.fx.spawn_spark(enemy.pos, drift, VENOM_COLOR, 0.4, 6.0);
            }
            if trail_due && enemy.quarry && enemy.vel.length() > 40.0 {
                let drift: Vec2 = -enemy.vel * 0.15 + from_angle(self.time * 7.0 + enemy.id as f32) * 30.0;
                self.fx.spawn_spark(enemy.pos, drift, BOUNTY_COLOR, 0.45, 4.0);
            }
            if trail_due && (enemy.burn > 0.0 || matches!(enemy.mode, Mode::Rush(_))) {
                let drift: Vec2 = Vec2::new(self.rng.signed() * 40.0, -60.0);
                self.fx.spawn_spark(enemy.pos, drift, EXHAUST_COLOR, 0.4, 8.0);
            }

            if enemy.detonated() {
                enemy.health = 0.0;
            }
            let solid: bool = !enemy.phased() && !enemy.airborne() && !enemy.illusion;
            for (pilot, &(pos, exposed)) in ships.iter().enumerate().filter(|_| solid) {
                let body: bool = enemy
                    .trail
                    .iter()
                    .any(|piece: &Vec2| squares_overlap(*piece, SEGMENT_SIZE, pos, PLAYER_SIZE));
                let sucked: bool = !enemy.kind.is_boss()
                    && maws
                        .iter()
                        .any(|&(at, reach): &(Vec2, f32)| (enemy.pos - at).length() < reach);
                if exposed && !sucked && (body || squares_overlap(enemy.pos, stats.size, pos, PLAYER_SIZE)) {
                    contact[pilot] = worst(contact[pilot], (stats.contact, pace));
                }
                if flying[pilot] && enemy.beam_rest <= 0.0 && swept(enemy, pos, (&paces, &shields)) {
                    contact[pilot] = worst(contact[pilot], (BEAM_DAMAGE, paces.at_big(pos)));
                }
            }
        }

        let room: usize = self.max_alive().saturating_sub(self.enemies.len() + self.portals.len());
        for kind in summons.into_iter().take(room) {
            self.open_portal(kind);
        }
        for pos in healers {
            self.heal_enemies(pos);
        }
        for (pos, count) in clutches {
            self.lay_eggs(pos, count);
        }
        for (pos, aim) in mimics {
            self.mimic(pos, aim);
        }
        for pos in pillars {
            self.raise_pillar(pos);
        }
        for (kind, pos) in copies {
            self.copy_boss(kind, pos);
        }
        for (id, pos, mark, begun, struck) in moves {
            if let Some(attack) = begun {
                self.begin_move((pos, mark), attack);
            }
            if let Some(attack) = struck {
                self.land_move(id, pos, attack);
            }
        }
        for (center, pos, boss) in rams {
            self.rammed_dome(center, pos, boss);
        }
        for pos in landings {
            self.fx.add_shake(8.0);
            self.fx.spawn_ring(pos, 90.0, DUST);
            self.burst(pos, (200, 190, 180), 24, 240.0, 0.5, 7.0);
        }
        for pos in crashes {
            self.fx.add_shake(16.0);
            self.fx.spawn_ring(pos, 160.0, EXHAUST_COLOR);
            self.burst(pos, (200, 190, 180), 50, 380.0, 0.7, 9.0);
            self.cue(Cue::Crash);
        }
        self.step_breaks();
        if sniped {
            self.cue(Cue::Snipe);
        } else if shot {
            self.cue(Cue::EnemyShoot);
        }
        for (pilot, (damage, pace)) in contact.into_iter().enumerate() {
            self.scorch(pilot, damage, pace);
        }
        for (pilot, dealt) in ailing {
            self.credit(pilot, None, dealt);
        }
    }

    /// Has the bosses that just moved on to another phase make a show of it.
    fn step_breaks(&mut self) {
        let broken: Vec<(Vec2, Rgb, bool)> = self
            .enemies
            .iter_mut()
            .filter_map(|e: &mut Enemy| {
                std::mem::take(&mut e.broke).then(|| (e.pos, e.kind.stats().color, e.needs_pylons()))
            })
            .collect();

        for (pos, color, guarded) in broken {
            self.bullets.retain(|b: &Bullet| b.friendly);
            self.freeze = self.freeze.max(0.15);
            self.fx.add_shake(20.0);
            for radius in [160.0, 300.0, 440.0] {
                self.fx.spawn_ring(pos, radius, color);
            }
            self.burst(pos, color, 90, 520.0, 0.8, 9.0);
            self.cue(Cue::BossBreak);
            if guarded {
                self.raise_pylons(PYLONS);
            }
        }
    }

    /// Turns the charged shot of the ship nearest to `pos` against it, along `aim`.
    fn mimic(&mut self, pos: Vec2, aim: Vec2) {
        let angle: f32 = aim.y.atan2(aim.x);
        let target: usize = self.nearest_ship(pos).unwrap_or(0);
        let (count, spread, size, speed): (i32, f32, f32, f32) = match self.players[target].arms.base {
            WeaponType::Hammer => (9, 0.14, 24.0, 430.0),
            WeaponType::Needle => (3, 0.3, 27.0, 620.0),
            _ => (1, 0.0, 45.0, 560.0),
        };
        for i in 0..count {
            let dir: Vec2 = from_angle(angle + (i as f32 - (count - 1) as f32 / 2.0) * spread);
            self.bullets.push(Bullet {
                size,
                charged: true,
                ..Bullet::hostile(pos, dir * speed, MIMIC_DAMAGE)
            });
        }
        self.fx.add_shake(8.0);
        self.fx.spawn_ring(pos, 120.0, EnemyKind::Nemesis.stats().color);
        self.cue(Cue::ChargedShot);
    }

    fn heal_enemies(&mut self, pos: Vec2) {
        self.fx.spawn_ring(pos, MENDER_RANGE, HEAL_COLOR);
        for enemy in &mut self.enemies {
            let near: bool = (enemy.pos - pos).length() < MENDER_RANGE;
            let patient: bool = enemy.kind != EnemyKind::Mender && !enemy.kind.is_boss();
            if near && patient && enemy.health > 0.0 && enemy.health < enemy.max_health {
                enemy.mend(MENDER_HEAL);
                self.fx.spawn_popup(enemy.pos, "+".into(), HEAL_COLOR);
            }
        }
    }

    /// Pushes overlapping enemies apart.
    pub(super) fn separate_enemies(&mut self) {
        for i in 0..self.enemies.len() {
            for j in (i + 1)..self.enemies.len() {
                let gap: Vec2 = self.enemies[i].pos - self.enemies[j].pos;
                let reach: f32 = (self.enemies[i].kind.stats().size + self.enemies[j].kind.stats().size) / 2.0;
                let distance: f32 = gap.length();

                if distance < reach && distance > 0.01 {
                    let push: Vec2 = gap / distance * ((reach - distance) * 0.5);
                    self.enemies[i].shift(&self.arena, push);
                    self.enemies[j].shift(&self.arena, -push);
                }
            }
        }
    }

    /// Sets off pending blasts and removes the dead, repeating while the dead
    /// set off blasts of their own.
    pub(crate) fn resolve_deaths(&mut self) {
        loop {
            while let Some(blast) = self.blasts.pop() {
                if blast.player_damage > 0.0 && self.paces().at(blast.pos) < 1.0 {
                    self.late.push((OPENING, Late::Blast(blast)));
                } else {
                    self.explode(&blast);
                }
            }

            while let Some(index) = self.enemies.iter().position(|e: &Enemy| e.health <= 0.0) {
                let enemy: Enemy = self.enemies.swap_remove(index);
                self.on_kill(&enemy);
            }

            if self.blasts.is_empty() {
                break;
            }
        }
    }

    /// Counts `dealt` damage to the ship `pilot`, done with `weapon` if it was.
    pub(crate) fn credit(&mut self, pilot: usize, weapon: Option<WeaponType>, dealt: f32) {
        let Some(player) = self.players.get_mut(pilot).filter(|_: &&mut Player| dealt > 0.0) else {
            return;
        };
        match weapon {
            Some(weapon) => player.stats.damage[weapon as usize] += dealt,
            None => player.stats.other += dealt,
        }
    }

    /// Sets off an explosion at `pos`, made up anew each time.
    pub(crate) fn blow_up(&mut self, pos: Vec2, size: Size, burn: Burn, color: Rgb) {
        let seed: f32 = self.rng.unit() * 100.0;
        self.fx.spawn_explosion(pos, size, burn, color, seed);
    }

    /// Lays out what a boss's move `attack`, aimed at `mark`, warns of: the safe
    /// spots from a cataclysm, where a slam lands, or where rifts erupt.
    fn begin_move(&mut self, (from, mark): (Vec2, Vec2), attack: Attack) {
        let (lead, _): (f32, f32) = attack.timing();
        match attack {
            Attack::Cataclysm => {
                let ships: Vec<Vec2> = self.ships();
                self.fallout.zones = boss::safe_spots(&ships, lead, &self.arena, &mut self.rng);
                self.cue(Cue::Warning);
            }
            Attack::Rifts => {
                let gap: Vec2 = mark - from;
                let dir: Vec2 = gap.normalise();
                let side: Vec2 = Vec2::new(-dir.y, dir.x);
                let step: f32 = ((gap.length() + RIFT_PAST) / RIFTS as f32).max(RIFT_STEP);
                for i in 0..RIFTS {
                    let last: bool = i + 1 == RIFTS;
                    let sway: f32 = (self.rng.unit() - 0.5) * 2.0 * RIFT_SWAY;
                    let timer: f32 = lead + RIFT_STAGGER * i as f32;
                    let grow: f32 = if last { 1.6 } else { 1.0 };
                    self.hazards.push(Hazard {
                        pos: from + dir * (step * (i + 1) as f32) + side * sway,
                        timer,
                        lead: timer,
                        radius: RIFT_RADIUS * grow,
                        damage: (RIFT_DAMAGE * grow, 0.0),
                        strike: Strike::Rift,
                    });
                }
            }
            _ => {}
        }
    }

    /// Has a boss's move `attack` land, the boss `id` being at `pos`.
    pub(crate) fn land_move(&mut self, id: u32, pos: Vec2, attack: Attack) {
        let pos: Vec2 = if matches!(attack, Attack::Slam | Attack::Dive) {
            self.repel(id, pos)
        } else {
            pos
        };
        match attack {
            Attack::Miasma => {
                let phase: u32 = self
                    .enemies
                    .iter()
                    .find(|e: &&Enemy| e.id == id)
                    .map_or(1, |e: &Enemy| e.phase);
                let mut marks: Vec<Vec2> = Vec::new();
                for player in self.players.iter().filter(|p: &&Player| p.alive()) {
                    marks.push(player.pos);
                    marks.push(player.pos + player.vel * SHELL_LEAD);
                }
                let wanted: usize = SHELLS + phase.min(3) as usize;
                while !marks.is_empty() && marks.len() < wanted {
                    let around: Vec2 = marks[self.rng.index(marks.len())];
                    marks.push(around + from_angle(self.rng.unit() * TAU) * (CLOUD_RADIUS * 1.6));
                }
                for to in marks {
                    self.fallout.shells.push(Shell {
                        from: pos,
                        to,
                        left: SHELL_FLIGHT,
                        flight: SHELL_FLIGHT,
                    });
                }
                self.blow_up(pos, Size::Large, Burn::Dust, SMOG_COLOR);
                self.cue(Cue::Explosion);
            }
            Attack::Cataclysm => {
                self.fallout.sweeps.push((pos, 0.0));
                self.fx.spawn_wave(pos, 420.0, 0.6, (255, 90, 60));
                self.fx.spawn_glare(0.7);
                self.fx.add_shake(30.0);
                self.cue(Cue::BossBreak);
            }
            Attack::Pull => {
                let color: Rgb = self
                    .enemies
                    .iter()
                    .find(|e: &&Enemy| e.id == id)
                    .map_or(DUST, |e: &Enemy| e.kind.stats().color);
                let (reach, life): (f32, f32) = PULL_BURST;
                self.fx.spawn_glare(0.3);
                self.fx.add_shake(14.0);
                self.fx.spawn_wave(pos, PULL_BLAST * reach, life, color);
                self.fx
                    .spawn_explosion(pos, Size::Huge, Burn::Fire, color, pos.x * 0.37 + pos.y * 0.71);
                self.blasts.push(Blast {
                    pos,
                    radius: PULL_BLAST,
                    enemy_damage: 0.0,
                    player_damage: PULL_DAMAGE,
                    color,
                    owner: None,
                    burn: Burn::Fire,
                    weapon: None,
                    heavy: true,
                });
            }
            Attack::Dive => {
                self.blasts.push(Blast {
                    pos,
                    radius: SURFACE_BLAST,
                    enemy_damage: 0.0,
                    player_damage: SURFACE_DAMAGE,
                    color: EnemyKind::Leviathan.stats().color,
                    owner: None,
                    burn: Burn::Goo,
                    weapon: None,
                    heavy: true,
                });
                self.fx
                    .spawn_ring(pos, SURFACE_BLAST * 1.6, EnemyKind::Leviathan.stats().color);
                self.fx.add_shake(20.0);
            }
            Attack::Coil => {
                let tail: Option<Vec2> = self
                    .enemies
                    .iter()
                    .find(|e: &&Enemy| e.id == id)
                    .and_then(|e: &Enemy| e.trail.last().copied());
                if let Some(tail) = tail {
                    self.blasts.push(Blast {
                        pos:           tail,
                        radius:        LASH_BLAST,
                        enemy_damage:  0.0,
                        player_damage: LASH_DAMAGE,
                        color:         EnemyKind::Leviathan.stats().color,
                        owner:         None,
                        burn:          Burn::Goo,
                        weapon:        None,
                        heavy:         true,
                    });
                    self.fx
                        .spawn_ring(tail, LASH_BLAST * 1.4, EnemyKind::Leviathan.stats().color);
                    self.fx.add_shake(14.0);
                }
            }
            Attack::Slam => {
                if self.paces().at(pos) < 1.0 {
                    self.late.push((OPENING, Late::Slam(pos)));
                } else {
                    self.slam(pos);
                }
            }
            _ => {}
        }
    }

    /// Has a boss come down at `pos`, on whatever ship is there.
    pub(crate) fn slam(&mut self, pos: Vec2) {
        let blow: Blast = Blast {
            pos,
            radius: SLAM_RADIUS,
            enemy_damage: 0.0,
            player_damage: SLAM_DAMAGE,
            color: DUST,
            owner: None,
            burn: Burn::Dust,
            weapon: None,
            heavy: true,
        };
        for pilot in self.shield_from(&blow) {
            self.hurt_player(pilot, SLAM_DAMAGE);
        }
        let (reach, life): (f32, f32) = SLAM_WAVE;
        self.fx.spawn_wave(pos, SLAM_RADIUS * reach, life, DUST);
        self.blow_up(pos, Size::Large, Burn::Dust, DUST);
        self.fx.add_shake(24.0);
        self.cue(Cue::Crash);
    }

    /// Raises a pillar a boss called up at `pos`, for a while.
    fn raise_pillar(&mut self, pos: Vec2) {
        let mut pillar: Enemy = Enemy::new(self.next_id, EnemyKind::Pylon, pos, self.wave, &mut self.rng);
        pillar.barrier = true;
        pillar.fuse = Some(PILLAR_LIFE);
        self.next_id += 1;
        self.enemies.push(pillar);
        self.fx.spawn_ring(pos, 50.0, EnemyKind::Pylon.stats().color);
    }

    /// Calls up a copy of a boss of that `kind` near `pos`, which bursts at a touch.
    fn copy_boss(&mut self, kind: EnemyKind, pos: Vec2) {
        let away: Vec2 = from_angle(self.rng.unit() * TAU) * CLONE_SPREAD;
        let mut copy: Enemy = Enemy::new(self.next_id, kind, pos + away, self.wave, &mut self.rng);
        copy.illusion = true;
        copy.max_health = 1.0;
        copy.health = 1.0;
        copy.guard = None;
        copy.trail.clear();
        copy.fuse = Some(CLONE_LIFE);
        self.next_id += 1;
        self.enemies.push(copy);
        self.fx.spawn_ring(pos + away, 120.0, kind.stats().color);
    }

    /// Runs what bosses' moves keep doing: pulls dragging ships in, smog hurting
    /// those in it, and safe spots lasting only while a cataclysm is coming.
    pub(super) fn step_moves(&mut self, dt: f32) {
        let pulling: Vec<Vec2> = self
            .enemies
            .iter()
            .filter(|e: &&Enemy| {
                matches!(
                    e.cast,
                    Some(Cast {
                        attack: Attack::Pull,
                        active: true,
                        ..
                    })
                )
            })
            .map(|e: &Enemy| e.pos)
            .collect();
        let paces: Paces = self.paces();
        for boss in pulling {
            for player in self.players.iter_mut().filter(|p: &&mut Player| p.alive()) {
                let gap: Vec2 = boss - player.pos;
                if gap.length() < PULL_REACH {
                    let speed: f32 = PULL_SPEED * paces.at_big(player.pos);
                    let drawn: Vec2 = gap.normalise() * (speed * dt).min(gap.length());
                    player.pos = self.arena.slide(player.pos, PLAYER_SIZE, drawn).pos;
                }
            }
        }

        for shell in &mut self.fallout.shells {
            let over: Vec2 = shell.from.lerp(shell.to, shell.progress());
            shell.left -= dt * paces.at(over);
        }
        let landed: Vec<Shell> = self
            .fallout
            .shells
            .extract_if(.., |s: &mut Shell| s.left <= 0.0)
            .collect();
        for shell in landed {
            let at: Vec2 = self.burst_on_dome(shell.from, shell.to);
            self.fallout.clouds.push(Cloud {
                pos:    at,
                radius: CLOUD_RADIUS,
                life:   CLOUD_LIFE,
                anchor: u32::MAX,
            });
            self.blow_up(at, Size::Medium, Burn::Goo, SMOG_COLOR);
        }
        for cloud in &mut self.fallout.clouds {
            cloud.life -= dt;
            let anchor: Option<&Enemy> = self.enemies.iter().find(|e: &&Enemy| e.id == cloud.anchor);
            if let Some(anchor) = anchor {
                cloud.pos = anchor.pos;
            }
        }
        self.fallout.clouds.retain(|c: &Cloud| c.life > 0.0);
        for pilot in 0..self.players.len() {
            let ship: Vec2 = self.players[pilot].pos;
            let gassed: bool = self
                .fallout
                .clouds
                .iter()
                .any(|c: &Cloud| (c.pos - ship).length() < c.radius);
            if gassed && self.dome_over(ship).is_none() {
                self.scorch(pilot, CLOUD_HIT, paces.at_big(ship));
            }
        }

        self.step_sweeps(dt);
        let domes: usize = self.domes().len();
        let shields: Vec<(Vec2, f32)> = self.shields();
        let leaning: Vec<(usize, Vec2)> = self
            .enemies
            .iter()
            .flat_map(|e: &Enemy| e.leaning_on_domes(&paces, &shields))
            .filter(|&(shield, _): &(usize, Vec2)| shield < domes)
            .collect();
        for (dome, at) in leaning {
            if let Some(index) = self.dome_over(shields[dome].0) {
                self.wear_dome(index, at, DOME_BEAM * dt);
            }
        }
        let jets: Vec<Vec<Vec2>> = self
            .enemies
            .iter()
            .flat_map(|e: &Enemy| e.jet_paths(&paces, &shields))
            .filter(|path: &Vec<Vec2>| path[0] != path[path.len() - 1])
            .collect();
        for pilot in 0..self.players.len() {
            let ship: Vec2 = self.players[pilot].pos;
            if jets.iter().any(|path: &Vec<Vec2>| near_path(ship, path, JET_WIDTH)) {
                self.scorch(pilot, JET_HIT, paces.at_big(ship));
            }
        }
        let charging: bool = self
            .enemies
            .iter()
            .any(|e: &Enemy| e.cast.is_some_and(|c: Cast| c.attack == Attack::Cataclysm));
        if !charging && self.fallout.sweeps.is_empty() {
            self.fallout.zones.clear();
        }
        self.step_revivals(dt);
    }

    /// Drives the walls of fire from cataclysms out across the map, burning each
    /// ship they pass over but for those in a safe spot.
    fn step_sweeps(&mut self, dt: f32) {
        let paces: Paces = self.paces();
        let mut sweeps: Vec<(Vec2, f32)> = std::mem::take(&mut self.fallout.sweeps);
        for (from, reach) in &mut sweeps {
            let next: f32 = *reach + SWEEP_SPEED * dt * paces.ring(*from, *reach);
            for pilot in 0..self.players.len() {
                let ship: Vec2 = self.players[pilot].pos;
                let passing: bool = (*reach..next).contains(&(ship - *from).length());
                let safe: bool = self
                    .fallout
                    .zones
                    .iter()
                    .any(|z: &Vec2| (*z - ship).length() < ZONE_RADIUS);
                if passing && !safe && !self.shelter_from_fire(ship, *from) {
                    self.hurt_player(pilot, CATACLYSM_DAMAGE);
                    self.blow_up(ship, Size::Medium, Burn::Fire, (255, 120, 40));
                }
            }
            for zone in self.fallout.zones.clone() {
                let edge: f32 = (zone - *from).length() - ZONE_RADIUS;
                if (*reach..next).contains(&edge) {
                    self.fx_shield(zone, *from);
                }
            }
            *reach = next;
        }
        sweeps.retain(|&(_, reach): &(Vec2, f32)| reach < crate::common::ARENA_SIZE.length());
        self.fallout.sweeps = sweeps;
    }

    /// Has the shield over a safe spot at `zone` throw off a wall of fire coming
    /// from `from`: sparks glancing off it and running round its edge.
    fn fx_shield(&mut self, zone: Vec2, from: Vec2) {
        let facing: f32 = (from - zone).y.atan2((from - zone).x);
        for i in 0..SHIELD_SPARKS {
            let spread: f32 = (i as f32 / (SHIELD_SPARKS - 1) as f32 - 0.5) * PI;
            let angle: f32 = facing + spread;
            let side: f32 = if spread < 0.0 { -1.0 } else { 1.0 };
            let around: Vec2 = from_angle(angle + side * FRAC_PI_2) * 260.0;
            let color: Rgb = if i % 3 == 0 { (255, 240, 170) } else { SHIELD_GREEN };
            self.fx
                .spawn_spark(zone + from_angle(angle) * ZONE_RADIUS, around, color, 0.45, 4.0);
        }
        self.fx.add_shake(4.0);
    }

    /// Brings back a twin that went down alone, once the other has stood long
    /// enough, or lets it go for good once the other is down too.
    fn step_revivals(&mut self, dt: f32) {
        if !self.enemies.iter().any(|e: &Enemy| e.kind == EnemyKind::Twin) {
            self.revivals.clear();
            return;
        }
        for revival in &mut self.revivals {
            revival.timer -= dt;
        }
        let back: Vec<Revival> = self.revivals.extract_if(.., |r: &mut Revival| r.timer <= 0.0).collect();
        for revival in back {
            let mut twin: Enemy = Enemy::new(self.next_id, EnemyKind::Twin, revival.pos, self.wave, &mut self.rng);
            twin.sicken(TWIN_RETURN * (1.0 + CREW_HEALTH * self.extra_ships()));
            twin.health = twin.max_health;
            let rules: Vec<Rule> = self.rules().to_vec();
            twin.attacks = boss::draft(EnemyKind::Twin, twin.guard, (self.wild(), &rules), &mut self.rng);
            self.next_id += 1;
            self.enemies.push(twin);
            self.fx.spawn_ring(revival.pos, 160.0, EnemyKind::Twin.stats().color);
            self.cue(Cue::Portal);
        }
    }

    /// Has the bosses dealt their last blow blow up bit by bit, then all at once.
    pub(super) fn step_husks(&mut self, dt: f32) {
        for i in 0..self.husks.len() {
            let before: f32 = self.husks[i].shifting;
            let left: f32 = before - dt;
            self.husks[i].shifting = left;
            self.husks[i].mode = Mode::Windup(left.max(0.0));
            if left > 0.0 && (before / AGONY_BEAT).floor() != (left / AGONY_BEAT).floor() {
                let (pos, stats): (Vec2, EnemyStats) = (self.husks[i].pos, self.husks[i].kind.stats());
                if let Some(piece) = self.husks[i].trail.pop() {
                    self.blow_up(piece, Size::Large, Burn::Fire, stats.color);
                    self.fx.add_shake(6.0);
                    self.cue(Cue::Explosion);
                    continue;
                }
                let spot: Vec2 = pos + from_angle(self.rng.unit() * TAU) * (stats.size * 0.45 * self.rng.unit());
                let size: Size = if self.rng.unit() < 0.25 {
                    Size::Large
                } else {
                    Size::Medium
                };
                self.blow_up(spot, size, Burn::Fire, stats.color);
                self.fx.add_shake(5.0);
                self.cue(Cue::Explosion);
            }
        }

        let gone: Vec<Enemy> = self.husks.extract_if(.., |h: &mut Enemy| h.shifting <= 0.0).collect();
        for husk in gone {
            let (pos, stats): (Vec2, EnemyStats) = (husk.pos, husk.kind.stats());
            self.blow_up(pos, Size::Huge, Burn::Fire, stats.color);
            self.blow_up(pos, Size::Large, Burn::Goo, stats.color);
            self.fx.spawn_wave(pos, DEATH_WAVE, 0.9, stats.color);
            self.fx.spawn_wave(pos, DEATH_WAVE * 0.6, 1.5, DUST);
            let seed: f32 = pos.x * 0.37 + pos.y * 0.71;
            let roll = |k: f32| -> f32 { ((seed * 12.9898 + k * 78.233).sin() * 43_758.547).fract().abs() };
            for i in 0..DEATH_BLASTS {
                let dir: Vec2 = from_angle((i as f32 + roll(i as f32)) / DEATH_BLASTS as f32 * TAU);
                let spot: Vec2 = pos + dir * stats.size * (0.3 + 0.5 * roll(i as f32 + 20.0));
                self.fx
                    .spawn_explosion(spot, Size::Medium, Burn::Fire, stats.color, seed + i as f32);
            }
            self.fx.spawn_burst(ParticleProps {
                pos,
                color: (255, 150, 60),
                count: 30,
                speed: 260.0,
                seed,
                life: 1.6,
                size: 5.0,
            });
            self.fx.add_shake(25.0);
            self.cue(Cue::BossDeath);
        }
    }

    pub(crate) fn explode(&mut self, blast: &Blast) {
        let mut blasted: f32 = 0.0;
        for enemy in &mut self.enemies {
            let reach: f32 = blast.radius + enemy.kind.stats().size / 2.0;
            let gap: Vec2 = enemy.pos - blast.pos;
            if gap.length() < reach {
                let before: f32 = enemy.health.max(0.0);
                if enemy.hurt(blast.enemy_damage, blast.pos) {
                    enemy.flash = 0.08;
                    enemy.slayer = blast.owner.unwrap_or(enemy.slayer);
                    blasted += before - enemy.health.max(0.0);
                }
                if !enemy.kind.is_boss() {
                    enemy.vel += gap.normalise() * 400.0;
                }
            }
        }

        if let Some(owner) = blast.owner {
            self.credit(owner, blast.weapon, blasted);
        }
        if blast.player_damage > 0.0 {
            for pilot in self.shield_from(blast) {
                self.hurt_player(pilot, blast.player_damage);
            }
        }

        let caught = |mine: &mut Vec2| -> bool { (*mine - blast.pos).length() < blast.radius + MINE_SIZE / 2.0 };
        let caught: Vec<Vec2> = self.perils.mines.extract_if(.., caught).collect();
        for mine in caught {
            self.set_off(mine);
        }

        let size: Size = match blast.radius {
            r if r < 70.0 => Size::Small,
            r if r < 130.0 => Size::Medium,
            r if r < 220.0 => Size::Large,
            _ => Size::Huge,
        };
        self.fx.add_shake(blast.radius * 0.07);
        let (reach, life): (f32, f32) = BLAST_WAVE;
        self.fx.spawn_wave(blast.pos, blast.radius * reach, life, blast.color);
        self.blow_up(blast.pos, size, blast.burn, blast.color);
        self.cue(Cue::Explosion);
    }

    fn on_kill(&mut self, enemy: &Enemy) {
        if enemy.illusion || enemy.barrier {
            let size: Size = if enemy.illusion { Size::Medium } else { Size::Small };
            self.blow_up(enemy.pos, size, Burn::Dust, enemy.kind.stats().color);
            self.cue(Cue::Blocked);
            return;
        }
        let stats: EnemyStats = enemy.kind.stats();
        let boss: bool = enemy.kind.is_boss();
        let slayer: usize = enemy.slayer.min(self.players.len() - 1);
        self.players[slayer].stats.kills += 1;
        if self.players[slayer].loadout.holds(Relic::Bloodlust) {
            self.players[slayer].rush = RUSH_TIME;
        }
        self.spare_devices(slayer);
        if self.players[slayer].loadout.holds(Relic::SoulLantern) {
            self.players[slayer].souls += 1;
            if self.players[slayer].souls >= SOULS {
                self.players[slayer].souls = 0;
                self.storm(slayer, SOUL_BOLTS, SOUL_DAMAGE * self.damage_multiplier(slayer));
            }
        }
        let killer: &mut Player = &mut self.players[slayer];
        let refuels: bool = killer.ability.active && killer.loadout.has(Upgrade::Refuel);
        let harvests: bool = killer.warp.harvest > 0.0 && killer.loadout.has(Upgrade::Harvest);
        if refuels || harvests {
            killer.ability.energy = (killer.ability.energy + ENERGY_PER_KILL).min(1.0);
            let (to, color): (Vec2, Rgb) = (killer.pos, self.ship_color(slayer));
            self.fx.spawn_wisp(enemy.pos, to, color);
        }

        let partnered: bool = enemy.kind == EnemyKind::Twin
            && self
                .enemies
                .iter()
                .any(|e: &Enemy| e.kind == EnemyKind::Twin && e.health > 0.0);
        if partnered {
            self.revivals.push(Revival {
                pos:   enemy.pos,
                timer: TWIN_REVIVAL,
            });
            self.blow_up(enemy.pos, Size::Large, Burn::Goo, stats.color);
            self.fx.add_shake(10.0);
            self.cue(Cue::Kill);
        } else if enemy.devoured {
            self.cue(Cue::Kill);
        } else if boss {
            self.bullets.retain(|b: &Bullet| b.friendly);
            self.freeze = self.freeze.max(0.25);
            self.fx.add_shake(14.0);
            self.fx.spawn_ring(enemy.pos, stats.size * 1.6, stats.color);
            self.cue(Cue::BossBreak);
            self.husks.push(enemy.husk(AGONY));
            for pilot in 0..self.players.len() {
                self.heal(pilot, self.players[pilot].loadout.max_health() * BOSS_REPAIR);
            }
            for ward in self
                .enemies
                .iter_mut()
                .filter(|e: &&mut Enemy| e.kind.is_rooted() || e.illusion)
            {
                ward.fuse = None;
                ward.health = 0.0;
            }
        } else {
            let size: Size = if enemy.elite || stats.size >= 33.0 {
                Size::Medium
            } else {
                Size::Small
            };
            let burn: Burn = if enemy.kind == EnemyKind::Pylon {
                Burn::Fire
            } else {
                Burn::Goo
            };
            self.blow_up(enemy.pos, size, burn, stats.color);
            self.fx.spawn_ring(enemy.pos, stats.size * 1.6, stats.color);
            self.cue(Cue::Kill);
        }

        let volatile: f32 = self.mutated(Mutation::Volatile);
        if volatile > 0.0 && !boss && !enemy.kind.is_rooted() && !enemy.devoured {
            self.hazards.push(Hazard {
                pos:    enemy.pos,
                timer:  VOLATILE_FUSE,
                lead:   VOLATILE_FUSE,
                radius: VOLATILE_RADIUS,
                damage: (VOLATILE_DAMAGE * volatile, 0.0),
                strike: Strike::Exhaust,
            });
        }

        match enemy.kind {
            _ if enemy.devoured => {}
            EnemyKind::Egg if enemy.detonated() => {
                for _ in 0..EGG_BROOD {
                    self.spawn(EnemyKind::Spore, enemy.pos);
                }
                for hive in self.enemies.iter_mut().filter(|e: &&mut Enemy| e.broods()) {
                    hive.mend(hive.max_health * EGG_HEAL);
                    self.fx.spawn_beam(enemy.pos, hive.pos, HEAL_COLOR);
                }
            }
            EnemyKind::Burster => self.blasts.push(Blast {
                pos:           enemy.pos,
                radius:        BLAST_RADIUS,
                enemy_damage:  BURSTER_ENEMY_DAMAGE,
                player_damage: BURSTER_PLAYER_DAMAGE,
                color:         stats.color,
                owner:         None,
                burn:          Burn::Flare,
                weapon:        None,
                heavy:         false,
            }),
            EnemyKind::Amoeba => {
                for i in 0..3 {
                    let away: Vec2 = from_angle(TAU * i as f32 / 3.0);
                    let spot: Vec2 = self
                        .arena
                        .slide(enemy.pos, EnemyKind::Spore.stats().size, away * 22.0)
                        .pos;
                    self.spawn(EnemyKind::Spore, spot);
                }
            }
            _ if enemy.burn > 0.0 && self.players[slayer].loadout.has(Upgrade::ChainReaction) => {
                self.blasts.push(Blast {
                    pos:           enemy.pos,
                    radius:        BLAST_RADIUS * 0.8,
                    enemy_damage:  CHAIN_DAMAGE * self.damage_multiplier(slayer),
                    player_damage: 0.0,
                    color:         EXHAUST_COLOR,
                    owner:         Some(slayer),
                    burn:          Burn::Fire,
                    weapon:        None,
                    heavy:         false,
                })
            }
            _ => {}
        }

        if enemy.detonated() || self.all_down() {
            return;
        }

        self.streak.kills += 1;
        self.streak.best = self.streak.best.max(self.streak.kills);
        self.streak.timer = COMBO_WINDOW;
        let worth: u32 = stats.score * if enemy.elite { ELITE_SCORE } else { 1 } * self.multiplier();
        self.score += worth;
        self.fx
            .spawn_popup(enemy.pos - Vec2::Y * SCORE_LIFT, format!("+{worth}"), SCORE_COLOR);
        if self.players[slayer].alive() && self.players[slayer].loadout.has(Upgrade::Salvage) {
            self.heal(slayer, self.players[slayer].loadout.health_per_kill());
            self.fx.spawn_wisp(enemy.pos, self.players[slayer].pos, HEAL_COLOR);
        }
        if self.players[slayer].alive() {
            self.siphon(slayer);
        }

        if enemy.quarry {
            self.pay_bounty(enemy.pos);
        }
        if boss || self.rng.unit() < HEAL_DROP_CHANCE {
            let reachable: bool = !self.arena.blocked(enemy.pos, PICKUP_SIZE);
            let pos: Vec2 = if reachable { enemy.pos } else { self.free_spot() };
            self.pickups.push(Pickup {
                pos,
                kind: PickupKind::Heal,
                quirk: None,
                life: HEAL_PICKUP_LIFE,
            });
        }
    }

    /// Pays out the bounty of a hunt where it was caught: score, a weapon and
    /// repairs.
    fn pay_bounty(&mut self, pos: Vec2) {
        self.objective.hunt_timer = 0.0;
        let bonus: u32 = BOUNTY * self.multiplier();
        self.score += bonus;
        self.fx
            .spawn_popup(pos - Vec2::Y * 40.0, format!("BOUNTY +{bonus}"), (255, 210, 80));
        self.fx.spawn_ring(pos, 200.0, (255, 210, 80));
        let weapon: WeaponType = self.pick_weapon();
        let quirk: Option<Quirk> = self.pick_quirk(weapon);
        let reachable: bool = !self.arena.blocked(pos, PICKUP_SIZE);
        let spot: Vec2 = if reachable { pos } else { self.free_spot() };
        self.pickups.push(Pickup {
            pos: spot,
            kind: PickupKind::Weapon(weapon),
            life: WEAPON_PICKUP_LIFE,
            quirk,
        });
        for side in [-1.0, 1.0] {
            self.pickups.push(Pickup {
                pos:   spot + Vec2::X * (side * 60.0),
                kind:  PickupKind::Heal,
                quirk: None,
                life:  HEAL_PICKUP_LIFE,
            });
        }
        self.cue(Cue::Pickup);
    }

    /// Charges the player's shot a little, for a kill.
    fn siphon(&mut self, pilot: usize) {
        let gain: f32 = self.players[pilot].loadout.charge_per_kill();
        if gain <= 0.0 || self.players[pilot].charge.level >= 1.0 {
            return;
        }

        self.players[pilot].charge.level += gain;
        self.players[pilot].charge.kept += gain;
        if self.players[pilot].charge.level >= 1.0 {
            self.players[pilot].charge.spent = true;
            self.fill_charge(pilot);
        }
    }
}
