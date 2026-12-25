//! How waves go from start to end: spawns, events, kills, score and cards.

use super::*;

#[test]
fn the_points_a_kill_is_worth_rise_above_it_in_their_own_color() {
    use crate::gfx::effects::Fx;

    let mut world: World = empty_world();
    add_enemy(&mut world, EnemyKind::Skitter, center() + Vec2::new(300.0, 0.0));
    let pos: Vec2 = world.enemies[0].pos;
    world.enemies[0].health = -1.0;
    world.fx.record();
    world.step(DT, &PlayerInput::default());
    let points: Vec<([f32; 2], String, Rgb)> = world
        .fx
        .take_recorded()
        .into_iter()
        .filter_map(|f: Fx| match f {
            Fx::Popup { pos, text, color } if text.starts_with('+') => Some((pos, text, color)),
            _ => None,
        })
        .collect();
    assert_eq!(points.len(), 1);
    assert_eq!(points[0].2, SCORE_COLOR);
    assert!(points[0].0[1] < pos.y - SCORE_LIFT / 2.0);
}

#[test]
fn a_long_run_in_every_ship_stays_sane_and_always_progresses() {
    for (seed, ship) in Ship::ALL.into_iter().enumerate() {
        let mut world: World = World::new(seed as u64, ship, 1);
        world.demo = true;
        let mut armed: usize = 0;

        for dt in [DT, 1.0 / 30.0, 1.0 / 144.0].into_iter().cycle().take(400_000) {
            world.step(dt, &world.autopilot(0));
            world.cues.clear();
            assert_sane(&world);
            assert!(world.wave_time < 360.0, "{ship:?} stuck on wave {}", world.wave);

            if world.players[0].arms.special.is_none() {
                armed += 1;
                world.players[0].equip(WeaponType::PICKUPS[armed % WeaponType::PICKUPS.len()]);
            }
            if world.wave_cleared() {
                world.finish_wave();
                reward(&mut world, |_: &Card| true);
                world.start_wave(world.wave + 1);
            }
            if world.wave > FINAL_WAVE + 1 {
                break;
            }
        }

        assert!(world.wave > FINAL_WAVE, "{ship:?} only reached wave {}", world.wave);
        assert!(armed > WeaponType::PICKUPS.len());
    }
}

#[test]
fn nothing_hurts_once_the_wave_is_cleared() {
    let mut world: World = empty_world();
    world.asteroids.push(Asteroid {
        pos:   world.players[0].pos,
        timer: 0.5,
    });
    world
        .bullets
        .push(Bullet::hostile(world.players[0].pos, Vec2::ZERO, 50.0));
    world.step(DT, &PlayerInput::default());
    let after: f32 = world.players[0].health;

    for _ in 0..120 {
        world.step(DT, &PlayerInput::default());
        world.players[0].invulnerable = 0.0;
        assert!(!world.hurt_player(0, 50.0));
    }
    assert_eq!(world.players[0].health, after);
    assert!(world.asteroids.is_empty());
}

#[test]
fn the_game_is_won_only_by_clearing_the_final_wave() {
    for (wave, won) in [(FINAL_WAVE - 1, false), (FINAL_WAVE, true), (FINAL_WAVE + 1, false)] {
        let mut world: World = World::new(1, Ship::Vanguard, wave);
        assert!(!world.victorious());
        world.arrivals.queue.clear();
        for _ in 0..240 {
            world.step(DT, &PlayerInput::default());
        }
        assert_eq!(world.victorious(), won, "wave {wave}");
    }
}

/// A quiet wave of `event`, nothing in it but what the event brings.
fn eventful(event: WaveEvent) -> World {
    let mut world: World = empty_world();
    world.demo = true;
    world.event = event;
    world.lay_event();
    world
}

#[test]
fn an_ambush_springs_all_around_a_ship() {
    let mut world: World = eventful(WaveEvent::Ambush);
    let ship: Vec2 = world.players[0].pos;
    for _ in 0..30 {
        world.open_portal(EnemyKind::Skitter);
    }
    let close: usize = world
        .portals
        .iter()
        .filter(|p: &&Portal| ((p.pos - ship).length() - AMBUSH_RING).abs() < 1.0)
        .count();
    assert!(close > 20, "{close} of 30 close by");
}

