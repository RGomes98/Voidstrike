//! The weapons ships carry, and charging them.

use super::*;

#[test]
fn weapons_turn_up_late_one_at_a_time_and_never_carry_over() {
    let mut world: World = empty_world();
    world.start_wave(2);
    world.arrivals.queue.clear();
    let weapons = |world: &World| -> usize {
        world
            .pickups
            .iter()
            .filter(|p: &&Pickup| matches!(p.kind, PickupKind::Weapon(_)))
            .count()
    };
    let mut first: Option<f32> = None;
    for step in 0..(200.0 / DT) as usize {
        world.step(DT, &PlayerInput::default());
        assert!(weapons(&world) <= 1);
        if first.is_none() && weapons(&world) == 1 {
            first = Some(step as f32 * DT);
        }
    }
    assert!(first.is_some_and(|t: f32| t >= FIRST_WEAPON_PICKUP - 1.0), "{first:?}");

    world.start_wave(3);
    assert_eq!(weapons(&world), 0);
}

#[test]
fn the_weapon_in_hand_swaps_and_refills() {
    let mut world: World = empty_world();
    let swap: PlayerInput = PlayerInput {
        swap: true,
        ..PlayerInput::default()
    };
    world.step(DT, &swap);
    assert_eq!(world.players[0].weapon(), WeaponType::Pulse);

    world.players[0].equip(WeaponType::Plasma);
    world.players[0].arms.ammo = 3.0;
    world.step(DT, &swap);
    assert_eq!(world.players[0].weapon(), WeaponType::Pulse);
    world.step(DT, &swap);
    assert_eq!(
        (world.players[0].weapon(), world.players[0].arms.ammo),
        (WeaponType::Plasma, 3.0)
    );

    world.players[0].equip(WeaponType::Plasma);
    assert_eq!(world.players[0].arms.ammo, WeaponType::Plasma.stats().ammo);
}

#[test]
fn weapons_invested_in_turn_up_more() {
    let mut world: World = empty_world();
    world.players[0].loadout.grant(Upgrade::Stasis);
    let found: usize = (0..600)
        .filter(|_: &i32| world.pick_weapon() == WeaponType::Ion)
        .count();
    assert!((160..290).contains(&found), "{found} out of 600");
}

#[test]
fn siphoning_kills_fill_the_charge() {
    let mut world: World = empty_world();
    world.players[0].loadout.grant(Upgrade::Siphon);
    for _ in 0..25 {
        add_enemy(&mut world, EnemyKind::Skitter, Vec2::new(60.0, 60.0));
        world.enemies[0].health = 0.0;
        world.resolve_deaths();
    }
    assert_eq!(world.players[0].charge.level, 1.0);
}

#[test]
fn cooling_down_takes_as_long_at_any_frame_rate_and_nothing_charges_meanwhile() {
    let hold: PlayerInput = PlayerInput {
        charge: true,
        ..PlayerInput::default()
    };
    let cooling = |rate: u32| -> f32 {
        let dt: f32 = 1.0 / rate as f32;
        let mut world: World = empty_world();
        world.players[0].charge.level = 1.0;
        world.step(dt, &hold);
        assert!(world.players[0].charge.rest > 1.0);
        world.step(dt, &PlayerInput::default());

        let mut steps: u32 = 0;
        while world.players[0].charge.rest > 0.0 {
            world.step(dt, &hold);
            steps += 1;
            assert!(world.players[0].charge.rest <= 0.0 || world.players[0].charge.level <= 0.0);
        }
        steps as f32 / rate as f32
    };
    let (slow, fast): (f32, f32) = (cooling(60), cooling(3000));
    assert!((slow - fast).abs() < 0.05, "{slow} {fast}");
}

#[test]
fn a_stored_shot_waits_for_the_cooldown() {
    let mut world: World = empty_world();
    world.players[0].charge.level = 1.0;
    world.players[0].charge.rest = 1.0;
    let hold: PlayerInput = PlayerInput {
        charge: true,
        ..PlayerInput::default()
    };
    world.step(DT, &hold);
    assert!(world.bullets.is_empty());
}

