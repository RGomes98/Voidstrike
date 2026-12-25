//! Flying a run together: hosting, joining, the lobby, and keeping the crew's
//! screens in step with the host's run.

use std::net::{IpAddr, SocketAddr};

use redixel::prelude::{ConnectError, GameContext, KeyCode, NetConfig, NoOpNetwork, Vec2, launch_parameter, try_build};

use super::{Phase, Voidstrike};
use crate::{
    audio::Sfx,
    game::{Action, MENU_LOCK, TREE_LOCK},
    net::{
        CREW, PORT, PROTOCOL, SNAPSHOT_EVERY, Stage, ToCrew, ToHost,
        link::{Guest, Host, Link, Seat, turned},
    },
    run::{
        sector::Sector,
        upgrade::{Loadout, LoadoutState},
    },
    ships::ship::Ship,
    ui::{
        cards::Table,
        menu::{self, JoinKey, Menu, Pick},
    },
    world::{Player, PlayerInput, RunMode, Stats, World},
};

/// The keys of a keyboard that type something to join a host with, and what. There
/// is no U among them, as no code has one.
const TYPING_KEYS: [(KeyCode, char); 50] = [
    (KeyCode::Digit0, '0'),
    (KeyCode::Digit1, '1'),
    (KeyCode::Digit2, '2'),
    (KeyCode::Digit3, '3'),
    (KeyCode::Digit4, '4'),
    (KeyCode::Digit5, '5'),
    (KeyCode::Digit6, '6'),
    (KeyCode::Digit7, '7'),
    (KeyCode::Digit8, '8'),
    (KeyCode::Digit9, '9'),
    (KeyCode::Numpad0, '0'),
    (KeyCode::Numpad1, '1'),
    (KeyCode::Numpad2, '2'),
    (KeyCode::Numpad3, '3'),
    (KeyCode::Numpad4, '4'),
    (KeyCode::Numpad5, '5'),
    (KeyCode::Numpad6, '6'),
    (KeyCode::Numpad7, '7'),
    (KeyCode::Numpad8, '8'),
    (KeyCode::Numpad9, '9'),
    (KeyCode::Period, '.'),
    (KeyCode::NumpadDecimal, '.'),
    (KeyCode::Semicolon, ':'),
    (KeyCode::Slash, ':'),
    (KeyCode::NumpadComma, '.'),
    (KeyCode::KeyA, 'A'),
    (KeyCode::KeyB, 'B'),
    (KeyCode::KeyC, 'C'),
    (KeyCode::KeyD, 'D'),
    (KeyCode::KeyE, 'E'),
    (KeyCode::KeyF, 'F'),
    (KeyCode::KeyG, 'G'),
    (KeyCode::KeyH, 'H'),
    (KeyCode::KeyI, 'I'),
    (KeyCode::KeyJ, 'J'),
    (KeyCode::KeyK, 'K'),
    (KeyCode::KeyL, 'L'),
    (KeyCode::KeyM, 'M'),
    (KeyCode::KeyN, 'N'),
    (KeyCode::KeyO, 'O'),
    (KeyCode::KeyP, 'P'),
    (KeyCode::KeyQ, 'Q'),
    (KeyCode::KeyR, 'R'),
    (KeyCode::KeyS, 'S'),
    (KeyCode::KeyT, 'T'),
    (KeyCode::KeyV, 'V'),
    (KeyCode::KeyW, 'W'),
    (KeyCode::KeyX, 'X'),
    (KeyCode::KeyY, 'Y'),
    (KeyCode::KeyZ, 'Z'),
];

/// The longest address that can be typed, and how long the code of a host is.
const ADDRESS_LENGTH: usize = 21;
const CODE_LENGTH: usize = 10;

/// How long to wait for a host to answer before giving up on it, in seconds.
const REACH_TIME: f32 = 12.0;

/// The most the host has a crew member hear at once: whatever comes in while no battle
/// is on waits for the next.
const MOST_CUES: usize = 256;

/// Where the game runs in a browser. An invite opens it there, with the host to
/// join.
const INVITE_PAGE: &str = "https://redixel-web.vercel.app/?play=voidstrike";

/// A link for others to join a hosted run from a browser, and the QR code of it:
/// `width` modules a side, `dark` for each of them, row by row.
pub struct Invite {
    pub link:  String,
    pub width: usize,
    pub dark:  Vec<bool>,
}

