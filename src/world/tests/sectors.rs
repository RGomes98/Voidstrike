//! Beyond known space: the rules, mutations and stops of its sectors, and what they pay.

use super::*;

fn world_under(rule: Rule, mutations: &[Mutation]) -> World {
    let mut world: World = empty_world();
    let sector: Sector = Sector {
        rules: vec![rule],
        ..Sector::first(&mut Rng::new(5))
    };
    world.embark(sector);
    world
        .voyage
        .iter_mut()
        .for_each(|v: &mut Voyage| v.mutations.extend(mutations));
    world
}

#[test]
fn every_rule_with_every_ship_lets_waves_be_finished() {
    let alone = Rule::ALL.into_iter().map(|rule: Rule| vec![rule]);
    let both = Rule::ALL.into_iter().flat_map(|a: Rule| {
        let fair = move |b: &Rule| -> bool { a < *b && a.mixes_with(*b) };
        Rule::ALL.into_iter().filter(fair).map(move |b: Rule| vec![a, b])
    });
    for (i, rules) in alone.chain(both).enumerate() {
        let ships: &[Ship] = if rules.len() == 1 {
            &Ship::ALL
        } else {
            std::slice::from_ref(&Ship::ALL[i % Ship::ALL.len()])
        };
        for &ship in ships {
            let mut world: World = World::beyond(i as u64, ship);
            if let Some(voyage) = &mut world.voyage {
                voyage.sector.rules = rules.clone();
                voyage.mutations = Mutation::ALL.into();
            }
            world.demo = true;
            world.start_wave(6);
            while world.wave < BOSS_EVERY * 2 {
                world.step(DT, &world.autopilot(0));
                world.cues.clear();
                assert_sane(&world);
                assert!(world.wave_time < 360.0, "{rules:?} {ship:?} stuck on wave {}", world.wave);
                if world.wave_cleared() {
                    world.start_wave(world.wave + 1);
                }
            }
        }
    }
}

#[test]
fn a_voyage_goes_through_sectors_without_end_or_victory() {
    let mut world: World = World::beyond(3, Ship::Vanguard);
    world.demo = true;
    for wave in 1..=60 {
        world.start_wave(wave);
        assert!(!world.victorious());
        assert_eq!(world.at_crossroads(), wave % BOSS_EVERY == 0);
        if world.at_crossroads() {
            let [a, _]: [Sector; 2] = world.routes();
            assert_eq!(a.number, wave / BOSS_EVERY + 1);
            world.embark(a);
        }
    }
    assert_eq!(world.voyage.map(|v: Voyage| v.mutations.len()), Some(12));

    let mut known: World = World::new(3, Ship::Vanguard, FINAL_WAVE);
    assert!(known.at_crossroads() && known.rules().is_empty());
    assert_eq!(known.routes()[0].number, 6);
    known.start_wave(4);
    assert!(!known.at_crossroads());
    known.start_wave(5);
    assert!(known.at_crossroads());
    let stops: [Sector; 2] = known.routes();
    assert!(
        stops
            .iter()
            .all(|s: &Sector| s.stopover && s.stop.is_some_and(|t: Stop| t != Stop::Workshop))
    );
    known.crossroads.crossing = Some(false);
    assert!(!known.at_crossroads());
    known.start_wave(6);
    assert!(known.crossroads.crossing.is_none());
}

#[test]
fn every_way_beyond_known_space_stops_somewhere() {
    let mut world: World = World::beyond(3, Ship::Vanguard);
    world.start_wave(BOSS_EVERY);
    for _ in 0..20 {
        assert!(world.routes().iter().all(|s: &Sector| s.stop.is_some() && !s.stopover));
    }
}

