//! What ships do besides shooting: their abilities, tricks and shields.

use super::*;

#[test]
fn boosting_right_after_a_comet_rides_it_untouchable_until_it_ends() {
    let ride = |tricks: &[Upgrade], wait: usize| -> (f32, bool, bool) {
        let mut world: World = world_with(Ship::Vanguard);
        world.arena = Arena::open();
        world.enemies.clear();
        world.demo = false;
        let start: Vec2 = Vec2::new(500.0, 700.0);
        (world.players[0].pos, world.players[0].facing) = (start, 0.0);
        for trick in tricks {
            world.players[0].loadout.grant(*trick);
        }
        world.players[0].charge.level = 1.0;
        world.release_charge(0);
        for _ in 0..wait {
            world.step(DT, &PlayerInput::default());
        }
        let (mut rode, mut hurt): (bool, bool) = (false, false);
        for _ in 0..40 {
            world.step(DT, &boosting(Vec2::X));
            if world.players[0].riding {
                rode = true;
                hurt |= world.hurt_player(0, 5.0);
            }
        }
        let far: f32 = world.players[0].pos.x - start.x;
        for _ in 0..90 {
            world.step(DT, &PlayerInput::default());
        }
        assert!(!world.players[0].riding);
        (far, rode, hurt)
    };
    let (plain, rider): ((f32, bool, bool), (f32, bool, bool)) = (ride(&[], 2), ride(&[Upgrade::CometRider], 2));
    assert!(
        !plain.1 && rider.1 && !rider.2 && rider.0 > plain.0 + 60.0,
        "{plain:?} {rider:?}"
    );
    assert!(!ride(&[Upgrade::CometRider], 45).1);
}

#[test]
fn a_grudge_grows_with_what_the_shield_stops_and_goes_into_one_shockwave() {
    let mut world: World = world_with(Ship::Bulwark);
    world.players[0].loadout.grant(Upgrade::Grudge);
    world.enemies.clear();
    let strength = |world: &mut World| -> f32 {
        world.bullets.clear();
        world.players[0].charge.level = 1.0;
        world.release_charge(0);
        world.bullets[0].damage
    };
    let plain: f32 = strength(&mut world);
    world.bullets.clear();
    let pos: Vec2 = world.players[0].pos;
    for _ in 0..40 {
        world
            .bullets
            .push(Bullet::hostile(pos + Vec2::X * 30.0, Vec2::ZERO, 12.0));
    }
    world.step(DT, &boosting(Vec2::ZERO));
    assert_eq!(world.players[0].grudge, 1.0);
    assert!((strength(&mut world) / plain - 2.0).abs() < 1e-3);
    assert!((strength(&mut world) / plain - 1.0).abs() < 1e-3);
}

#[test]
fn a_blackout_has_enemies_go_for_where_a_phantom_warped_from() {
    let heads_back = |tricks: &[Upgrade]| -> bool {
        let mut world: World = world_with(Ship::Phantom);
        world.arena = Arena::open();
        world.players[0].pos = Vec2::new(900.0, 600.0);
        for trick in tricks {
            world.players[0].loadout.grant(*trick);
        }
        world.enemies.clear();
        world.warp(0, Vec2::X);
        add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(1020.0, 600.0));
        let before: f32 = world.enemies[0].pos.x;
        for _ in 0..20 {
            world.step(DT, &PlayerInput::default());
        }
        world.enemies[0].pos.x < before
    };
    assert!(heads_back(&[Upgrade::Blackout]) && !heads_back(&[]));
}

#[test]
fn a_bulwark_destroys_bullets_rams_and_takes_no_contact_damage() {
    let hold: PlayerInput = PlayerInput {
        ability: true,
        ..PlayerInput::default()
    };
    for reflects in [false, true] {
        let mut world: World = world_with(Ship::Bulwark);
        if reflects {
            world.players[0].loadout.grant(Upgrade::Mirror);
        }
        let pos: Vec2 = world.players[0].pos;
        add_enemy(&mut world, EnemyKind::Behemoth, pos + Vec2::X * 20.0);
        world
            .bullets
            .push(Bullet::hostile(pos + Vec2::Y * 40.0, Vec2::ZERO - Vec2::Y * 100.0, 10.0));
        for _ in 0..10 {
            world.step(DT, &hold);
        }
        assert_eq!(world.players[0].health, Ship::Bulwark.stats().health);
        assert!(world.enemies[0].health < world.enemies[0].max_health);
        assert!(world.bullets.iter().all(|b: &Bullet| b.friendly));
        assert_eq!(!world.bullets.is_empty(), reflects);
    }
}

/// A quiet map with a ship that learnt `trick`.
fn taught(ship: Ship, trick: Upgrade) -> World {
    let mut world: World = world_with(ship);
    world.demo = true;
    world.play(0, Card::Ability(trick));
    assert!(world.players[0].loadout.has(trick));
    world
}