impl Invite {
    /// The invite to join the host at `address`, whose certificate is `hash`.
    fn new(address: &str, hash: &[u8; 32]) -> Option<Self> {
        let link: String = format!("{INVITE_PAGE}&join={address}&cert={}", to_hex(hash));
        log::info!("Invite for browsers: {link}");
        let code: qrcode::QrCode = qrcode::QrCode::with_error_correction_level(&link, qrcode::EcLevel::L).ok()?;
        let dark: Vec<bool> = code
            .to_colors()
            .into_iter()
            .map(|c: qrcode::Color| c == qrcode::Color::Dark)
            .collect();
        Some(Self {
            link,
            width: code.width(),
            dark,
        })
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b: &u8| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Option<[u8; 32]> {
    let mut bytes: [u8; 32] = [0; 32];
    if text.len() != 64 {
        return None;
    }
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(bytes)
}

/// What is typed to join a host: its `address`, and the `code` that tells it from
/// anyone else who may answer there. `coding` is whether the code is the one of them
/// being typed.
#[derive(Debug, Clone, Default)]
pub struct JoinForm {
    pub address: String,
    pub code:    String,
    pub coding:  bool,
}

impl JoinForm {
    /// Types `c` after the rest, if it can go there and there is room for it.
    fn type_in(&mut self, c: char) {
        let (text, length, fits): (&mut String, usize, bool) = if self.coding {
            (&mut self.code, CODE_LENGTH, c.is_ascii_alphanumeric())
        } else {
            (&mut self.address, ADDRESS_LENGTH, c.is_ascii_digit() || ".:".contains(c))
        };
        if fits && text.len() < length {
            text.push(c);
        }
    }

    /// Erases the last letter typed.
    fn erase(&mut self) {
        if self.coding { &mut self.code } else { &mut self.address }.pop();
    }

    /// Where the host is, once its address is whole.
    pub fn host(&self) -> Option<SocketAddr> {
        let with_port: String = if self.address.contains(':') {
            self.address.clone()
        } else {
            format!("{}:{PORT}", self.address)
        };
        with_port.parse().ok()
    }

    /// Whether there is all it takes to join.
    pub fn complete(&self) -> bool {
        self.host().is_some() && self.code.len() == CODE_LENGTH
    }

    /// How to join the host, once its address is whole: only if it has the code
    /// typed, or the certificate `hash` of an invite.
    fn config(&self, hash: Option<[u8; 32]>) -> Option<NetConfig> {
        Some(NetConfig {
            protocol_id: PROTOCOL,
            server_cert_hash: hash,
            server_code: Some(self.code.clone()).filter(|c: &String| !c.is_empty()),
            ..NetConfig::client(self.host()?)
        })
    }
}

/// How to host a run for others at `bind`.
fn host_config(bind: SocketAddr) -> NetConfig {
    NetConfig {
        max_clients: CREW - 1,
        protocol_id: PROTOCOL,
        ..NetConfig::server(bind)
    }
}

/// What to say when a host could not be joined because of `error`, or because it
/// did not answer in time if there is none, to someone `invited` or who typed its
/// code.
fn unjoined(error: Option<ConnectError>, invited: bool) -> &'static str {
    match error {
        Some(ConnectError::ServerNotVerified) if invited => "THE INVITE IS NOT FOR THIS HOST",
        Some(ConnectError::ServerNotVerified) => "THE CODE DOES NOT MATCH THIS HOST",
        _ => "COULD NOT REACH THE HOST",
    }
}

/// What the lobby shows besides who is aboard. `code` is what the crew needs to
/// join, empty if there is none.
pub struct LobbyView {
    pub hosting: bool,
    pub address: Option<String>,
    pub code:    String,
    pub mode:    RunMode,
    pub ship:    Ship,
    pub ready:   bool,
    pub joined:  bool,
}

impl Voidstrike {
    fn host_link(&mut self) -> Option<&mut Host> {
        match &mut self.link {
            Some(Link::Host(host)) => Some(host),
            _ => None,
        }
    }

    fn guest_link(&mut self) -> Option<&mut Guest> {
        match &mut self.link {
            Some(Link::Guest(guest)) => Some(guest),
            _ => None,
        }
    }

    /// Whether this game runs a run others fly too.
    pub(super) fn hosting(&self) -> bool {
        matches!(self.link, Some(Link::Host(_)))
    }

    /// Whether this game flies a run someone else runs.
    pub(super) fn guesting(&self) -> bool {
        matches!(self.link, Some(Link::Guest(_)))
    }

    /// Whether this player is waiting for the rest of the crew to go on.
    pub(super) fn waiting(&self) -> bool {
        match &self.link {
            Some(Link::Host(host)) => host.seats[0].ready || host.seats[0].vote.is_some(),
            Some(Link::Guest(guest)) => guest.ready || guest.voted,
            None => false,
        }
    }

    fn tell(&self, ctx: &mut dyn GameContext<Action>, message: &ToCrew) {
        if let Some(Link::Host(host)) = &self.link {
            host.broadcast(ctx.network(), message);
        }
    }

    fn ask(&self, ctx: &mut dyn GameContext<Action>, message: &ToHost) {
        if let Some(Link::Guest(guest)) = &self.link {
            guest.send(ctx.network(), message);
        }
    }

    /// The tickrate to start the network at.
    fn tickrate(ctx: &dyn GameContext<Action>) -> f64 {
        let step: f64 = ctx.fixed_delta();
        if step > 0.0 { 1.0 / step } else { 60.0 }
    }

    /// Chooses between hosting a run for others and joining one.
    pub(super) fn run_multiplayer(
        &mut self,
        mut menu: Menu,
        ctx: &mut dyn GameContext<Action>,
        dt: f32,
        back: bool,
    ) -> Phase {
        self.run_demo(dt);
        let pick: Option<Pick> =
            self.run_list(&mut menu, ctx, dt, menu::MULTIPLAYER_ITEMS.len(), menu::MULTIPLAYER_TOP);
        if pick.is_some() {
            self.notice = None;
        }
        match pick.filter(|p: &Pick| p.pressed).map(|p: Pick| p.item) {
            Some(0) => self.host(ctx),
            Some(1) => Phase::Join(JoinForm {
                address: self.address.clone(),
                ..JoinForm::default()
            }),
            Some(_) => Phase::title(),
            None if back => Phase::title(),
            None => Phase::Multiplayer(menu),
        }
    }

