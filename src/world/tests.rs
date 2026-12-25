use super::*;
use crate::{
    common::{ARENA_SIZE, GUARD_RADIUS},
    run::{deck::Ascent, stop::Stop},
    ships::quirk::Perk,
};

pub const DT: f32 = 1.0 / 60.0;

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

pub fn empty_world() -> World {
    world_with(Ship::Vanguard)
}

pub fn world_with(ship: Ship) -> World {
    let mut world: World = World::new(1, ship, 1);
    world.queue.clear();
    world.arena = Arena::with_walls(&[(4, 3), (5, 3), (4, 4), (5, 4)]);
    world.flow = FlowField::new(&world.arena, world.players[0].pos);
    world
}

pub fn add_enemy(world: &mut World, kind: EnemyKind, pos: Vec2) {
    world.spawn(kind, pos);
}

pub fn fly(world: &mut World, steps: usize) {
    for _ in 0..steps {
        world.step_combat(DT, false);
        world.resolve_deaths();
    }
}

fn reward(world: &mut World, likes: impl Fn(&Card) -> bool) {
    if world.earns_cards() {
        let cards: Vec<Card> = world.deal(0);
        let card: Option<&Card> = cards.iter().find(|c: &&Card| likes(c)).or(cards.first());
        world.play(0, *card.unwrap_or(&Card::Repair));
    }
    let upgrades: Vec<Upgrade> = Upgrade::tree(world.players[0].loadout.ship).collect();
    while world.players[0].loadout.points > 0 {
        let start: usize = world.rng.index(upgrades.len());
        let open: Option<Upgrade> = (0..upgrades.len())
            .map(|i: usize| upgrades[(start + i) % upgrades.len()])
            .find(|u: &Upgrade| world.players[0].loadout.obstacle(*u).is_none());
        let Some(upgrade) = open else { break };
        world.take_upgrade(0, upgrade);
    }
}

fn assert_sane(world: &World) {
    let player: &Player = &world.players[0];
    assert!(player.pos.x.is_finite() && player.pos.y.is_finite() && player.health.is_finite());
    assert!(
        !world.arena.blocked(player.pos, PLAYER_SIZE),
        "player in a wall at {:?}",
        player.pos
    );
    assert!(player.health <= world.players[0].loadout.max_health());
    assert!((0.0..=1.0).contains(&player.energy) && (0.0..=1.0).contains(&player.charge));
    assert!(world.bullets.len() < 2000);

    for enemy in &world.enemies {
        let size: f32 = enemy.kind.stats().size;
        assert!(enemy.pos.x.is_finite() && enemy.pos.y.is_finite());
        if enemy.kind.is_boss() {
            assert!((0.0..=ARENA_SIZE.x).contains(&enemy.pos.x) && (0.0..=ARENA_SIZE.y).contains(&enemy.pos.y));
        } else {
            assert!(
                !world.arena.blocked(enemy.pos, size),
                "{:?} in a wall at {:?}",
                enemy.kind,
                enemy.pos
            );
        }
    }
}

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
    known.crossing = Some(false);
    assert!(!known.at_crossroads());
    known.start_wave(6);
    assert!(known.crossing.is_none());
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

    world.players[0].quirk = Some(Quirk {
        perk: Perk::Seeking,
        flaw: Flaw::Rate,
    });
    world.rework();
    let quirk: Quirk = world.players[0].quirk.unwrap();
    assert!(quirk.perk == Perk::Seeking && quirk.flaw != Flaw::Rate);

    world.risky = true;
    world.start_wave(2);
    assert!(world.risk_wave && !world.risky);
    assert!(world.queue.iter().any(|k: &EnemyKind| k.is_boss()));
    assert!(world.earns_cards());
    let cards: Vec<Card> = world.deal(0);
    assert!(cards.iter().any(|c: &Card| c.tier() == Tier::Void) || cards.is_empty());
}

#[test]
fn a_black_hole_pulls_all_but_bosses_yet_every_ship_outruns_it() {
    let mut world: World = world_under(Rule::BlackHole, &[]);
    let hole: Vec2 = center() + Vec2::X * 300.0;
    world.hole = Some(hole);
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
            let hole: Vec2 = far.hole.unwrap();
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
        world.hole = Some(hole);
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
    world.mines = vec![spot, spot + Vec2::X * 90.0, spot + Vec2::X * 600.0];
    add_enemy(&mut world, EnemyKind::Behemoth, spot + Vec2::Y * 60.0);
    let health: f32 = world.enemies[0].health;
    world.bullets.push(Bullet::hostile(spot, Vec2::X, 5.0));
    world.step(DT, &PlayerInput::default());
    assert_eq!(world.mines.len(), 1);
    assert!(world.enemies[0].health < health && world.bullets.is_empty());

    world.mines[0] = world.players[0].pos;
    let health: f32 = world.players[0].health;
    world.step(DT, &PlayerInput::default());
    assert!(world.mines.is_empty() && world.players[0].health < health);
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
    assert!(swarm.queue.len() as f32 > usual.queue.len() as f32 * 1.5);
    assert!(swarm.max_alive() > usual.max_alive());
    assert_eq!(swarm.enemies[0].max_health, usual.enemies[0].max_health / 2.0);
}

