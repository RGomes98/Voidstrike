//! What a real host and its crew send each other, for the fuzzer to start from:
//! few of the bytes it would make up by itself are a message at all.

use std::{fs, path::PathBuf};

use voidstrike::{
    foes::kind::EnemyKind,
    net::{Berth, InputState, Stage, ToCrew, ToHost, pack},
    run::{
        relic::Relic,
        stop::Stop,
        upgrade::{LoadoutState, Upgrade},
    },
    ships::ship::Ship,
    world::{Player, PlayerInput, RunMode, World},
};

use crate::{SHIPS, WAVES};

/// What the player does, by its place in [`ACTIONS`](crate::ACTIONS).
const CONFIRM: u8 = 2;
const FIRST: u8 = 11;

/// How long each wave is fought before the crew is shown it, in steps.
const STEPS: [usize; 3] = [30, 300, 900];

/// Writes `seeds` into the corpus of `target`, over those of an older protocol.
pub fn write(target: &str, seeds: Vec<Vec<u8>>) {
    let corpus: PathBuf = [env!("CARGO_MANIFEST_DIR"), "corpus", target].iter().collect();
    fs::create_dir_all(&corpus).expect("the corpus can be written to");
    for (i, seed) in seeds.iter().enumerate() {
        fs::write(corpus.join(format!("seed-{i:02}")), seed).expect("the corpus can be written to");
    }
}

/// An input that starts at `start` and goes through `things`: what each is, and
/// its message.
fn script(start: u8, things: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut input: Vec<u8> = vec![start];
    for (what, bytes) in things {
        let length: u16 = bytes.len().try_into().expect("a message fits its length");
        input.push(*what);
        input.extend(length.to_le_bytes());
        input.extend(bytes);
    }
    input
}

/// What a crew says in the lobby, and all it can ask for in a run.
pub fn to_host() -> Vec<Vec<u8>> {
    let input: InputState = InputState::new(
        &PlayerInput {
            aim: Some(voidstrike::common::ARENA_SIZE),
            shoot: true,
            ability: true,
            ..PlayerInput::default()
        },
        1,
    );
    let ask = |message: ToHost| -> (u8, Vec<u8>) { (0x40, pack(&message)) };
    let asked: Vec<(u8, Vec<u8>)> = vec![
        ask(ToHost::Hello { ship: Ship::Sentinel }),
        ask(ToHost::Choose { ship: Ship::Chrono }),
        ask(ToHost::Ready(true)),
        ask(ToHost::Input(input)),
        ask(ToHost::Pick(1)),
        ask(ToHost::Take(Upgrade::PhaseCoil)),
        ask(ToHost::Relic(Relic::Satellite)),
        ask(ToHost::Buy(0)),
        ask(ToHost::Vote(1)),
        (0x20, Vec::new()),
        (0x00, Vec::new()),
    ];
    // Cards, a relic, the upgrades, the ways out and whatever is there, the crew agreeing.
    let onward: Vec<(u8, Vec<u8>)> = [CONFIRM, FIRST, CONFIRM, CONFIRM, CONFIRM, CONFIRM, CONFIRM, CONFIRM]
        .into_iter()
        .flat_map(|action: u8| {
            let said = |client: u8, message: ToHost| -> (u8, Vec<u8>) { (0x40 | client << 4, pack(&message)) };
            [
                said(0, ToHost::Ready(true)),
                said(1, ToHost::Ready(true)),
                said(0, ToHost::Vote(1)),
                said(1, ToHost::Vote(1)),
                (0xE0, Vec::new()),
                (0xE0 | action, Vec::new()),
            ]
        })
        .collect();
    let mut seeds: Vec<Vec<u8>> = vec![script(0, &asked)];
    for wave in 0..WAVES.len() as u8 {
        seeds.push(script(wave << 4 | 1, &asked));
        seeds.push(script(wave << 4 | 5, &onward));
    }
    seeds.push(script(3, &asked));
    seeds.push(script(7, &onward));
    seeds
}

/// What a host tells its crew over a run, all together and one message at a time.
pub fn to_crew() -> Vec<Vec<u8>> {
    let berths: Vec<Berth> = SHIPS.map(|ship: Ship| Berth { ship, ready: true }).to_vec();
    let mut world: World = World::of(RunMode::Aeternum, 7, &SHIPS);
    let loadouts: Vec<LoadoutState> = world
        .players
        .iter()
        .map(|p: &Player| LoadoutState::from(&p.loadout))
        .collect();
    let messages: Vec<(u8, Vec<u8>)> = [
        ToCrew::Lobby { berths, seat: 1 },
        ToCrew::Start {
            seat:  1,
            ships: SHIPS.to_vec(),
            mode:  RunMode::Aeternum,
        },
        ToCrew::Wave(world.wave_state()),
        ToCrew::Loadouts(loadouts),
        ToCrew::Stage(Stage::Playing),
        ToCrew::Snapshot(Box::new(world.snapshot())),
        ToCrew::Deal {
            cards:  world.deal(1),
            relics: true,
        },
        ToCrew::Stage(Stage::Upgrades),
        ToCrew::Shop(world.wares(1)),
        ToCrew::Stop(Stop::Altar),
        ToCrew::Routes(Box::new(world.routes())),
        ToCrew::Votes(vec![Some(0), Some(1), None]),
        ToCrew::Stats {
            stats:      world.players.iter().map(|p: &Player| p.stats.clone()).collect(),
            best_combo: 12,
        },
        ToCrew::Stage(Stage::Ended { won: true }),
        ToCrew::Stage(Stage::Lobby),
    ]
    .iter()
    .map(|message: &ToCrew| (0, pack(message)))
    .collect();

    let mut seeds: Vec<Vec<u8>> = vec![script(0, &messages)];
    seeds.extend(
        messages
            .iter()
            .map(|message: &(u8, Vec<u8>)| script(1, std::slice::from_ref(message))),
    );
    for wave in WAVES {
        for steps in STEPS {
            seeds.push(battle(World::crew(7, &SHIPS, wave), steps));
        }
    }
    seeds.push(battle(World::of(RunMode::Aeternum, 7, &SHIPS), STEPS[2]));
    for kind in EnemyKind::ALL {
        let mut world: World = World::crew(7, &SHIPS, 1);
        world.arrivals.queue = vec![kind; 2];
        seeds.push(battle(world, STEPS[1]));
    }
    seeds
}

/// `world` after a fight of `steps`, as its crew sees and hears it.
fn battle(mut world: World, steps: usize) -> Vec<u8> {
    world.fx.record();
    for _ in 0..steps {
        let inputs: [PlayerInput; SHIPS.len()] = std::array::from_fn(|pilot: usize| world.autopilot(pilot));
        world.step_crew(1.0 / 60.0, &inputs);
    }
    let messages: [ToCrew; 3] = [
        ToCrew::Wave(world.wave_state()),
        ToCrew::Snapshot(Box::new(world.snapshot())),
        ToCrew::Events {
            fx:   world.fx.take_recorded().into_iter().rev().take(40).collect(),
            cues: world.cues.iter().rev().take(40).copied().collect(),
        },
    ];
    script(1, &messages.map(|message: ToCrew| (0, pack(&message))))
}