    /// Opens a lobby for others to join.
    pub(super) fn host(&mut self, ctx: &mut dyn GameContext<Action>) -> Phase {
        let config: NetConfig = host_config(SocketAddr::from(([0, 0, 0, 0], PORT)));
        match try_build(&config, Self::tickrate(ctx)) {
            Ok(network) => {
                ctx.set_network(network);
                self.link = Some(Link::Host(Host::new(Ship::default())));
                self.address = local_address().map_or_else(String::new, |ip: IpAddr| format!("{ip}:{PORT}"));
                self.code = ctx.network().certificate_code().unwrap_or_default();
                let hash: Option<[u8; 32]> = ctx.network().certificate_hash();
                self.invite = hash
                    .filter(|_: &[u8; 32]| !self.address.is_empty())
                    .and_then(|h: [u8; 32]| Invite::new(&self.address, &h));
                self.me = 0;
                Phase::Lobby {
                    menu: Menu::new(MENU_LOCK),
                    mode: RunMode::Campaign,
                }
            }
            Err(e) => {
                log::warn!("Cannot host: {e}");
                self.notice = Some("COULD NOT HOST HERE");
                Phase::title()
            }
        }
    }

    /// Types the address and the code of a host, then joins it.
    pub(super) fn run_join(&mut self, mut form: JoinForm, ctx: &mut dyn GameContext<Action>, back: bool) -> Phase {
        self.run_demo(ctx.delta_time() as f32);
        let tapped: Option<JoinKey> = menu::ui_cursor(ctx)
            .filter(|_: &Vec2| ctx.input().just_pressed(Action::Shoot))
            .and_then(|pos: Vec2| menu::join_key_at(pos, form.coding));
        if back || tapped == Some(JoinKey::Back) {
            self.notice = None;
            return Phase::Multiplayer(Menu::new(0.0));
        }
        if cfg!(target_arch = "wasm32") {
            return Phase::Join(form);
        }

        let mut typed: Vec<char> = TYPING_KEYS
            .iter()
            .filter(|(key, _): &&(KeyCode, char)| ctx.input().key_just_pressed(*key))
            .map(|(_, c): &(KeyCode, char)| *c)
            .collect();
        let mut erase: bool = ctx.input().key_just_pressed(KeyCode::Backspace);
        let mut go: bool = ctx.input().just_pressed(Action::Confirm);
        match tapped {
            Some(JoinKey::Letter(c)) => typed.push(c),
            Some(JoinKey::Erase) => erase = true,
            Some(JoinKey::Go) => go = true,
            Some(JoinKey::Address) => form.coding = false,
            Some(JoinKey::Code) => form.coding = true,
            _ if ctx.input().key_just_pressed(KeyCode::Tab) => form.coding = !form.coding,
            _ => {}
        }

        if erase || go || !typed.is_empty() {
            self.notice = None;
        }
        if erase {
            form.erase();
        }
        for c in typed {
            form.type_in(c);
        }
        if !go {
            return Phase::Join(form);
        }
        if !form.complete() {
            let coding: bool = form.host().is_some();
            let moved: bool = std::mem::replace(&mut form.coding, coding) != coding;
            self.sound(ctx, if moved { Sfx::Select } else { Sfx::Move }, 0.6);
            return Phase::Join(form);
        }

        self.connect(ctx, form, None)
    }

    /// Opens the run an invite link led to, if the game was opened by one.
    pub(super) fn join_invite(&mut self, ctx: &mut dyn GameContext<Action>) -> Option<Phase> {
        let address: String = launch_parameter("join")?;
        let hash: Option<[u8; 32]> = launch_parameter("cert").as_deref().and_then(from_hex);
        let form: JoinForm = JoinForm {
            address,
            ..JoinForm::default()
        };
        Some(self.connect(ctx, form, hash))
    }

    /// Joins the host in `form`, trusting the certificate `hash` of an invite if
    /// given, as a browser needs to.
    fn connect(&mut self, ctx: &mut dyn GameContext<Action>, form: JoinForm, hash: Option<[u8; 32]>) -> Phase {
        let Some(config) = form.config(hash) else {
            self.sound(ctx, Sfx::Move, 0.6);
            return Phase::Join(form);
        };
        match try_build(&config, Self::tickrate(ctx)) {
            Ok(network) => {
                ctx.set_network(network);
                self.link = Some(Link::Guest(Guest::new()));
                (self.address, self.code) = (form.address, form.code);
                self.sound(ctx, Sfx::Select, 0.6);
                Phase::Lobby {
                    menu: Menu::new(MENU_LOCK),
                    mode: RunMode::Campaign,
                }
            }
            Err(e) => {
                log::warn!("Cannot join {}: {e}", form.address);
                self.notice = Some("COULD NOT JOIN");
                Phase::title()
            }
        }
    }

    /// Leaves the run flown together, if there is one, and drops the network.
    pub(super) fn leave_link(&mut self, ctx: &mut dyn GameContext<Action>) {
        if self.link.take().is_some() {
            ctx.set_network(Box::new(NoOpNetwork));
        }
        self.invite = None;
        self.me = 0;
    }

