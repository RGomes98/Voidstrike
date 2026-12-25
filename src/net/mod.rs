//! What crosses the network in a run flown together: the host runs the
//! [`World`], the others send what they want to do and get back what there is to
//! see.

pub mod link;

use redixel::prelude::Vec2;
use serde::{Deserialize, Serialize};

use crate::{
    common::Rgb,
    foes::{
        boss::{Cast, Cloud, Fallout, SHELL_FLIGHT, Shell},
        enemy::{Enemy, Mode},
        kind::{EnemyKind, Guard},
    },
    gfx::effects::{Fx, MOST_PARTICLES},
    run::{
        deck::{Card, HAND_SIZE},
        sector::{Rule, Sector, Voyage},
        upgrade::{LoadoutState, Upgrade},
    },
    ships::{
        device::{Device, DeviceKind, Rewind},
        mirror::Mirror,
        quirk::Quirk,
        rivet::Rivet,
        ship::Ship,
        tongue::{Lash, Leech, Mouth, Reach},
        weapon::{Bullet, WeaponType},
    },
    world::{
        Ability, Aegis, Arms, Arrivals, Asteroid, Beacon, Charge, Crossroads, Cue, Decoy, Hazard, Objective, Perils,
        Pickup, PickupKind, Player, PlayerInput, Portal, Revival, Stats, Streak, Warp, World,
        pace::{Late, Paces},
    },
};

/// The port a host listens on unless told otherwise.
pub const PORT: u16 = 5000;

/// Tells this game's builds apart from any other's on the same port.
pub const PROTOCOL: u64 = 0x564F_4944_5354_5207;

/// How many ships can fly together.
pub const CREW: usize = 4;

/// How often the host sends what there is to see, in fixed steps.
pub const SNAPSHOT_EVERY: u64 = 2;

type Point = [f32; 2];

fn point(v: Vec2) -> Point {
    [v.x, v.y]
}

fn vec(p: Point) -> Vec2 {
    Vec2::new(p[0], p[1])
}

/// The vector a crew member sent, unless it is infinite, NaN or too long for its
/// length to be a number, any of which would spread to whatever it touches.
fn sound(p: Point) -> Option<Vec2> {
    Some(vec(p)).filter(|v: &Vec2| v.length().is_finite())
}

/// The longest message from the host that is heard, several times the busiest there
/// is, and the most of one kind of thing in it, bullets aside, and of what abilities
/// set up.
const LONGEST: usize = 32 * 1024;
const CROWD: usize = 256;
const DEVICES: usize = 64;

/// How far from the map's corner and how fast anything the host shows can be, and how
/// many seconds it can last; and how wide it can be. More than anything ever is, and
/// little enough for all of it to be drawn.
const FAR: f32 = 20_000.0;
const WIDE: f32 = 1500.0;

/// The last wave the host can say it is at, far past where anyone gets.
const LAST_WAVE: u32 = 100_000;

/// Whether each of `values` is a number, and no further than [`FAR`].
fn near(values: &[f32]) -> bool {
    values.iter().all(|v: &f32| v.abs() <= FAR)
}

/// Whether something `size` wide is no wider than [`WIDE`].
fn fits(size: f32) -> bool {
    size.abs() <= WIDE
}

/// What a crew member sends the host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToHost {
    /// Joins, wanting to fly `ship`.
    Hello { ship: Ship },
    /// Changes the ship it wants to fly, before the run starts.
    Choose { ship: Ship },
    /// What it wants its ship to do, sent every step while it plays.
    Input(InputState),
    /// Plays the card at this place of the hand it was dealt.
    Pick(usize),
    /// Spends a point on the tree.
    Take(Upgrade),
    /// Wants to go on to the next wave, or would rather wait.
    Ready(bool),
    /// Wants to go this way out of the sector.
    Vote(usize),
    /// Keeps this relic a boss left.
    Relic(crate::run::relic::Relic),
    /// Buys the ware at this place of the stall it was shown.
    Buy(usize),
}

/// What the host sends its crew.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToCrew {
    /// Who is aboard so far, the ship each has and whether each is ready, and
    /// which of them this member is.
    Lobby { berths: Vec<Berth>, seat: usize },
    /// The run starts, with this member in seat `seat`.
    Start {
        seat:  usize,
        ships: Vec<Ship>,
        mode:  crate::world::RunMode,
    },
    /// A wave starts.
    Wave(WaveState),
    /// What there is to see, sent over and over while a wave is fought.
    Snapshot(Box<Snapshot>),
    /// What there is to hear and the bigger effects, since the last of these.
    Events { cues: Vec<Cue>, fx: Vec<Fx> },
    /// Every ship's upgrades, as they now stand.
    Loadouts(Vec<LoadoutState>),
    /// Cards for this member to pick one of, and whether a relic comes after.
    Deal { cards: Vec<Card>, relics: bool },
    /// What a merchant shows this seat, to buy any of with its points.
    Shop(Vec<crate::run::stop::Ware>),
    /// Where the way on stopped, for those that need every member to choose.
    Stop(crate::run::stop::Stop),
    /// The ways out of the sector to vote between.
    Routes(Box<[Sector; 2]>),
    /// The way each seat voted for so far, if it has.
    Votes(Vec<Option<usize>>),
    /// What every ship did over the run, and the best combo, as it ends.
    Stats { stats: Vec<Stats>, best_combo: u32 },
    /// What everyone moves on to.
    Stage(Stage),
}

impl ToCrew {
    /// Unpacks a message from the host, unless it is nothing a host would say: a
    /// crew member's game shows whatever comes out of here as it is.
    pub fn heard(bytes: &[u8]) -> Option<Self> {
        let short: bool = bytes.len() <= LONGEST;
        short.then(|| unpack(bytes)).flatten().filter(Self::sound)
    }

    fn sound(&self) -> bool {
        match self {
            Self::Lobby { berths, .. } => berths.len() <= CREW,
            Self::Start { seat, ships, .. } => ships.len() <= CREW && *seat < ships.len(),
            Self::Wave(state) => state.sound(),
            Self::Snapshot(snapshot) => snapshot.sound(),
            Self::Events { fx, .. } => fx.iter().all(sound_fx),
            Self::Loadouts(loadouts) => loadouts.iter().all(LoadoutState::sound),
            Self::Routes(routes) => routes.iter().all(sound_sector),
            Self::Stats { stats, .. } => stats
                .iter()
                .all(|s: &Stats| s.dealt().is_finite() && s.taken.is_finite()),
            Self::Deal { cards, .. } => (1..=HAND_SIZE).contains(&cards.len()),
            Self::Shop(wares) => wares.len() <= HAND_SIZE + 1,
            Self::Stop(_) | Self::Votes(_) | Self::Stage(_) => true,
        }
    }
}

fn sound_sector(sector: &Sector) -> bool {
    sector.number <= LAST_WAVE && sector.rules.len() <= Rule::ALL.len()
}

fn sound_fx(fx: &Fx) -> bool {
    match *fx {
        Fx::Burst {
            pos,
            count,
            speed,
            seed,
            life,
            size,
            ..
        } => near(&pos) && near(&[speed, seed, life]) && fits(size) && usize::from(count) <= MOST_PARTICLES,
        Fx::Ring { pos, radius, .. } | Fx::Shatter { pos, radius, .. } => near(&pos) && fits(radius),
        Fx::Beam { from, to, .. } | Fx::Wisp { from, to, .. } | Fx::Swallow { from, to, .. } => {
            near(&from) && near(&to)
        }
        Fx::Strike { pos, .. } | Fx::Popup { pos, .. } => near(&pos),
        Fx::Wave { pos, radius, life, .. } => near(&pos) && near(&[life]) && fits(radius),
        Fx::Number { pos, amount, .. } => near(&pos) && amount.is_finite(),
        Fx::Parry {
            pos,
            reach,
            angle,
            cost,
            ..
        } => near(&pos) && near(&[angle, cost]) && fits(reach),
        Fx::Scar { from, to, width } => near(&from) && near(&to) && fits(width),
        Fx::Ripple { pos, along, .. } => near(&pos) && near(&along),
        Fx::Warp { from, to, facing } => near(&from) && near(&to) && near(&[facing]),
        Fx::Shake(amount) | Fx::Glare(amount) => near(&[amount]),
        Fx::Explosion { pos, seed, .. } => near(&pos) && near(&[seed]),
        Fx::Spray { pos, back, seed, .. } => near(&pos) && near(&back) && near(&[seed]),
    }
}

/// A seat in the lobby.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Berth {
    pub ship:  Ship,
    pub ready: bool,
}

