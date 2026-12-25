//! What each relic does, and how they are given.

use super::*;

#[test]
fn a_vanguard_s_relics_leave_fire_and_wipe_shots_out() {
    let mut world: World = holding(Ship::Vanguard, Relic::CometTrail);
    for _ in 0..20 {
        world.step(DT, &boosting(Vec2::X));
    }
    assert!(!world.embers.is_empty());
    let spot: Vec2 = world.embers[0].0;
    add_enemy(&mut world, EnemyKind::Behemoth, spot);
    let full: f32 = world.enemies[0].health;
    world.step_embers(0.1);
    assert!(world.enemies[0].health < full);

    let mut world: World = holding(Ship::Vanguard, Relic::Slipstream);
    world.step(DT, &boosting(Vec2::X));
    let near: Vec2 = world.players[0].pos + Vec2::Y * 20.0;
    world.bullets.push(Bullet::hostile(near, Vec2::ZERO, 10.0));
    world.step(DT, &boosting(Vec2::X));
    assert!(world.bullets.iter().all(|b: &Bullet| b.friendly));
}

#[test]
fn a_bulwark_s_relics_cover_allies_and_stun() {
    for (relic, caught) in [(Relic::Bastion, true), (Relic::Shockplate, false)] {
        let mut world: World = holding(Ship::Bulwark, relic);
        world.step(DT, &boosting(Vec2::ZERO));
        let far: Vec2 = world.players[0].pos + Vec2::X * (GUARD_RADIUS * 1.8);
        world.bullets.push(Bullet::hostile(far, Vec2::ZERO, 10.0));
        world.step(DT, &boosting(Vec2::ZERO));
        assert_eq!(world.bullets.iter().all(|b: &Bullet| b.friendly), caught, "{relic:?}");
    }

    let mut world: World = holding(Ship::Bulwark, Relic::Shockplate);
    let spot: Vec2 = world.players[0].pos + Vec2::X * 40.0;
    add_enemy(&mut world, EnemyKind::Behemoth, spot);
    world.enemies[0].health = 1e6;
    world.step(DT, &boosting(Vec2::ZERO));
    world.step(DT, &boosting(Vec2::ZERO));
    assert!(world.enemies[0].stun > 0.0);
}

#[test]
fn a_phantom_s_relics_tear_through_and_warp_again_for_free() {
    let mut world: World = holding(Ship::Phantom, Relic::Rift);
    let spot: Vec2 = world.players[0].pos + Vec2::X * 120.0;
    add_enemy(&mut world, EnemyKind::Behemoth, spot);
    world.enemies[0].health = 1e6;
    world.step(DT, &boosting(Vec2::X));
    assert!(world.enemies[0].health < 1e6);

    let mut world: World = holding(Ship::Phantom, Relic::Echo);
    world.step(DT, &boosting(Vec2::X));
    let spent: f32 = world.players[0].ability.energy;
    let start: Vec2 = world.players[0].pos;
    world.step(DT, &PlayerInput::default());
    world.step(DT, &boosting(Vec2::Y));
    assert!(world.players[0].pos != start);
    assert!(world.players[0].ability.energy >= spent);
}