    /// Who is aboard and what this player has picked, for the lobby to show.
    pub(super) fn lobby_view(&self, mode: RunMode) -> LobbyView {
        match &self.link {
            Some(Link::Host(host)) => LobbyView {
                hosting: true,
                address: Some(self.address.clone()).filter(|a: &String| !a.is_empty()),
                code: self.code.clone(),
                mode,
                ship: host.seats[0].ship,
                ready: true,
                joined: true,
            },
            Some(Link::Guest(guest)) => LobbyView {
                hosting: false,
                address: Some(self.address.clone()),
                code: String::new(),
                mode,
                ship: guest.ship,
                ready: guest.ready,
                joined: guest.joined,
            },
            None => LobbyView {
                hosting: false,
                address: None,
                code: String::new(),
                mode,
                ship: Ship::default(),
                ready: false,
                joined: false,
            },
        }
    }

    /// Who is aboard, as the lobby lists them.
    pub(super) fn berths(&self) -> Vec<crate::net::Berth> {
        match &self.link {
            Some(Link::Host(host)) => host.lobby(),
            Some(Link::Guest(guest)) => guest.lobby.clone(),
            None => Vec::new(),
        }
    }

    /// Waits for the crew to come aboard and be ready, picking a ship meanwhile.
    pub(super) fn run_lobby(
        &mut self,
        (mut menu, mode): (Menu, RunMode),
        ctx: &mut dyn GameContext<Action>,
        dt: f32,
        back: bool,
    ) -> Phase {
        self.run_demo(dt);
        let hosting: bool = self.hosting();
        let count: usize = if hosting { menu::HOST_ITEMS } else { menu::CREW_ITEMS };
        let pick: Option<Pick> = self.run_list(&mut menu, ctx, dt, count, menu::LOBBY_TOP);
        let stay = |menu: Menu, mode: RunMode| -> Phase { Phase::Lobby { menu, mode } };

        if let Some(guest) = self.guest_link()
            && guest.joined
            && !guest.greeted
        {
            guest.greeted = true;
            let ship: Ship = guest.ship;
            self.ask(ctx, &ToHost::Hello { ship });
        }
        if back {
            self.leave_link(ctx);
            return Phase::title();
        }
        let Some(pick) = pick else { return stay(menu, mode) };

        match (hosting, pick.item) {
            (_, 0) => {
                let seat: usize = self.guest_link().map_or(0, |guest: &mut Guest| guest.seat);
                let ship: Ship = turned(&self.berths(), Some(seat), self.lobby_view(mode).ship, pick.step);
                match &mut self.link {
                    Some(Link::Host(host)) => {
                        host.seats[0].ship = ship;
                        host.send_lobby(ctx.network());
                    }
                    Some(Link::Guest(guest)) => {
                        guest.ship = ship;
                        guest.send(ctx.network(), &ToHost::Choose { ship });
                    }
                    None => {}
                }
                stay(menu, mode)
            }
            (true, 1) => stay(menu, mode.next()),
            (true, 2) if pick.pressed => {
                let all_ready: bool = self.berths().iter().all(|b: &crate::net::Berth| b.ready);
                if all_ready {
                    self.sound(ctx, Sfx::Ready, 0.6);
                    return self.launch(ctx, mode);
                }
                self.sound(ctx, Sfx::Move, 0.6);
                stay(menu, mode)
            }
            (false, 1) => {
                let ready: bool = match self.guest_link() {
                    Some(guest) => {
                        guest.ready = !guest.ready;
                        guest.ready
                    }
                    None => false,
                };
                self.ask(ctx, &ToHost::Ready(ready));
                stay(menu, mode)
            }
            (_, _) if pick.pressed => {
                self.leave_link(ctx);
                Phase::title()
            }
            _ => stay(menu, mode),
        }
    }

    /// Starts the run for everyone aboard.
    fn launch(&mut self, ctx: &mut dyn GameContext<Action>, mode: RunMode) -> Phase {
        let seed: u64 = ctx.elapsed_time().to_bits();
        let ships: Vec<Ship> = match self.host_link() {
            Some(host) => {
                host.open = false;
                host.reset_ready();
                host.seats.iter().map(|s: &Seat| s.ship).collect()
            }
            None => return Phase::title(),
        };
        self.world = World::of(mode, seed, &ships);
        self.world.fx.record();
        self.me = 0;
        if let Some(Link::Host(host)) = &self.link {
            for seat in 1..host.seats.len() {
                let start: ToCrew = ToCrew::Start {
                    seat,
                    ships: ships.clone(),
                    mode,
                };
                host.send(ctx.network(), seat, &start);
            }
        }
        self.share_wave(ctx);
        self.share_loadouts(ctx);
        if mode == RunMode::Aeternum {
            Phase::Overture { age: 0.0 }
        } else {
            Phase::Playing
        }
    }

    /// Tells the crew about the wave just started.
    pub(super) fn share_wave(&self, ctx: &mut dyn GameContext<Action>) {
        self.tell(ctx, &ToCrew::Wave(self.world.wave_state()));
    }

