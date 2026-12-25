//! The tests of a run, by what they are about, and the worlds they start from.

use super::*;
use crate::{
    common::{ARENA_SIZE, GUARD_RADIUS},
    run::{deck::Ascent, stop::Stop},
    ships::quirk::Perk,
};

mod abilities;
mod bosses;
mod crew;
mod relics;
mod sectors;
mod waves;
mod weapons;

pub const DT: f32 = 1.0 / 60.0;

pub fn empty_world() -> World {
    world_with(Ship::Vanguard)
}

pub fn world_with(ship: Ship) -> World {
    let mut world: World = World::new(1, ship, 1);
    world.arrivals.queue.clear();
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
    assert!((0.0..=1.0).contains(&player.ability.energy) && (0.0..=1.0).contains(&player.charge.level));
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

fn crew_of_two() -> World {
    let mut world: World = World::crew(1, &[Ship::Vanguard, Ship::Phantom], 1);
    world.arrivals.queue.clear();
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

/// A quiet open map for `ship` holding `relic`, with nothing else in it.
fn holding(ship: Ship, relic: Relic) -> World {
    let mut world: World = World::sandbox(6, ship);
    world.arena = Arena::open();
    world.players[0].pos = center();
    world.players[0].ability.energy = 1.0;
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
