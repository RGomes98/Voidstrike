//! Several ships together: who is hit, credited and brought back.

use super::*;

#[test]
fn enemies_go_for_the_nearest_ship() {
    let mut world: World = crew_of_two();
    let near: Vec2 = world.players[1].pos;
    add_enemy(&mut world, EnemyKind::Skitter, near - Vec2::X * 300.0);
    idle_crew(&mut world, 30);
    assert!((world.enemies[0].pos - near).length() < 290.0);
}

#[test]
fn a_hit_is_credited_to_the_ship_that_fired() {
    let mut world: World = crew_of_two();
    let ship: Vec2 = world.players[1].pos;
    add_enemy(&mut world, EnemyKind::Behemoth, ship + Vec2::Y * 200.0);
    let shot: Bullet = world.plain_shot(1, WeaponType::Pulse, ship, Vec2::Y);
    assert_eq!(shot.owner, 1);
    world.bullets.push(shot);
    idle_crew(&mut world, 30);
    assert_eq!(world.enemies[0].slayer, 1);
    assert!(world.enemies[0].health < world.enemies[0].max_health);
}

#[test]
fn a_pickup_goes_to_whoever_touches_it() {
    let mut world: World = crew_of_two();
    world.pickups.push(Pickup {
        pos:   world.players[1].pos,
        kind:  PickupKind::Weapon(WeaponType::Ion),
        quirk: None,
        life:  5.0,
    });
    idle_crew(&mut world, 1);
    assert_eq!(world.players[1].arms.special, Some(WeaponType::Ion));
    assert_eq!(world.players[0].arms.special, None);
}

#[test]
fn a_wreck_comes_back_only_while_an_ally_stays_by_it() {
    let mut world: World = crew_of_two();
    world.players[1].health = 0.0;
    assert!(!world.all_down());

    idle_crew(&mut world, (REVIVE_TIME * 1.5 / DT) as usize);
    assert!(!world.players[1].alive());

    world.players[0].pos = world.players[1].pos - Vec2::X * (REVIVE_RADIUS / 2.0);
    idle_crew(&mut world, (REVIVE_TIME * 0.5 / DT) as usize);
    assert!(!world.players[1].alive() && world.revival(1) > 0.4);
    idle_crew(&mut world, (REVIVE_TIME * 0.6 / DT) as usize);
    let max: f32 = world.players[1].loadout.max_health();
    assert!((world.players[1].health - max * REVIVE_HEALTH).abs() < 1e-3);
    assert_eq!(world.players[0].stats.rescued, vec![1]);
    assert!(world.players[1].stats.rescued.is_empty());

    world.players[0].health = 0.0;
    world.players[1].health = 0.0;
    assert!(world.all_down());
}

#[test]
fn a_hit_shakes_only_the_screen_of_the_ship_hit() {
    let mut world: World = crew_of_two();
    world.players[1].invulnerable = 0.0;
    assert!(world.hurt_player(1, 10.0));
    assert!(world.players[1].jolt > 0.0);
    assert_eq!(world.players[0].jolt, 0.0);
    assert_eq!(world.fx.shake_offset(1.0), Vec2::ZERO);
}

#[test]
fn a_ship_whose_pilot_left_is_out_of_the_run_for_good() {
    let mut world: World = crew_of_two();
    world.players[1].absent = true;
    world.players[0].pos = world.players[1].pos;
    idle_crew(&mut world, (REVIVE_TIME * 1.5 / DT) as usize);
    assert!(!world.players[1].alive());
    assert_eq!(world.revival(1), 0.0);

    world.finish_wave();
    assert!(!world.players[1].alive());
    assert!(world.ships().len() == 1 && world.nearest_ship(world.players[1].pos) == Some(0));

    world.players[0].health = 0.0;
    assert!(world.all_down());
}

#[test]
fn a_ship_keeps_the_way_its_pilot_steers_for_its_engine() {
    let mut world: World = crew_of_two();
    let left: PlayerInput = PlayerInput {
        direction: Vec2::new(-3.0, 0.0),
        ..PlayerInput::default()
    };
    world.step_crew(DT, &[left, PlayerInput::default()]);
    assert_eq!(world.players[0].thrust, Vec2::new(-1.0, 0.0));
    assert_eq!(world.players[1].thrust, Vec2::ZERO);
}

#[test]
fn a_warp_leaves_its_trail_for_the_crew_to_see() {
    let mut world: World = World::crew(1, &[Ship::Phantom, Ship::Vanguard], 1);
    world.arena = Arena::open();
    world.fx.record();
    world.players[0].ability.energy = 1.0;
    world.warp(0, Vec2::X);
    let warped: bool = world
        .fx
        .take_recorded()
        .iter()
        .any(|fx: &crate::gfx::effects::Fx| matches!(fx, crate::gfx::effects::Fx::Warp { .. }));
    assert!(warped);
}

#[test]
fn every_wreck_is_back_for_the_next_wave() {
    let mut world: World = crew_of_two();
    world.players[0].health = 0.0;
    world.finish_wave();
    assert!(world.players[0].alive());
}

#[test]
fn each_ship_beyond_the_first_makes_a_wave_bigger_and_tougher() {
    let lone: World = World::new(3, Ship::Vanguard, 4);
    let mut pair: World = World::crew(3, &[Ship::Vanguard, Ship::Bulwark], 4);
    assert!(pair.arrivals.queue.len() > lone.arrivals.queue.len());

    let mut solo: World = World::new(3, Ship::Vanguard, 4);
    for world in [&mut solo, &mut pair] {
        world.enemies.clear();
        add_enemy(world, EnemyKind::Pylon, center());
    }
    let ratio: f32 = pair.enemies[0].max_health / solo.enemies[0].max_health;
    assert!((ratio - (1.0 + CREW_HEALTH)).abs() < 1e-4);
}