    /// Tells the crew how every ship's upgrades now stand.
    pub(super) fn share_loadouts(&self, ctx: &mut dyn GameContext<Action>) {
        let loadouts: Vec<LoadoutState> = self
            .world
            .players
            .iter()
            .map(|p: &crate::world::Player| LoadoutState::from(&p.loadout))
            .collect();
        self.tell(ctx, &ToCrew::Loadouts(loadouts));
    }

    /// Deals every crew member their own cards to pick from.
    pub(super) fn deal_crew(&mut self, ctx: &mut dyn GameContext<Action>) {
        let seats: usize = self.host_link().map_or(0, |h: &mut Host| h.seats.len());
        for seat in 1..seats {
            let cards: Vec<crate::run::deck::Card> = self.world.deal(seat);
            if let Some(Link::Host(host)) = &mut self.link {
                host.seats[seat].hand = cards.clone();
                let relics: bool = self.world.crossroads.relic_due;
                host.send(ctx.network(), seat, &ToCrew::Deal { cards, relics });
            }
        }
    }

    /// Opens, on the host, a merchant's stall for every member of the crew,
    /// keeping what each is shown so that it can buy nothing else.
    pub(super) fn open_shops(&mut self, ctx: &mut dyn GameContext<Action>) {
        let seats: usize = self.host_link().map_or(0, |h: &mut Host| h.seats.len());
        for seat in 1..seats {
            let wares: Vec<crate::run::stop::Ware> = self.world.wares(seat);
            if let Some(Link::Host(host)) = &mut self.link {
                host.seats[seat].wares = wares.iter().copied().map(Some).collect();
                host.send(ctx.network(), seat, &ToCrew::Shop(wares));
            }
        }
    }

    /// Takes in, on the host, what the crew asked for: cards, upgrades, whether
    /// they are ready, and their votes. Gone members' ships stay wrecked.
    pub(super) fn hear_crew(&mut self, ctx: &mut dyn GameContext<Action>) {
        let Some(Link::Host(host)) = &mut self.link else { return };
        let inbox: Vec<(usize, ToHost)> = std::mem::take(&mut host.inbox);
        let mut changed: bool = false;
        let mut voted: bool = false;
        for (seat, message) in inbox {
            match message {
                ToHost::Pick(index) => {
                    let card: Option<crate::run::deck::Card> = host.seats[seat].hand.get(index).copied();
                    host.seats[seat].hand.clear();
                    if let Some(card) = card {
                        self.world.play(seat, card);
                        changed = true;
                    }
                }
                ToHost::Take(upgrade) => {
                    changed |= self.world.take_upgrade(seat, upgrade);
                }
                ToHost::Relic(relic) => {
                    changed |= self.world.take_relic(seat, relic);
                }
                ToHost::Buy(index) => {
                    let ware: Option<crate::run::stop::Ware> = host.seats[seat].take_ware(index);
                    if let Some(ware) = ware {
                        changed |= self.world.buy(seat, ware);
                    }
                }
                ToHost::Ready(ready) => host.seats[seat].ready = ready,
                ToHost::Vote(way) => {
                    host.seats[seat].vote = Some(way.min(1));
                    voted = true;
                }
                _ => {}
            }
        }
        for (seat, player) in host.seats.iter().zip(&mut self.world.players) {
            if seat.gone {
                player.absent = true;
            }
        }
        if voted {
            let votes: Vec<Option<usize>> = host.votes();
            host.broadcast(ctx.network(), &ToCrew::Votes(votes));
        }
        if changed {
            self.share_loadouts(ctx);
        }
    }

    /// Takes in, on a crew member's side, what the host sent, and the screen it
    /// says to move on to, if any.
    pub(super) fn hear_host(&mut self, phase: Phase, ctx: &mut dyn GameContext<Action>) -> Phase {
        let Some(Link::Guest(guest)) = &mut self.link else {
            return phase;
        };
        if guest.lost || (!guest.joined && (guest.refused.is_some() || guest.waited > REACH_TIME)) {
            let (joined, refused): (bool, Option<ConnectError>) = (guest.joined, guest.refused);
            let invited: bool = self.code.is_empty();
            self.leave_link(ctx);
            self.world = Self::demo();
            self.notice = Some(if joined {
                "THE HOST IS GONE"
            } else {
                unjoined(refused, invited)
            });
            if joined || invited {
                return Phase::title();
            }
            return Phase::Join(JoinForm {
                address: self.address.clone(),
                code:    self.code.clone(),
                coding:  refused == Some(ConnectError::ServerNotVerified),
            });
        }
        guest.waited += ctx.delta_time() as f32;

        let messages: Vec<ToCrew> = guest.inbox.drain(..).collect();
        let mut phase: Phase = phase;
        for message in messages {
            phase = self.take_in(message, phase, ctx);
        }
        phase
    }