#[test]
fn stops_charge_and_pay_what_they_say() {
    let mut world: World = World::new(3, Ship::Vanguard, 1);
    world.players[0].loadout.points = 4;
    world.players[0].health = 10.0;
    let wares: Vec<Ware> = world.wares(0);
    assert_eq!(wares.last(), Some(&Ware::Repair));
    assert!(world.buy(0, Ware::Repair));
    assert_eq!(world.players[0].loadout.points, 3);
    assert!(world.players[0].health > 10.0);
    let void: Ware = Ware::Card(Card::Mastery(WeaponType::Plasma));
    assert_eq!(void.price(), 3);
    assert!(world.buy(0, void));
    assert_eq!(world.players[0].loadout.points, 0);
    assert!(!world.buy(0, Ware::Repair), "nothing is bought without the points");
    assert_eq!(world.players[0].loadout.points, 0);

    let mut crew: World = World::crew(3, &[Ship::Vanguard, Ship::Phantom], 1);
    crew.players[1].loadout.points = 1;
    assert!(!crew.buy(0, Ware::Repair));
    assert!(crew.buy(1, Ware::Repair));
    assert_eq!(crew.players[1].loadout.points, 0);

    let whole: f32 = world.players[0].loadout.max_health();
    world.sacrifice();
    assert!((world.players[0].loadout.max_health() - whole * (1.0 - ALTAR_TOLL)).abs() < 1e-3);
    assert!(world.players[0].health <= world.players[0].loadout.max_health());

    world.players[0].arms.quirk = Some(Quirk {
        perk: Perk::Seeking,
        flaw: Flaw::Rate,
    });
    world.rework();
    let quirk: Quirk = world.players[0].arms.quirk.unwrap();
    assert!(quirk.perk == Perk::Seeking && quirk.flaw != Flaw::Rate);

    world.crossroads.risky = true;
    world.start_wave(2);
    assert!(world.risk_wave && !world.crossroads.risky);
    assert!(world.arrivals.queue.iter().any(|k: &EnemyKind| k.is_boss()));
    assert!(world.earns_cards());
    let cards: Vec<Card> = world.deal(0);
    assert!(cards.iter().any(|c: &Card| c.tier() == Tier::Void) || cards.is_empty());
}

#[test]
fn a_black_hole_pulls_all_but_bosses_yet_every_ship_outruns_it() {
    let mut world: World = world_under(Rule::BlackHole, &[]);
    let hole: Vec2 = center() + Vec2::X * 300.0;
    world.perils.hole = Some(hole);
    add_enemy(&mut world, EnemyKind::Pylon, center() + Vec2::Y * 200.0);
    let pylon: Vec2 = world.enemies[0].pos;
    world.step(DT, &PlayerInput::default());
    assert!(world.players[0].pos.x > center().x);
    assert_eq!(world.enemies[0].pos, pylon);

    world.players[0].pos = hole - Vec2::X * (HOLE_CORE / 2.0);
    world.enemies.clear();
    add_enemy(&mut world, EnemyKind::Behemoth, hole + Vec2::Y * 3.0);
    let (health, armor): (f32, f32) = (world.players[0].health, world.enemies[0].health);
    world.step(DT, &PlayerInput::default());
    assert!(world.players[0].health < health && world.enemies[0].health < armor);

    for ship in Ship::ALL {
        assert!(ship.stats().speed > HOLE_PULL * 1.2);
        for seed in 0..40 {
            let mut far: World = World::beyond(seed, ship);
            if let Some(voyage) = &mut far.voyage {
                voyage.sector.rules = vec![Rule::BlackHole];
            }
            far.start_wave(2);
            let hole: Vec2 = far.perils.hole.unwrap();
            assert!((hole - center()).length() >= HOLE_AWAY.0);
        }
    }
}

#[test]
fn a_black_hole_pins_nothing_to_a_wall_or_a_corner() {
    let walls: Vec<(usize, usize)> = (12..=18).map(|row: usize| (18, row)).collect();
    let hole: Vec2 = Vec2::new(17.0 * CELL, 11.5 * CELL);
    let mut starts: Vec<Vec2> = vec![Vec2::new(17.5 * CELL, 15.5 * CELL)];
    for x in -2..=2 {
        for y in 0..=3 {
            starts.push(Vec2::new(19.0 * CELL + x as f32 * 20.0, 12.5 * CELL + y as f32 * 20.0));
        }
    }

    for start in starts {
        let mut world: World = world_under(Rule::BlackHole, &[]);
        world.arena = Arena::with_walls(&walls);
        if world.arena.blocked(start, EnemyKind::Behemoth.stats().size) {
            continue;
        }
        world.flow = FlowField::new(&world.arena, world.players[0].pos);
        world.perils.hole = Some(hole);
        add_enemy(&mut world, EnemyKind::Behemoth, start);
        for _ in 0..600 {
            world.players[0].pos = center();
            world.players[0].health = world.players[0].loadout.max_health();
            world.step(DT, &PlayerInput::default());
        }
        let gone: bool = world.enemies.iter().all(|e: &Enemy| e.kind != EnemyKind::Behemoth);
        assert!(gone || (world.enemies[0].pos - start).length() > 2.0 * CELL, "{start:?}");
    }
}