#[test]
fn a_bounty_runs_pays_out_when_caught_and_gets_away_when_not() {
    let mut world: World = eventful(WaveEvent::Hunt);
    let quarry: &Enemy = world.enemies.iter().find(|e: &&Enemy| e.quarry).expect("no bounty");
    assert!(quarry.elite);
    let id: u32 = quarry.id;
    let away = |w: &World| -> f32 {
        w.enemies
            .iter()
            .find(|e: &&Enemy| e.id == id)
            .map_or(0.0, |e: &Enemy| (e.pos - w.players[0].pos).length())
    };
    world.enemies.iter_mut().find(|e: &&mut Enemy| e.id == id).unwrap().pos = world.players[0].pos + Vec2::X * 200.0;
    let start: f32 = away(&world);
    for _ in 0..60 {
        world.step(DT, &PlayerInput::default());
    }
    assert!(away(&world) > start, "{start} {}", away(&world));

    let score: u32 = world.score;
    world
        .enemies
        .iter_mut()
        .find(|e: &&mut Enemy| e.id == id)
        .unwrap()
        .health = 0.0;
    world.step(DT, &PlayerInput::default());
    assert!(world.score >= score + BOUNTY);
    assert!(
        world
            .pickups
            .iter()
            .any(|p: &Pickup| matches!(p.kind, PickupKind::Weapon(_)))
    );
    assert_eq!(world.objective.hunt_timer, 0.0);

    let mut world: World = eventful(WaveEvent::Hunt);
    for _ in 0..((HUNT_TIME + 1.0) / DT) as usize {
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.enemies.iter().all(|e: &Enemy| !e.quarry));
}

#[test]
fn a_beacon_wears_down_falls_or_pays_off_if_it_stands() {
    let mut world: World = eventful(WaveEvent::Escort);
    let pos: Vec2 = world.objective.beacon.as_ref().expect("no beacon").pos;
    let full: f32 = world.objective.beacon.as_ref().unwrap().health;
    add_enemy(&mut world, EnemyKind::Behemoth, pos);
    for _ in 0..30 {
        world.enemies[0].pos = pos;
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.objective.beacon.as_ref().unwrap().health < full);
    world.objective.beacon.as_mut().unwrap().health = 0.1;
    world.enemies[0].pos = pos;
    world.step(DT, &PlayerInput::default());
    assert!(world.objective.beacon.is_none());

    let mut world: World = eventful(WaveEvent::Escort);
    let score: u32 = world.score;
    world.step(DT, &PlayerInput::default());
    assert!(world.objective.beacon.is_none() && world.score >= score + BEACON_BONUS);
}

#[test]
fn there_is_always_somewhere_to_spawn() {
    for seed in 1..=24 {
        let mut world: World = World::new(seed, Ship::Vanguard, 1);
        let cells: Vec<Vec2> = world.arena.cells(false).collect();
        for cell in cells {
            world.players[0].pos = cell;
            let spot: Vec2 = world.free_spot();
            assert!(!world.arena.solid_at(spot));
        }
    }
}

#[test]
fn an_idle_player_dies() {
    let mut world: World = World::new(9, Ship::Vanguard, 1);
    for _ in 0..60 * 60 {
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.all_down());
    assert_eq!(world.score, 0);
}

#[test]
fn a_wave_clears_only_after_its_last_enemy_and_pays_a_point() {
    let mut world: World = empty_world();
    add_enemy(&mut world, EnemyKind::Behemoth, Vec2::new(60.0, 60.0));
    for _ in 0..90 {
        world.step(DT, &PlayerInput::default());
    }
    assert!(!world.wave_cleared());

    world.enemies[0].health = 0.0;
    for _ in 0..240 {
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.wave_cleared());

    world.finish_wave();
    assert_eq!(world.players[0].loadout.points, 1);
    assert!(world.take_upgrade(0, Upgrade::PowerCore));
    assert!(!world.take_upgrade(0, Upgrade::PowerCore));
}

