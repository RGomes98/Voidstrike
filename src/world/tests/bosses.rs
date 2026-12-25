//! The bosses: their moves, how they guard themselves and how they go down.

use super::*;

#[test]
fn late_campaign_bosses_are_tougher_and_wild_ones_with_many_moves_softer() {
    assert_eq!(boss_health(false, 10, 2), 1.0);
    assert_eq!(boss_health(false, 15, 1), LATE_BOSS.1);
    assert_eq!(boss_health(false, FINAL_WAVE, 3), LATE_BOSS.1);
    assert_eq!(boss_health(true, 26, 3), 1.0);
    assert_eq!(boss_health(true, 30, 1), 1.0);
    assert_eq!(boss_health(true, 30, 2), WILD_BOSS.1);

    let mut world: World = World::new(3, Ship::Vanguard, 15);
    world.enemies.clear();
    world.spawn(EnemyKind::Reaper, center());
    let reaper: &Enemy = world
        .enemies
        .iter()
        .find(|e: &&Enemy| e.kind == EnemyKind::Reaper)
        .unwrap();
    let plain: Enemy = Enemy::new(0, EnemyKind::Reaper, center(), 15, &mut Rng::new(1));
    assert!((reaper.max_health / plain.max_health - LATE_BOSS.1).abs() < 1e-3);
}

/// A sandbox with a boss of that `kind` making `attack` only and not
/// guarding itself, the ship some way off.
fn facing(kind: EnemyKind, attack: Attack) -> World {
    let mut world: World = World::sandbox(4, Ship::Vanguard);
    world.arena = Arena::open();
    world.players[0].pos = center();
    world.demo = false;
    world.summon(kind, (None, Some(attack)));
    let boss: usize = world
        .enemies
        .iter()
        .position(|e: &Enemy| e.kind == kind)
        .expect("no boss");
    world.enemies.swap(0, boss);
    world.enemies.truncate(1);
    world.enemies[0].pos = center() + Vec2::X * 420.0;
    world.enemies[0].guard = None;
    world
}

#[test]
fn every_move_warns_lands_and_ends() {
    for attack in Attack::ALL {
        let mut world: World = facing(EnemyKind::Warden, attack);
        let (mut warned, mut ended, mut most): (bool, bool, usize) = (false, false, 0);
        for _ in 0..(12.0 / DT) as usize {
            world.players[0].health = world.players[0].loadout.max_health();
            world.step(DT, &PlayerInput::default());
            let hostile: usize = world.bullets.iter().filter(|b: &&Bullet| !b.friendly).count();
            let called: usize = world.enemies.len() - 1;
            let laid: usize =
                world.hazards.len() + world.fallout.clouds.len() + world.fallout.zones.len() + world.perils.mines.len();
            most = most.max(hostile + laid + called);
            match world.enemies[0].cast {
                Some(cast) if cast.attack == attack => warned = true,
                None if warned => ended = true,
                _ => {}
            }
            if ended {
                break;
            }
        }
        assert!(warned && ended, "{attack:?} warned {warned} ended {ended}");
        assert!(most > 0 || attack == Attack::Pull, "{attack:?} did nothing");
    }
}

#[test]
fn a_wall_of_fire_burns_a_ship_only_as_it_goes_over_it_and_never_in_a_dome() {
    for sheltered in [false, true] {
        let mut world: World = World::sandbox(4, Ship::Vanguard);
        world.demo = false;
        world.summon(EnemyKind::Behemoth, (None, None));
        world.enemies[0].pos = Vec2::splat(CELL);
        let ship: Vec2 = world.players[0].pos;
        if sheltered {
            world.fallout.zones.push(ship);
        }
        world.fallout.sweeps.push((ship + Vec2::X * 600.0, 0.0));
        let mut burnt_at: Option<f32> = None;
        for _ in 0..(2.0 / DT) as usize {
            world.players[0].pos = ship;
            world.step(DT, &PlayerInput::default());
            if burnt_at.is_none() && world.players[0].stats.taken > 0.0 {
                burnt_at = world.fallout.sweeps.first().map(|&(_, reach): &(Vec2, f32)| reach);
            }
        }
        match burnt_at {
            Some(reach) => assert!(!sheltered && (600.0..700.0).contains(&reach), "{reach}"),
            None => assert!(sheltered, "the fire went by"),
        }
        assert!(world.fallout.sweeps.is_empty() || world.fallout.sweeps[0].1 > 600.0);
    }
}