#[test]
fn a_tap_never_fires_what_kills_charged() {
    let mut world: World = empty_world();
    world.players[0].charge.level = 0.5;
    for charge in [true, false] {
        let input: PlayerInput = PlayerInput {
            charge,
            ..PlayerInput::default()
        };
        world.step(DT, &input);
    }
    assert!(world.bullets.is_empty());
    assert_eq!(world.players[0].charge.level, 0.5);
}

#[test]
fn weapons_do_as_much_at_any_frame_rate() {
    for ship in Ship::ALL {
        let dealt = |rate: u32| -> f32 {
            let mut world: World = world_with(ship);
            let pos: Vec2 = world.players[0].pos + Vec2::X * 120.0;
            add_enemy(&mut world, EnemyKind::Behemoth, pos);
            world.enemies[0].health = 100_000.0;
            let input: PlayerInput = PlayerInput {
                aim: Some(pos),
                shoot: true,
                ..PlayerInput::default()
            };
            for _ in 0..rate * 3 {
                world.players[0].pos = pos - Vec2::X * 120.0;
                world.enemies[0].pos = pos;
                world.players[0].invulnerable = 1.0;
                world.bullets.retain(|b: &Bullet| b.friendly);
                world.step(1.0 / rate as f32, &input);
            }
            100_000.0 - world.enemies[0].health
        };
        let (slow, fast): (f32, f32) = (dealt(60), dealt(2000));
        assert!(slow > 50.0 && (slow - fast).abs() < fast * 0.15, "{ship:?}: {slow} {fast}");
    }
}

#[test]
fn every_ship_fires_its_own_weapon_and_charged_shot() {
    let mut shots: Vec<(WeaponType, &str)> = Vec::new();
    for ship in Ship::ALL {
        let mut world: World = world_with(ship);
        world.shoot(0);
        assert!(world.bullets.iter().all(|b: &Bullet| b.weapon == ship.weapon()));
        world.players[0].equip(WeaponType::Railgun);
        world.players[0].arms.ammo = 0.0;
        world.players[0].spend_ammo(1.0);
        assert_eq!(world.players[0].weapon(), ship.weapon());
        let shot: (WeaponType, &str) = (ship.weapon(), ship.weapon().charged_name());
        assert!(!shots.contains(&shot));
        shots.push(shot);
    }
}

#[test]
fn letting_go_early_fires_and_the_longer_held_the_stronger() {
    let hold: PlayerInput = PlayerInput {
        charge: true,
        ..PlayerInput::default()
    };
    let mut last: f32 = 0.0;
    for steps in [5, 20, 40, 60, 80] {
        let mut world: World = empty_world();
        for _ in 0..steps {
            world.step(DT, &hold);
            assert!(world.bullets.is_empty());
        }
        world.step(DT, &PlayerInput::default());
        assert_eq!(world.players[0].charge.level, 0.0);

        let damage: f32 = world.bullets.first().map_or(0.0, |b: &Bullet| b.damage);
        assert!(damage > last || steps == 5, "{steps} steps did {damage}");
        last = damage;
    }
    assert!(last > 0.0);

    let mut world: World = empty_world();
    world.players[0].charge.level = 1.0;
    world.release_charge(0);
    assert!(world.bullets[0].damage > last * 1.3);
}

#[test]
fn a_full_charge_keeps_until_the_next_press() {
    let mut world: World = empty_world();
    let hold: PlayerInput = PlayerInput {
        charge: true,
        ..PlayerInput::default()
    };
    for _ in 0..180 {
        world.step(DT, &hold);
    }
    for _ in 0..180 {
        world.step(DT, &PlayerInput::default());
    }
    assert_eq!(world.players[0].charge.level, 1.0);
    assert!(world.bullets.is_empty());

    world.step(DT, &hold);
    assert_eq!(world.players[0].charge.level, 0.0);
    assert!(!world.bullets.is_empty());

    for _ in 0..60 {
        world.step(DT, &hold);
    }
    assert_eq!(world.players[0].charge.level, 0.0);
}