#[test]
fn relics_for_any_ship_do_what_they_say() {
    let mut world: World = holding(Ship::Vanguard, Relic::Graviton);
    world.players[0].charge.level = 1.0;
    let start: Vec2 = world.players[0].pos;
    world.release_charge(0);
    let mixed: Rgb = (255 / 2 + 235 / 2, 255 / 2 + 110 / 2, 120 / 2 + 255 / 2);
    assert!(
        world
            .bullets
            .iter()
            .any(|b: &Bullet| b.charged && b.tint == Some(mixed))
    );
    for _ in 0..90 {
        world.step(DT, &PlayerInput::default());
    }
    let well: &Bullet = world.bullets.iter().find(|b: &&Bullet| b.well).unwrap();
    assert!(((well.pos - start).length() - GRAVITON_AHEAD).abs() < 30.0 && well.vel.length() < 20.0);

    let mut world: World = holding(Ship::Vanguard, Relic::ScrapShield);
    let pickup: Pickup = Pickup {
        pos:   world.players[0].pos,
        kind:  PickupKind::Heal,
        life:  5.0,
        quirk: None,
    };
    world.collect(0, &pickup);
    assert!(world.players[0].aegis.up);

    let mut world: World = holding(Ship::Vanguard, Relic::Bloodlust);
    let spot: Vec2 = world.players[0].pos + Vec2::X * 500.0;
    add_enemy(&mut world, EnemyKind::Skitter, spot);
    world.enemies[0].health = 0.0;
    world.step(DT, &PlayerInput::default());
    assert!(world.players[0].rush > 0.0);

    let mut world: World = holding(Ship::Vanguard, Relic::Voltaic);
    let spot: Vec2 = world.players[0].pos + Vec2::X * 200.0;
    add_enemy(&mut world, EnemyKind::Behemoth, spot);
    world.enemies[0].health = 1e6;
    world.players[0].invulnerable = 0.0;
    assert!(world.hurt_player(0, 5.0));
    assert!(world.enemies[0].health < 1e6);

    let mut world: World = crew_of_two();
    world.players[1].pos = world.players[0].pos + Vec2::X * 300.0;
    assert!(world.take_relic(0, Relic::TetherLink));
    let spot: Vec2 = world.players[0].pos + Vec2::X * 150.0;
    add_enemy(&mut world, EnemyKind::Behemoth, spot);
    world.enemies[0].health = 1e6;
    world.step_tethers(0.1);
    assert_eq!(world.tethers(), vec![(0, 1)]);
    assert!(world.enemies[0].health < 1e6);
}

#[test]
fn an_hourglass_stops_enemies_once_a_wave_and_only_low_on_hull() {
    let mut world: World = holding(Ship::Vanguard, Relic::Hourglass);
    world.demo = false;
    let spot: Vec2 = world.players[0].pos + Vec2::X * 500.0;
    add_enemy(&mut world, EnemyKind::Behemoth, spot);
    let full: f32 = world.players[0].loadout.max_health();
    for (health, stops) in [(full, false), (full * 0.4, true), (full * 0.4, false)] {
        world.enemies[0].stun = 0.0;
        world.players[0].health = health;
        world.players[0].invulnerable = 0.0;
        assert!(world.hurt_player(0, full * 0.1));
        assert_eq!(world.enemies[0].stun > 0.0, stops, "at {health}");
    }
}

#[test]
fn shots_bend_away_from_a_lodestone_and_into_a_lightning_rod() {
    let closest = |ship: Ship, relic: Option<Relic>, aside: f32| -> f32 {
        let mut world: World = relic.map_or_else(|| world_with(ship), |r: Relic| holding(ship, r));
        world.demo = true;
        let pos: Vec2 = world.players[0].pos;
        world.players[0].ability.active = true;
        world
            .bullets
            .push(Bullet::hostile(pos + Vec2::new(300.0, aside), -Vec2::X * 300.0, 10.0));
        let mut best: f32 = f32::MAX;
        for _ in 0..90 {
            world.bend_shots(0, DT);
            let bullet: &mut Bullet = &mut world.bullets[0];
            bullet.pos += bullet.vel * DT;
            assert!((bullet.vel.length() - 300.0).abs() < 0.1);
            best = best.min((bullet.pos - pos).length());
        }
        best
    };
    assert!(closest(Ship::Vanguard, Some(Relic::Lodestone), 12.0) > closest(Ship::Vanguard, None, 12.0) + 5.0);
    assert!(closest(Ship::Vanguard, Some(Relic::Lodestone), 0.0) < 40.0);
    assert!(closest(Ship::Bulwark, None, 150.0) > 140.0);
    assert!(closest(Ship::Bulwark, Some(Relic::LightningRod), 150.0) < GUARD_RADIUS);
}

#[test]
fn a_hair_trigger_fires_what_is_picked_up_for_nothing() {
    let mut world: World = holding(Ship::Vanguard, Relic::HairTrigger);
    world.players[0].charge.level = 0.4;
    let pickup = |kind: PickupKind| -> Pickup {
        Pickup {
            pos: center(),
            kind,
            life: 5.0,
            quirk: None,
        }
    };
    world.collect(0, &pickup(PickupKind::Heal));
    assert!(world.bullets.is_empty());
    world.collect(0, &pickup(PickupKind::Weapon(WeaponType::Railgun)));
    assert!(world.bullets.iter().any(|b: &Bullet| b.charged));
    assert_eq!(world.players[0].charge.level, 0.4);
    assert_eq!(world.players[0].arms.ammo, world.room(0));
    assert_eq!(world.players[0].weapon(), WeaponType::Railgun);
}