#[test]
fn a_jet_of_plasma_burns_what_is_along_it_and_nothing_beside_it() {
    for (aside, burnt) in [(0.0, true), (std::f32::consts::FRAC_PI_2, false)] {
        let mut world: World = facing(EnemyKind::Warden, Attack::Spiral);
        world.summon(EnemyKind::Behemoth, (None, None));
        world.enemies[1].pos = Vec2::splat(CELL);
        let gap: Vec2 = world.players[0].pos - world.enemies[0].pos;
        world.players[0].pos = world.enemies[0].pos + from_angle(gap.y.atan2(gap.x) + aside) * 300.0;
        world.enemies[0].cast = Some(Cast {
            attack: Attack::Spiral,
            left:   2.0,
            active: true,
            facing: gap.y.atan2(gap.x) - crate::foes::boss::JET_SPIN,
        });
        world.players[0].invulnerable = 0.0;
        world.step(DT, &PlayerInput::default());
        assert_eq!(world.players[0].stats.taken > 0.0, burnt, "aside {aside}");
    }
}

#[test]
fn a_leaping_boss_is_out_of_reach_in_the_air_and_lands_on_the_ship() {
    let mut world: World = facing(EnemyKind::Warden, Attack::Slam);
    let ship: Vec2 = world.players[0].pos;
    let mut aloft: bool = false;
    for _ in 0..(12.0 / DT) as usize {
        world.players[0].pos = ship;
        world.players[0].invulnerable = 0.0;
        world.step(DT, &PlayerInput::default());
        if world.enemies[0].airborne() && !aloft {
            aloft = true;
            let before: f32 = world.enemies[0].health;
            world.bullets.push(Bullet {
                damage: 50.0,
                ..Bullet::new(WeaponType::Pulse, world.enemies[0].pos, Vec2::ZERO)
            });
            world.step_combat(DT, false);
            assert_eq!(world.enemies[0].health, before, "hit in the air");
        }
        if aloft && world.enemies[0].cast.is_none() {
            break;
        }
    }
    assert!(aloft, "never leapt");
    assert!((world.enemies[0].pos - ship).length() < SLAM_RADIUS, "landed far off");
    assert!(world.players[0].stats.taken > 0.0, "the landing hurt nobody");
}

#[test]
fn a_diving_leviathan_comes_up_under_the_ship_inside_the_map() {
    let mut world: World = facing(EnemyKind::Leviathan, Attack::Dive);
    let ship: Vec2 = world.players[0].pos;
    let mut dove: bool = false;
    for _ in 0..(12.0 / DT) as usize {
        world.players[0].pos = ship;
        world.players[0].health = world.players[0].loadout.max_health();
        world.step(DT, &PlayerInput::default());
        dove |= world.enemies[0].airborne();
        if dove && world.enemies[0].cast.is_none() {
            break;
        }
    }
    let head: Vec2 = world.enemies[0].pos;
    assert!(dove, "never dove");
    assert!(
        (head - ship).length() < SURFACE_BLAST,
        "came up at {head:?}, the ship at {ship:?}"
    );
    let edge: Vec2 = crate::common::ARENA_SIZE;
    assert!((0.0..=edge.x).contains(&head.x) && (0.0..=edge.y).contains(&head.y));
}