    fn take_in(&mut self, message: ToCrew, phase: Phase, ctx: &mut dyn GameContext<Action>) -> Phase {
        match message {
            ToCrew::Start { seat, ships, mode } => {
                self.me = seat;
                self.world = World::of(mode, 0, &ships);
                if mode == RunMode::Aeternum {
                    Phase::Overture { age: 0.0 }
                } else {
                    Phase::Playing
                }
            }
            ToCrew::Wave(state) => {
                let sector = |w: &World| -> Option<u64> {
                    w.voyage.as_ref().map(|v: &crate::run::sector::Voyage| v.sector.seed)
                };
                let before: Option<u64> = sector(&self.world);
                self.world.lay_out(&state);
                let moved: bool = before.is_some() && sector(&self.world) != before;
                if moved && !matches!(phase, Phase::Overture { .. }) {
                    Phase::Briefing { age: 0.0 }
                } else {
                    phase
                }
            }
            ToCrew::Snapshot(snapshot) => {
                self.world.apply(&snapshot);
                phase
            }
            ToCrew::Events { cues, fx } => {
                self.world.cues.extend(cues);
                self.world.cues.truncate(MOST_CUES);
                self.world.fx.replay(fx);
                phase
            }
            ToCrew::Loadouts(loadouts) => {
                for (player, loadout) in self.world.players.iter_mut().zip(&loadouts) {
                    player.loadout = Loadout::from(loadout);
                }
                phase
            }
            ToCrew::Stop(crate::run::stop::Stop::Altar) => {
                let relics: Vec<crate::run::relic::Relic> = self.world.relics_for(self.me);
                Phase::relics(relics)
            }
            ToCrew::Stop(_) => phase,
            ToCrew::Shop(wares) => Phase::shop(wares),
            ToCrew::Deal { cards, relics } => {
                self.world.crossroads.relic_due = relics;
                self.sound(ctx, Sfx::Deal, 0.6);
                Phase::Cards {
                    menu:  Menu::new(0.0),
                    table: Table::new(cards),
                }
            }
            ToCrew::Routes(routes) => {
                if let Some(guest) = self.guest_link() {
                    guest.voted = false;
                    guest.vote = None;
                    guest.votes.clear();
                }
                Phase::Routes {
                    menu: Menu::new(TREE_LOCK),
                    routes,
                    age: 0.0,
                }
            }
            ToCrew::Votes(votes) => {
                if let Some(guest) = self.guest_link() {
                    guest.votes = votes;
                }
                phase
            }
            ToCrew::Stats { stats, best_combo } => {
                self.world.tally(stats, best_combo);
                phase
            }
            ToCrew::Stage(stage) => self.move_on(stage, phase),
            ToCrew::Lobby { .. } => phase,
        }
    }

    fn move_on(&mut self, stage: Stage, phase: Phase) -> Phase {
        if let Some(guest) = self.guest_link() {
            guest.ready = false;
            guest.voted = false;
        }
        match stage {
            Stage::Playing if matches!(phase.root(), Phase::Playing) => phase,
            Stage::Playing => Phase::Playing,
            Stage::Upgrades if matches!(phase, Phase::Cards { .. } | Phase::Upgrades { .. }) => phase,
            Stage::Upgrades => Phase::between_waves(),
            Stage::Ended { won } => Phase::Ended {
                menu: Menu::new(super::END_LOCK),
                won,
                record: false,
                age: 0.0,
            },
            Stage::Lobby => Phase::Lobby {
                menu: Menu::new(MENU_LOCK),
                mode: RunMode::Campaign,
            },
        }
    }

    /// Tells the crew, on the host, about the screen everyone moves on to.
    pub(super) fn announce(&self, before: Option<Stage>, ctx: &mut dyn GameContext<Action>) {
        let now: Option<Stage> = self.phase.stage();
        if self.hosting()
            && now != before
            && let Some(stage) = now
        {
            if matches!(stage, Stage::Ended { .. }) {
                let stats: Vec<Stats> = self.world.players.iter().map(|p: &Player| p.stats.clone()).collect();
                let best_combo: u32 = self.world.streak.best;
                self.tell(ctx, &ToCrew::Stats { stats, best_combo });
            }
            self.tell(ctx, &ToCrew::Stage(stage));
        }
    }

    /// Runs the waves on the host, every ship doing what its pilot asks.
    pub(super) fn fly_crew(&mut self, local: PlayerInput, dt: f32) {
        let inputs: Vec<PlayerInput> = match self.host_link() {
            Some(host) => host.inputs(local),
            None => vec![local],
        };
        self.world.step_crew(dt, &inputs);
    }

    /// Keeps the run going while this player looks at a menu over it, their ship
    /// left idle. Returns where the run went, if it went on without them.
    pub(super) fn keep_flying(&mut self, ctx: &mut dyn GameContext<Action>, dt: f32) -> Option<Phase> {
        if self.guesting() {
            self.steer(ctx, &PlayerInput::default());
            self.world.drift(dt);
            self.play_cues(ctx);
            return None;
        }
        self.fly_crew(PlayerInput::default(), dt);
        self.play_cues(ctx);
        self.after_step(ctx)
    }

    /// Tells the host what this crew member wants their ship to do.
    pub(super) fn steer(&mut self, ctx: &mut dyn GameContext<Action>, input: &PlayerInput) {
        if let Some(Link::Guest(guest)) = &mut self.link {
            guest.steer(ctx.network(), input);
        }
    }

    /// Plays the card picked, here and on the host.
    pub(super) fn pick_card(&mut self, ctx: &mut dyn GameContext<Action>, index: usize) {
        self.ask(ctx, &ToHost::Pick(index));
    }