/// The screen everyone is on, as far as the run is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Stage {
    Lobby,
    Playing,
    Upgrades,
    Ended { won: bool },
}

/// A [`PlayerInput`] as it crosses the network. `swaps` counts every swap asked
/// for so far, so that one is never lost with the step that asked for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct InputState {
    pub direction: Point,
    pub aim:       Option<Point>,
    pub shoot:     bool,
    pub charge:    bool,
    pub ability:   bool,
    pub swaps:     u8,
}

impl InputState {
    /// What `input` wants, `swaps` swaps asked for so far.
    pub fn new(input: &PlayerInput, swaps: u8) -> Self {
        Self {
            direction: point(input.direction),
            aim: input.aim.map(point),
            shoot: input.shoot,
            charge: input.charge,
            ability: input.ability,
            swaps,
        }
    }

    /// The input for a step, given how many swaps were seen before it. A
    /// direction or an aim that is not `sound` is left out.
    pub fn input(&self, seen: u8) -> PlayerInput {
        PlayerInput {
            direction: sound(self.direction).unwrap_or_default(),
            aim:       self.aim.and_then(sound),
            shoot:     self.shoot,
            charge:    self.charge,
            ability:   self.ability,
            swap:      self.swaps != seen,
        }
    }
}

/// Everything a wave is fought on, for a crew member to lay it out the same.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaveState {
    pub wave:   u32,
    pub voyage: Option<VoyageState>,
    pub arena:  u64,
    pub event:  crate::foes::wave::WaveEvent,
    pub risky:  bool,
}

impl WaveState {
    fn sound(&self) -> bool {
        self.wave <= LAST_WAVE
            && self
                .voyage
                .as_ref()
                .is_none_or(|v: &VoyageState| sound_sector(&v.sector))
    }
}

/// A [`Voyage`] as it crosses the network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoyageState {
    pub sector:    Sector,
    pub mutations: Vec<crate::run::sector::Mutation>,
}

impl From<&Voyage> for VoyageState {
    fn from(voyage: &Voyage) -> Self {
        let Voyage { sector, mutations } = voyage;
        Self {
            sector:    sector.clone(),
            mutations: mutations.clone(),
        }
    }
}

impl From<&VoyageState> for Voyage {
    fn from(state: &VoyageState) -> Self {
        let VoyageState { sector, mutations } = state;
        Self {
            sector:    sector.clone(),
            mutations: mutations.clone(),
        }
    }
}

/// Everything there is to see of a wave being fought.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub time:        f32,
    pub wave_time:   f32,
    pub score:       u32,
    pub combo:       u32,
    pub combo_timer: f32,
    pub clear_timer: f32,
    pub hole:        Option<Point>,
    pub guard:       Option<Guard>,
    pub mines:       Vec<Point>,
    pub ships:       Vec<ShipState>,
    pub enemies:     Vec<EnemyState>,
    pub husks:       Vec<EnemyState>,
    pub clouds:      Vec<(Point, f32, f32, u32)>,
    pub zones:       Vec<Point>,
    pub sweeps:      Vec<(Point, f32)>,
    pub shells:      Vec<(Point, Point, f32)>,
    pub revivals:    Vec<(Point, f32)>,
    pub beacon:      Option<(Point, f32, f32)>,
    pub hunt_timer:  f32,
    pub embers:      Vec<(Point, f32)>,
    pub bullets:     Vec<BulletState>,
    pub pickups:     Vec<PickupState>,
    pub portals:     Vec<(Point, f32, EnemyKind)>,
    pub asteroids:   Vec<(Point, f32)>,
    pub hazards:     Vec<HazardState>,
    pub decoys:      Vec<(Point, f32)>,
    pub wings:       Vec<(Point, f32, u8, f32)>,
    pub devices:     Vec<DeviceState>,
    pub late:        Vec<(Point, f32, Rgb, f32)>,
    pub rivets:      Vec<(Point, u8, f32)>,
    pub lashes:      Vec<(u8, f32, f32, bool)>,
}

impl Snapshot {
    /// Whether all of it can be shown. Only times, damage and health, which grow for
    /// as long as a run goes on, have no more limit than being numbers.
    fn sound(&self) -> bool {
        let Self {
            time,
            wave_time,
            score: _,
            combo: _,
            combo_timer,
            clear_timer,
            hole,
            guard: _,
            mines,
            ships,
            enemies,
            husks,
            clouds,
            zones,
            sweeps,
            shells,
            revivals,
            beacon,
            hunt_timer,
            embers,
            bullets,
            pickups,
            portals,
            asteroids,
            hazards,
            decoys,
            wings,
            devices,
            late,
            rivets,
            lashes,
        } = self;
        let crowds: [usize; 18] = [
            mines.len(),
            enemies.len(),
            husks.len(),
            clouds.len(),
            zones.len(),
            sweeps.len(),
            shells.len(),
            revivals.len(),
            embers.len(),
            pickups.len(),
            portals.len(),
            asteroids.len(),
            hazards.len(),
            decoys.len(),
            wings.len(),
            late.len(),
            rivets.len(),
            lashes.len(),
        ];
        crowds.into_iter().all(|count: usize| count <= CROWD)
            && ships.len() <= CREW
            && devices.len() <= DEVICES
            && time.is_finite()
            && wave_time.is_finite()
            && near(&[*combo_timer, *clear_timer, *hunt_timer])
            && hole.iter().chain(mines).chain(zones).all(|p: &Point| near(p))
            && ships.iter().all(ShipState::sound)
            && enemies.iter().chain(husks).all(EnemyState::sound)
            && clouds
                .iter()
                .all(|(pos, radius, life, _)| near(pos) && near(&[*life]) && fits(*radius))
            && sweeps.iter().all(|(pos, front)| near(pos) && near(&[*front]))
            && shells
                .iter()
                .all(|(from, to, left)| near(from) && near(to) && near(&[*left]))
            && beacon
                .is_none_or(|(pos, health, max): (Point, f32, f32)| near(&pos) && health.is_finite() && max.is_finite())
            && [revivals, embers, asteroids, decoys]
                .into_iter()
                .flatten()
                .all(|(pos, value): &(Point, f32)| near(pos) && fits(*value))
            && bullets.iter().all(BulletState::sound)
            && pickups.iter().all(|p: &PickupState| near(&p.pos) && near(&[p.life]))
            && portals.iter().all(|(pos, timer, _)| near(pos) && near(&[*timer]))
            && hazards
                .iter()
                .all(|h: &HazardState| near(&h.pos) && near(&[h.timer, h.lead]) && fits(h.radius))
            && wings
                .iter()
                .all(|(pos, facing, _, timer)| near(pos) && near(&[*facing, *timer]))
            && devices.iter().all(DeviceState::sound)
            && late
                .iter()
                .all(|(pos, radius, _, left)| near(pos) && near(&[*left]) && fits(*radius))
            && rivets.iter().all(|(pos, _, life)| near(pos) && near(&[*life]))
            && lashes.iter().all(|(_, angle, tip, _)| near(&[*angle]) && fits(*tip))
    }
}

/// What there is to see of what an ability set up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceState {
    pub kind:   DeviceKind,
    pub pos:    Point,
    pub facing: f32,
    pub reach:  f32,
    pub timer:  f32,
    pub life:   f32,
    pub owner:  u8,
    pub stops:  bool,
    pub held:   f32,
    pub owed:   f32,
    pub again:  bool,
}

impl DeviceState {
    fn sound(&self) -> bool {
        near(&self.pos)
            && near(&[self.facing, self.timer, self.life, self.held])
            && fits(self.reach)
            && self.owed.is_finite()
    }
}

/// What there is to see of a ship.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShipState {
    pub pos:            Point,
    pub vel:            Point,
    pub facing:         f32,
    pub health:         f32,
    pub energy:         f32,
    pub charge:         f32,
    pub charge_rest:    f32,
    pub ammo:           f32,
    pub invulnerable:   f32,
    pub shoot_cooldown: f32,
    pub boosting:       bool,
    pub charging:       bool,
    pub aegis:          bool,
    pub base:           WeaponType,
    pub special:        Option<WeaponType>,
    pub special_drawn:  bool,
    pub quirk:          Option<Quirk>,
    pub hurt:           f32,
    pub revive:         f32,
    pub jolt:           f32,
    pub thrust:         Point,
    pub absent:         bool,
    pub maw:            f32,
    pub mirror:         f32,
    pub mirror_size:    f32,
    pub leech:          Option<u32>,
    pub grudge:         f32,
    pub riding:         bool,
    pub unseen:         (Point, f32),
}