#[test]
fn mines_blow_up_when_shot_or_touched_and_set_each_other_off() {
    let spot: Vec2 = center() + Vec2::X * 400.0;
    let mut world: World = world_under(Rule::Mines, &[]);
    world.perils.mines = vec![spot, spot + Vec2::X * 90.0, spot + Vec2::X * 600.0];
    add_enemy(&mut world, EnemyKind::Behemoth, spot + Vec2::Y * 60.0);
    let health: f32 = world.enemies[0].health;
    world.bullets.push(Bullet::hostile(spot, Vec2::X, 5.0));
    world.step(DT, &PlayerInput::default());
    assert_eq!(world.perils.mines.len(), 1);
    assert!(world.enemies[0].health < health && world.bullets.is_empty());

    world.perils.mines[0] = world.players[0].pos;
    let health: f32 = world.players[0].health;
    world.step(DT, &PlayerInput::default());
    assert!(world.perils.mines.is_empty() && world.players[0].health < health);
}

#[test]
fn lightning_strikes_only_after_a_warning() {
    let mut world: World = world_under(Rule::Storm, &[]);
    add_enemy(&mut world, EnemyKind::Pylon, center() + Vec2::splat(700.0));
    let health: f32 = world.players[0].health;
    while world.hazards.is_empty() {
        world.step(DT, &PlayerInput::default());
    }
    assert!(
        world
            .hazards
            .iter()
            .all(|h: &Hazard| h.strike == Strike::Bolt && h.timer > 0.9)
    );
    for hazard in &mut world.hazards {
        hazard.pos = world.players[0].pos;
    }
    world.step(DT * 10.0, &PlayerInput::default());
    assert_eq!(world.players[0].health, health);
    for _ in 0..70 {
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.players[0].health < health);
}

#[test]
fn ships_slide_on_ice() {
    let coast = |rule: Rule| -> f32 {
        let mut world: World = world_under(rule, &[]);
        world.players[0].vel = Vec2::X * 300.0;
        for _ in 0..30 {
            world.step(DT, &PlayerInput::default());
        }
        world.players[0].pos.x - center().x
    };
    assert!(coast(Rule::Ice) > 3.0 * coast(Rule::Darkness));
}

#[test]
fn a_swarm_is_bigger_and_weaker() {
    let (mut swarm, mut usual): (World, World) = (World::beyond(1, Ship::Vanguard), World::beyond(1, Ship::Vanguard));
    for (world, rule) in [(&mut swarm, Rule::Swarm), (&mut usual, Rule::Ice)] {
        if let Some(voyage) = &mut world.voyage {
            voyage.sector.rules = vec![rule];
        }
        world.rng = Rng::new(8);
        world.start_wave(7);
        world.spawn(EnemyKind::Amoeba, center() + Vec2::X * 300.0);
    }
    assert!(swarm.arrivals.queue.len() as f32 > usual.arrivals.queue.len() as f32 * 1.5);
    assert!(swarm.max_alive() > usual.max_alive());
    assert_eq!(swarm.enemies[0].max_health, usual.enemies[0].max_health / 2.0);
}

#[test]
fn weapons_found_beyond_known_space_are_unlike_others() {
    let found = |mut world: World| -> World {
        world.demo = true;
        world.arrivals.weapon_timer = 0.0;
        world.step(DT, &PlayerInput::default());
        world
    };
    assert!(found(World::new(1, Ship::Vanguard, 3)).pickups[0].quirk.is_none());

    for seed in 0..60 {
        let mut world: World = found(World::beyond(seed, Ship::Vanguard));
        let quirk: Quirk = world.pickups[0].quirk.unwrap();
        world.pickups[0].pos = world.players[0].pos;
        world.step(DT, &PlayerInput::default());
        assert_eq!(world.players[0].quirk(), Some(quirk));
        let full: f32 = world.players[0].loadout.ammo(world.players[0].weapon());
        assert_eq!(world.players[0].arms.ammo < full, quirk.flaw == Flaw::Ammo);
        assert_eq!(world.players[0].arms.ammo, world.room(0));
        assert_eq!(world.players[0].share(Flaw::Speed) < 1.0, quirk.flaw == Flaw::Speed);

        world.swap_weapon(0);
        assert_eq!(world.players[0].quirk(), None);
        world.players[0].equip(WeaponType::Ion);
        assert_eq!(world.players[0].quirk(), None);
    }
}