#[test]
fn a_soul_lantern_strikes_every_so_many_kills() {
    let mut world: World = holding(Ship::Vanguard, Relic::SoulLantern);
    let ship: Vec2 = world.players[0].pos;
    add_enemy(&mut world, EnemyKind::Behemoth, ship + Vec2::X * 200.0);
    world.enemies[0].health = 1e6;
    for kill in 1..=SOULS {
        assert_eq!(world.enemies[0].health, 1e6, "before kill {kill}");
        add_enemy(&mut world, EnemyKind::Skitter, ship + Vec2::Y * 400.0);
        world.enemies[1].health = 0.0;
        world.resolve_deaths();
    }
    assert!(world.enemies[0].health < 1e6);
}

#[test]
fn an_anchored_ship_pierces_only_while_it_stands_still() {
    let mut world: World = holding(Ship::Vanguard, Relic::Anchor);
    let mut pierce = |direction: Vec2| -> u32 {
        world.bullets.clear();
        world.players[0].shoot_cooldown = 0.0;
        let input: PlayerInput = PlayerInput {
            direction,
            shoot: true,
            ..PlayerInput::default()
        };
        world.step(DT, &input);
        world.bullets[0].pierce
    };
    let moving: u32 = pierce(Vec2::X);
    assert!(pierce(Vec2::ZERO) > moving);
}

#[test]
fn a_satellite_hurts_what_it_touches_as_much_at_any_frame_rate() {
    let hurt = |rate: u32| -> f32 {
        let mut world: World = holding(Ship::Vanguard, Relic::Satellite);
        for _ in 0..rate {
            world.enemies.clear();
            let rock: Vec2 = world.satellite(0).expect("no rock");
            add_enemy(&mut world, EnemyKind::Behemoth, rock);
            world.enemies[0].health = 1e6;
            world.step_satellites(1.0 / rate as f32);
        }
        world.players[0].stats.other
    };
    assert!(hurt(60) > 100.0);
    assert!((hurt(60) - hurt(600)).abs() < hurt(60) * 0.1);
    assert!(world_with(Ship::Vanguard).satellite(0).is_none());
}

#[test]
fn a_wingman_fires_along_for_a_while() {
    let mut world: World = holding(Ship::Vanguard, Relic::Wingman);
    world.shoot(0);
    let alone: usize = world.bullets.len();
    world.step(DT, &boosting(Vec2::X));
    assert_eq!(world.wings.len(), 1);
    world.bullets.clear();
    world.shoot(0);
    assert_eq!(world.bullets.len(), alone * 2);
    for _ in 0..130 {
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.wings.is_empty());
}

#[test]
fn an_undertow_drags_enemies_along_a_warp() {
    let dragged = |relic: Relic| -> f32 {
        let mut world: World = holding(Ship::Phantom, relic);
        let spot: Vec2 = world.players[0].pos - Vec2::X * 80.0;
        add_enemy(&mut world, EnemyKind::Skitter, spot);
        world.step(DT, &boosting(Vec2::X));
        for _ in 0..30 {
            world.step(DT, &PlayerInput::default());
        }
        world.enemies[0].pos.x - spot.x
    };
    assert!(dragged(Relic::Undertow) > dragged(Relic::Echo) + 80.0);
}

#[test]
fn a_relic_is_kept_once_and_only_by_its_ship() {
    let mut world: World = World::sandbox(6, Ship::Vanguard);
    assert!(world.take_relic(0, Relic::Bloodlust));
    assert!(!world.take_relic(0, Relic::Bloodlust));
    assert!(!world.take_relic(0, Relic::Echo));
    let offer: Vec<Relic> = world.relics_for(0);
    assert!(offer.iter().all(|r: &Relic| *r != Relic::Bloodlust));
}

#[test]
fn points_make_up_for_relics_once_there_are_none_left() {
    let mut world: World = World::crew(6, &[Ship::Vanguard, Ship::Phantom], 1);
    let before: Vec<u32> = world.players.iter().map(|p: &Player| p.loadout.points).collect();
    for relic in Relic::ALL {
        world.take_relic(0, relic);
    }
    assert!(world.relics_for(0).is_empty() && !world.relics_for(1).is_empty());
    world.make_up_for_relics();
    assert_eq!(world.players[0].loadout.points, before[0] + SPARE_RELIC);
    assert_eq!(world.players[1].loadout.points, before[1]);
}