impl ShipState {
    fn sound(&self) -> bool {
        [self.pos, self.vel, self.thrust, self.unseen.0]
            .iter()
            .all(|p: &Point| near(p))
            && near(&[
                self.facing,
                self.energy,
                self.charge,
                self.charge_rest,
                self.ammo,
                self.invulnerable,
                self.shoot_cooldown,
                self.hurt,
                self.revive,
                self.jolt,
                self.maw,
                self.mirror,
                self.grudge,
                self.unseen.1,
            ])
            && fits(self.mirror_size)
            && self.health.is_finite()
    }
}

/// What there is to see of an enemy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnemyState {
    pub id:         u32,
    pub kind:       EnemyKind,
    pub pos:        Point,
    pub vel:        Point,
    pub health:     f32,
    pub max_health: f32,
    pub flash:      f32,
    pub burn:       f32,
    pub chill:      f32,
    pub stun:       f32,
    pub venom:      f32,
    pub venom_time: f32,
    pub lag:        f32,
    pub fuse:       Option<f32>,
    pub elite:      bool,
    pub mode:       Mode,
    pub aim:        Point,
    pub phase:      u32,
    pub shifting:   f32,
    pub guard:      Option<Guard>,
    pub wards:      u32,
    pub dizzy:      f32,
    pub bounce:     f32,
    pub turn:       f32,
    pub strafe:     f32,
    pub beam_rest:  f32,
    pub cast:       Option<crate::foes::boss::Cast>,
    pub mark:       Point,
    pub clock:      f32,
    pub trail:      Vec<Point>,
    pub burrow:     Point,
    pub quarry:     bool,
}

impl EnemyState {
    fn sound(&self) -> bool {
        let doing: f32 = match self.mode {
            Mode::Roam => 0.0,
            Mode::Windup(left) | Mode::Rush(left) => left,
        };
        let cast: [f32; 2] = self.cast.map_or([0.0; 2], |c: Cast| [c.left, c.facing]);
        [self.pos, self.vel, self.aim, self.mark, self.burrow]
            .iter()
            .chain(&self.trail)
            .all(|p: &Point| near(p))
            && self.trail.len() <= CROWD
            && near(&cast)
            && near(&[
                self.flash,
                self.burn,
                self.chill,
                self.stun,
                self.venom_time,
                self.lag,
                self.fuse.unwrap_or(0.0),
                doing,
                self.shifting,
                self.dizzy,
                self.bounce,
                self.turn,
                self.strafe,
                self.beam_rest,
                self.clock,
            ])
            && [self.health, self.max_health, self.venom]
                .iter()
                .all(|v: &f32| v.is_finite())
    }
}

/// What there is to see of a bullet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BulletState {
    pub pos:      Point,
    pub vel:      Point,
    pub size:     f32,
    pub weapon:   WeaponType,
    pub friendly: bool,
    pub life:     f32,
    pub max_life: f32,
    pub charged:  bool,
    pub well:     bool,
    pub chills:   bool,
    pub tint:     Option<Rgb>,
    pub seeks:    bool,
    pub orbit:    f32,
}

impl BulletState {
    fn sound(&self) -> bool {
        near(&self.pos) && near(&self.vel) && near(&[self.life, self.max_life, self.orbit]) && fits(self.size)
    }
}

/// What there is to see of a pickup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PickupState {
    pub pos:   Point,
    pub kind:  PickupKind,
    pub life:  f32,
    pub quirk: Option<Quirk>,
}

/// What there is to see of a hazard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HazardState {
    pub pos:    Point,
    pub timer:  f32,
    pub lead:   f32,
    pub radius: f32,
    pub strike: crate::world::Strike,
}

/// What there is to see of a ship.
fn ship_state(p: &Player) -> ShipState {
    let &Player {
        pos,
        vel,
        facing,
        health,
        arms:
            Arms {
                base,
                special,
                drawn: special_drawn,
                quirk,
                ammo,
            },
        ability:
            Ability {
                energy,
                active: boosting,
                // What the host flies the ship by: the crew sees what comes of it.
                delay: _,
                held: _,
            },
        charge:
            Charge {
                level: charge,
                rest: charge_rest,
                // Sent as `charging`, which is all there is to see of them.
                held: _,
                spent: _,
                // What the host flies the ship by: the crew sees what comes of it.
                spare: _,
                kept: _,
            },
        aegis:
            Aegis {
                up: aegis,
                // What the host flies the ship by: the crew sees what comes of it.
                timer: _,
            },
        warp:
            Warp {
                unseen,
                // What the host flies the ship by: the crew sees what comes of it.
                ambush: _,
                echo: _,
                harvest: _,
            },
        mouth:
            Mouth {
                maw,
                leech,
                // Only for looks: elsewhere a lamprey's jaws don't snap shut as it swallows.
                gulp: _,
                // What the host flies the ship by: the crew sees what comes of it.
                gorged: _,
            },
        mirror: Mirror {
            left: mirror,
            size: mirror_size,
        },
        invulnerable,
        shoot_cooldown,
        hurt,
        revive,
        jolt,
        thrust,
        absent,
        grudge,
        riding,
        // Sent apart: `ToCrew::Loadouts`, and `ToCrew::Stats` as the run ends.
        loadout: _,
        stats: _,
        // What the host flies the ship and deals its cards by: the crew sees what comes of it.
        volley: _,
        drone_cooldown: _,
        failsafe: _,
        rush: _,
        hourglass: _,
        rewind: Rewind { wounds: _, rest: _ },
        deja: _,
        scorched: _,
        sight: _,
        souls: _,
        passed: _,
    } = p;
    ShipState {
        pos: point(pos),
        vel: point(vel),
        facing,
        health,
        energy,
        charge,
        charge_rest,
        ammo,
        invulnerable,
        shoot_cooldown,
        boosting,
        charging: p.charging(),
        aegis,
        base,
        special,
        special_drawn,
        quirk,
        hurt,
        revive,
        jolt,
        thrust: point(thrust),
        absent,
        maw,
        mirror,
        mirror_size,
        leech: leech.map(|l: Leech| l.boss),
        grudge,
        riding,
        unseen: (point(unseen.0), unseen.1),
    }
}

/// Shows a ship as `state` says it is.
fn show_ship(player: &mut Player, state: &ShipState) {
    let &ShipState {
        pos,
        vel,
        facing,
        health,
        energy,
        charge,
        charge_rest,
        ammo,
        invulnerable,
        shoot_cooldown,
        boosting,
        charging,
        aegis,
        base,
        special,
        special_drawn,
        quirk,
        hurt,
        revive,
        jolt,
        thrust,
        absent,
        maw,
        mirror,
        mirror_size,
        leech,
        grudge,
        riding,
        unseen,
    } = state;
    player.pos = vec(pos);
    player.vel = vec(vel);
    player.facing = facing;
    player.health = health;
    player.ability.energy = energy;
    player.charge.level = charge;
    player.charge.rest = charge_rest;
    player.arms.ammo = ammo;
    player.invulnerable = invulnerable;
    player.shoot_cooldown = shoot_cooldown;
    player.ability.active = boosting;
    player.aegis.up = aegis;
    player.arms.base = base;
    player.arms.special = special;
    player.arms.drawn = special_drawn;
    player.arms.quirk = quirk;
    player.hurt = player.hurt.max(hurt);
    player.revive = revive;
    player.jolt = player.jolt.max(jolt);
    player.thrust = vec(thrust);
    player.absent = absent;
    player.mouth.maw = maw;
    player.mirror.left = mirror;
    player.mirror.size = mirror_size;
    player.grudge = grudge;
    player.riding = riding;
    player.warp.unseen = (vec(unseen.0), unseen.1);
    player.charge.held = charging;
    player.charge.spent = false;
    player.mouth.leech = leech.map(|boss: u32| Leech {
        boss,
        offset: Vec2::ZERO,
        left: 1.0,
        bite: 1.0,
        health,
    });

    let Player {
        // Set above.
        pos: _,
        vel: _,
        facing: _,
        health: _,
        arms:
            Arms {
                base: _,
                special: _,
                drawn: _,
                quirk: _,
                ammo: _,
            },
        ability:
            Ability {
                energy: _,
                active: _,
                // Not sent: see `ship_state`.
                delay: _,
                held: _,
            },
        charge:
            Charge {
                level: _,
                rest: _,
                held: _,
                spent: _,
                // Not sent: see `ship_state`.
                spare: _,
                kept: _,
            },
        aegis: Aegis {
            up: _,
            // Not sent: see `ship_state`.
            timer: _,
        },
        warp:
            Warp {
                unseen: _,
                // Not sent: see `ship_state`.
                ambush: _,
                echo: _,
                harvest: _,
            },
        mouth:
            Mouth {
                maw: _,
                leech: _,
                // Not sent: see `ship_state`.
                gulp: _,
                gorged: _,
            },
        mirror: Mirror { left: _, size: _ },
        invulnerable: _,
        shoot_cooldown: _,
        hurt: _,
        revive: _,
        jolt: _,
        thrust: _,
        absent: _,
        grudge: _,
        riding: _,
        // Not sent with the rest: see `ship_state`.
        loadout: _,
        stats: _,
        volley: _,
        drone_cooldown: _,
        failsafe: _,
        rush: _,
        hourglass: _,
        rewind: Rewind { wounds: _, rest: _ },
        deja: _,
        scorched: _,
        sight: _,
        souls: _,
        passed: _,
    } = player;
}