#[test]
fn ascensions_multiply_and_keep_piling_up() {
    let mut world: World = World::beyond(3, Ship::Vanguard);
    let damage = |w: &World| -> f32 { w.plain_shot(0, WeaponType::Pulse, center(), Vec2::X).damage };
    world.play(0, Card::Tune(WeaponType::Pulse, crate::run::deck::Tuning::Damage));
    let (hit, hull): (f32, f32) = (damage(&world), world.players[0].loadout.max_health());
    for _ in 0..10 {
        world.play(0, Card::Ascension(Ascent::Guns));
        world.play(0, Card::Ascension(Ascent::Hull));
    }
    let most: f32 = 1.2_f32.powi(10);
    assert!((damage(&world) / hit - most).abs() < 0.01);
    assert!((world.players[0].loadout.max_health() / hull - most).abs() < 0.01);
    assert!((world.players[0].health - world.players[0].loadout.max_health()).abs() < 0.1);

    let state: crate::run::upgrade::LoadoutState = (&world.players[0].loadout).into();
    let copy: Loadout = (&state).into();
    assert_eq!(copy.ascended(Ascent::Guns), 10);
    assert_eq!(copy.max_health(), world.players[0].loadout.max_health());
}

#[test]
fn cards_come_with_bosses_and_halfway_to_them() {
    let earned: Vec<u32> = (1..=FINAL_WAVE)
        .filter(|wave: &u32| World::new(1, Ship::Vanguard, *wave).earns_cards())
        .collect();
    assert_eq!(earned, [3, 5, 8, 10, 13, 15, 18, 20, 23, 25]);
}

#[test]
fn no_single_hit_takes_too_much() {
    for wave in [1, 25, 90] {
        for ship in Ship::ALL {
            let mut world: World = world_with(ship);
            world.wave = wave;
            world.hurt_player(0, 9999.0);
            let left: f32 = world.players[0].health / world.players[0].loadout.max_health();
            assert!((left - (1.0 - WORST_HIT)).abs() < 0.001, "{ship:?} kept {left} in wave {wave}");
        }
    }
}

#[test]
fn reinforcements_never_crowd_the_map_past_its_limit() {
    let mut world: World = empty_world();
    world.start_wave(20);
    world.arrivals.queue.clear();
    add_enemy(&mut world, EnemyKind::Warden, center() + Vec2::X * 400.0);
    while world.enemies.len() < world.max_alive() - 1 {
        let x: f32 = 100.0 + 60.0 * world.enemies.len() as f32;
        add_enemy(&mut world, EnemyKind::Pylon, Vec2::new(x, 100.0));
    }
    for _ in 0..60 * 60 {
        world.players[0].health = world.players[0].loadout.max_health();
        world.step(DT, &PlayerInput::default());
        assert!(world.enemies.len() + world.portals.len() <= world.max_alive());
    }
}

#[test]
fn burster_deaths_chain_and_terminate() {
    let mut world: World = empty_world();
    for i in 0..8 {
        add_enemy(&mut world, EnemyKind::Burster, Vec2::new(60.0 + i as f32 * 60.0, 60.0));
    }
    world.enemies[0].health = 0.0;
    world.resolve_deaths();

    assert!(world.enemies.is_empty());
    assert_eq!(world.players[0].health, world.players[0].loadout.max_health());
}

#[test]
fn an_amoeba_leaves_three_spores() {
    let mut world: World = empty_world();
    add_enemy(&mut world, EnemyKind::Amoeba, Vec2::new(60.0, 60.0));
    world.enemies[0].health = 0.0;
    world.resolve_deaths();

    assert_eq!(world.enemies.len(), 3);
    assert!(world.enemies.iter().all(|e: &Enemy| e.kind == EnemyKind::Spore));
}

#[test]
fn combos_multiply_the_score() {
    let mut world: World = empty_world();
    for _ in 0..COMBO_KILLS_PER_STEP {
        add_enemy(&mut world, EnemyKind::Skitter, Vec2::new(60.0, 60.0));
        world.enemies[0].health = 0.0;
        world.resolve_deaths();
    }
    assert_eq!(world.multiplier(), 2);
    assert_eq!(world.score, 10 * (COMBO_KILLS_PER_STEP - 1) + 20);
}