#[test]
fn mutations_change_what_enemies_do() {
    let mut forking: World = world_under(Rule::Darkness, &[Mutation::Forking]);
    add_enemy(&mut forking, EnemyKind::Pylon, center() + Vec2::splat(700.0));
    forking.bullets.push(Bullet {
        forks: 1,
        ..Bullet::hostile(Vec2::new(300.0, 900.0), Vec2::X * 100.0, 10.0)
    });
    for _ in 0..40 {
        forking.step(DT, &PlayerInput::default());
    }
    assert_eq!(forking.bullets.len(), 2);
    assert!(forking.bullets.iter().all(|b: &Bullet| b.damage < 10.0 && b.forks == 0));

    let mut volatile: World = world_under(Rule::Darkness, &[Mutation::Volatile]);
    add_enemy(&mut volatile, EnemyKind::Skitter, center() + Vec2::X * 40.0);
    add_enemy(&mut volatile, EnemyKind::Pylon, center() + Vec2::splat(700.0));
    volatile.enemies[0].health = 0.0;
    let health: f32 = volatile.players[0].health;
    volatile.step(DT, &PlayerInput::default());
    assert!(volatile.hazards.len() == 1 && volatile.players[0].health == health);
    for _ in 0..60 {
        volatile.step(DT, &PlayerInput::default());
    }
    assert!(volatile.players[0].health < health);

    let mut regrowth: World = world_under(Rule::Darkness, &[Mutation::Regrowth]);
    for kind in [EnemyKind::Behemoth, EnemyKind::Behemoth, EnemyKind::Pylon] {
        let x: f32 = 400.0 + 100.0 * regrowth.enemies.len() as f32;
        add_enemy(&mut regrowth, kind, center() + Vec2::new(x, 500.0));
    }
    regrowth.demo = true;
    regrowth.enemies.iter_mut().for_each(|e: &mut Enemy| e.health *= 0.5);
    regrowth.enemies[1].burn = 60.0;
    let before: Vec<f32> = regrowth.enemies.iter().map(|e: &Enemy| e.health).collect();
    for _ in 0..240 {
        regrowth.step(DT, &PlayerInput::default());
    }
    let healed: Vec<bool> = (0..3).map(|i: usize| regrowth.enemies[i].health > before[i]).collect();
    assert_eq!(healed, vec![true, false, false]);

    let chased = |mutations: &[Mutation]| -> f32 {
        let mut world: World = world_under(Rule::Darkness, mutations);
        add_enemy(&mut world, EnemyKind::Skitter, center() + Vec2::X * 500.0);
        for _ in 0..40 {
            world.step(DT, &PlayerInput::default());
        }
        world.enemies[0].pos.x
    };
    assert!(chased(&[Mutation::Frenzy]) < chased(&[]) - 5.0);
}

#[test]
fn a_boss_pays_a_relic_about_half_the_time_and_then_no_altar_is_offered() {
    let mut world: World = World::new(7, Ship::Vanguard, 5);
    let paid: usize = (0..1000).filter(|_: &i32| world.roll_boss_relic()).count();
    assert!((400..600).contains(&paid), "{paid} of 1000");

    while !world.roll_boss_relic() {}
    for _ in 0..40 {
        let ways: [Sector; 2] = world.routes();
        assert!(ways.iter().all(|s: &Sector| s.stop != Some(Stop::Altar)));
    }
    world.start_wave(6);
    assert!(!world.crossroads.boss_relic);
}

#[test]
fn only_bosses_beyond_known_space_leave_an_ascension_and_merchants_never_sell_one() {
    let rises = |hand: &[Card]| -> usize { hand.iter().filter(|c: &&Card| matches!(c, Card::Ascension(_))).count() };
    for seed in 0..40 {
        for (mut world, beyond) in [
            (World::new(seed, Ship::Phantom, 1), false),
            (World::beyond(seed, Ship::Phantom), true),
        ] {
            world.event = WaveEvent::None;
            assert_eq!(rises(&world.deal(0)), 0);
            world.event = WaveEvent::Boss;
            assert_eq!(rises(&world.deal(0)), usize::from(beyond));
            let wares: Vec<Ware> = world.wares(0);
            assert!(!wares.iter().any(|w: &Ware| matches!(w, Ware::Card(Card::Ascension(_)))));
        }
    }
}