/// What there is to see of an enemy.
fn enemy_state(e: &Enemy) -> EnemyState {
    let &Enemy {
        id,
        kind,
        pos,
        vel,
        health,
        max_health,
        flash,
        burn,
        chill,
        stun,
        venom,
        venom_time,
        lag,
        fuse,
        elite,
        mode,
        aim,
        phase,
        shifting,
        guard,
        wards,
        dizzy,
        bounce,
        turn,
        strafe,
        beam_rest,
        cast,
        mark,
        ref trail,
        burrow,
        quarry,
        calm_clock,
        // Worked out by each copy of the run, from the fields its beams go through.
        bends: _,
        // Seen through what comes of them: where it is, what it fires and who it hurts.
        devoured: _,
        broke: _,
        barrier: _,
        slayer: _,
        hop: _,
        baited: _,
        wary: _,
        deflect_rest: _,
        pace: _,
        fire_timer: _,
        special_timer: _,
        summon_timer: _,
        clutch_timer: _,
        stun_rest: _,
        calm: _,
        volley: _,
        summoned: _,
        attacks: _,
        attack_timer: _,
        casts: _,
        rushes: _,
        // Drawn like the boss it copies: only the music, and what a decoy fools, tell it apart.
        illusion: _,
    } = e;
    EnemyState {
        id,
        kind,
        pos: point(pos),
        vel: point(vel),
        health,
        max_health,
        flash,
        burn,
        chill,
        stun,
        venom,
        venom_time,
        lag,
        fuse,
        elite,
        mode,
        aim: point(aim),
        phase,
        shifting,
        guard,
        wards,
        dizzy,
        bounce,
        turn,
        strafe,
        beam_rest,
        cast,
        mark: point(mark),
        trail: trail.iter().copied().map(point).collect(),
        burrow: point(burrow),
        quarry,
        clock: calm_clock,
    }
}

/// An enemy as `state` shows it, carrying on from what it was in `old` if it was
/// there already.
fn restore(state: &EnemyState, old: &mut Vec<Enemy>, wave: u32, rng: &mut crate::common::Rng) -> Enemy {
    let &EnemyState {
        id,
        kind,
        pos,
        vel,
        health,
        max_health,
        flash,
        burn,
        chill,
        stun,
        venom,
        venom_time,
        lag,
        fuse,
        elite,
        mode,
        aim,
        phase,
        shifting,
        guard,
        wards,
        dizzy,
        bounce,
        turn,
        strafe,
        beam_rest,
        cast,
        mark,
        ref trail,
        burrow,
        quarry,
        clock,
    } = state;
    let kept: Enemy = match old.iter().position(|e: &Enemy| e.id == id) {
        Some(index) => old.swap_remove(index),
        None => Enemy::new(id, kind, vec(pos), wave, rng),
    };
    Enemy {
        id,
        kind,
        pos: vec(pos),
        vel: vec(vel),
        health,
        max_health,
        flash,
        burn,
        chill,
        stun,
        venom,
        venom_time,
        lag,
        fuse,
        elite,
        mode,
        aim: vec(aim),
        phase,
        shifting,
        guard,
        wards,
        dizzy,
        bounce,
        turn,
        strafe,
        beam_rest,
        cast,
        mark: vec(mark),
        trail: trail.iter().copied().map(vec).collect(),
        burrow: vec(burrow),
        quarry,
        calm_clock: clock,
        // Not sent: see `enemy_state`.
        bends: kept.bends,
        devoured: kept.devoured,
        broke: kept.broke,
        barrier: kept.barrier,
        slayer: kept.slayer,
        hop: kept.hop,
        baited: kept.baited,
        wary: kept.wary,
        deflect_rest: kept.deflect_rest,
        pace: kept.pace,
        fire_timer: kept.fire_timer,
        special_timer: kept.special_timer,
        summon_timer: kept.summon_timer,
        clutch_timer: kept.clutch_timer,
        stun_rest: kept.stun_rest,
        calm: kept.calm,
        volley: kept.volley,
        summoned: kept.summoned,
        attacks: kept.attacks,
        attack_timer: kept.attack_timer,
        casts: kept.casts,
        rushes: kept.rushes,
        illusion: kept.illusion,
    }
}

/// What there is to see of a bullet.
fn bullet_state(b: &Bullet) -> BulletState {
    let &Bullet {
        pos,
        vel,
        size,
        weapon,
        friendly,
        life,
        max_life,
        charged,
        well,
        chills,
        tint,
        seeks,
        orbit,
        // What it does to whatever it hits, and where it goes next, which the host works out.
        damage: _,
        pierce: _,
        bounces: _,
        blast_damage: _,
        homing: _,
        pull: _,
        ignites: _,
        stuns: _,
        venom: _,
        returns: _,
        arcs: _,
        split: _,
        forks: _,
        struck: _,
        destroyed: _,
        owner: _,
        shard: _,
        toughness: _,
        hops: _,
        // Only for looks: how far its light reaches, how it fades inside a rock, and the glow of
        // a rivet called back and of a disc grinding a foe.
        blast: _,
        ghost: _,
        back: _,
        grind: _,
    } = b;
    BulletState {
        pos: point(pos),
        vel: point(vel),
        size,
        weapon,
        friendly,
        life,
        max_life,
        charged,
        well,
        chills,
        tint,
        seeks,
        orbit,
    }
}

/// A bullet as `state` shows it, harmless and otherwise like any of its weapon's.
fn show_bullet(state: &BulletState) -> Bullet {
    let &BulletState {
        pos,
        vel,
        size,
        weapon,
        friendly,
        life,
        max_life,
        charged,
        well,
        chills,
        tint,
        seeks,
        orbit,
    } = state;
    let plain: Bullet = Bullet::new(weapon, vec(pos), Vec2::ZERO);
    Bullet {
        pos: vec(pos),
        vel: vec(vel),
        size,
        weapon,
        friendly,
        life,
        max_life,
        charged,
        well,
        chills,
        tint,
        seeks,
        orbit,
        // Not sent: see `bullet_state`.
        damage: plain.damage,
        pierce: plain.pierce,
        bounces: plain.bounces,
        blast_damage: plain.blast_damage,
        homing: plain.homing,
        pull: plain.pull,
        ignites: plain.ignites,
        stuns: plain.stuns,
        venom: plain.venom,
        returns: plain.returns,
        arcs: plain.arcs,
        split: plain.split,
        forks: plain.forks,
        struck: plain.struck,
        destroyed: plain.destroyed,
        owner: plain.owner,
        shard: plain.shard,
        toughness: plain.toughness,
        hops: plain.hops,
        blast: plain.blast,
        ghost: plain.ghost,
        back: plain.back,
        grind: plain.grind,
    }
}

/// What there is to see of what an ability set up.
fn device_state(d: &Device) -> DeviceState {
    let &Device {
        kind,
        pos,
        facing,
        reach,
        timer,
        life,
        owner,
        stops,
        held,
        owed,
        again,
        // What it does to enemies and when, which the host works out.
        cooldown: _,
        zap: _,
        shots: _,
        power: _,
        debts: _,
        lost: _,
        cut: _,
    } = d;
    DeviceState {
        kind,
        pos: point(pos),
        facing,
        reach,
        timer,
        life,
        owner: owner as u8,
        stops,
        held,
        owed,
        again,
    }
}

/// What an ability set up, as `state` shows it.
fn show_device(state: &DeviceState) -> Device {
    let &DeviceState {
        kind,
        pos,
        facing,
        reach,
        timer,
        life,
        owner,
        stops,
        held,
        owed,
        again,
    } = state;
    let owner: usize = usize::from(owner);
    let plain: Device = Device::new(kind, (vec(pos), facing), (reach, life), owner);
    Device {
        kind,
        pos: vec(pos),
        facing,
        reach,
        timer,
        life,
        owner,
        stops,
        held,
        owed,
        again,
        // Not sent: see `device_state`.
        cooldown: plain.cooldown,
        zap: plain.zap,
        shots: plain.shots,
        power: plain.power,
        debts: plain.debts,
        lost: plain.lost,
        cut: plain.cut,
    }
}