    /// Tells the crew where the way on stopped, on the host.
    pub(super) fn tell_stop(&self, ctx: &mut dyn GameContext<Action>, stop: crate::run::stop::Stop) {
        if self.hosting() {
            self.tell(ctx, &ToCrew::Stop(stop));
        }
    }

    /// Keeps a relic, here and on the host.
    pub(super) fn ask_buy(&mut self, ctx: &mut dyn GameContext<Action>, index: usize) {
        self.ask(ctx, &ToHost::Buy(index));
    }

    pub(super) fn ask_relic(&mut self, ctx: &mut dyn GameContext<Action>, relic: crate::run::relic::Relic) {
        self.ask(ctx, &ToHost::Relic(relic));
    }

    /// Spends a point, here and on the host.
    pub(super) fn ask_upgrade(&mut self, ctx: &mut dyn GameContext<Action>, upgrade: crate::run::upgrade::Upgrade) {
        self.ask(ctx, &ToHost::Take(upgrade));
    }

    /// Says this player wants to go on to the next wave. Reports whether the
    /// whole crew does, on the host; a crew member always waits for the host.
    pub(super) fn ready_up(&mut self, ctx: &mut dyn GameContext<Action>) -> bool {
        match &mut self.link {
            Some(Link::Host(host)) => {
                host.seats[0].ready = true;
                if host.all_ready() {
                    host.reset_ready();
                    return true;
                }
                false
            }
            Some(Link::Guest(guest)) => {
                if !guest.ready {
                    guest.ready = true;
                    guest.send(ctx.network(), &ToHost::Ready(true));
                }
                false
            }
            None => true,
        }
    }

    /// Votes for a way out of the sector. Reports the way the crew chose, once
    /// it has, on the host.
    pub(super) fn vote(&mut self, ctx: &mut dyn GameContext<Action>, way: Option<usize>) -> Option<usize> {
        match &mut self.link {
            Some(Link::Host(host)) => {
                if way.is_some() && host.seats[0].vote.is_none() {
                    host.seats[0].vote = way;
                    let votes: Vec<Option<usize>> = host.votes();
                    host.broadcast(ctx.network(), &ToCrew::Votes(votes));
                }
                let chosen: Option<usize> = host.verdict();
                if chosen.is_some() {
                    host.reset_ready();
                }
                chosen
            }
            Some(Link::Guest(guest)) => {
                if let Some(way) = way.filter(|_: &usize| !guest.voted) {
                    guest.voted = true;
                    guest.vote = Some(way);
                    guest.send(ctx.network(), &ToHost::Vote(way));
                }
                None
            }
            None => way,
        }
    }

    /// The way this player voted for, if they did.
    pub(super) fn my_vote(&self) -> Option<usize> {
        match &self.link {
            Some(Link::Host(host)) => host.seats[0].vote,
            Some(Link::Guest(guest)) => guest.vote,
            None => None,
        }
    }

    /// The ship of each player still aboard and the way they voted for, if they did.
    pub(super) fn ballots(&self) -> Vec<(Ship, Option<usize>)> {
        let votes: Vec<Option<usize>> = match &self.link {
            Some(Link::Host(host)) => host.votes(),
            Some(Link::Guest(guest)) => guest.votes.clone(),
            None => Vec::new(),
        };
        self.world
            .players
            .iter()
            .zip(votes)
            .filter(|(p, _): &(&crate::world::Player, Option<usize>)| !p.absent)
            .map(|(p, v): (&crate::world::Player, Option<usize>)| (p.loadout.ship, v))
            .collect()
    }

    /// Shows the crew the ways out of the sector, on the host.
    pub(super) fn share_routes(&self, ctx: &mut dyn GameContext<Action>, routes: &[Sector; 2]) {
        self.tell(ctx, &ToCrew::Routes(Box::new(routes.clone())));
    }

    /// Sends what there is to see and hear, on the host, every fixed step.
    pub(super) fn pump(&mut self, ctx: &mut dyn GameContext<Action>) {
        match &mut self.link {
            Some(Link::Host(host)) => {
                host.pump(ctx.network());
                self.tick += 1;
                if matches!(self.phase.root(), Phase::Playing) && self.tick.is_multiple_of(SNAPSHOT_EVERY) {
                    host.spray(ctx.network(), &ToCrew::Snapshot(Box::new(self.world.snapshot())));
                    for player in self.world.players.iter_mut().skip(1) {
                        player.jolt = 0.0;
                    }
                }
                let fx: Vec<crate::gfx::effects::Fx> = self.world.fx.take_recorded();
                if !fx.is_empty() || !self.heard.is_empty() {
                    let cues: Vec<crate::world::Cue> = std::mem::take(&mut self.heard);
                    host.broadcast(ctx.network(), &ToCrew::Events { cues, fx });
                }
            }
            Some(Link::Guest(guest)) => guest.pump(ctx.network()),
            None => {}
        }
    }