#[test]
fn weapons_found_beyond_known_space_are_unlike_others() {
    let found = |mut world: World| -> World {
        world.demo = true;
        world.weapon_timer = 0.0;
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
        assert_eq!(world.players[0].ammo < full, quirk.flaw == Flaw::Ammo);
        assert_eq!(world.players[0].ammo, world.room(0));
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
    assert!(!world.boss_relic);
}

#[test]
fn weapons_turn_up_late_one_at_a_time_and_never_carry_over() {
    let mut world: World = empty_world();
    world.start_wave(2);
    world.queue.clear();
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

            if world.players[0].special.is_none() {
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
        world.queue.clear();
        for _ in 0..240 {
            world.step(DT, &PlayerInput::default());
        }
        assert_eq!(world.victorious(), won, "wave {wave}");
    }
}

fn crew_of_two() -> World {
    let mut world: World = World::crew(1, &[Ship::Vanguard, Ship::Phantom], 1);
    world.queue.clear();
    world.arena = Arena::open();
    world.players[0].pos = center() - Vec2::X * 600.0;
    world.players[1].pos = center() + Vec2::X * 600.0;
    world.flow = FlowField::toward(&world.arena, &world.ships());
    world
}

fn idle_crew(world: &mut World, steps: usize) {
    let inputs: [PlayerInput; 2] = [PlayerInput::default(), PlayerInput::default()];
    for _ in 0..steps {
        world.step_crew(DT, &inputs);
    }
}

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
    assert_eq!(world.players[1].special, Some(WeaponType::Ion));
    assert_eq!(world.players[0].special, None);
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
            let laid: usize = world.hazards.len() + world.clouds.len() + world.zones.len() + world.mines.len();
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
            world.zones.push(ship);
        }
        world.sweeps.push((ship + Vec2::X * 600.0, 0.0));
        let mut burnt_at: Option<f32> = None;
        for _ in 0..(2.0 / DT) as usize {
            world.players[0].pos = ship;
            world.step(DT, &PlayerInput::default());
            if burnt_at.is_none() && world.players[0].stats.taken > 0.0 {
                burnt_at = world.sweeps.first().map(|&(_, reach): &(Vec2, f32)| reach);
            }
        }
        match burnt_at {
            Some(reach) => assert!(!sheltered && (600.0..700.0).contains(&reach), "{reach}"),
            None => assert!(sheltered, "the fire went by"),
        }
        assert!(world.sweeps.is_empty() || world.sweeps[0].1 > 600.0);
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
    assert_eq!(world.hunt_timer, 0.0);

    let mut world: World = eventful(WaveEvent::Hunt);
    for _ in 0..((HUNT_TIME + 1.0) / DT) as usize {
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.enemies.iter().all(|e: &Enemy| !e.quarry));
}

#[test]
fn a_beacon_wears_down_falls_or_pays_off_if_it_stands() {
    let mut world: World = eventful(WaveEvent::Escort);
    let pos: Vec2 = world.beacon.as_ref().expect("no beacon").pos;
    let full: f32 = world.beacon.as_ref().unwrap().health;
    add_enemy(&mut world, EnemyKind::Behemoth, pos);
    for _ in 0..30 {
        world.enemies[0].pos = pos;
        world.step(DT, &PlayerInput::default());
    }
    assert!(world.beacon.as_ref().unwrap().health < full);
    world.beacon.as_mut().unwrap().health = 0.1;
    world.enemies[0].pos = pos;
    world.step(DT, &PlayerInput::default());
    assert!(world.beacon.is_none());

    let mut world: World = eventful(WaveEvent::Escort);
    let score: u32 = world.score;
    world.step(DT, &PlayerInput::default());
    assert!(world.beacon.is_none() && world.score >= score + BEACON_BONUS);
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

/// A quiet open map for `ship` holding `relic`, with nothing else in it.
fn holding(ship: Ship, relic: Relic) -> World {
    let mut world: World = World::sandbox(6, ship);
    world.arena = Arena::open();
    world.players[0].pos = center();
    world.players[0].energy = 1.0;
    assert!(world.take_relic(0, relic));
    world
}

fn boosting(dir: Vec2) -> PlayerInput {
    PlayerInput {
        direction: dir,
        ability: true,
        ..PlayerInput::default()
    }
}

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
    let spent: f32 = world.players[0].energy;
    let start: Vec2 = world.players[0].pos;
    world.step(DT, &PlayerInput::default());
    world.step(DT, &boosting(Vec2::Y));
    assert!(world.players[0].pos != start);
    assert!(world.players[0].energy >= spent);
}