impl World {
    /// Everything there is to see of the wave being fought.
    pub fn snapshot(&self) -> Snapshot {
        let &Self {
            time,
            wave_time,
            score,
            clear_timer,
            streak:
                Streak {
                    kills: combo,
                    timer: combo_timer,
                    // Sent as the run ends: `ToCrew::Stats`.
                    best: _,
                },
            perils:
                Perils {
                    hole,
                    ref mines,
                    // What the host runs the fight by: the crew sees and hears what comes of it.
                    mine_timer: _,
                    storm_timer: _,
                },
            fallout:
                Fallout {
                    ref clouds,
                    ref zones,
                    ref sweeps,
                    ref shells,
                },
            objective: Objective { ref beacon, hunt_timer },
            guard,
            ref players,
            ref enemies,
            ref husks,
            ref revivals,
            ref embers,
            ref bullets,
            ref pickups,
            ref portals,
            ref asteroids,
            ref hazards,
            ref decoys,
            ref wings,
            ref devices,
            ref late,
            ref rivets,
            ref lashes,
            // Sent as each wave starts, as they stay the same through it: see `wave_state`.
            arena: _,
            arena_seed: _,
            voyage: _,
            event: _,
            wave: _,
            risk_wave: _,
            // Sent apart, for none to be lost: `ToCrew::Events`.
            fx: _,
            cues: _,
            // What the host runs the fight by: the crew sees and hears what comes of it.
            blasts: _,
            echoes: _,
            caught: _,
            wire_clock: _,
            mirror_clock: _,
            hurled: _,
            combos: _,
            freeze: _,
            flow: _,
            arrivals:
                Arrivals {
                    queue: _,
                    spawn_timer: _,
                    asteroid_timer: _,
                    weapon_timer: _,
                },
            next_id: _,
            // What the host settles between waves, telling the crew with the cards and the ways out.
            crossroads:
                Crossroads {
                    crossing: _,
                    risky: _,
                    relic_due: _,
                    boss_relic: _,
                },
            // Each copy of the run has its own, for its own effects or for playing itself.
            rng: _,
            trail_timer: _,
            demo: _,
        } = self;
        Snapshot {
            time,
            wave_time,
            score,
            combo,
            combo_timer,
            clear_timer,
            hole: hole.map(point),
            guard,
            mines: mines.iter().copied().map(point).collect(),
            ships: players.iter().map(ship_state).collect(),
            enemies: enemies.iter().map(enemy_state).collect(),
            husks: husks.iter().map(enemy_state).collect(),
            clouds: clouds
                .iter()
                .map(
                    |&Cloud {
                         pos,
                         radius,
                         life,
                         anchor,
                     }: &Cloud| (point(pos), radius, life, anchor),
                )
                .collect(),
            zones: zones.iter().copied().map(point).collect(),
            sweeps: sweeps.iter().map(|&(p, r): &(Vec2, f32)| (point(p), r)).collect(),
            shells: shells
                .iter()
                .map(
                    |&Shell {
                         from,
                         to,
                         left,
                         // The same for every shell.
                         flight: _,
                     }: &Shell| (point(from), point(to), left),
                )
                .collect(),
            revivals: revivals
                .iter()
                .map(|&Revival { pos, timer }: &Revival| (point(pos), timer))
                .collect(),
            beacon: beacon
                .as_ref()
                .map(|&Beacon { pos, health, max }: &Beacon| (point(pos), health, max)),
            hunt_timer,
            // Not whose they are, which only matters to the host.
            embers: embers
                .iter()
                .map(|&(pos, life, _): &(Vec2, f32, usize)| (point(pos), life))
                .collect(),
            bullets: bullets.iter().map(bullet_state).collect(),
            pickups: pickups
                .iter()
                .map(|&Pickup { pos, kind, life, quirk }: &Pickup| PickupState {
                    pos: point(pos),
                    kind,
                    life,
                    quirk,
                })
                .collect(),
            portals: portals
                .iter()
                .map(|&Portal { pos, timer, kind }: &Portal| (point(pos), timer, kind))
                .collect(),
            asteroids: asteroids
                .iter()
                .map(|&Asteroid { pos, timer }: &Asteroid| (point(pos), timer))
                .collect(),
            hazards: hazards
                .iter()
                .map(
                    |&Hazard {
                         pos,
                         timer,
                         lead,
                         radius,
                         strike,
                         // Dealt by the host.
                         damage: _,
                     }: &Hazard| HazardState {
                        pos: point(pos),
                        timer,
                        lead,
                        radius,
                        strike,
                    },
                )
                .collect(),
            decoys: decoys
                .iter()
                .map(
                    |&Decoy {
                         pos,
                         facing,
                         // The host blows it up, for whoever left it: they all look the same.
                         timer: _,
                         owner: _,
                     }: &Decoy| (point(pos), facing),
                )
                .collect(),
            wings: wings
                .iter()
                .map(
                    |&Decoy {
                         pos,
                         facing,
                         timer,
                         owner,
                     }: &Decoy| (point(pos), facing, owner as u8, timer),
                )
                .collect(),
            devices: devices.iter().map(device_state).collect(),
            late: late
                .iter()
                .map(|(left, late): &(f32, Late)| {
                    let (pos, radius): (Vec2, f32) = late.place();
                    (point(pos), radius, late.color(), *left)
                })
                .collect(),
            rivets: rivets
                .iter()
                .map(
                    |&Rivet {
                         pos,
                         owner,
                         life,
                         // What it is in and how it hurts that, which the host works out.
                         host: _,
                         prick: _,
                     }: &Rivet| (point(pos), owner as u8, life),
                )
                .collect(),
            lashes: lashes
                .iter()
                .map(
                    |&Lash {
                         owner,
                         angle,
                         tip,
                         hook,
                         // How it moves and whom it hits, which the host works out.
                         reach: _,
                         age: _,
                         turned: _,
                         struck: _,
                         // Only for looks: elsewhere a lamprey's jaws don't gape as it reels a foe in.
                         phase: _,
                         held: _,
                     }: &Lash| (owner as u8, angle, tip, hook.is_some()),
                )
                .collect(),
        }
    }

