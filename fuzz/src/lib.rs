//! Plays the game on either side of a run flown together, with whatever bytes the
//! fuzzer makes up arriving from the other side.
//!
//! An input is a byte that says where the game starts, then what happens to it, one
//! thing after another: a byte for what the player does (its low half), what it is
//! (three bits) and whether a while goes by after it, two for how long the message is,
//! and the message.

mod context;
pub mod seeds;

use std::cell::RefCell;

use context::{Arrival, Context, STEP};
use redixel::prelude::{Game, GameContext, SERVER_ID, Vec2};
use voidstrike::{
    game::{Action, Voidstrike},
    net::{
        ToCrew,
        link::{Guest, Host, Link, Seat},
        pack,
    },
    ships::ship::Ship,
    world::{RunMode, World},
};

/// How many frames the game goes on for after each thing that happens to it, and
/// after one a while goes by after, or the last.
const FRAMES: usize = 2;
const A_WHILE: usize = 40;

/// The waves a host may start in: some with cards after them, some with a boss.
const WAVES: [u32; 8] = [1, 3, 5, 10, 13, 20, 25, 30];

const SHIPS: [Ship; 3] = [Ship::Vanguard, Ship::Phantom, Ship::Lamprey];

/// What the player can do in a frame. The mouse always is somewhere.
const ACTIONS: [Option<Action>; 16] = [
    None,
    Some(Action::Shoot),
    Some(Action::Confirm),
    Some(Action::Up),
    Some(Action::Down),
    Some(Action::Left),
    Some(Action::Right),
    Some(Action::Charge),
    Some(Action::Ability),
    Some(Action::Swap),
    Some(Action::Upgrades),
    Some(Action::First),
    Some(Action::Second),
    Some(Action::Third),
    Some(Action::Pause),
    Some(Action::Back),
];

/// A host with a crew of two, in the lobby, or in a wave or just past it, with cards
/// dealt and a stall open, that hears `data` from them.
pub fn host(data: &[u8]) {
    let Some((&start, script)) = data.split_first() else {
        return;
    };
    let mut ctx: Context = Context::default();
    let mut host: Host = Host::new(SHIPS[0]);
    ctx.arrive(Arrival::Joined(1));
    ctx.arrive(Arrival::Joined(2));
    host.pump(ctx.network());

    let world: World = if start & 1 == 0 {
        World::new(0, SHIPS[0], 9)
    } else {
        host.open = false;
        let mut world: World = if start & 2 == 0 {
            World::crew(7, &SHIPS, WAVES[usize::from(start >> 4 & 7)])
        } else {
            World::of(RunMode::Aeternum, 7, &SHIPS)
        };
        if start & 4 != 0 {
            while !world.wave_cleared() {
                world.arrivals.queue.clear();
                world.enemies.clear();
                world.step_crew(STEP as f32, &[]);
            }
        }
        for player in &mut world.players {
            player.loadout.points = 9;
        }
        for (pilot, seat) in host.seats.iter_mut().enumerate() {
            let seat: &mut Seat = seat;
            seat.hand = world.deal(pilot);
            seat.wares = world.wares(pilot).into_iter().map(Some).collect();
        }
        world
    };
    run((Link::Host(host), world), ctx, script, |what, bytes| {
        let client: u64 = u64::from(what & 1) + 1;
        match what >> 1 {
            0 => Arrival::Joined(client),
            1 => Arrival::Left(client),
            _ => Arrival::Bytes(client, bytes),
        }
    });
}

/// A guest, in the lobby or already in a run, that hears `data` from its host.
pub fn guest(data: &[u8]) {
    let Some((&start, script)) = data.split_first() else {
        return;
    };
    let mut ctx: Context = Context::default();
    ctx.arrive(Arrival::Joined(SERVER_ID));
    if start & 1 != 0 {
        let mode: RunMode = if start & 2 == 0 {
            RunMode::Campaign
        } else {
            RunMode::Aeternum
        };
        let world: World = World::of(mode, 7, &SHIPS);
        let ships: Vec<Ship> = SHIPS.to_vec();
        for message in [ToCrew::Start { seat: 1, ships, mode }, ToCrew::Wave(world.wave_state())] {
            ctx.arrive(Arrival::Bytes(SERVER_ID, pack(&message)));
        }
    }
    let demo: World = World::new(0, SHIPS[0], 9);
    run((Link::Guest(Guest::new()), demo), ctx, script, |_, bytes| {
        Arrival::Bytes(SERVER_ID, bytes)
    });
}

thread_local! {
    /// The game, its pictures found once and for all, as that takes far longer than
    /// playing through an input does.
    static GAME: RefCell<Voidstrike> = RefCell::new({
        let mut game: Voidstrike = Voidstrike::new();
        game.on_start(&mut Context::default());
        game
    });
}

/// Plays the game from `link` and `world` on through `script`, `arrival` telling
/// what each thing in it is.
fn run((link, world): (Link, World), mut ctx: Context, mut script: &[u8], arrival: impl Fn(u8, Vec<u8>) -> Arrival) {
    GAME.with_borrow_mut(|game: &mut Voidstrike| {
        game.board(link, world);
        frames(game, &mut ctx, FRAMES, 0);
        while let [what, low, high, rest @ ..] = script {
            let length: usize = usize::from(u16::from_le_bytes([*low, *high])).min(rest.len());
            let (bytes, after): (&[u8], &[u8]) = rest.split_at(length);
            ctx.arrive(arrival(what >> 4 & 7, bytes.to_vec()));
            frames(game, &mut ctx, if what & 0x80 == 0 { FRAMES } else { A_WHILE }, *what);
            script = after;
        }
        frames(game, &mut ctx, A_WHILE, 0);
    });
}

/// Runs `count` frames, of which only the last is drawn, as that takes most of the
/// time.
fn frames(game: &mut Voidstrike, ctx: &mut Context, count: usize, what: u8) {
    for frame in 0..count {
        let pressed: Option<Action> = ACTIONS[usize::from(what & 15)].clone().filter(|_: &Action| frame == 0);
        let across: f32 = f32::from(what) / 255.0;
        ctx.next_frame(pressed, Vec2::new(across, 0.5));
        game.on_fixed_update(ctx);
        game.on_update(ctx);
    }
    game.on_render(ctx);
}