#[test]
fn relics_for_any_ship_do_what_they_say() {
    let mut world: World = holding(Ship::Vanguard, Relic::Graviton);
    world.players[0].charge = 1.0;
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
    assert!(world.players[0].aegis);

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
        world.players[0].boosting = true;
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
    world.players[0].charge = 0.4;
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
    assert_eq!(world.players[0].charge, 0.4);
    assert_eq!(world.players[0].ammo, world.room(0));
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
        world.players[0].charge = 1.0;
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
        world.players[0].charge = 1.0;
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
            aimed = world.shells.iter().map(|s: &Shell| s.to).collect();
        } else if world.shells.is_empty() {
            break;
        }
    }
    assert!(aimed.len() >= SHELLS, "{} shells", aimed.len());
    let ship: Vec2 = world.players[0].pos;
    assert!(aimed.iter().any(|to: &Vec2| (*to - ship).length() < CLOUD_RADIUS));
    for to in &aimed {
        assert!(world.clouds.iter().any(|c: &Cloud| c.pos == *to), "no gas at {to:?}");
    }
}

#[test]
fn smog_hurts_those_in_it_and_no_one_else() {
    let mut world: World = crew_of_two();
    world.players[0].invulnerable = 0.0;
    world.players[1].invulnerable = 0.0;
    world.clouds.push(Cloud {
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
    assert_eq!(world.sweeps.len(), 1, "no wall of fire went out");
    assert!(!world.zones.is_empty(), "the safe spots went before the fire did");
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
    world.players[0].energy = 1.0;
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
    assert!(pair.queue.len() > lone.queue.len());

    let mut solo: World = World::new(3, Ship::Vanguard, 4);
    for world in [&mut solo, &mut pair] {
        world.enemies.clear();
        add_enemy(world, EnemyKind::Pylon, center());
    }
    let ratio: f32 = pair.enemies[0].max_health / solo.enemies[0].max_health;
    assert!((ratio - (1.0 + CREW_HEALTH)).abs() < 1e-4);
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
    world.players[0].ammo = 3.0;
    world.step(DT, &swap);
    assert_eq!(world.players[0].weapon(), WeaponType::Pulse);
    world.step(DT, &swap);
    assert_eq!((world.players[0].weapon(), world.players[0].ammo), (WeaponType::Plasma, 3.0));

    world.players[0].equip(WeaponType::Plasma);
    assert_eq!(world.players[0].ammo, WeaponType::Plasma.stats().ammo);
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
        let before: f32 = world.players[0].energy;
        world.step(DT, &boosting(Vec2::X));
        assert_eq!(world.players[0].energy > before, refuels, "{trick:?}");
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
    assert!(world.players[0].charge > 0.1);
}

#[test]
fn a_bulwark_s_tricks_feed_throw_back_and_hurl() {
    let gained = |learnt: bool| -> f32 {
        let mut world: World = world_with(Ship::Bulwark);
        if learnt {
            world.play(0, Card::Ability(Upgrade::Absorber));
        }
        world.step(DT, &boosting(Vec2::ZERO));
        world.players[0].energy = 0.5;
        for _ in 0..4 {
            let near: Vec2 = world.players[0].pos + Vec2::Y * 30.0;
            world.bullets.push(Bullet::hostile(near, Vec2::ZERO, 10.0));
        }
        world.step(DT, &boosting(Vec2::ZERO));
        world.players[0].energy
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
    world.players[0].charge_rest = 5.0;
    world.step(DT, &boosting(Vec2::X));
    assert_eq!(world.players[0].charge_rest, 0.0);

    let mut world: World = taught(Ship::Phantom, Upgrade::NeedleStorm);
    world.step(DT, &boosting(Vec2::X));
    assert_eq!(world.bullets.len(), STORM_NEEDLES);

    for (wait, fed) in [(1, true), (120, false)] {
        let mut world: World = taught(Ship::Phantom, Upgrade::Harvest);
        world.step(DT, &boosting(Vec2::X));
        for _ in 0..wait {
            world.step(DT, &PlayerInput::default());
        }
        world.players[0].energy = 0.3;
        world.players[0].energy_delay = 1.0;
        let spot: Vec2 = world.players[0].pos + Vec2::Y * 400.0;
        add_enemy(&mut world, EnemyKind::Skitter, spot);
        world.enemies[0].health = 0.0;
        world.step(DT, &PlayerInput::default());
        assert_eq!(world.players[0].energy > 0.4, fed, "{wait} steps after");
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
            world.players[0].energy = 1.0;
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
    assert!(world.players[0].energy < 0.7);
    assert!(world.players[0].invulnerable > 0.4 && world.players[0].ambush > 0.9);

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
            (world.players[0].energy, world.enemies[0].max_health - world.enemies[0].health)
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
fn siphoning_kills_fill_the_charge() {
    let mut world: World = empty_world();
    world.players[0].loadout.grant(Upgrade::Siphon);
    for _ in 0..25 {
        add_enemy(&mut world, EnemyKind::Skitter, Vec2::new(60.0, 60.0));
        world.enemies[0].health = 0.0;
        world.resolve_deaths();
    }
    assert_eq!(world.players[0].charge, 1.0);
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
    world.queue.clear();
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
        let kind: EnemyKind = world.queue.iter().copied().find(|k: &EnemyKind| k.is_boss()).unwrap();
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
fn cooling_down_takes_as_long_at_any_frame_rate_and_nothing_charges_meanwhile() {
    let hold: PlayerInput = PlayerInput {
        charge: true,
        ..PlayerInput::default()
    };
    let cooling = |rate: u32| -> f32 {
        let dt: f32 = 1.0 / rate as f32;
        let mut world: World = empty_world();
        world.players[0].charge = 1.0;
        world.step(dt, &hold);
        assert!(world.players[0].charge_rest > 1.0);
        world.step(dt, &PlayerInput::default());

        let mut steps: u32 = 0;
        while world.players[0].charge_rest > 0.0 {
            world.step(dt, &hold);
            steps += 1;
            assert!(world.players[0].charge_rest <= 0.0 || world.players[0].charge <= 0.0);
        }
        steps as f32 / rate as f32
    };
    let (slow, fast): (f32, f32) = (cooling(60), cooling(3000));
    assert!((slow - fast).abs() < 0.05, "{slow} {fast}");
}

#[test]
fn a_stored_shot_waits_for_the_cooldown() {
    let mut world: World = empty_world();
    world.players[0].charge = 1.0;
    world.players[0].charge_rest = 1.0;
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
    world.players[0].charge = 0.5;
    for charge in [true, false] {
        let input: PlayerInput = PlayerInput {
            charge,
            ..PlayerInput::default()
        };
        world.step(DT, &input);
    }
    assert!(world.bullets.is_empty());
    assert_eq!(world.players[0].charge, 0.5);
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
        world.players[0].ammo = 0.0;
        world.players[0].spend_ammo(1.0);
        assert_eq!(world.players[0].weapon(), ship.weapon());
        let shot: (WeaponType, &str) = (ship.weapon(), ship.weapon().charged_name());
        assert!(!shots.contains(&shot));
        shots.push(shot);
    }
}

#[test]
fn invulnerability_absorbs_repeat_hits_and_a_shield_the_first() {
    let mut world: World = empty_world();
    assert!(world.hurt_player(0, 10.0));
    assert!(!world.hurt_player(0, 10.0));
    assert_eq!(world.players[0].health, world.players[0].loadout.max_health() - 10.0);

    world.players[0].invulnerable = 0.0;
    world.players[0].aegis = true;
    assert!(!world.hurt_player(0, 10.0));
    assert!(!world.players[0].aegis);
    assert_eq!(world.players[0].health, world.players[0].loadout.max_health() - 10.0);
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

#[test]
fn boosting_drains_until_empty_then_recovers() {
    let mut world: World = empty_world();
    let boosting: PlayerInput = PlayerInput {
        direction: Vec2::Y,
        ability: true,
        ..PlayerInput::default()
    };
    world.step(DT, &boosting);
    assert!(world.players[0].boosting);

    let mut longest: u32 = 0;
    while world.players[0].boosting {
        world.step(DT, &boosting);
        longest += 1;
    }
    assert!((45..120).contains(&longest), "lasted {longest} steps");
    assert!(world.players[0].energy < BOOST_MINIMUM);

    for _ in 0..240 {
        world.step(DT, &PlayerInput::default());
    }
    assert_eq!(world.players[0].energy, 1.0);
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
        assert_eq!(world.players[0].charge, 0.0);

        let damage: f32 = world.bullets.first().map_or(0.0, |b: &Bullet| b.damage);
        assert!(damage > last || steps == 5, "{steps} steps did {damage}");
        last = damage;
    }
    assert!(last > 0.0);

    let mut world: World = empty_world();
    world.players[0].charge = 1.0;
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
    assert_eq!(world.players[0].charge, 1.0);
    assert!(world.bullets.is_empty());

    world.step(DT, &hold);
    assert_eq!(world.players[0].charge, 0.0);
    assert!(!world.bullets.is_empty());

    for _ in 0..60 {
        world.step(DT, &hold);
    }
    assert_eq!(world.players[0].charge, 0.0);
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