    /// Shows what `snapshot` says there is to see, for a crew member's own copy
    /// of a run the host is running.
    pub fn apply(&mut self, snapshot: &Snapshot) {
        let &Snapshot {
            time,
            wave_time,
            score,
            combo,
            combo_timer,
            clear_timer,
            hole,
            guard,
            ref mines,
            ref ships,
            ref enemies,
            ref husks,
            ref clouds,
            ref zones,
            ref sweeps,
            ref shells,
            ref revivals,
            ref beacon,
            hunt_timer,
            ref embers,
            ref bullets,
            ref pickups,
            ref portals,
            ref asteroids,
            ref hazards,
            ref decoys,
            ref wings,
            ref devices,
            ref late,
            ref rivets,
            ref lashes,
        } = snapshot;
        self.time = time;
        self.wave_time = wave_time;
        self.score = score;
        self.streak.kills = combo;
        self.streak.timer = combo_timer;
        self.clear_timer = clear_timer;
        self.perils.hole = hole.map(vec);
        self.guard = guard;
        self.perils.mines = mines.iter().copied().map(vec).collect();

        for (player, ship) in self.players.iter_mut().zip(ships) {
            show_ship(player, ship);
        }

        let wave: u32 = self.wave;
        let mut old: Vec<Enemy> = std::mem::take(&mut self.enemies);
        for state in enemies {
            let enemy: Enemy = restore(state, &mut old, wave, &mut self.rng);
            self.enemies.push(enemy);
        }
        self.fallout.clouds = clouds
            .iter()
            .map(|&(pos, radius, life, anchor): &(Point, f32, f32, u32)| Cloud {
                pos: vec(pos),
                radius,
                life,
                anchor,
            })
            .collect();
        self.fallout.zones = zones.iter().copied().map(vec).collect();
        self.fallout.sweeps = sweeps.iter().map(|&(p, r): &(Point, f32)| (vec(p), r)).collect();
        self.fallout.shells = shells
            .iter()
            .map(|&(from, to, left): &(Point, Point, f32)| Shell {
                from: vec(from),
                to: vec(to),
                left,
                flight: SHELL_FLIGHT,
            })
            .collect();
        self.objective.beacon = beacon.map(|(pos, health, max): (Point, f32, f32)| Beacon {
            pos: vec(pos),
            health,
            max,
        });
        self.objective.hunt_timer = hunt_timer;
        self.embers = embers
            .iter()
            .map(|&(pos, life): &(Point, f32)| (vec(pos), life, 0))
            .collect();
        self.revivals = revivals
            .iter()
            .map(|&(pos, timer): &(Point, f32)| Revival { pos: vec(pos), timer })
            .collect();
        let mut old: Vec<Enemy> = std::mem::take(&mut self.husks);
        for state in husks {
            let husk: Enemy = restore(state, &mut old, wave, &mut self.rng);
            self.husks.push(husk);
        }

        self.bullets = bullets.iter().map(show_bullet).collect();
        self.pickups = pickups
            .iter()
            .map(|&PickupState { pos, kind, life, quirk }: &PickupState| Pickup {
                pos: vec(pos),
                kind,
                life,
                quirk,
            })
            .collect();
        self.portals = portals
            .iter()
            .map(|&(pos, timer, kind): &(Point, f32, EnemyKind)| Portal {
                pos: vec(pos),
                timer,
                kind,
            })
            .collect();
        self.asteroids = asteroids
            .iter()
            .map(|&(pos, timer): &(Point, f32)| Asteroid { pos: vec(pos), timer })
            .collect();
        self.hazards = hazards
            .iter()
            .map(
                |&HazardState {
                     pos,
                     timer,
                     lead,
                     radius,
                     strike,
                 }: &HazardState| Hazard {
                    pos: vec(pos),
                    timer,
                    lead,
                    radius,
                    damage: (0.0, 0.0),
                    strike,
                },
            )
            .collect();
        self.decoys = decoys
            .iter()
            .map(|&(pos, facing): &(Point, f32)| Decoy {
                pos: vec(pos),
                facing,
                timer: 0.0,
                owner: 0,
            })
            .collect();
        let crew: usize = self.players.len();
        self.wings = wings
            .iter()
            .map(|&(pos, facing, owner, timer): &(Point, f32, u8, f32)| Decoy {
                pos: vec(pos),
                facing,
                timer,
                owner: (owner as usize).min(crew - 1),
            })
            .collect();
        self.devices = devices
            .iter()
            .filter(|d: &&DeviceState| usize::from(d.owner) < crew)
            .map(show_device)
            .collect();
        self.lashes = lashes
            .iter()
            .map(|&(owner, angle, tip, hook): &(u8, f32, f32, bool)| Lash {
                owner: usize::from(owner).min(self.players.len().saturating_sub(1)),
                angle,
                reach: tip,
                hook: hook.then_some(1.0),
                age: self.time,
                tip,
                turned: tip,
                phase: Reach::Out,
                held: None,
                struck: Vec::new(),
            })
            .collect();
        self.rivets = rivets
            .iter()
            .map(|&(pos, owner, life): &(Point, u8, f32)| Rivet {
                pos: vec(pos),
                owner: usize::from(owner).min(self.players.len().saturating_sub(1)),
                life,
                host: None,
                prick: 0.0,
            })
            .collect();
        self.late = late
            .iter()
            .map(|&(pos, radius, color, left): &(Point, f32, Rgb, f32)| (left, Late::Shown(vec(pos), radius, color)))
            .collect();

        let Self {
            // Set above.
            time: _,
            wave_time: _,
            score: _,
            clear_timer: _,
            streak:
                Streak {
                    kills: _,
                    timer: _,
                    // Not sent with the rest: see `snapshot`.
                    best: _,
                },
            perils:
                Perils {
                    hole: _,
                    mines: _,
                    // Not sent with the rest: see `snapshot`.
                    mine_timer: _,
                    storm_timer: _,
                },
            fallout:
                Fallout {
                    clouds: _,
                    zones: _,
                    sweeps: _,
                    shells: _,
                },
            objective: Objective {
                beacon: _,
                hunt_timer: _,
            },
            guard: _,
            players: _,
            enemies: _,
            husks: _,
            revivals: _,
            embers: _,
            bullets: _,
            pickups: _,
            portals: _,
            asteroids: _,
            hazards: _,
            decoys: _,
            wings: _,
            devices: _,
            late: _,
            rivets: _,
            lashes: _,
            // Not sent with the rest: see `snapshot`.
            arena: _,
            arena_seed: _,
            voyage: _,
            event: _,
            wave: _,
            risk_wave: _,
            fx: _,
            cues: _,
            blasts: _,
            echoes: _,
            caught: _,
            wire_clock: _,
            mirror_clock: _,
            hurled: _,
            combos: _,
            freeze: _,
            flow: _,
            arrivals:
                Arrivals {
                    queue: _,
                    spawn_timer: _,
                    asteroid_timer: _,
                    weapon_timer: _,
                },
            crossroads:
                Crossroads {
                    crossing: _,
                    risky: _,
                    relic_due: _,
                    boss_relic: _,
                },
            next_id: _,
            rng: _,
            trail_timer: _,
            demo: _,
        } = self;
    }

    /// Carries a crew member's own copy of the run on between snapshots: what
    /// moves keeps moving, and what counts down keeps counting.
    pub fn drift(&mut self, dt: f32) {
        self.settle(dt);
        self.shed_trails(dt);
        self.time += dt;
        self.wave_time += dt;
        for player in self.players.iter_mut().filter(|p: &&mut Player| p.alive()) {
            player.pos += player.vel * dt;
        }
        let paces: Paces = self.paces();
        for enemy in &mut self.enemies {
            enemy.pos += enemy.vel * (dt * paces.around(enemy));
            enemy.flash = (enemy.flash - dt).max(0.0);
        }
        for bullet in &mut self.bullets {
            let dt: f32 = if bullet.friendly { dt } else { dt * paces.at(bullet.pos) };
            bullet.pos += bullet.vel * dt;
            bullet.life -= dt;
        }
        for portal in &mut self.portals {
            portal.timer -= dt * paces.at(portal.pos);
        }
        for asteroid in &mut self.asteroids {
            asteroid.timer -= dt * paces.at(asteroid.pos);
        }
        for hazard in &mut self.hazards {
            hazard.timer -= dt * paces.at(hazard.pos);
        }
        for late in &mut self.late {
            late.0 -= dt;
        }
        self.step_bends(dt);
    }

    /// What a wave is fought on, for a crew member to lay it out the same.
    pub fn wave_state(&self) -> WaveState {
        WaveState {
            wave:   self.wave,
            voyage: self.voyage.as_ref().map(VoyageState::from),
            arena:  self.arena_seed,
            event:  self.event,
            risky:  self.risk_wave,
        }
    }

    /// Lays out the wave the host started, for a crew member's own copy.
    pub fn lay_out(&mut self, state: &WaveState) {
        let &WaveState {
            wave,
            ref voyage,
            arena,
            event,
            risky,
        } = state;
        self.voyage = voyage.as_ref().map(Voyage::from);
        self.wave = wave;
        self.event = event;
        self.risk_wave = risky;
        self.arena_seed = arena;
        self.arena = World::lay_arena(self.voyage.as_ref(), &mut crate::common::Rng::new(arena));
        self.wave_time = 0.0;
        self.clear_timer = 0.0;
        self.enemies.clear();
        self.bullets.clear();
        self.portals.clear();
        self.asteroids.clear();
        self.hazards.clear();
        self.decoys.clear();
        self.wings.clear();
        self.devices.clear();
        self.late.clear();
        self.perils.mines.clear();
        self.rivets.clear();
        self.lashes.clear();
    }

    /// Takes in what the host says every ship did over the run, but for rescues of
    /// ships there are not.
    pub fn tally(&mut self, stats: Vec<Stats>, best_combo: u32) {
        let crew: usize = self.players.len();
        for (player, mut stats) in self.players.iter_mut().zip(stats) {
            stats.rescued.retain(|ship: &u8| usize::from(*ship) < crew);
            player.stats = stats;
        }
        self.streak.best = best_combo;
    }
}

/// Packs a message for the network.
pub fn pack<T: Serialize>(message: &T) -> Vec<u8> {
    postcard::to_allocvec(message).unwrap_or_default()
}