#[test]
fn a_vanguard_s_tricks_refuel_charge_and_end_in_a_ring_of_shots() {
    for (trick, refuels) in [(Upgrade::Refuel, true), (Upgrade::Broadside, false)] {
        let mut world: World = taught(Ship::Vanguard, trick);
        world.step(DT, &boosting(Vec2::X));
        let spot: Vec2 = world.players[0].pos + Vec2::Y * 400.0;
        add_enemy(&mut world, EnemyKind::Skitter, spot);
        world.enemies[0].health = 0.0;
        let before: f32 = world.players[0].ability.energy;
        world.step(DT, &boosting(Vec2::X));
        assert_eq!(world.players[0].ability.energy > before, refuels, "{trick:?}");
    }

    let mut world: World = taught(Ship::Vanguard, Upgrade::Broadside);
    world.step(DT, &boosting(Vec2::X));
    assert!(world.bullets.is_empty());
    world.step(DT, &PlayerInput::default());
    assert_eq!(world.bullets.len(), BROADSIDE_SHOTS);
    world.step(DT, &PlayerInput::default());
    assert_eq!(world.bullets.len(), BROADSIDE_SHOTS);

    let mut world: World = taught(Ship::Vanguard, Upgrade::HotCore);
    for _ in 0..20 {
        world.step(DT, &boosting(Vec2::X));
    }
    assert!(world.players[0].charge.level > 0.1);
}

#[test]
fn a_bulwark_s_tricks_feed_throw_back_and_hurl() {
    let gained = |learnt: bool| -> f32 {
        let mut world: World = world_with(Ship::Bulwark);
        if learnt {
            world.play(0, Card::Ability(Upgrade::Absorber));
        }
        world.step(DT, &boosting(Vec2::ZERO));
        world.players[0].ability.energy = 0.5;
        for _ in 0..4 {
            let near: Vec2 = world.players[0].pos + Vec2::Y * 30.0;
            world.bullets.push(Bullet::hostile(near, Vec2::ZERO, 10.0));
        }
        world.step(DT, &boosting(Vec2::ZERO));
        world.players[0].ability.energy
    };
    assert!((gained(true) - gained(false) - ABSORBED * 4.0).abs() < 1e-4);

    let mut world: World = taught(Ship::Bulwark, Upgrade::Repulsor);
    let spot: Vec2 = world.players[0].pos + Vec2::X * (REPULSOR_REACH * 0.8);
    add_enemy(&mut world, EnemyKind::Skitter, spot);
    world.step(DT, &boosting(Vec2::ZERO));
    world.step(DT, &PlayerInput::default());
    assert!(world.enemies[0].vel.x > REPULSOR_PUSH * 0.7);

    let mut world: World = taught(Ship::Bulwark, Upgrade::WreckingBall);
    let ship: Vec2 = world.players[0].pos;
    add_enemy(&mut world, EnemyKind::Skitter, ship + Vec2::X * 40.0);
    add_enemy(&mut world, EnemyKind::Behemoth, ship + Vec2::X * 190.0);
    world.enemies[0].health = 1e6;
    let full: f32 = world.enemies[1].health;
    for _ in 0..30 {
        world.step(DT, &boosting(Vec2::ZERO));
    }
    assert!(world.enemies[1].health < full);
}

#[test]
fn a_phantom_s_tricks_cool_it_down_burst_and_feed_on_kills() {
    let mut world: World = taught(Ship::Phantom, Upgrade::ColdJump);
    world.players[0].charge.rest = 5.0;
    world.step(DT, &boosting(Vec2::X));
    assert_eq!(world.players[0].charge.rest, 0.0);

    let mut world: World = taught(Ship::Phantom, Upgrade::NeedleStorm);
    world.step(DT, &boosting(Vec2::X));
    assert_eq!(world.bullets.len(), STORM_NEEDLES);

    for (wait, fed) in [(1, true), (120, false)] {
        let mut world: World = taught(Ship::Phantom, Upgrade::Harvest);
        world.step(DT, &boosting(Vec2::X));
        for _ in 0..wait {
            world.step(DT, &PlayerInput::default());
        }
        world.players[0].ability.energy = 0.3;
        world.players[0].ability.delay = 1.0;
        let spot: Vec2 = world.players[0].pos + Vec2::Y * 400.0;
        add_enemy(&mut world, EnemyKind::Skitter, spot);
        world.enemies[0].health = 0.0;
        world.step(DT, &PlayerInput::default());
        assert_eq!(world.players[0].ability.energy > 0.4, fed, "{wait} steps after");
    }
}