    /// Opens the lobby again after a run, on the host, for another.
    pub(super) fn reopen(&mut self, ctx: &mut dyn GameContext<Action>) -> Phase {
        if let Some(Link::Host(host)) = &mut self.link {
            host.open = true;
            host.seats.retain(|s: &Seat| !s.gone);
            host.reset_ready();
            host.send_lobby(ctx.network());
        }
        self.world = Self::demo();
        Phase::Lobby {
            menu: Menu::new(MENU_LOCK),
            mode: RunMode::Campaign,
        }
    }
}

/// This machine's address on its network, for the crew to join. Found by
/// pointing a socket outwards, which sends nothing.
fn local_address() -> Option<IpAddr> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let socket: std::net::UdpSocket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect("8.8.8.8:80").ok()?;
        socket.local_addr().ok().map(|a: SocketAddr| a.ip())
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::{
        net::UdpSocket,
        time::{Duration, Instant},
    };

    use redixel::prelude::NetworkManager;

    use super::*;

    #[test]
    fn an_invite_carries_the_host_and_its_certificate() {
        let hash: [u8; 32] = std::array::from_fn(|i: usize| i as u8 * 7);
        let invite: Invite = Invite::new("192.168.0.12:5000", &hash).unwrap();
        assert!(invite.link.starts_with(INVITE_PAGE));
        assert!(invite.link.contains("&join=192.168.0.12:5000&cert="));
        assert_eq!(invite.dark.len(), invite.width * invite.width);

        let cert: &str = invite.link.rsplit("cert=").next().unwrap();
        assert_eq!(from_hex(cert), Some(hash));
        assert_eq!(from_hex("abc"), None);
        assert_eq!(from_hex(&"zz".repeat(32)), None);
    }

    /// What was typed to join `address` with `code`, a letter at a time.
    fn typed(address: &str, code: &str) -> JoinForm {
        let mut form: JoinForm = JoinForm::default();
        address.chars().for_each(|c: char| form.type_in(c));
        form.coding = true;
        code.chars().for_each(|c: char| form.type_in(c));
        form
    }

    #[test]
    fn joining_takes_a_whole_address_and_a_whole_code() {
        assert!(typed("192.168.0.12", "7K3M9QX2BD").complete());
        assert!(typed("192.168.0.12:7000", "7K3M9QX2BD").complete());
        assert!(!typed("192.168.0", "7K3M9QX2BD").complete());
        assert!(!typed("192.168.0.12", "7K3M9QX2B").complete());
        assert!(!typed("192.168.0.12", "").complete());
        assert_eq!(typed("192.168.0.12", "").host(), "192.168.0.12:5000".parse().ok());
    }

    #[test]
    fn what_is_typed_goes_where_it_fits_and_can_be_erased() {
        let mut form: JoinForm = typed("A1Z.2:-", "7K.3:M9QX2BDEF");
        assert_eq!((form.address.as_str(), form.code.as_str()), ("1.2:", "7K3M9QX2BD"));
        form.erase();
        form.coding = false;
        form.erase();
        assert_eq!((form.address.as_str(), form.code.as_str()), ("1.2", "7K3M9QX2B"));
    }

    #[test]
    fn a_wrong_code_is_told_from_a_host_that_did_not_answer() {
        let wrong: &str = unjoined(Some(ConnectError::ServerNotVerified), false);
        assert!(wrong.contains("CODE"));
        assert!(unjoined(Some(ConnectError::ServerNotVerified), true).contains("INVITE"));
        assert_eq!(unjoined(Some(ConnectError::Failed), false), unjoined(None, false));
        assert_ne!(unjoined(None, false), wrong);
    }

    /// Joins a host as `form` and `hash` say to, over the real network, and waits for
    /// both sides to know of it, or for the guest to know why it could not.
    fn join(host_net: &mut dyn NetworkManager, form: &JoinForm, hash: Option<[u8; 32]>) -> Result<(), ConnectError> {
        let mut guest_net: Box<dyn NetworkManager> = try_build(&form.config(hash).unwrap(), 60.0).unwrap();
        let (mut host, mut guest): (Host, Guest) = (Host::new(Ship::default()), Guest::new());
        let deadline: Instant = Instant::now() + Duration::from_secs(60);
        while !guest.joined || host.seats.len() < 2 {
            if let Some(e) = guest.refused {
                assert_eq!(host.seats.len(), 1);
                return Err(e);
            }
            assert!(Instant::now() < deadline);
            host_net.update();
            host.pump(host_net);
            guest_net.update();
            guest.pump(&mut *guest_net);
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    #[test]
    fn a_guest_joins_with_the_code_or_the_invite_of_the_host_and_not_with_another_code() {
        // Another program can take the port that was free, so it tries a few.
        let (mut net, address): (Box<dyn NetworkManager>, SocketAddr) = (0..20)
            .find_map(|_: i32| {
                let free: SocketAddr = UdpSocket::bind("127.0.0.1:0").ok()?.local_addr().ok()?;
                Some((try_build(&host_config(free), 60.0).ok()?, free))
            })
            .unwrap();
        let address: String = address.to_string();
        let code: String = net.certificate_code().unwrap();
        let wrong: String = code.chars().map(|c: char| if c == '7' { '8' } else { '7' }).collect();

        assert_eq!(
            join(&mut *net, &typed(&address, &wrong), None),
            Err(ConnectError::ServerNotVerified)
        );
        assert_eq!(join(&mut *net, &typed(&address, &code), None), Ok(()));
        let hash: Option<[u8; 32]> = net.certificate_hash();
        assert_eq!(join(&mut *net, &typed(&address, ""), hash), Ok(()));
    }
}