#[test]
fn a_leviathan_breathes_out_of_its_mouth_at_the_ship_it_turned_to() {
    let mut world: World = facing(EnemyKind::Leviathan, Attack::Breath);
    let ship: Vec2 = world.players[0].pos + Vec2::new(-150.0, 300.0);
    let lair: Vec2 = world.enemies[0].pos;
    let off = |a: f32, b: f32| -> f32 { ((a - b + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI).abs() };
    let mut worst: Option<f32> = None;
    for _ in 0..(12.0 / DT) as usize {
        if world.enemies[0].cast.is_none() {
            let back: Vec2 = (ship - lair).normalise() * crate::foes::enemy::SEGMENT_GAP;
            world.enemies[0].pos = lair;
            for (k, piece) in world.enemies[0].trail.iter_mut().enumerate() {
                *piece = lair + back * (k + 1) as f32;
            }
        }
        world.players[0].pos = ship;
        world.players[0].health = world.players[0].loadout.max_health();
        world.step(DT, &PlayerInput::default());
        let leviathan: &Enemy = &world.enemies[0];
        let Some(cast) = leviathan.cast.filter(|c: &Cast| c.active && c.attack == Attack::Breath) else {
            if worst.is_some() {
                break;
            }
            continue;
        };
        let (_, breath): (Vec2, f32) = leviathan.jets()[0];
        if worst.is_none() {
            let toward: Vec2 = ship - leviathan.pos;
            assert!(off(cast.facing, toward.y.atan2(toward.x)) < 0.2, "breathed away from the ship");
        }
        let neck: Vec2 = leviathan.pos - leviathan.trail[0];
        let out: f32 = off(breath, neck.y.atan2(neck.x));
        worst = Some(worst.map_or(out, |w: f32| w.max(out)));
    }
    let worst: f32 = worst.expect("never breathed");
    assert!(worst < 0.5, "breathed {worst} radians off the way its head faced");
}

#[test]
fn a_coiling_leviathan_always_leaves_a_way_out() {
    let mut world: World = facing(EnemyKind::Leviathan, Attack::Coil);
    let ship: Vec2 = world.players[0].pos;
    let mut tightest: Option<f32> = None;
    for _ in 0..(12.0 / DT) as usize {
        world.players[0].pos = ship;
        world.players[0].health = world.players[0].loadout.max_health();
        world.step(DT, &PlayerInput::default());
        let leviathan: &Enemy = &world.enemies[0];
        let Some(cast) = leviathan.cast.filter(|c: &Cast| c.active && c.attack == Attack::Coil) else {
            continue;
        };
        let mut bearings: Vec<f32> = std::iter::once(leviathan.pos)
            .chain(leviathan.trail.iter().copied())
            .map(|p: Vec2| (p - leviathan.mark).y.atan2((p - leviathan.mark).x).rem_euclid(TAU))
            .collect();
        bearings.sort_by(f32::total_cmp);
        let widest: f32 = bearings
            .windows(2)
            .map(|w: &[f32]| w[1] - w[0])
            .fold(TAU - bearings[bearings.len() - 1] + bearings[0], f32::max);
        if cast.progress() > 0.8 {
            tightest = Some(tightest.map_or(widest, |t: f32| t.min(widest)));
        }
    }
    let gap: f32 = tightest.expect("never coiled");
    assert!(gap * 120.0 > PLAYER_SIZE * 2.0, "the coil closed to {gap} radians");
}

#[test]
fn a_leviathan_goes_up_a_piece_at_a_time_from_its_tail() {
    let mut world: World = World::sandbox(4, Ship::Vanguard);
    world.demo = true;
    world.summon(EnemyKind::Leviathan, (None, None));
    world.step(DT, &PlayerInput::default());
    let pieces: usize = world.enemies[0].trail.len();
    world.enemies[0].health = 0.0;
    world.step(DT, &PlayerInput::default());
    let mut shrank: bool = false;
    while let Some(husk) = world.husks.first() {
        shrank |= husk.trail.len() < pieces;
        world.step(DT, &PlayerInput::default());
    }
    assert!(shrank, "its body never went up");
    assert!(world.enemies.is_empty());
}

#[test]
fn a_twin_down_alone_comes_back_but_not_if_both_go_down_together() {
    let mut world: World = World::sandbox(4, Ship::Vanguard);
    world.demo = true;
    world.summon(EnemyKind::Twin, (None, None));
    let twins = |w: &World| -> usize { w.enemies.iter().filter(|e: &&Enemy| e.kind == EnemyKind::Twin).count() };
    assert_eq!(twins(&world), 2);

    world.enemies[0].health = 0.0;
    world.step(DT, &PlayerInput::default());
    assert_eq!((twins(&world), world.revivals.len()), (1, 1));
    assert!(world.husks.is_empty());
    for _ in 0..((TWIN_REVIVAL + 0.5) / DT) as usize {
        world.step(DT, &PlayerInput::default());
    }
    assert_eq!((twins(&world), world.revivals.len()), (2, 0));

    for twin in world
        .enemies
        .iter_mut()
        .filter(|e: &&mut Enemy| e.kind == EnemyKind::Twin)
    {
        twin.health = 0.0;
    }
    for _ in 0..((TWIN_REVIVAL + 0.5) / DT) as usize {
        world.step(DT, &PlayerInput::default());
    }
    assert_eq!((twins(&world), world.revivals.len()), (0, 0));
}

#[test]
fn a_leviathan_is_hurt_only_in_its_head_and_its_tail() {
    let mut world: World = World::sandbox(4, Ship::Vanguard);
    world.demo = true;
    world.summon(EnemyKind::Leviathan, (None, None));
    world.step(DT, &PlayerInput::default());
    let shot_at = |world: &mut World, piece: Option<usize>| -> f32 {
        let leviathan: &Enemy = &world.enemies[0];
        let pos: Vec2 = piece.map_or(leviathan.pos, |k: usize| leviathan.trail[k]);
        let before: f32 = leviathan.health;
        world.bullets.clear();
        world.bullets.push(Bullet {
            damage: 10.0,
            ..Bullet::new(WeaponType::Pulse, pos, Vec2::ZERO)
        });
        world.step_combat(DT, false);
        before - world.enemies[0].health
    };
    let last: usize = world.enemies[0].trail.len() - 1;
    assert!(shot_at(&mut world, None) > 0.0);
    assert_eq!(shot_at(&mut world, Some(last / 2)), 0.0);
    assert!(shot_at(&mut world, Some(last)) > 0.0);
}

#[test]
fn copies_burst_at_a_touch_for_nothing_and_pillars_stand_then_crumble() {
    let mut world: World = facing(EnemyKind::Overlord, Attack::Clones);
    world.demo = true;
    while world.enemies.len() < 3 {
        world.step(DT, &PlayerInput::default());
        world.enemies.retain(|e: &Enemy| e.kind != EnemyKind::Pylon);
    }
    let copies: Vec<u32> = world
        .enemies
        .iter()
        .filter(|e: &&Enemy| e.illusion)
        .map(|e: &Enemy| e.id)
        .collect();
    assert_eq!(copies.len(), 2);
    while !world.bullets.iter().any(|b: &Bullet| !b.friendly && b.damage == 0.0) {
        world.step(DT, &PlayerInput::default());
        assert!(world.wave_time < 30.0, "the copies never fired");
    }
    let score: u32 = world.score;
    world
        .enemies
        .iter_mut()
        .find(|e: &&mut Enemy| e.illusion)
        .unwrap()
        .health = 0.0;
    world.step(DT, &PlayerInput::default());
    assert_eq!(world.score, score);
    assert_eq!(world.enemies.iter().filter(|e: &&Enemy| e.illusion).count(), 1);

    let mut world: World = facing(EnemyKind::Overlord, Attack::Walls);
    world.demo = true;
    while !world.enemies.iter().any(|e: &Enemy| e.barrier) {
        world.step(DT, &PlayerInput::default());
    }
    let pillar: &Enemy = world.enemies.iter().find(|e: &&Enemy| e.barrier).unwrap();
    let (id, pos): (u32, Vec2) = (pillar.id, pillar.pos);
    assert!(
        !world
            .enemies
            .iter_mut()
            .find(|e: &&mut Enemy| e.id == id)
            .unwrap()
            .hurt(50.0, pos + Vec2::X)
    );
    for _ in 0..(7.0 / DT) as usize {
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.enemies.iter().all(|e: &Enemy| e.id != id));
}

#[test]
fn the_tip_of_a_leviathans_tail_is_hurt_however_it_guards_its_head() {
    for guard in [Guard::Armor, Guard::Mirror] {
        for side in 0..8 {
            let mut world: World = World::sandbox(3, Ship::Vanguard);
            world.summon(EnemyKind::Leviathan, (Some(guard), None));
            let boss: &mut Enemy = world
                .enemies
                .iter_mut()
                .find(|e: &&mut Enemy| e.kind.is_boss())
                .unwrap();
            boss.shifting = 0.0;
            boss.turn = side as f32 * TAU / 8.0;
            let tail: Vec2 = *boss.trail.last().unwrap();
            let before: f32 = boss.health;
            assert!(!boss.deflects(tail + Vec2::X * 20.0), "{guard:?}");
            boss.hurt(10.0, tail + Vec2::X * 20.0);
            assert!(boss.health < before, "{guard:?} turned {side}");
        }
    }
}

#[test]
fn bosses_beyond_known_space_are_any_of_them_from_the_first_sector_on() {
    let mut met: Vec<EnemyKind> = Vec::new();
    for seed in 0..40 {
        let mut world: World = World::beyond(seed, Ship::Vanguard);
        world.start_wave(BOSS_EVERY);
        let boss: EnemyKind = world
            .arrivals
            .queue
            .iter()
            .copied()
            .find(|k: &EnemyKind| k.is_boss())
            .expect("no boss");
        assert!(world.guard.is_some(), "{boss:?} guards itself its own way");
        if !met.contains(&boss) {
            met.push(boss);
        }
    }
    assert!(met.len() >= 5, "only {met:?}");
}

#[test]
fn poison_canisters_land_on_a_ship_and_ahead_of_it_and_turn_to_gas_there() {
    let mut world: World = facing(EnemyKind::Hive, Attack::Miasma);
    world.players[0].vel = Vec2::new(200.0, 0.0);
    let mut aimed: Vec<Vec2> = Vec::new();
    for _ in 0..(12.0 / DT) as usize {
        world.players[0].health = world.players[0].loadout.max_health();
        world.step(DT, &PlayerInput::default());
        if aimed.is_empty() {
            aimed = world.fallout.shells.iter().map(|s: &Shell| s.to).collect();
        } else if world.fallout.shells.is_empty() {
            break;
        }
    }
    assert!(aimed.len() >= SHELLS, "{} shells", aimed.len());
    let ship: Vec2 = world.players[0].pos;
    assert!(aimed.iter().any(|to: &Vec2| (*to - ship).length() < CLOUD_RADIUS));
    for to in &aimed {
        assert!(world.fallout.clouds.iter().any(|c: &Cloud| c.pos == *to), "no gas at {to:?}");
    }
}

#[test]
fn smog_hurts_those_in_it_and_no_one_else() {
    let mut world: World = crew_of_two();
    world.players[0].invulnerable = 0.0;
    world.players[1].invulnerable = 0.0;
    world.fallout.clouds.push(Cloud {
        pos:    world.players[0].pos,
        radius: CLOUD_RADIUS,
        life:   CLOUD_LIFE,
        anchor: u32::MAX,
    });
    idle_crew(&mut world, 30);
    assert!(world.players[0].stats.taken > 0.0);
    assert_eq!(world.players[1].stats.taken, 0.0);
}

#[test]
fn a_pull_draws_ships_in_and_a_cataclysm_sends_fire_out_past_its_safe_spots() {
    let mut world: World = facing(EnemyKind::Warden, Attack::Pull);
    let start: f32 = (world.enemies[0].pos - world.players[0].pos).length();
    let mut closest: f32 = start;
    for _ in 0..(8.0 / DT) as usize {
        world.players[0].health = world.players[0].loadout.max_health();
        world.step(DT, &PlayerInput::default());
        closest = closest.min((world.enemies[0].pos - world.players[0].pos).length());
    }
    assert!(closest < start - 150.0, "{start} {closest}");

    let mut world: World = facing(EnemyKind::Warden, Attack::Cataclysm);
    for _ in 0..(16.0 / DT) as usize {
        world.players[0].health = world.players[0].loadout.max_health();
        world.step(DT, &PlayerInput::default());
        if world.enemies[0].cast.is_none() && world.enemies[0].casts > 0 {
            break;
        }
    }
    assert_eq!(world.fallout.sweeps.len(), 1, "no wall of fire went out");
    assert!(!world.fallout.zones.is_empty(), "the safe spots went before the fire did");
}

#[test]
fn a_boss_dealt_its_last_blow_blows_up_for_a_while_before_the_wave_clears() {
    let mut world: World = empty_world();
    add_enemy(&mut world, EnemyKind::Overlord, Vec2::new(900.0, 300.0));
    world.step(DT, &PlayerInput::default());
    for enemy in &mut world.enemies {
        enemy.health = 0.0;
    }
    world.step(DT, &PlayerInput::default());
    assert_eq!(world.husks.len(), 1);

    let mut steps: usize = 0;
    while !world.husks.is_empty() {
        assert!(!world.wave_cleared());
        world.step(DT, &PlayerInput::default());
        steps += 1;
        assert!(steps < 600, "the boss never blew up");
    }
    assert!(steps as f32 * DT > AGONY, "{steps}");
    for _ in 0..240 {
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.wave_cleared());
}

#[test]
fn bosses_beyond_the_campaign_guard_themselves_another_boss_s_way() {
    let mut mixed: Vec<(EnemyKind, Guard)> = Vec::new();
    for seed in 0..800 {
        let known: bool = seed % 4 == 0;
        let mut world: World = if known {
            World::new(seed, Ship::Vanguard, FINAL_WAVE)
        } else {
            World::beyond(seed, Ship::Vanguard)
        };
        world.demo = true;
        world.start_wave(if known {
            FINAL_WAVE
        } else {
            BOSS_EVERY * (1 + seed as u32 % 9)
        });
        let kind: EnemyKind = world
            .arrivals
            .queue
            .iter()
            .copied()
            .find(|k: &EnemyKind| k.is_boss())
            .unwrap();
        world.spawn(kind, center() + Vec2::X * 400.0);
        let boss: &Enemy = world.enemies.iter().find(|e: &&Enemy| e.kind.is_boss()).unwrap();

        if known {
            assert_eq!(boss.guard, kind.guard());
            continue;
        }
        let guard: Guard = boss.guard.unwrap();
        let rocky: bool = world.voyage.as_ref().unwrap().sector.shape != Shape::Open;
        assert!(guard.suits(kind, rocky));
        assert_eq!(
            boss.needs_pylons(),
            world.enemies.iter().any(|e: &Enemy| e.kind == EnemyKind::Pylon)
        );
        if !mixed.contains(&(kind, guard)) {
            mixed.push((kind, guard));
        }
    }
    assert_eq!(mixed.len(), 34);
}

#[test]
fn a_boss_takes_its_wards_along_and_patches_up_the_ship() {
    let mut world: World = empty_world();
    add_enemy(&mut world, EnemyKind::Overlord, Vec2::new(900.0, 300.0));
    assert_eq!(world.enemies.len(), 1 + PYLONS);
    assert!(!world.enemies[0].hurt(50.0, Vec2::ZERO));

    world.players[0].health = 10.0;
    world.enemies[0].health = 0.0;
    world.resolve_deaths();
    assert!(world.enemies.is_empty());
    assert!(world.players[0].health >= 10.0 + world.players[0].loadout.max_health() * BOSS_REPAIR);
}

#[test]
fn an_overlord_puts_its_pylons_back_up_in_every_phase() {
    let mut world: World = empty_world();
    add_enemy(&mut world, EnemyKind::Overlord, Vec2::new(900.0, 300.0));
    world.enemies.truncate(1);
    world.count_wards();
    assert!(world.enemies[0].hurt(1e9, Vec2::ZERO));
    world.step(DT, &PlayerInput::default());
    assert_eq!(world.enemies[0].phase, 2);
    assert_eq!(
        world
            .enemies
            .iter()
            .filter(|e: &&Enemy| e.kind == EnemyKind::Pylon)
            .count(),
        PYLONS
    );
}

#[test]
fn eggs_hatch_into_spores_and_heal_the_hive_unless_broken() {
    for broken in [false, true] {
        let mut world: World = empty_world();
        add_enemy(&mut world, EnemyKind::Hive, Vec2::new(900.0, 300.0));
        world.enemies[0].hurt(200.0, Vec2::ZERO);
        let before: f32 = world.enemies[0].health;
        add_enemy(&mut world, EnemyKind::Egg, Vec2::new(900.0, 500.0));
        if broken {
            world.enemies[1].health = 0.0;
        } else {
            world.enemies[1].fuse = Some(0.0);
            world.enemies[1].health = 0.0;
        }
        world.resolve_deaths();
        let spores: usize = world
            .enemies
            .iter()
            .filter(|e: &&Enemy| e.kind == EnemyKind::Spore)
            .count();
        assert_eq!(spores, if broken { 0 } else { EGG_BROOD });
        assert_eq!(world.enemies[0].health > before, !broken);
    }
}

#[test]
fn a_wardens_beam_hurts_on_its_line_and_leaves_the_gap_alone() {
    let mut world: World = empty_world();
    add_enemy(&mut world, EnemyKind::Warden, Vec2::new(900.0, 700.0));
    let boss: &Enemy = &world.enemies[0];
    let at = |angle: f32| -> Vec2 { boss.pos + from_angle(boss.turn + angle) * 400.0 };
    assert!(swept(boss, at(std::f32::consts::PI), (&Paces::default(), &[])));
    assert!(!swept(boss, at(0.0), (&Paces::default(), &[])) && !swept(boss, at(1.5), (&Paces::default(), &[])));
}

#[test]
fn even_the_strongest_build_takes_a_while_to_beat_a_boss() {
    for ship in Ship::ALL {
        for wave in (1..=5).map(|i: u32| i * BOSS_EVERY) {
            let mut world: World = World::new(9, ship, wave);
            world.demo = true;
            for past in 1..wave {
                world.wave = past;
                world.event = if past % BOSS_EVERY == 0 {
                    WaveEvent::Boss
                } else {
                    WaveEvent::None
                };
                world.players[0].loadout.points += 1;
                for upgrade in [
                    Upgrade::PowerCore,
                    Upgrade::Overclock,
                    Upgrade::Targeting,
                    Upgrade::Drone,
                ] {
                    world.take_upgrade(0, upgrade);
                }
                let own: WeaponType = ship.weapon();
                reward(&mut world, |c: &Card| {
                    matches!(c, Card::Mastery(w) | Card::Tune(w, _) if *w == own)
                        || matches!(c, Card::Fusion(u) if u.weapon() == Some(own))
                });
            }
            world.wave = wave;
            world.event = WaveEvent::Boss;
            let mut fought: f32 = 0.0;
            while !world.wave_clearing() && fought < 300.0 {
                let fighting: bool = world.enemies.iter().any(|e: &Enemy| e.kind.is_boss());
                fought += if fighting { DT } else { 0.0 };
                world.step(DT, &world.autopilot(0));
            }
            assert!(fought > 15.0, "{ship:?} beat wave {wave} in {fought}");
            assert!(world.wave_clearing(), "{ship:?} never beat wave {wave}");
        }
    }
}
