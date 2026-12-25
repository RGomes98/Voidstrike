//! What bullets do as they hit: damage, critical hits, combos, shards and blasts,
//! and those that armor or other bullets stop.

use super::*;

/// How far around a combo reaches, how long the fire of an inferno burns, and
/// how many shards a shatter or shrapnel bursts into, each with what share of
/// the shot's damage.
const COMBO_REACH: f32 = 140.0;
const COMBO_FIRE: f32 = 2.2;
const SHARDS: usize = 6;
const SHARD_SHARE: f32 = 0.3;

/// How many enemies a railgun's hit arcs to, and the share of its damage, or of
/// its lance's.
const RAIL_ARCS: usize = 2;
const RAIL_ARC_SHARE: f32 = 0.4;
const LANCE_ARC_SHARE: f32 = 0.12;

/// How far a critical hit hurts the enemies around, and the share of its damage.
const CRIT_REACH: f32 = 90.0;
const CRIT_SHARE: f32 = 0.4;

/// How fast armor sends a shot back, and how long until the next.
const DEFLECT_SPEED: f32 = 360.0;
const DEFLECT_REST: f32 = 0.15;

/// How many shots a railgun gets back for a kill.
const RECLAIMED: f32 = 2.0;

/// How far to each side of its way the smaller comets a split one lets go of fly,
/// and how big they are and how hard they hit, next to it.
const COMET_FAN: f32 = 0.5;
const COMET_SIZE: f32 = 0.6;
const COMET_SHARE: f32 = 0.4;

/// How much of the damage done a hemophage mends, and the most for a hit.
const HEMOPHAGE: (f32, f32) = (0.01, 1.0);

/// How many sparks fly off each enemy a lance goes through.
const LANCE_SPARKS: usize = 200;

impl World {
    /// Hurts an enemy from `from`, sometimes doubly, and knocks it by `push`,
    /// counting it to the ship `pilot` and the `weapon` it was dealt with.
    pub(crate) fn damage_enemy(
        &mut self,
        (pilot, weapon): (usize, Option<WeaponType>),
        index: usize,
        damage: f32,
        from: Vec2,
        push: Vec2,
    ) {
        let critical: bool = self.rng.unit() < self.players[pilot].loadout.crit_chance();
        let damage: f32 = if critical {
            damage * self.players[pilot].loadout.crit_multiplier()
        } else {
            damage
        };
        let enemy: &mut Enemy = &mut self.enemies[index];
        let late: bool = (enemy.chill > 0.0 || enemy.lag > 0.0) && self.players[pilot].loadout.has(Upgrade::Paradox);
        let damage: f32 = if late { damage * 1.3 } else { damage };
        let (id, pos, kind): (u32, Vec2, EnemyKind) = (enemy.id, enemy.pos, enemy.kind);
        let before: f32 = enemy.health.max(0.0);
        if !enemy.hurt(damage, from) {
            let edge: Vec2 = pos + (from - pos).normalise() * (kind.stats().size / 2.0);
            self.burst(edge, (200, 220, 255), 4, 220.0, 0.25, 4.0);
            self.cue(Cue::Blocked);
            return;
        }

        enemy.flash = 0.08;
        enemy.slayer = pilot;
        if !kind.is_boss() {
            enemy.vel += push;
        }
        let dealt: f32 = before - enemy.health.max(0.0);
        self.fx.spawn_number(id, pos, dealt, critical);
        self.credit(pilot, weapon, dealt);
        if self.players[pilot].loadout.holds(Relic::Hemophage) {
            self.heal(pilot, (dealt * HEMOPHAGE.0).min(HEMOPHAGE.1));
        }
        self.burst(pos, kind.stats().color, 5, 200.0, 0.3, 5.0);
        if critical {
            self.spread_critical((pilot, weapon), id, pos, damage * CRIT_SHARE);
        }
        self.cue(Cue::Hit);
    }