#[test]
fn a_phantom_warps_over_rocks_but_never_into_one() {
    for seed in 0..40 {
        let mut world: World = World::new(seed, Ship::Phantom, 1);
        world.demo = true;
        for step in 0..400 {
            let before: Vec2 = world.players[0].pos;
            let input: PlayerInput = PlayerInput {
                direction: from_angle(step as f32 * 0.7),
                ability: step % 2 == 0,
                ..PlayerInput::default()
            };
            world.players[0].ability.energy = 1.0;
            world.step(DT, &input);
            assert!(!world.arena.blocked(world.players[0].pos, PLAYER_SIZE), "seed {seed}");
            assert!((world.players[0].pos - before).length() < WARP_DISTANCE + 20.0);
        }
    }
}

#[test]
fn a_warp_spends_energy_dodges_and_sets_up_its_upgrades() {
    let mut world: World = world_with(Ship::Phantom);
    for upgrade in [Upgrade::Ambush, Upgrade::Decoy, Upgrade::PhaseShift] {
        world.players[0].loadout.grant(upgrade);
    }
    let start: Vec2 = world.players[0].pos;
    add_enemy(&mut world, EnemyKind::Behemoth, start + Vec2::X * 60.0);
    let jump: PlayerInput = PlayerInput {
        direction: Vec2::ZERO - Vec2::X,
        ability: true,
        ..PlayerInput::default()
    };
    world.step(DT, &jump);
    assert!(world.players[0].pos.x < start.x - WARP_DISTANCE * 0.9);
    assert!(world.players[0].ability.energy < 0.7);
    assert!(world.players[0].invulnerable > 0.4 && world.players[0].warp.ambush > 0.9);

    for _ in 0..60 {
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.enemies[0].health < world.enemies[0].max_health);
}

#[test]
fn abilities_are_worth_the_same_at_any_frame_rate() {
    for ship in [Ship::Vanguard, Ship::Bulwark] {
        let outcome = |rate: u32| -> (f32, f32) {
            let mut world: World = world_with(ship);
            let pos: Vec2 = world.players[0].pos;
            add_enemy(&mut world, EnemyKind::Warden, pos);
            let hold: PlayerInput = PlayerInput {
                direction: Vec2::X,
                ability: true,
                ..PlayerInput::default()
            };
            for _ in 0..rate / 2 {
                world.players[0].pos = pos;
                world.enemies[0].pos = pos;
                world.players[0].invulnerable = 1.0;
                world.step(1.0 / rate as f32, &hold);
            }
            (
                world.players[0].ability.energy,
                world.enemies[0].max_health - world.enemies[0].health,
            )
        };

        let (slow, fast): ((f32, f32), (f32, f32)) = (outcome(60), outcome(6000));
        assert!((slow.0 - fast.0).abs() < 0.03, "{ship:?} energy {slow:?} {fast:?}");
        assert!((slow.1 - fast.1).abs() <= slow.1 * 0.1, "{ship:?} damage {slow:?} {fast:?}");
    }
}

#[test]
fn a_failsafe_survives_once_per_wave() {
    let mut world: World = empty_world();
    world.players[0].loadout.grant(Upgrade::Failsafe);
    world.players[0].health = 1.0;
    world.hurt_player(0, 9999.0);
    assert!(!world.all_down());

    world.players[0].invulnerable = 0.0;
    world.players[0].health = 1.0;
    world.hurt_player(0, 9999.0);
    assert!(world.all_down());
}

#[test]
fn invulnerability_absorbs_repeat_hits_and_a_shield_the_first() {
    let mut world: World = empty_world();
    assert!(world.hurt_player(0, 10.0));
    assert!(!world.hurt_player(0, 10.0));
    assert_eq!(world.players[0].health, world.players[0].loadout.max_health() - 10.0);

    world.players[0].invulnerable = 0.0;
    world.players[0].aegis.up = true;
    assert!(!world.hurt_player(0, 10.0));
    assert!(!world.players[0].aegis.up);
    assert_eq!(world.players[0].health, world.players[0].loadout.max_health() - 10.0);
}

#[test]
fn boosting_drains_until_empty_then_recovers() {
    let mut world: World = empty_world();
    let boosting: PlayerInput = PlayerInput {
        direction: Vec2::Y,
        ability: true,
        ..PlayerInput::default()
    };
    world.step(DT, &boosting);
    assert!(world.players[0].ability.active);

    let mut longest: u32 = 0;
    while world.players[0].ability.active {
        world.step(DT, &boosting);
        longest += 1;
    }
    assert!((45..120).contains(&longest), "lasted {longest} steps");
    assert!(world.players[0].ability.energy < BOOST_MINIMUM);

    for _ in 0..240 {
        world.step(DT, &PlayerInput::default());
    }
    assert_eq!(world.players[0].ability.energy, 1.0);
}

#[test]
fn armor_raises_and_heals_health() {
    let mut world: World = empty_world();
    world.players[0].health = 50.0;
    world.players[0].loadout.points = 1;
    assert!(world.take_upgrade(0, Upgrade::Bulkheads));
    assert_eq!(world.players[0].health, 75.0);
    assert_eq!(world.players[0].loadout.max_health(), 125.0);
}