/// Unpacks a message from the network, if it is one.
pub fn unpack<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Option<T> {
    postcard::from_bytes(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        run::{
            deck::{Ascent, Tuning},
            relic::Relic,
            upgrade::Loadout,
        },
        world::tests::DT,
    };

    fn busy_crew(wave: u32, steps: usize) -> World {
        let mut world: World = World::crew(9, &[Ship::Vanguard, Ship::Phantom], wave);
        world.demo = true;
        for _ in 0..steps {
            let inputs: [PlayerInput; 2] = [world.autopilot(0), world.autopilot(1)];
            world.step_crew(DT, &inputs);
        }
        world
    }

    fn replica_of(host: &World) -> World {
        let mut replica: World = World::crew(1, &[Ship::Vanguard, Ship::Phantom], 1);
        replica.lay_out(&unpack::<WaveState>(&pack(&host.wave_state())).unwrap());
        replica
    }

    #[test]
    fn a_crew_member_sees_what_the_host_runs() {
        let host: World = busy_crew(6, 500);
        assert!(!host.enemies.is_empty() && !host.bullets.is_empty());

        let mut replica: World = replica_of(&host);
        assert_eq!(replica.arena.rocks.len(), host.arena.rocks.len());
        let sent: Snapshot = unpack(&pack(&host.snapshot())).unwrap();
        replica.apply(&sent);

        for (mine, theirs) in replica.players.iter().zip(&host.players) {
            assert_eq!(mine.pos, theirs.pos);
            assert_eq!(mine.health, theirs.health);
        }
        assert_eq!(replica.enemies.len(), host.enemies.len());
        for (mine, theirs) in replica.enemies.iter().zip(&host.enemies) {
            assert_eq!((mine.id, mine.pos, mine.health), (theirs.id, theirs.pos, theirs.health));
        }
        assert_eq!(replica.bullets.len(), host.bullets.len());
        assert_eq!(replica.bullets[0].color(), host.bullets[0].color());
        assert_eq!(replica.score, host.score);
    }

    #[test]
    fn a_crew_member_sees_a_lit_fuse_and_which_way_beams_turn() {
        let mut host: World = busy_crew(6, 1);
        let mut burster: Enemy = Enemy::new(900, EnemyKind::Burster, Vec2::ZERO, 6, &mut host.rng);
        (burster.fuse, burster.strafe) = (Some(0.25), 0.5);
        host.enemies.push(burster);

        let mut replica: World = replica_of(&host);
        replica.apply(&unpack(&pack(&host.snapshot())).unwrap());
        let shown: &Enemy = replica.enemies.iter().find(|e: &&Enemy| e.id == 900).unwrap();
        assert_eq!((shown.fuse, shown.strafe), (Some(0.25), 0.5));
    }

    #[test]
    fn a_crew_member_s_game_leaves_the_trails_the_host_does_not_send() {
        let host: World = busy_crew(6, 600);
        let mut replica: World = replica_of(&host);
        replica.apply(&host.snapshot());
        let before: usize = replica.fx.particle_count();
        replica.drift(0.05);
        assert!(replica.fx.particle_count() > before + host.bullets.len() / 2);
    }

    #[test]
    fn what_there_is_to_see_fits_the_network() {
        let host: World = busy_crew(12, 1500);
        let size: usize = pack(&host.snapshot()).len();
        assert!(size < 24 * 1024, "{size} bytes for {} bullets", host.bullets.len());
    }

    /// Whether `message` reaches a crew member's game.
    fn is_heard(message: &ToCrew) -> bool {
        ToCrew::heard(&pack(message)).is_some()
    }

    #[test]
    fn all_a_host_says_over_a_run_is_heard() {
        for (seed, wave) in [5, 10, 15, 20, 25, 30, 45].into_iter().enumerate() {
            let crew: [Ship; CREW] = std::array::from_fn(|i: usize| Ship::ALL[(seed + i) % Ship::ALL.len()]);
            let mut world: World = World::crew(seed as u64, &crew, wave);
            world.demo = true;
            world.fx.record();
            for pilot in 0..CREW {
                world.players[pilot].loadout.points = 60;
                for upgrade in Upgrade::ALL.into_iter().cycle().take(5 * Upgrade::ALL.len()) {
                    world.take_upgrade(pilot, upgrade);
                }
                for _ in 0..5 {
                    let (cards, relics): (Vec<Card>, Vec<Relic>) = (world.deal(pilot), world.relics_for(pilot));
                    cards.into_iter().for_each(|card: Card| world.play(pilot, card));
                    relics.into_iter().for_each(|relic: Relic| {
                        world.take_relic(pilot, relic);
                    });
                }
            }
            assert!(is_heard(&ToCrew::Wave(world.wave_state())), "wave {wave}");
            for step in 0..600 {
                let inputs: [PlayerInput; CREW] = std::array::from_fn(|pilot: usize| world.autopilot(pilot));
                world.step_crew(DT, &inputs);
                let (fx, cues): (Vec<Fx>, Vec<Cue>) = (world.fx.take_recorded(), std::mem::take(&mut world.cues));
                assert!(is_heard(&ToCrew::Events { cues, fx }), "wave {wave}, step {step}");
                if step % 20 == 0 {
                    let shown: Snapshot = world.snapshot();
                    assert!(is_heard(&ToCrew::Snapshot(Box::new(shown))), "wave {wave}, step {step}");
                }
            }
        }
    }

    #[test]
    fn upgrades_taken_as_often_as_they_can_be_are_heard() {
        for ship in Ship::ALL {
            let mut world: World = World::crew(1, &[ship], 1);
            world.players[0].loadout.points = 99;
            for _ in 0..9 {
                for upgrade in Upgrade::ALL {
                    world.take_upgrade(0, upgrade);
                    world.play(0, Card::Fusion(upgrade));
                }
                for weapon in WeaponType::ALL {
                    world.play(0, Card::Mastery(weapon));
                    world.play(0, Card::Tune(weapon, Tuning::Damage));
                }
                world.play(0, Card::Ascension(Ascent::Hull));
                world.sacrifice();
            }
            let loadout: LoadoutState = LoadoutState::from(&world.players[0].loadout);
            assert!(is_heard(&ToCrew::Loadouts(vec![loadout])), "{ship:?}");
        }
    }

    #[test]
    fn a_run_a_crew_member_has_no_seat_in_is_not_heard() {
        let start = |seat: usize, crew: usize| -> ToCrew {
            ToCrew::Start {
                seat,
                ships: vec![Ship::Vanguard; crew],
                mode: crate::world::RunMode::Campaign,
            }
        };
        assert!(is_heard(&start(1, 2)));
        for (seat, crew) in [(0, 0), (2, 2), (usize::MAX, 2), (0, CREW + 1)] {
            assert!(!is_heard(&start(seat, crew)), "{seat} of {crew}");
        }
    }

    #[test]
    fn a_hand_without_cards_or_with_too_many_is_not_heard() {
        let deal = |count: usize| -> ToCrew {
            ToCrew::Deal {
                cards:  vec![Card::Repair; count],
                relics: false,
            }
        };
        let shop = |count: usize| -> ToCrew { ToCrew::Shop(vec![crate::run::stop::Ware::Repair; count]) };
        assert!(is_heard(&deal(1)) && is_heard(&deal(HAND_SIZE)) && is_heard(&shop(HAND_SIZE + 1)));
        assert!(!is_heard(&deal(0)) && !is_heard(&deal(HAND_SIZE + 1)) && !is_heard(&shop(HAND_SIZE + 2)));
    }

    #[test]
    fn a_wave_past_any_other_is_not_heard() {
        let mut host: World = World::of(crate::world::RunMode::Aeternum, 1, &[Ship::Vanguard]);
        let routes: [Sector; 2] = host.routes();
        assert!(is_heard(&ToCrew::Wave(host.wave_state())) && is_heard(&ToCrew::Routes(Box::new(routes.clone()))));

        let mut late: WaveState = host.wave_state();
        late.wave = u32::MAX;
        assert!(!is_heard(&ToCrew::Wave(late)));
        let mut far: WaveState = host.wave_state();
        far.voyage.as_mut().unwrap().sector.number = u32::MAX;
        assert!(!is_heard(&ToCrew::Wave(far)));
        let on: [Sector; 2] = routes.map(|route: Sector| Sector {
            number: u32::MAX,
            ..route
        });
        assert!(!is_heard(&ToCrew::Routes(Box::new(on))));
    }

    #[test]
    fn more_upgrades_than_there_are_are_not_heard() {
        let host: World = busy_crew(1, 1);
        let mut loadout: LoadoutState = LoadoutState::from(&host.players[0].loadout);
        loadout.ranks[Upgrade::Drone as usize] = u32::MAX;
        assert!(!is_heard(&ToCrew::Loadouts(vec![loadout])));
    }

    #[test]
    fn a_snapshot_that_cannot_be_shown_is_not_heard() {
        let host: World = busy_crew(6, 300);
        assert!(!host.enemies.is_empty() && !host.bullets.is_empty());
        let breaks: [fn(&mut Snapshot, f32); 10] = [
            |s: &mut Snapshot, bad: f32| s.time = if bad.is_finite() { f32::NAN } else { bad },
            |s: &mut Snapshot, bad: f32| s.hole = Some([0.0, bad]),
            |s: &mut Snapshot, bad: f32| s.ships[0].pos[0] = bad,
            |s: &mut Snapshot, bad: f32| s.ships[1].jolt = bad,
            |s: &mut Snapshot, bad: f32| s.enemies[0].vel[1] = bad,
            |s: &mut Snapshot, bad: f32| s.enemies[0].mode = Mode::Rush(bad),
            |s: &mut Snapshot, bad: f32| s.enemies[0].trail.push([bad, 0.0]),
            |s: &mut Snapshot, bad: f32| s.bullets[0].size = bad,
            |s: &mut Snapshot, bad: f32| s.sweeps.push(([0.0; 2], bad)),
            |s: &mut Snapshot, bad: f32| s.lashes.push((0, 0.0, bad, false)),
        ];
        for bad in UNSOUND {
            for (i, spoil) in breaks.iter().enumerate() {
                let mut snapshot: Snapshot = host.snapshot();
                spoil(&mut snapshot, bad);
                assert!(!is_heard(&ToCrew::Snapshot(Box::new(snapshot))), "{i}: {bad}");
            }
        }
    }

    #[test]
    fn more_of_anything_than_can_be_shown_is_not_heard() {
        let mut snapshot: Snapshot = busy_crew(6, 1).snapshot();
        snapshot.clouds = vec![([0.0; 2], 1.0, 1.0, 0); CROWD];
        assert!(is_heard(&ToCrew::Snapshot(Box::new(snapshot.clone()))));
        snapshot.clouds.push(([0.0; 2], 1.0, 1.0, 0));
        assert!(!is_heard(&ToCrew::Snapshot(Box::new(snapshot))));
    }

    #[test]
    fn effects_that_cannot_be_shown_are_not_heard() {
        let (pos, color): ([f32; 2], Rgb) = ([0.0; 2], (0, 0, 0));
        let burst = |count: u16| -> Fx {
            Fx::Burst {
                pos,
                color,
                count,
                speed: 1.0,
                seed: 1.0,
                life: 1.0,
                size: 1.0,
            }
        };
        let events = |fx: Fx| -> ToCrew {
            ToCrew::Events {
                cues: Vec::new(),
                fx:   vec![fx],
            }
        };
        assert!(is_heard(&events(burst(40))) && !is_heard(&events(burst(u16::MAX))));
        for bad in UNSOUND {
            for fx in [
                Fx::Shake(bad),
                Fx::Ring {
                    pos,
                    radius: bad,
                    color,
                },
                Fx::Beam {
                    from: pos,
                    to: [bad, 0.0],
                    color,
                },
            ] {
                assert!(!is_heard(&events(fx.clone())), "{fx:?}");
            }
        }
    }

    #[test]
    fn a_message_longer_than_any_host_has_a_reason_to_send_is_not_heard() {
        let votes = |count: usize| -> ToCrew { ToCrew::Votes(vec![None; count]) };
        assert!(is_heard(&votes(CREW)) && !is_heard(&votes(LONGEST)));
    }

    #[test]
    fn a_rescue_of_a_ship_there_is_not_is_left_out() {
        let mut replica: World = busy_crew(1, 1);
        let stats: Stats = Stats {
            rescued: vec![1, 2, 255],
            ..Stats::default()
        };
        replica.tally(vec![stats; 3], 7);
        assert_eq!(replica.players[0].stats.rescued, [1]);
        assert_eq!(replica.streak.best, 7);
    }

    #[test]
    fn a_swap_is_seen_once_however_many_steps_repeat_it() {
        let ask: PlayerInput = PlayerInput {
            swap: true,
            ..PlayerInput::default()
        };
        let state: InputState = unpack(&pack(&InputState::new(&ask, 3))).unwrap();
        assert!(state.input(2).swap);
        assert!(!state.input(3).swap);
    }

    const UNSOUND: [f32; 4] = [f32::INFINITY, f32::NEG_INFINITY, f32::NAN, f32::MAX];

    #[test]
    fn a_direction_or_an_aim_that_is_not_sound_is_left_out() {
        for bad in UNSOUND {
            for point in [[bad, 0.0], [0.0, bad], [bad, bad]] {
                let state: InputState = InputState {
                    direction: point,
                    aim: Some(point),
                    shoot: true,
                    ..InputState::default()
                };
                let input: PlayerInput = unpack::<InputState>(&pack(&state)).unwrap().input(0);
                assert_eq!((input.direction, input.aim, input.shoot), (Vec2::ZERO, None, true), "{point:?}");
            }
        }
        let state: InputState = InputState {
            direction: [-1.0, 0.5],
            aim: Some([-300.0, 4000.0]),
            ..InputState::default()
        };
        let input: PlayerInput = state.input(0);
        assert_eq!(
            (input.direction, input.aim),
            (Vec2::new(-1.0, 0.5), Some(Vec2::new(-300.0, 4000.0)))
        );
    }

    #[test]
    fn no_input_from_the_crew_takes_a_ship_out_of_the_numbers() {
        let finite = |v: Vec2| -> bool { v.x.is_finite() && v.y.is_finite() };
        for ship in Ship::ALL {
            for bad in UNSOUND {
                let mut world: World = World::crew(9, &[Ship::Vanguard, ship], 1);
                for step in 0..120 {
                    let state: InputState = InputState {
                        direction: [bad, 0.0],
                        aim:       Some([0.0, bad]),
                        shoot:     true,
                        charge:    step % 60 < 40,
                        ability:   step % 30 < 15,
                        swaps:     0,
                    };
                    world.step_crew(DT, &[PlayerInput::default(), state.input(0)]);
                    let player: &crate::world::Player = &world.players[1];
                    assert!(
                        finite(player.pos)
                            && finite(player.vel)
                            && player.facing.is_finite()
                            && player.sight.is_finite(),
                        "{ship:?}, {bad}"
                    );
                    assert!(world.bullets.iter().all(|b: &Bullet| finite(b.pos)), "{ship:?}, {bad}");
                }
            }
        }
    }

    #[test]
    fn upgrades_cross_the_network_whole() {
        let mut world: World = busy_crew(2, 1);
        world.players[1].loadout.points = 5;
        world.play(1, Card::Repair);
        for upgrade in Upgrade::tree(Ship::Phantom).take(3) {
            world.take_upgrade(1, upgrade);
        }
        let sent: LoadoutState = unpack(&pack(&LoadoutState::from(&world.players[1].loadout))).unwrap();
        assert_eq!(LoadoutState::from(&Loadout::from(&sent)), sent);
    }

    #[test]
    fn a_merchant_s_wares_and_a_purchase_cross_the_network_whole() {
        let mut world: World = busy_crew(2, 1);
        let wares: Vec<crate::run::stop::Ware> = world.wares(1);
        let shown: ToCrew = ToCrew::Shop(wares.clone());
        assert_eq!(unpack::<ToCrew>(&pack(&shown)), Some(shown));
        let bought: ToHost = ToHost::Buy(wares.len() - 1);
        assert_eq!(unpack::<ToHost>(&pack(&bought)), Some(bought));
    }

    #[test]
    fn what_each_ship_did_crosses_the_network_whole() {
        let mut host: World = busy_crew(4, 1);
        for _ in 0..600 {
            let inputs: [PlayerInput; 2] = [host.autopilot(0), host.autopilot(1)];
            host.step_crew(DT, &inputs);
        }
        let stats: Vec<Stats> = host.players.iter().map(|p: &Player| p.stats.clone()).collect();
        assert!(stats.iter().any(|s: &Stats| s.dealt() > 0.0));
        let message: ToCrew = ToCrew::Stats {
            stats:      stats.clone(),
            best_combo: host.streak.best,
        };
        let Some(ToCrew::Stats {
            stats: sent,
            best_combo,
        }) = unpack::<ToCrew>(&pack(&message))
        else {
            panic!("the stats did not cross");
        };
        assert_eq!((sent, best_combo), (stats, host.streak.best));
    }

    #[test]
    fn the_bigger_effects_are_shown_again_elsewhere() {
        let mut host: World = busy_crew(3, 1);
        host.fx.record();
        for _ in 0..300 {
            let inputs: [PlayerInput; 2] = [host.autopilot(0), host.autopilot(1)];
            host.step_crew(DT, &inputs);
        }
        let fx: Vec<Fx> = unpack(&pack(&host.fx.take_recorded())).unwrap();
        assert!(!fx.is_empty());
        assert!(host.fx.take_recorded().is_empty());

        let mut replica: World = replica_of(&host);
        let before: usize = replica.fx.particle_count();
        replica.fx.replay(fx);
        assert!(replica.fx.particle_count() > before);
    }
}