    /// Has a critical hit on the enemy `id` at `pos` hurt the ones around it.
    fn spread_critical(&mut self, (pilot, weapon): (usize, Option<WeaponType>), id: u32, pos: Vec2, damage: f32) {
        self.fx.spawn_popup(pos, CRIT_WORD.into(), CRIT_COLOR);
        self.fx.spawn_ring(pos, CRIT_REACH, CRIT_COLOR);
        let mut spread: f32 = 0.0;
        for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| e.id != id) {
            let before: f32 = enemy.health.max(0.0);
            if (enemy.pos - pos).length() < CRIT_REACH && enemy.hurt(damage, pos) {
                enemy.flash = 0.08;
                enemy.slayer = pilot;
                let dealt: f32 = before - enemy.health.max(0.0);
                self.fx.spawn_number(enemy.id, enemy.pos, dealt, false);
                spread += dealt;
            }
        }
        self.credit(pilot, weapon, spread);
    }

    /// Resolves bullets against enemies, the ships, and each other.
    pub(crate) fn resolve_hits(&mut self) {
        let mut damage_taken: Vec<f32> = vec![0.0; self.players.len()];

        for i in 0..self.bullets.len() {
            let bullet: &mut Bullet = &mut self.bullets[i];
            if bullet.destroyed || bullet.well {
                continue;
            }

            if bullet.friendly {
                self.hit_enemies(i);
                continue;
            }
            let (pos, size, damage): (Vec2, f32, f32) = (bullet.pos, bullet.size, bullet.damage);
            if self.hit_beacon(pos, size, damage) {
                self.bullets[i].destroyed = true;
                continue;
            }
            let bullet: &mut Bullet = &mut self.bullets[i];
            let struck: Option<usize> = self.players.iter().position(|p: &Player| {
                p.alive() && p.invulnerable <= 0.0 && squares_overlap(bullet.pos, bullet.size, p.pos, PLAYER_SIZE)
            });
            if let Some(pilot) = struck {
                bullet.destroyed = true;
                if bullet.seeks {
                    let (pos, damage): (Vec2, f32) = (bullet.pos, bullet.damage);
                    self.blasts.push(Blast {
                        pos,
                        radius: SEEKER_BLAST,
                        enemy_damage: 0.0,
                        player_damage: damage,
                        color: SEEKER_COLOR,
                        owner: None,
                        burn: Burn::Goo,
                        weapon: None,
                        heavy: false,
                    });
                } else {
                    damage_taken[pilot] = damage_taken[pilot].max(bullet.damage);
                }
            }
        }

        self.cancel_bullets();
        for (pilot, damage) in damage_taken.into_iter().enumerate() {
            self.hurt_player(pilot, damage);
        }
        self.sweep_bullets();
    }

    /// Lands the bullet at `index` on the first enemy it touches anew.
    fn hit_enemies(&mut self, index: usize) {
        let bullet: &mut Bullet = &mut self.bullets[index];
        let touched: Option<usize> = self.enemies.iter().position(|e: &Enemy| {
            let solid: bool = !e.phased() && !e.airborne();
            solid
                && squares_overlap(bullet.pos, bullet.size, e.pos, e.kind.stats().size)
                && !bullet.struck.contains(&e.id)
        });
        let body: Option<(usize, bool)> = self.enemies.iter().enumerate().find_map(|(i, e): (usize, &Enemy)| {
            let last: usize = e.trail.len().saturating_sub(1);
            e.trail
                .iter()
                .position(|piece: &Vec2| squares_overlap(bullet.pos, bullet.size, *piece, SEGMENT_SIZE))
                .filter(|_: &usize| !bullet.struck.contains(&e.id))
                .map(|k: usize| (i, k == last))
        });
        let touched: Option<usize> = match body {
            Some((i, true)) => Some(i),
            Some((_, false)) => {
                let pos: Vec2 = bullet.pos;
                bullet.destroyed = true;
                self.burst(pos, (200, 220, 255), 4, 220.0, 0.25, 4.0);
                self.cue(Cue::Blocked);
                return;
            }
            None => touched,
        };
        let Some(target) = touched else { return };
        if self.enemies[target].deflects(bullet.pos) {
            self.deflect(index, target);
            return;
        }

        bullet.struck.push(self.enemies[target].id);
        if bullet.pierce == 0 {
            bullet.destroyed = true;
        } else {
            bullet.pierce -= 1;
        }

        let enemy: &mut Enemy = &mut self.enemies[target];
        let (pos, kind): (Vec2, EnemyKind) = (enemy.pos, enemy.kind);
        bullet.afflict(enemy);

        let damage: f32 = bullet.current_damage();
        let shove: f32 = bullet.weapon.stats().shove
            * match (bullet.charged, bullet.weapon) {
                (true, _) => 1.5,
                _ => 1.0,
            };
        let disc: bool = bullet.weapon == WeaponType::Disc && !bullet.charged && !bullet.back;
        let rivet: bool = bullet.weapon == WeaponType::Rivet && !bullet.charged && !bullet.back;
        let force: f32 = 300.0 * (damage / 20.0).min(1.5) * (PLAYER_SIZE / kind.stats().size) * shove;
        let (from, color): (Vec2, Rgb) = (bullet.pos, bullet.color());
        let push: Vec2 = bullet.vel.normalise() * force;
        let (lance, arcs, rail): (bool, bool, bool) = (bullet.ghost, bullet.arcs, bullet.weapon == WeaponType::Railgun);
        let pilot: usize = bullet.owner.min(self.players.len() - 1);
        let shot: WeaponType = bullet.weapon;
        let combos: Vec<Combo> = if bullet.shard {
            Vec::new()
        } else {
            Traits::of(bullet).combos()
        };
        if shot == WeaponType::Pulse && self.bullets[index].charged && self.bullets[index].hops > 0 {
            self.split_comet(index);
        }
        if lance && rail {
            self.burst(pos, kind.stats().color, LANCE_SPARKS, 260.0, 0.4, 5.0);
        }
        self.damage_enemy((pilot, Some(shot)), target, damage, from, push);
        if rivet {
            let (id, size): (u32, f32) = (self.enemies[target].id, kind.stats().size);
            self.drive_rivet(pilot, from, Some((id, pos, size)));
        }
        if disc {
            let reach: f32 = (self.bullets[index].size + kind.stats().size) / 2.0;
            let away: Vec2 = (self.bullets[index].pos - pos).normalise();
            self.bullets[index].pos = pos + away * reach;
            self.hop_disc(index);
        }
        if rail && self.players[pilot].loadout.has(Upgrade::Recycler) && self.enemies[target].health <= 0.0 {
            let room: f32 = self.room(pilot);
            self.players[pilot].reload(RECLAIMED, room);
        }
        if arcs {
            let share: f32 = if lance { LANCE_ARC_SHARE } else { RAIL_ARC_SHARE };
            self.arc_from((pilot, Some(shot)), target, damage * share, color);
        }
        for combo in combos {
            self.set_off_combo(combo, (pilot, shot), pos, damage);
        }
    }

    /// Has the comet at `index` let go of two smaller ones, one to each side of its
    /// way, which leave alone whatever it hit.
    fn split_comet(&mut self, index: usize) {
        self.bullets[index].hops = 0;
        let comet: Bullet = self.bullets[index].clone();
        let heading: f32 = comet.vel.y.atan2(comet.vel.x);
        for side in [-COMET_FAN, COMET_FAN] {
            self.bullets.push(Bullet {
                vel: from_angle(heading + side) * comet.vel.length(),
                size: comet.size * COMET_SIZE,
                damage: comet.damage * COMET_SHARE,
                blast: comet.blast * COMET_SIZE,
                blast_damage: comet.blast_damage * COMET_SHARE,
                pierce: 1,
                life: comet.max_life,
                destroyed: false,
                ..comet.clone()
            });
        }
    }

    /// Has `combo` happen where a shot of the ship `pilot` hit, at `pos`, for
    /// `damage`: the first time in the run, with its name for all to see.
    fn set_off_combo(&mut self, combo: Combo, (pilot, weapon): (usize, WeaponType), pos: Vec2, damage: f32) {
        if !self.combos.contains(&combo) {
            self.combos.push(combo);
            self.fx
                .spawn_popup(pos - Vec2::Y * 50.0, combo.name().into(), combo.color());
        }
        self.fx.spawn_ring(pos, COMBO_REACH * 0.7, combo.color());
        let near = |e: &Enemy| -> bool { (e.pos - pos).length() < COMBO_REACH && !e.illusion };
        match combo {
            Combo::Inferno => {
                for k in 0..3 {
                    let spot: Vec2 = pos + from_angle(k as f32 * TAU / 3.0) * 30.0;
                    self.embers.push((spot, COMBO_FIRE, pilot));
                }
            }
            Combo::Shatter | Combo::Shrapnel => {
                let seeking: bool = combo == Combo::Shrapnel;
                for k in 0..SHARDS {
                    let dir: Vec2 = from_angle(k as f32 * TAU / SHARDS as f32 + 0.3);
                    self.bullets.push(Bullet {
                        damage: damage * SHARD_SHARE,
                        size: 9.0,
                        life: 0.6,
                        max_life: 0.6,
                        homing: if seeking { 8.0 } else { 0.0 },
                        owner: pilot,
                        shard: true,
                        tint: Some(combo.color()),
                        ..Bullet::new(weapon, pos + dir * 30.0, dir)
                    });
                }
            }
            Combo::Plague => {
                for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| near(e)) {
                    enemy.venom = enemy.venom.max(damage * 0.2);
                    enemy.venom_time = enemy.venom_time.max(3.0);
                }
            }
            Combo::Superconductor => {
                for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| near(e)) {
                    enemy.freeze();
                    enemy.chill = enemy.chill.max(1.5);
                }
            }
            Combo::Wildfire => {
                for enemy in self.enemies.iter_mut().filter(|e: &&mut Enemy| near(e)) {
                    enemy.burn = enemy.burn.max(2.5);
                    enemy.slayer = pilot;
                }
            }
        }
    }

    /// Has the armor of the enemy at `target` stop the bullet at `index`, and
    /// now and then send it back.
    fn deflect(&mut self, index: usize, target: usize) {
        let bullet: &mut Bullet = &mut self.bullets[index];
        let enemy: &mut Enemy = &mut self.enemies[target];
        let away: Vec2 = (bullet.pos - enemy.pos).normalise();
        let pos: Vec2 = bullet.pos;
        bullet.destroyed = true;
        bullet.blast = 0.0;
        bullet.split = None;

        if enemy.deflect_rest <= 0.0 {
            enemy.deflect_rest = DEFLECT_REST;
            let damage: f32 = enemy.kind.stats().shot_damage;
            self.bullets.push(Bullet::hostile(pos, away * DEFLECT_SPEED, damage));
        }
        self.burst(pos, (255, 240, 200), 5, 240.0, 0.25, 5.0);
        self.cue(Cue::Blocked);
    }

    /// Lightning from an enemy just hit to the ones nearest to it.
    fn arc_from(&mut self, (pilot, weapon): (usize, Option<WeaponType>), index: usize, damage: f32, color: Rgb) {
        let from: Vec2 = self.enemies[index].pos;
        let mut struck: Vec<u32> = vec![self.enemies[index].id];

        while struck.len() <= RAIL_ARCS
            && let Some(next) = self.nearest_enemy(from, ARC_JUMP, &struck)
        {
            struck.push(self.enemies[next].id);
            self.fx.spawn_beam(from, self.enemies[next].pos, color);
            self.damage_enemy((pilot, weapon), next, damage, from, Vec2::ZERO);
        }
    }

    /// Destroys bullets of opposite sides that meet. Charged ones survive it.
    fn cancel_bullets(&mut self) {
        let mut sparks: Vec<Vec2> = Vec::new();

        for i in 0..self.bullets.len() {
            for j in (i + 1)..self.bullets.len() {
                let (a, b): (&Bullet, &Bullet) = (&self.bullets[i], &self.bullets[j]);
                if a.friendly != b.friendly
                    && !a.destroyed
                    && !b.destroyed
                    && squares_overlap(a.pos, a.size, b.pos, b.size)
                {
                    let spent: (bool, bool) = (!a.charged && a.toughness == 0, !b.charged && b.toughness == 0);
                    sparks.push(a.pos);
                    for (k, gone) in [(i, spent.0), (j, spent.1)] {
                        let bullet: &mut Bullet = &mut self.bullets[k];
                        bullet.destroyed = gone;
                        if !gone && !bullet.friendly {
                            bullet.toughness = bullet.toughness.saturating_sub(1);
                        }
                    }
                }
            }
        }

        for pos in sparks {
            self.burst(pos, (255, 255, 168), 6, 200.0, 0.3, 5.0);
        }
    }

    /// Sends the pieces of a bullet flying all around. They leave alone
    /// whatever it hit.
    fn burst_apart(&mut self, bullet: &Bullet, split: Split) {
        let start: f32 = self.rng.unit() * TAU;
        for i in 0..split.count {
            let dir: Vec2 = from_angle(start + TAU * i as f32 / split.count as f32);
            let whole: Bullet = Bullet::new(split.weapon, bullet.pos, dir);
            self.bullets.push(Bullet {
                damage: split.damage,
                size: whole.size * 0.8,
                life: whole.life * 0.6,
                blast: whole.blast * 0.6,
                blast_damage: split.damage,
                ignites: bullet.ignites,
                chills: bullet.chills,
                tint: bullet.tint,
                struck: bullet.struck.clone(),
                ..whole
            });
        }
    }

    /// Removes spent bullets, setting off those that explode.
    fn sweep_bullets(&mut self) {
        let spent: Vec<Bullet> = self.bullets.extract_if(.., |b: &mut Bullet| b.destroyed).collect();

        for bullet in spent {
            let debt: bool = bullet.weapon == WeaponType::Echo && bullet.charged;
            if debt {
                self.open_debt(bullet.owner, bullet.pos, (bullet.blast, bullet.blast_damage));
            } else if bullet.friendly && bullet.blast > 0.0 {
                self.blasts.push(Blast {
                    pos:           bullet.pos,
                    radius:        bullet.blast,
                    enemy_damage:  bullet.blast_damage,
                    player_damage: 0.0,
                    color:         bullet.color(),
                    owner:         Some(bullet.owner),
                    burn:          Burn::Fire,
                    weapon:        Some(bullet.weapon),
                    heavy:         false,
                });
            }
            if let Some(split) = bullet.split {
                self.burst_apart(&bullet, split);
            }
            if bullet.seeks {
                self.blow_up(bullet.pos, crate::gfx::effects::Size::Small, Burn::Goo, SEEKER_COLOR);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        run::upgrade::Loadout,
        world::{
            Stats,
            arena::Arena,
            tests::{add_enemy, empty_world, fly},
        },
    };

    #[test]
    fn two_traits_together_set_off_a_combo_and_one_alone_does_not() {
        for (blast, combo) in [(0.0, false), (60.0, true)] {
            let mut world: World = empty_world();
            add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(300.0, 60.0));
            world.enemies[0].health = 1e6;
            world.bullets.push(Bullet {
                ignites: true,
                blast,
                ..Bullet::new(WeaponType::Pulse, Vec2::new(300.0, 60.0), Vec2::ZERO)
            });
            fly(&mut world, 2);
            assert_eq!(world.combos.contains(&Combo::Inferno), combo, "blast {blast}");
            assert_eq!(!world.embers.is_empty(), combo, "blast {blast}");
        }

        let mut world: World = empty_world();
        add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(300.0, 60.0));
        world.enemies[0].health = 1e6;
        world.bullets.push(Bullet {
            chills: true,
            bounces: 2,
            ..Bullet::new(WeaponType::Pulse, Vec2::new(300.0, 60.0), Vec2::ZERO)
        });
        fly(&mut world, 1);
        let shards: usize = world.bullets.iter().filter(|b: &&Bullet| b.shard).count();
        assert_eq!(shards, SHARDS);
    }

    #[test]
    fn a_piercing_bullet_hits_each_enemy_once() {
        let mut world: World = empty_world();
        world.players[0].pos = Vec2::new(100.0, 60.0);
        world.players[0].equip(WeaponType::Railgun);
        add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(200.0, 60.0));
        world.shoot(0);

        fly(&mut world, 60);
        assert_eq!(world.enemies[0].health, 200.0 - WeaponType::Railgun.stats().damage);
    }

    #[test]
    fn damage_counts_to_the_weapon_and_the_ship_that_dealt_it() {
        let mut world: World = World::crew(1, &[Ship::Vanguard, Ship::Phantom], 1);
        world.clear_arena();
        world.arena = Arena::open();
        world.players[0].pos = Vec2::new(100.0, 400.0);
        world.players[1].pos = Vec2::new(100.0, 60.0);
        world.players[1].equip(WeaponType::Railgun);
        world.players[1].loadout = Loadout::new(Ship::Phantom);
        add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(200.0, 60.0));
        world.enemies[0].health = 10_000.0;
        world.shoot(1);
        fly(&mut world, 60);

        let dealt: f32 = 10_000.0 - world.enemies[0].health;
        let stats: &Stats = &world.players[1].stats;
        assert!(dealt > 0.0);
        assert!((stats.damage[WeaponType::Railgun as usize] - dealt).abs() < 0.01, "{stats:?}");
        assert_eq!(stats.dealt(), stats.damage[WeaponType::Railgun as usize]);
        assert_eq!(world.players[0].stats.dealt(), 0.0);
    }

    #[test]
    fn a_lance_hits_neighbours_once_each_at_any_frame_rate() {
        for rate in [30, 60, 6000] {
            let mut world: World = empty_world();
            world.players[0].pos = Vec2::new(100.0, 60.0);
            world.players[0].equip(WeaponType::Railgun);
            world.players[0].charge.level = 1.0;
            for y in [42.0, 78.0] {
                add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(260.0, y));
            }
            for enemy in &mut world.enemies {
                enemy.health = 10_000.0;
            }
            world.release_charge(0);

            let damage: f32 = world.bullets[0].damage;
            for _ in 0..rate {
                world.step_combat(1.0 / rate as f32, false);
            }
            for enemy in &world.enemies {
                assert!(
                    (enemy.health - (10_000.0 - damage)).abs() < 0.1,
                    "{rate} FPS left {}",
                    enemy.health
                );
            }
        }
    }

    #[test]
    fn a_charged_shot_swallows_enemy_bullets() {
        let mut world: World = empty_world();
        world.players[0].pos = Vec2::new(100.0, 60.0);
        world.players[0].charge.level = 1.0;
        world.release_charge(0);
        world
            .bullets
            .push(Bullet::hostile(Vec2::new(160.0, 60.0), Vec2::ZERO, 10.0));
        fly(&mut world, 10);

        assert_eq!(world.bullets.len(), 1);
        assert!(world.bullets[0].charged);
    }

    #[test]
    fn fire_keeps_burning_after_the_flame() {
        let mut world: World = empty_world();
        world.players[0].pos = Vec2::new(100.0, 60.0);
        world.players[0].equip(WeaponType::Flare);
        add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(180.0, 60.0));
        world.shoot(0);
        fly(&mut world, 20);
        assert!(world.enemies[0].burn > 0.0);
    }

    #[test]
    fn a_split_comet_lets_go_of_two_smaller_ones_once_as_it_hits() {
        for (tricks, comets) in [(&[][..], 1), (&[Upgrade::SplitComet][..], 3)] {
            let mut world: World = empty_world();
            world.enemies.clear();
            (world.players[0].pos, world.players[0].facing) = (Vec2::new(600.0, 600.0), 0.0);
            for trick in tricks {
                world.players[0].loadout.grant(*trick);
            }
            for away in [150.0, 190.0] {
                add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(600.0 + away, 600.0));
                let foe: &mut Enemy = world.enemies.last_mut().unwrap();
                (foe.health, foe.max_health, foe.stun) = (1e6, 1e6, 99.0);
            }
            world.players[0].charge.level = 1.0;
            world.release_charge(0);
            let whole: f32 = world.bullets[0].damage;
            let mut most: usize = 0;
            for _ in 0..30 {
                fly(&mut world, 1);
                most = most.max(world.bullets.len());
            }
            assert_eq!(most, comets);
            assert!(
                world
                    .bullets
                    .iter()
                    .filter(|b: &&Bullet| b.damage < whole * 0.5)
                    .count()
                    <= 2
            );
        }
    }

    #[test]
    fn every_hit_shows_how_much_it_did_on_its_own() {
        use crate::gfx::effects::Fx;

        let mut world: World = empty_world();
        add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(600.0, 400.0));
        world.enemies[0].health = 10_000.0;
        world.fx.record();
        for damage in [30.0, 45.0] {
            world.damage_enemy((0, None), 0, damage, Vec2::new(500.0, 400.0), Vec2::ZERO);
        }
        let shown: Vec<(f32, bool)> = world
            .fx
            .take_recorded()
            .into_iter()
            .filter_map(|f: Fx| match f {
                Fx::Number { amount, crit, .. } => Some((amount, crit)),
                _ => None,
            })
            .collect();
        assert_eq!(shown.len(), 2);
        for ((amount, crit), damage) in shown.into_iter().zip([30.0, 45.0]) {
            let most: f32 = damage * world.players[0].loadout.crit_multiplier();
            assert!(if crit {
                amount <= most + 1e-3
            } else {
                (amount - damage).abs() < 1e-3
            });
        }
    }

    #[test]
    fn armor_sends_shots_back_except_through_its_gap() {
        for (turn, hurt) in [(PI, true), (0.0, false)] {
            let mut world: World = empty_world();
            world.players[0].pos = Vec2::new(100.0, 60.0);
            add_enemy(&mut world, EnemyKind::Warden, Vec2::new(260.0, 60.0));
            world.enemies[0].turn = turn;
            world.shoot(0);
            fly(&mut world, 20);
            assert_eq!(world.enemies[0].health < world.enemies[0].max_health, hurt);
            assert_eq!(world.bullets.iter().any(|b: &Bullet| !b.friendly), !hurt);
        }
    }
}
