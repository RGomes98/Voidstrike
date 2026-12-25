use std::f32::consts::{FRAC_PI_2, PI, TAU};

use redixel::prelude::Vec2;

use crate::{
    common::{
        AMBUSH_TIME, ASTEROID_DAMAGE, ASTEROID_INTERVAL, ASTEROID_WARNING, BEAM_DAMAGE, BEAM_WIDTH, BLAST_RADIUS,
        BOOST_DELAY, BOOST_KICK, BOOST_MINIMUM, BOOST_SPEED, BOOST_START, BOSS_EVERY, BOSS_REPAIR, BURN_DAMAGE,
        BURSTER_ENEMY_DAMAGE, BURSTER_PLAYER_DAMAGE, CHARGE_MINIMUM, COMBO_KILLS_PER_STEP, COMBO_MAX, COMBO_WINDOW,
        DECOY_DAMAGE, DECOY_FUSE, DODGE_MINIMUM, DODGE_TIME, ENEMY_BULLET_SIZE, FINAL_WAVE, FIRST_WEAPON_PICKUP,
        GUARD_RADIUS, GUARD_SPEED, HEAL_AMOUNT, HEAL_DROP_CHANCE, HEAL_PICKUP_LIFE, HURT_INVULNERABILITY, MENDER_HEAL,
        MENDER_RANGE, NOVA_DAMAGE, PHASE_SHIFT_TIME, PICKUP_SIZE, PLAYER_SIZE, RAM_DAMAGE, Rgb, Rng, SPAWN_INTERVAL,
        SPAWN_MAX_DISTANCE, SPAWN_MIN_DISTANCE, SPAWN_WARNING, SWARM_EXTRA, WARP_DISTANCE, WARP_TIME, WAVE_CLEAR_DELAY,
        WEAPON_PICKUP_INTERVAL, WEAPON_PICKUP_LIFE, WORST_HIT, distance_to_segment, from_angle, squares_overlap,
    },
    foes::{
        boss::{
            self, Attack, CLOUD_HIT, CLOUD_LIFE, CLOUD_RADIUS, Cast, Cloud, Fallout, SHELL_FLIGHT, Shell, ZONE_RADIUS,
        },
        enemy::{ELITE_SCORE, Enemy, Intent, MAX_EGGS, Mode, SEGMENT_SIZE},
        kind::{EnemyKind, EnemyStats, Guard},
        wave::{WaveEvent, elite_chance, ferocity, plan_wave, toughness},
    },
    gfx::effects::{Burn, Effects, ParticleProps, Size},
    run::{
        deck::{self, Card, Tier},
        relic::Relic,
        sector::{Mutation, Rule, Sector, Voyage},
        stop::{REPAIR_SHARE, Stop, Ware},
        upgrade::{Loadout, Upgrade},
    },
    ships::{
        device::{DOME_BEAM, Device, DeviceKind},
        quirk::{Flaw, Quirk},
        rivet::Rivet,
        ship::Ship,
        tongue::{Lash, Leech},
        weapon::{Bullet, WeaponType},
    },
    world::{
        arena::{Arena, CELL, FlowField, Outline, Shape, Slide, center},
        pace::{Late, OPENING, Paces},
    },
};

pub mod arena;
pub mod combat;
mod foes;
mod hazards;
pub mod pace;
mod run;
mod ships;
mod spawn;

const HEAL_COLOR: Rgb = (110, 255, 140);
const EXHAUST_COLOR: Rgb = (255, 150, 60);
const VENOM_COLOR: Rgb = (150, 255, 90);
const BOLT_COLOR: Rgb = (190, 220, 255);
const BOUNTY_COLOR: Rgb = (255, 210, 80);

/// What the player's own charged shot does to it, turned against it.
const MIMIC_DAMAGE: f32 = 18.0;

/// How hard enemies explode as they burn to death.
const CHAIN_DAMAGE: f32 = 45.0;

/// How often trails leave something behind, in seconds.
const TRAIL_INTERVAL: f32 = 0.04;

/// How far from a ship an ambush springs, how long a bounty takes to get away,
/// and what it is worth in score.
const AMBUSH_RING: f32 = 330.0;
pub const HUNT_TIME: f32 = 25.0;
const BOUNTY: u32 = 1500;
/// How much health a beacon has at first and more each wave, how big it is,
/// what keeping it standing is worth in score, and how much of each ship's hull
/// it repairs.
const BEACON_HEALTH: (f32, f32) = (300.0, 20.0);
pub const BEACON_SIZE: f32 = 60.0;
const BEACON_BONUS: u32 = 1500;
const BEACON_REPAIR: f32 = 0.3;

/// How long a boss's pillars stand, and its copies last; and how far from it the
/// copies show up.
const PILLAR_LIFE: f32 = 6.0;
const CLONE_LIFE: f32 = 9.0;
const CLONE_SPREAD: f32 = 220.0;

/// How long fire left by a boost burns, how far it reaches, and how hard.
const EMBER_LIFE: f32 = 1.4;
const EMBER_REACH: f32 = 46.0;
const EMBER_DAMAGE: f32 = 70.0;
/// How many shots a boost ends in, and how hard each hits.
const BROADSIDE_SHOTS: usize = 12;
const BROADSIDE_SHARE: f32 = 0.7;
/// How far a dropped shield throws enemies back from, and how hard.
const REPULSOR_REACH: f32 = 230.0;
const REPULSOR_PUSH: f32 = 1500.0;
/// How long what a shield rammed flies for, how hard it is sent off, how close to
/// the others it has to come, and how hard it hits them.
const HURL_TIME: f32 = 0.6;
const HURL_PUSH: f32 = 2000.0;
const HURL_REACH: f32 = 12.0;
const HURL_DAMAGE: f32 = 60.0;
/// How much of the energy bar a shot stopped by a shield gives back, and a kill
/// while boosting or within so long of a warp.
const ABSORBED: f32 = 0.04;
const ENERGY_PER_KILL: f32 = 0.2;
const HARVEST_WINDOW: f32 = 1.5;
/// How many needles a warp ends in.
const STORM_NEEDLES: usize = 14;
/// How far around a boosting ship enemy shots are wiped out by a slipstream.
const SLIPSTREAM_REACH: f32 = 54.0;
/// How much farther a bastion's shield reaches than a plain one.
pub const BASTION_REACH: f32 = 2.4;
/// How hard a rift hurts what lies on the way of a warp, and how wide it is.
const RIFT_HURT: f32 = 90.0;
const RIFT_WIDTH: f32 = 30.0;
/// How long a phantom can warp again for free after warping.
const ECHO_WINDOW: f32 = 1.0;
/// How long a singularity left by a charged shot lasts, and how far ahead of
/// the ship it is left.
pub const GRAVITON_LIFE: f32 = 2.2;
pub const GRAVITON_AHEAD: f32 = 240.0;
/// How long a kill keeps a ship faster, and by how much.
const RUSH_TIME: f32 = 2.0;
const RUSH_SPEED: f32 = 1.3;
/// How far lightning from a hit reaches, and how hard it hurts.
const VOLTAIC_REACH: f32 = 450.0;
const VOLTAIC_DAMAGE: f32 = 70.0;
/// How low a hull turns an hourglass, for how long it stops enemies, and the
/// wave it sends out to show it.
const HOURGLASS_HULL: f32 = 0.35;
const HOURGLASS_TIME: f32 = 2.5;
const HOURGLASS_WAVE: f32 = 620.0;
const HOURGLASS_COLOR: Rgb = (255, 220, 130);
/// How close enemy shots have to come for a lodestone to turn them away, and how
/// fast it does, in radians a second; and the same for a shield drawing them in.
const LODESTONE_REACH: f32 = 190.0;
const LODESTONE_TURN: f32 = 0.45;
const ROD_REACH: f32 = 380.0;
const ROD_TURN: f32 = 3.2;
/// How many kills light a soul lantern, how many enemies its lightning reaches,
/// and how hard it hits each.
const SOULS: u32 = 20;
const SOUL_BOLTS: usize = 8;
const SOUL_DAMAGE: f32 = 90.0;
/// How far from a ship its rock circles, how fast, in radians a second, how big
/// it is, and how hard it hits and shoves in a second of touching it.
const SATELLITE_ORBIT: f32 = 96.0;
const SATELLITE_SPIN: f32 = 2.6;
const SATELLITE_SIZE: f32 = 26.0;
const SATELLITE_DAMAGE: f32 = 260.0;
const SATELLITE_PUSH: f32 = 2600.0;
/// For how long a copy flies beside a ship, and how far to its side.
const WING_TIME: f32 = 2.0;

/// How far off and how long after it was fired a ship boosting can still catch its
/// comet, how fast it flies to it, how much of the comet's speed it keeps as it
/// gets off, and for how long nothing touches it then.
const RIDE_REACH: f32 = 320.0;
const RIDE_WINDOW: f32 = 0.5;
const RIDE_CATCH: f32 = 2000.0;
const RIDE_KEPT: f32 = 0.6;
const RIDE_GRACE: f32 = 0.25;
/// How much harm a shield has to stop for its grudge to be as big as it gets.
const GRUDGE_FULL: f32 = 120.0;
/// How long enemies take a phantom to still be where it warped from, and how much
/// sooner a boss sees through it.
const UNSEEN_TIME: f32 = 1.5;
pub const UNSEEN_BOSS: f32 = 0.75;
/// How far ahead at least a copy of a chrono takes it to be aiming.
const COPY_SIGHT: f32 = 160.0;
const WING_SIDE: f32 = 58.0;
/// How close to where a warp starts enemies are dragged along, and how fast for
/// each step of the way.
const UNDERTOW_REACH: f32 = 170.0;
const UNDERTOW_PULL: f32 = 7.0;
/// How long after a hit a chrono can still take back what it cost, and how long
/// it has to wait after doing so to do it again.
const WOUND_TIME: f32 = 2.0;
pub(crate) const REWIND_REST: f32 = 12.0;
/// How far apart allies can be for a tether to bind them, how close to it
/// something has to come to be hurt, and how hard.
pub const TETHER_RANGE: f32 = 520.0;
const TETHER_WIDTH: f32 = 28.0;
const TETHER_DAMAGE: f32 = 80.0;

/// How much of each ship's hull an altar takes, and the most it ever takes in
/// all.
const ALTAR_TOLL: f32 = 0.2;
const ALTAR_LIMIT: f32 = 0.6;
/// How many points make up for a relic when there is none left to give.
pub const SPARE_RELIC: u32 = 2;

/// How far apart twins show up, how long one that goes down alone takes to come
/// back, and with how much of its health.
const TWIN_APART: f32 = 260.0;
pub const TWIN_REVIVAL: f32 = 8.0;
const TWIN_RETURN: f32 = 0.5;

/// Where a boss's slam lands, how wide, and how hard it hits a ship.
pub const SLAM_RADIUS: f32 = 150.0;
/// How wide and how hard a leviathan coming up out of the void hits, and the
/// lash of its tail at the end of a coil.
const SURFACE_BLAST: f32 = 180.0;
const SURFACE_DAMAGE: f32 = 24.0;
const LASH_BLAST: f32 = 220.0;
const LASH_DAMAGE: f32 = 20.0;
const SLAM_DAMAGE: f32 = 24.0;
/// How many rifts a boss tears open in a chain towards a ship, at least how far
/// apart, how far past the ship the chain runs, how far aside each strays, how
/// wide each is, how hard it hits, and how long after the one before.
const RIFTS: usize = 6;
const RIFT_STEP: f32 = 130.0;
const RIFT_PAST: f32 = 220.0;
const RIFT_SWAY: f32 = 45.0;
const RIFT_RADIUS: f32 = 95.0;
const RIFT_DAMAGE: f32 = 18.0;
const RIFT_STAGGER: f32 = 0.16;
const RIFT_COLOR: Rgb = (170, 90, 255);
/// How far a boss's pull reaches, how fast it drags ships in, and how wide and
/// how hard the blow after it is.
const PULL_REACH: f32 = 900.0;
const PULL_SPEED: f32 = 300.0;
const PULL_BLAST: f32 = 170.0;
const PULL_DAMAGE: f32 = 22.0;
/// How much further than its blow the shockwave of a boss's pull reaches, in the
/// boss's own color, and how long it takes to fade.
const PULL_BURST: (f32, f32) = (2.4, 0.8);
/// How hard a cataclysm hits a ship caught outside the safe spots.
const CATACLYSM_DAMAGE: f32 = 55.0;
/// How close to a jet of plasma a ship gets burnt, and how badly each time.
const JET_WIDTH: f32 = 30.0;
const JET_HIT: f32 = 6.0;

/// How fast the wall of fire from a cataclysm sweeps out.
pub const SWEEP_SPEED: f32 = 900.0;
/// The color of the orbs a boss lets go to chase the ships, and of its smog.
/// How many shots past the first a wraith a boss lets go of can take.
const SEEKER_TOUGHNESS: u32 = 2;
const SMOG_COLOR: Rgb = (120, 170, 80);
/// How many canisters a boss lobs at least, and how far ahead of a ship one
/// lands, in seconds of its flight.
const SHELLS: usize = 3;
const SHELL_LEAD: f32 = 1.0;

/// How far `pos` is from the segment between `from` and `to`.
/// How much health a boss with `moves` has, as a share of its own, out in the
/// `wild` or not, in `wave`.
fn boss_health(wild: bool, wave: u32, moves: usize) -> f32 {
    match (wild, LATE_BOSS, WILD_BOSS) {
        (false, (from, share), _) if wave >= from => share,
        (true, _, (from, share)) if wave >= from && moves >= 2 => share,
        _ => 1.0,
    }
}

/// A boss's move that began or landed this step: the boss, where it was, where
/// it aimed, and the move.
type Move = (u32, Vec2, Vec2, Option<Attack>, Option<Attack>);

/// How far ahead of the ship what a test calls in shows up.
#[cfg(test)]
const SUMMON_DISTANCE: f32 = 360.0;

/// How long a boss takes to die once dealt its last blow, in seconds, and how
/// often it blows up on the way.
const AGONY: f32 = 3.0;
const AGONY_BEAT: f32 = 0.11;

/// The color of the dust a boss raises.
pub const DUST: Rgb = (150, 147, 155);

/// How many sparks the shield over a safe spot throws off a wall of fire.
const SHIELD_SPARKS: usize = 16;
const SHIELD_GREEN: Rgb = (90, 255, 150);

/// How far the shockwave of a boss going up reaches, and how many blasts go off
/// around it.
const DEATH_WAVE: f32 = 900.0;
const DEATH_BLASTS: usize = 7;
/// How much further than its blow the shockwave of a boss slamming down
/// reaches, and how long it takes to fade.
const SLAM_WAVE: (f32, f32) = (2.6, 0.7);
/// How much further than its reach a blast's shockwave goes, and how long it
/// takes to fade.
const BLAST_WAVE: (f32, f32) = (1.15, 0.75);

/// Which wave of a sector gives cards, besides the one with its boss.
const CARD_WAVE: u32 = 3;

/// The share of the hull a repair card gives back.
const CARD_REPAIR: f32 = 0.5;

/// How many pylons go up around a boss, and the final one.
const PYLONS: usize = 2;
const FINAL_PYLONS: usize = 3;

/// How far from a hive its eggs land.
const EGG_REACH: (f32, f32) = (90.0, 420.0);

/// How much of a hive an egg heals as it hatches, and what comes out of it.
const EGG_HEAL: f32 = 0.01;
const EGG_BROOD: usize = 2;

/// How quickly the ship gets up to speed and stops, as a rule and on ice.
const GRIP: f32 = 15.0;
const ICE_GRIP: f32 = 3.2;

/// How far away a black hole is from the middle of the map, how far it reaches, how
/// fast it pulls in what is about to fall, and what it does in there: to the ship,
/// and to the share of an enemy's health each second.
const HOLE_AWAY: (f32, f32) = (560.0, 1100.0);
const HOLE_REACH: f32 = 640.0;
const HOLE_PULL: f32 = 215.0;
pub const HOLE_CORE: f32 = 45.0;
const HOLE_DAMAGE: f32 = 14.0;
const HOLE_GRIND: f32 = 0.4;

/// How close an enemy has to get for a black hole not to let go of it, and how fast
/// it is drawn in until then, as a share of its own speed.
const HOLE_GRASP: f32 = 190.0;
const HOLE_LEEWAY: f32 = 0.75;

/// How many mines there are, how big they are, how often another shows up, and what
/// they do to the ship and, before growing along with it, to enemies.
const MINES: usize = 16;
const MINE_SIZE: f32 = 33.0;
const MINE_INTERVAL: f32 = 4.0;
const MINE_DAMAGE: (f32, f32) = (15.0, 45.0);

/// How often lightning strikes, how long after its warning, how much around it is
/// hit, and what it does to the ship and to enemies.
const STORM_INTERVAL: f32 = 1.0;
const STORM_WARNING: f32 = 0.95;
const STORM_RADIUS: f32 = 80.0;
const STORM_DAMAGE: (f32, f32) = (14.0, 30.0);

/// How many more enemies, as a share, a swarm has, and how tough each is.
const SWARM_SHARE: f32 = 0.75;
const SWARM_HEALTH: f32 = 0.5;

/// How much each mutation does every time over: how much faster enemies get, how
/// much health they get back each second, and how hard they explode.
const FRENZY: f32 = 0.12;
const REGROWTH: f32 = 0.01;
const VOLATILE_DAMAGE: f32 = 7.0;
const VOLATILE_RADIUS: f32 = 75.0;

/// How close an ally has to stay to a wreck to bring it back, for how long, and
/// with what share of its hull and how long untouchable it comes back.
pub const REVIVE_RADIUS: f32 = 110.0;
const REVIVE_TIME: f32 = 3.0;
const REVIVE_HEALTH: f32 = 0.3;
const REVIVE_GRACE: f32 = 2.0;

/// How much more health and how many more enemies each ship beyond the first
/// brings to a wave.
const CREW_HEALTH: f32 = 0.6;
const CREW_ENEMIES: f32 = 0.5;

/// From which wave, and by how much, the bosses of the campaign's last sectors
/// have more health, and those made up out in the wild with several moves less.
const LATE_BOSS: (u32, f32) = (15, 1.2);

/// The chance that a boss beaten pays a relic.
const BOSS_RELIC: f32 = 0.5;
const WILD_BOSS: (u32, f32) = (30, 0.8);
const VOLATILE_FUSE: f32 = 0.7;

/// The most of a mutation there is to feel.
const MUTATION_LIMIT: u32 = 3;

/// The color of the points a kill is worth, rising over it, and how far above
/// it they start, clear of the damage done to it.
const SCORE_COLOR: Rgb = (120, 190, 255);
const SCORE_LIFT: f32 = 28.0;

/// What the player wants to do this step. `aim` is an arena position. `swap` is
/// only set on the step it is asked for.
#[derive(Default)]
pub struct PlayerInput {
    pub direction: Vec2,
    pub aim:       Option<Vec2>,
    pub shoot:     bool,
    pub charge:    bool,
    pub ability:   bool,
    pub swap:      bool,
}

/// Something that happened and should be heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Cue {
    Shoot(WeaponType),
    ChargedShot,
    ChargeReady,
    Swap,
    EnemyShoot,
    Snipe,
    Boost,
    Guard,
    Warp,
    Hit,
    Kill,
    Hurt,
    Blocked,
    Explosion,
    BossDeath,
    BossBreak,
    Crash,
    Portal,
    Pickup,
    Heal,
    Warning,
    DiscHop,
    DiscCatch,
    Mirror,
    DomeUp,
    ParrySmall,
    ParryBig,
    DomeDown,
    RivetStick,
    Magnet,
    Hook,
    Suck,
    Gulp,
    FieldOn,
    FieldOff,
    Tick,
    DebtDue,
}

/// - `base`: the ship's own weapon.
/// - `special`, `ammo`: the weapon carried besides it, and what is left in it; `special_drawn` is whether it is the one in hand.
/// - `quirk`: what is odd about that weapon, if anything.
/// - `energy`: how much of the ship's ability is left, from 0 to 1, and
///   `energy_delay` how long until it starts coming back.
/// - `boosting`: whether the ability is in use, for the ships that hold it.
/// - `ambush`: how long a phantom hits harder for, having warped.
/// - `charge`: how charged the shot is, from 0 to 1. Once full it keeps until
///   fired; `spare_charge` is whether it then keeps once more, and `charge_kept`
///   how much of it did not come from holding the trigger.
/// - `charge_rest`: how long until another shot can be charged.
/// - `charge_spent`: whether holding the trigger is of no more use, the press
///   having already fired or filled the charge.
/// - `volley`: how many shots were fired so far.
/// - `aegis`: whether the next hit is blocked.
/// - `failsafe`: whether the next fatal hit is survived.
/// - `loadout`: its upgrades, and what it has to spend on more.
/// - `hurt`: fades from 1 to 0 after it is hit, for the screen to react to.
/// - `revive`: how long an ally has stayed by it since it was wrecked.
/// - `jolt`: how hard its pilot's screen is to shake, from what just happened to
///   it alone, until the game shakes it.
/// - `thrust`: the way its pilot is steering, if any, for its engine to show.
/// - `absent`: its pilot left the run, which goes on without the ship.
/// - `rush`: how much longer kills keep it faster, and `echo` how much longer it
///   can warp again for free.
/// - `mirror`: how much longer a sentinel holds its mirror up, and
///   `mirror_size` how big it is.
/// - `leech`: the boss a lamprey is latched onto, if any.
/// - `riding`: whether it is on the back of a comet of its own.
/// - `grudge`: how much stronger what its shield stopped makes its next shockwave,
///   from 0 to 1.
/// - `unseen`: where enemies still take it to be, having warped from there, and for
///   how much longer.
/// - `stats`: what it has done so far in the run.
pub struct Player {
    pub pos:            Vec2,
    pub vel:            Vec2,
    pub health:         f32,
    pub facing:         f32,
    pub base:           WeaponType,
    pub special:        Option<WeaponType>,
    pub special_drawn:  bool,
    pub quirk:          Option<Quirk>,
    pub ammo:           f32,
    pub energy:         f32,
    pub energy_delay:   f32,
    pub boosting:       bool,
    pub ability_held:   bool,
    pub invulnerable:   f32,
    pub ambush:         f32,
    pub charge:         f32,
    pub spare_charge:   bool,
    pub charge_kept:    f32,
    pub charge_rest:    f32,
    pub charge_held:    bool,
    pub charge_spent:   bool,
    pub shoot_cooldown: f32,
    pub volley:         u32,
    pub drone_cooldown: f32,
    pub aegis:          bool,
    pub aegis_timer:    f32,
    pub failsafe:       bool,
    pub loadout:        Loadout,
    pub hurt:           f32,
    pub revive:         f32,
    pub jolt:           f32,
    pub thrust:         Vec2,
    pub absent:         bool,
    pub rush:           f32,
    pub echo:           f32,
    pub warped:         f32,
    pub hourglass:      bool,
    pub wounds:         Vec<(f32, f32)>,
    pub rewind_rest:    f32,
    pub bite:           f32,
    pub gorged:         f32,
    pub maw:            f32,
    pub gulp:           f32,
    pub mirror:         f32,
    pub mirror_size:    f32,
    pub leech:          Option<Leech>,
    pub riding:         bool,
    pub grudge:         f32,
    pub unseen:         (Vec2, f32),
    pub deja:           Option<(f32, f32)>,
    pub scorched:       f32,
    pub sight:          f32,
    pub souls:          u32,
    pub stats:          Stats,
    pub passed:         (Vec<Card>, Vec<Relic>),
}

/// What a ship did over a run: the damage each weapon dealt, and `other` what
/// its ability, burns and poisons did; how many it killed; the ships it
/// `rescued`, by their place in [`World::players`]; and the damage it took.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Stats {
    pub damage:  [f32; WeaponType::ALL.len()],
    pub other:   f32,
    pub kills:   u32,
    pub rescued: Vec<u8>,
    pub taken:   f32,
}

impl Stats {
    /// All the damage dealt, however it was.
    pub fn dealt(&self) -> f32 {
        self.damage.iter().sum::<f32>() + self.other
    }
}

impl Player {
    fn new(ship: Ship) -> Self {
        Self {
            pos:            center(),
            vel:            Vec2::ZERO,
            health:         ship.stats().health,
            facing:         0.0,
            base:           ship.weapon(),
            special:        None,
            special_drawn:  false,
            quirk:          None,
            ammo:           0.0,
            energy:         1.0,
            energy_delay:   0.0,
            boosting:       false,
            ability_held:   false,
            invulnerable:   0.0,
            ambush:         0.0,
            charge:         0.0,
            spare_charge:   false,
            charge_kept:    0.0,
            charge_rest:    0.0,
            charge_held:    false,
            charge_spent:   false,
            shoot_cooldown: 0.0,
            volley:         0,
            drone_cooldown: 0.0,
            aegis:          false,
            aegis_timer:    0.0,
            failsafe:       true,
            loadout:        Loadout::new(ship),
            hurt:           0.0,
            revive:         0.0,
            jolt:           0.0,
            thrust:         Vec2::ZERO,
            absent:         false,
            rush:           0.0,
            echo:           0.0,
            warped:         0.0,
            hourglass:      true,
            wounds:         Vec::new(),
            rewind_rest:    0.0,
            bite:           0.0,
            gorged:         0.0,
            maw:            0.0,
            gulp:           0.0,
            mirror:         0.0,
            mirror_size:    0.0,
            leech:          None,
            riding:         false,
            grudge:         0.0,
            unseen:         (Vec2::ZERO, 0.0),
            deja:           None,
            scorched:       0.0,
            sight:          0.0,
            souls:          0,
            stats:          Stats::default(),
            passed:         (Vec::new(), Vec::new()),
        }
    }

    /// Whether it is still flying, rather than a wreck waiting to be revived or
    /// gone with its pilot.
    pub fn alive(&self) -> bool {
        self.health > 0.0 && !self.absent
    }

    /// Whether the trigger is being held to charge a shot.
    pub fn charging(&self) -> bool {
        self.charge_held && !self.charge_spent && self.charge_rest <= 0.0
    }

    /// The weapon in hand.
    pub fn weapon(&self) -> WeaponType {
        self.special
            .filter(|_: &WeaponType| self.special_drawn)
            .unwrap_or(self.base)
    }

    /// What is odd about the weapon in hand.
    pub fn quirk(&self) -> Option<Quirk> {
        self.quirk.filter(|_: &Quirk| self.special_drawn)
    }

    /// The share of something that is left with the weapon in hand.
    pub fn share(&self, flaw: Flaw) -> f32 {
        self.quirk().map_or(1.0, |quirk: Quirk| quirk.share(flaw))
    }

    /// Draws a full `weapon`, in place of any other but the ship's own.
    pub fn equip(&mut self, weapon: WeaponType) {
        self.special_drawn = weapon != self.base;
        if self.special_drawn {
            self.special = Some(weapon);
            self.quirk = None;
            self.ammo = weapon.stats().ammo;
        }
    }

    /// Uses up ammo of the weapon in hand, dropping it once empty.
    pub fn spend_ammo(&mut self, amount: f32) {
        if self.weapon() == self.base {
            return;
        }

        self.ammo -= amount;
        if self.ammo <= 0.001 {
            self.special = None;
            self.quirk = None;
            self.special_drawn = false;
        }
    }

    /// Gets ammo back, as long as there is `room` for it.
    pub fn reload(&mut self, amount: f32, room: f32) {
        if self.special.is_some() {
            self.ammo = (self.ammo + amount).min(room);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PickupKind {
    Weapon(WeaponType),
    Heal,
}

impl PickupKind {
    pub fn color(self) -> Rgb {
        match self {
            PickupKind::Weapon(weapon) => weapon.color(),
            PickupKind::Heal => HEAL_COLOR,
        }
    }
}

/// `quirk` is what is odd about the weapon it is, if anything.
pub struct Pickup {
    pub pos:   Vec2,
    pub kind:  PickupKind,
    pub life:  f32,
    pub quirk: Option<Quirk>,
}

impl Pickup {
    pub fn color(&self) -> Rgb {
        self.quirk.map_or(self.kind.color(), |quirk: Quirk| quirk.perk.color())
    }
}

/// A portal an enemy is about to come out of.
pub struct Portal {
    pub pos:   Vec2,
    pub timer: f32,
    pub kind:  EnemyKind,
}

/// An asteroid about to strike.
pub struct Asteroid {
    pub pos:   Vec2,
    pub timer: f32,
}

impl Asteroid {
    /// Which way it came from.
    pub const TRAIL: Vec2 = Vec2::new(0.447, -0.894);

    /// Where it is on its way down.
    pub fn in_flight(&self) -> Vec2 {
        self.pos + Self::TRAIL * (620.0 * self.timer / ASTEROID_WARNING)
    }
}

/// What a phantom leaves where it warped from, about to explode, and which
/// ship that was.
pub struct Decoy {
    pub pos:    Vec2,
    pub facing: f32,
    pub timer:  f32,
    pub owner:  usize,
}

/// What has to be kept standing through an escort.
pub struct Beacon {
    pub pos:    Vec2,
    pub health: f32,
    pub max:    f32,
}

/// Where a twin went down while the other still stands, and how long until it is
/// back unless the other goes down too.
pub struct Revival {
    pub pos:   Vec2,
    pub timer: f32,
}

/// An explosion, the ship it is credited to if it is any's and the weapon that
/// set it off if one did, what it is made of, and whether it is a boss's own
/// heavy blow, which wears a dome down more.
pub struct Blast {
    pub pos:           Vec2,
    pub radius:        f32,
    pub enemy_damage:  f32,
    pub player_damage: f32,
    pub color:         Rgb,
    pub owner:         Option<usize>,
    pub burn:          Burn,
    pub weapon:        Option<WeaponType>,
    pub heavy:         bool,
}

/// Somewhere about to be hit, by the `strike` it is. `lead` is how long the
/// warning lasts in all.
pub struct Hazard {
    pub pos:    Vec2,
    pub timer:  f32,
    pub lead:   f32,
    pub radius: f32,
    pub damage: (f32, f32),
    pub strike: Strike,
}

/// What is about to hit somewhere: lightning, what is left of an enemy going
/// up, or a rift a boss tore open erupting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Strike {
    Bolt,
    Exhaust,
    Rift,
}

/// What a run flown together is: the campaign, or AETERNUM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RunMode {
    Campaign,
    Aeternum,
}

impl RunMode {
    pub fn name(self) -> &'static str {
        match self {
            RunMode::Campaign => "CAMPAIGN",
            RunMode::Aeternum => "AETERNUM",
        }
    }

    /// The one after it, to choose between them in turn.
    pub fn next(self) -> Self {
        match self {
            RunMode::Campaign => RunMode::Aeternum,
            RunMode::Aeternum => RunMode::Campaign,
        }
    }
}

/// What a sector's rules, and now and then a boss, put on the map: the `mines`, how
/// long until another shows up and until lightning strikes again, and where the
/// black `hole` is, if there is one.
#[derive(Default)]
pub struct Perils {
    pub mines:       Vec<Vec2>,
    pub hole:        Option<Vec2>,
    pub mine_timer:  f32,
    pub storm_timer: f32,
}

/// What there is to do in a wave besides fighting, if its event asks for it: the
/// `beacon` to keep standing, and how long until a bounty gets away.
#[derive(Default)]
pub struct Objective {
    pub beacon:     Option<Beacon>,
    pub hunt_timer: f32,
}

/// What is still to come in a wave: the enemies of the `queue`, the next one last,
/// and how long until that one, another asteroid and another weapon.
pub struct Arrivals {
    pub queue:          Vec<EnemyKind>,
    pub spawn_timer:    f32,
    pub asteroid_timer: f32,
    pub weapon_timer:   f32,
}

/// What is settled between two waves. `crossing` is set once a way on is chosen,
/// until the next wave: whether it leaves known space. A `risky` way brings a boss
/// into the next wave, [`World::risk_wave`], which pays a relic, as `relic_due` says
/// one is. A boss pays one only now and then; `boss_relic` says whether it did, until
/// the next wave, so that the way on does not offer another at an altar.
#[derive(Default)]
pub struct Crossroads {
    pub crossing:   Option<bool>,
    pub risky:      bool,
    pub relic_due:  bool,
    pub boss_relic: bool,
}

/// The kills in a row, how long until they no longer count unless there is another,
/// and the most there were in the run.
#[derive(Default)]
pub struct Streak {
    pub(crate) kills: u32,
    pub(crate) timer: f32,
    pub best:         u32,
}

/// One run: the whole simulation, with no knowledge of windows, input devices
/// or audio. The game feeds it a [`PlayerInput`] and reads back state and cues.
///
/// `voyage` is set beyond known space, as may be `guard`, another boss's way of
/// guarding itself for the boss of the wave. `risk_wave` is whether a risky way brought
/// a boss into it. `husks` are bosses dealt their last blow, blowing up on their way
/// out. `hurled` are the enemies a shield sent flying into the others: which, for how
/// long yet, and by whose ship. `wings` are the copies that fly beside a ship for a
/// while and fire along with it, `devices` what abilities set up, and `echoes` the shots
/// about to fire again, and when. `late` is what blew up where time runs slow and has
/// yet to open up, and when it will.
pub struct World {
    pub arena:               Arena,
    pub players:             Vec<Player>,
    pub enemies:             Vec<Enemy>,
    pub bullets:             Vec<Bullet>,
    pub pickups:             Vec<Pickup>,
    pub portals:             Vec<Portal>,
    pub asteroids:           Vec<Asteroid>,
    pub blasts:              Vec<Blast>,
    pub decoys:              Vec<Decoy>,
    pub wings:               Vec<Decoy>,
    pub devices:             Vec<Device>,
    pub(crate) echoes:       Vec<(f32, Bullet)>,
    pub late:                Vec<(f32, Late)>,
    pub(crate) caught:       Vec<usize>,
    pub lashes:              Vec<Lash>,
    pub rivets:              Vec<Rivet>,
    pub(crate) wire_clock:   f32,
    pub(crate) mirror_clock: f32,
    pub hazards:             Vec<Hazard>,
    pub perils:              Perils,
    pub guard:               Option<Guard>,
    pub voyage:              Option<Voyage>,
    pub husks:               Vec<Enemy>,
    pub fallout:             Fallout,
    pub revivals:            Vec<Revival>,
    pub objective:           Objective,
    pub embers:              Vec<(Vec2, f32, usize)>,
    pub hurled:              Vec<(u32, f32, usize)>,
    pub combos:              Vec<crate::ships::combo::Combo>,
    pub crossroads:          Crossroads,
    pub risk_wave:           bool,
    pub fx:                  Effects,
    pub cues:                Vec<Cue>,
    pub rng:                 Rng,
    pub event:               WaveEvent,
    pub wave:                u32,
    pub score:               u32,
    pub time:                f32,
    pub wave_time:           f32,
    pub demo:                bool,
    pub(crate) flow:         FlowField,
    pub arrivals:            Arrivals,
    pub streak:              Streak,
    pub(crate) freeze:       f32,
    pub(crate) clear_timer:  f32,
    pub(crate) arena_seed:   u64,
    pub trail_timer:         f32,
    pub next_id:             u32,
}

impl World {
    /// Sets up a run in `ship` at wave `wave`, determined entirely by `seed` and
    /// the inputs.
    pub fn new(seed: u64, ship: Ship, wave: u32) -> Self {
        Self::crew(seed, &[ship], wave)
    }

    /// Sets up a run for one ship of each of `ships` together, at wave `wave`.
    pub fn crew(seed: u64, ships: &[Ship], wave: u32) -> Self {
        let mut world: Self = Self::blank(seed, ships);
        world.start_wave(wave);
        world
    }

    /// Sets up a run of that `mode` for one ship of each of `ships` together.
    pub fn of(mode: RunMode, seed: u64, ships: &[Ship]) -> Self {
        match mode {
            RunMode::Campaign => Self::crew(seed, ships, 1),
            RunMode::Aeternum => Self::beyond_crew(seed, ships),
        }
    }

    /// Sets up a run beyond known space.
    pub fn beyond(seed: u64, ship: Ship) -> Self {
        Self::beyond_crew(seed, &[ship])
    }

    /// Sets up a run beyond known space for one ship of each of `ships` together.
    pub fn beyond_crew(seed: u64, ships: &[Ship]) -> Self {
        let mut world: Self = Self::blank(seed, ships);
        let sector: Sector = Sector::first(&mut world.rng);
        world.embark(sector);
        world.start_wave(1);
        world
    }

    fn blank(seed: u64, ships: &[Ship]) -> Self {
        let arena: Arena = Arena::open();
        let flow: FlowField = FlowField::new(&arena, center());

        Self {
            arena,
            players: ships.iter().map(|ship: &Ship| Player::new(*ship)).collect(),
            enemies: Vec::new(),
            bullets: Vec::new(),
            pickups: Vec::new(),
            portals: Vec::new(),
            asteroids: Vec::new(),
            blasts: Vec::new(),
            decoys: Vec::new(),
            wings: Vec::new(),
            devices: Vec::new(),
            echoes: Vec::new(),
            late: Vec::new(),
            caught: Vec::new(),
            lashes: Vec::new(),
            rivets: Vec::new(),
            wire_clock: 0.0,
            mirror_clock: 0.0,
            hazards: Vec::new(),
            perils: Perils::default(),
            guard: None,
            voyage: None,
            husks: Vec::new(),
            fallout: Fallout::default(),
            revivals: Vec::new(),
            objective: Objective::default(),
            crossroads: Crossroads::default(),
            risk_wave: false,
            embers: Vec::new(),
            hurled: Vec::new(),
            combos: Vec::new(),
            fx: Effects::new(),
            cues: Vec::new(),
            rng: Rng::new(seed),
            event: WaveEvent::None,
            wave: 0,
            score: 0,
            time: 0.0,
            wave_time: 0.0,
            demo: false,
            flow,
            arrivals: Arrivals {
                queue:          Vec::new(),
                spawn_timer:    0.0,
                asteroid_timer: 0.0,
                weapon_timer:   FIRST_WEAPON_PICKUP,
            },
            streak: Streak::default(),
            freeze: 0.0,
            clear_timer: 0.0,
            arena_seed: 0,
            trail_timer: 0.0,
            next_id: 0,
        }
    }

    /// Sets up somewhere beyond known space for `ship` to try things in, with
    /// nothing to fight until it is called in.
    #[cfg(test)]
    pub fn sandbox(seed: u64, ship: Ship) -> Self {
        let mut world: Self = Self::blank(seed, &[ship]);
        world.voyage = Some(Voyage::new(Sector {
            seed,
            number: 1,
            rules: Vec::new(),
            mutation: None,
            shape: Shape::Open,
            prize: Tier::Void,
            stop: None,
            stopover: false,
        }));
        world.start_wave(1);
        world.event = WaveEvent::None;
        world.arrivals.queue.clear();
        world.guard = None;
        world
    }

    /// Whether every ship is a wreck, which ends the run.
    pub fn all_down(&self) -> bool {
        !self.players.iter().any(Player::alive)
    }

    /// Where every ship still flying is.
    pub fn ships(&self) -> Vec<Vec2> {
        self.players
            .iter()
            .filter(|p: &&Player| p.alive())
            .map(|p: &Player| p.pos)
            .collect()
    }

    /// The ship still flying nearest to `pos`, if any is.
    pub fn nearest_ship(&self, pos: Vec2) -> Option<usize> {
        (0..self.players.len())
            .filter(|&i: &usize| self.players[i].alive())
            .min_by(|&a: &usize, &b: &usize| {
                (self.players[a].pos - pos)
                    .length_sq()
                    .total_cmp(&(self.players[b].pos - pos).length_sq())
            })
    }

    /// Any one of the ships still flying, if any is.
    fn random_ship(&mut self) -> Option<usize> {
        let flying: Vec<usize> = (0..self.players.len())
            .filter(|&i: &usize| self.players[i].alive())
            .collect();
        (!flying.is_empty()).then(|| flying[self.rng.index(flying.len())])
    }

    /// How many ships there are beyond the first.
    fn extra_ships(&self) -> f32 {
        self.players.len().saturating_sub(1) as f32
    }

    /// Whether there is an enemy at `pos`, give or take.
    pub fn enemy_at(&self, pos: Vec2) -> bool {
        self.enemies
            .iter()
            .any(|e: &Enemy| squares_overlap(e.pos, e.kind.stats().size, pos, PLAYER_SIZE))
    }

    /// The score multiplier the current combo has earned.
    pub fn multiplier(&self) -> u32 {
        (1 + self.streak.kills / COMBO_KILLS_PER_STEP).min(COMBO_MAX)
    }

    /// How much of the time to keep the combo going is left, from 0 to 1.
    pub fn combo_left(&self) -> f32 {
        (self.streak.timer / COMBO_WINDOW).clamp(0.0, 1.0)
    }

    /// Inputs that play the game passably by themselves: circle around, closing
    /// in on and shooting the nearest enemy, or first a boss and whatever protects
    /// it, from where there is a gap in its armor, charging and boosting now and then.
    pub fn autopilot(&self, pilot: usize) -> PlayerInput {
        let urgency = |e: &Enemy| -> u32 {
            match e.kind {
                kind if kind.is_rooted() => 0,
                kind if kind.is_boss() => 1,
                _ => 2,
            }
        };
        let target: Option<Vec2> = self
            .enemies
            .iter()
            .map(|e: &Enemy| (urgency(e), e.pos - self.players[pilot].pos))
            .min_by(|a: &(u32, Vec2), b: &(u32, Vec2)| a.0.cmp(&b.0).then(a.1.length_sq().total_cmp(&b.1.length_sq())))
            .map(|(_, gap): (u32, Vec2)| gap);
        let flank: Option<Vec2> = self
            .enemies
            .iter()
            .find(|e: &&Enemy| e.armored())
            .map(|e: &Enemy| e.pos + from_angle(e.turn) * 220.0 - self.players[pilot].pos);
        let ship: Vec2 = self.players[pilot].pos;
        let chase: Vec2 = flank
            .or(target.filter(|gap: &Vec2| gap.length() > 220.0))
            .map_or(Vec2::ZERO, |gap: Vec2| {
                if self.arena.clear_path(ship, ship + gap, PLAYER_SIZE) {
                    gap.normalise()
                } else {
                    FlowField::new(&self.arena, ship + gap).direction(ship) * 1.5
                }
            });

        PlayerInput {
            direction: from_angle(self.time * 1.5) + chase * 0.9,
            aim:       target.map(|gap: Vec2| self.players[pilot].pos + gap),
            shoot:     target.is_some(),
            charge:    (self.time * 0.3).fract() < 0.25 && (self.players[pilot].charge < 1.0 || target.is_some()),
            ability:   (self.time * 0.4).fract() < 0.2,
            swap:      self.players[pilot].special.is_some() && !self.players[pilot].special_drawn,
        }
    }

    /// Lets the visual effects play out without advancing the run.
    pub fn settle(&mut self, dt: f32) {
        self.fx.ships = self
            .players
            .iter()
            .filter(|p: &&Player| p.alive())
            .map(|p: &Player| p.pos)
            .collect();
        self.fx.update(dt, &self.paces());
        for player in &mut self.players {
            player.hurt = (player.hurt - dt * 2.5).max(0.0);
        }
    }

    /// Advances the run by `dt` seconds, for a single ship.
    pub fn step(&mut self, dt: f32, input: &PlayerInput) {
        self.step_crew(dt, std::slice::from_ref(input));
    }

    /// Advances the run by `dt` seconds, each ship doing what its own of `inputs`
    /// says, or nothing if it has none.
    pub fn step_crew(&mut self, dt: f32, inputs: &[PlayerInput]) {
        self.settle(dt);
        for (pilot, input) in inputs.iter().enumerate().take(self.players.len()) {
            if input.swap && self.players[pilot].alive() {
                self.swap_weapon(pilot);
            }
        }

        if self.freeze > 0.0 {
            self.freeze -= dt;
            return;
        }

        self.time += dt;
        self.wave_time += dt;
        self.trail_timer -= dt;
        self.streak.timer -= dt;
        if self.streak.timer <= 0.0 {
            self.streak.kills = 0;
        }

        let trail_due: bool = self.trail_timer <= 0.0;
        if trail_due {
            self.trail_timer = TRAIL_INTERVAL;
        }

        self.step_spawns(dt, trail_due);
        self.step_asteroids(dt, trail_due);
        self.step_decoys(dt);
        self.step_wings(dt);
        self.step_echoes(dt);
        self.step_devices(dt);
        self.step_late(dt);
        self.step_bends(dt);
        self.step_rules(dt);
        self.step_hazards(dt);
        self.step_pickups(dt);
        let idle: PlayerInput = PlayerInput::default();
        for pilot in 0..self.players.len() {
            if self.players[pilot].alive() {
                self.step_player(pilot, dt, inputs.get(pilot).unwrap_or(&idle), trail_due);
            } else if !self.players[pilot].absent {
                self.step_wreck(pilot, dt);
            }
        }
        self.step_maws(dt);
        let ships: Vec<Vec2> = self.ships();
        if !ships.is_empty() && !self.flow.leads_to(&ships) {
            self.flow = FlowField::toward(&self.arena, &ships);
        }
        self.step_enemies(dt, trail_due);
        self.step_moves(dt);
        self.step_event(dt);
        self.step_embers(dt);
        self.step_hurled(dt);
        self.step_satellites(dt);
        self.step_tethers(dt);
        self.separate_enemies();
        self.step_combat(dt, trail_due);
        self.step_riders(dt);
        self.step_rivets(dt);
        for pilot in std::mem::take(&mut self.caught) {
            if inputs.get(pilot).is_some_and(|i: &PlayerInput| i.shoot) && self.players[pilot].alive() {
                self.shoot(pilot);
            }
        }
        self.resolve_deaths();
        self.step_husks(dt);

        let done: bool = self.arrivals.queue.is_empty()
            && self.portals.is_empty()
            && self.enemies.is_empty()
            && self.husks.is_empty()
            && self.revivals.is_empty();
        if done && !self.wave_clearing() {
            self.bullets.retain(|b: &Bullet| b.friendly);
            self.asteroids.clear();
            self.hazards.clear();
            self.reward_escort();
        }
        self.clear_timer = if done { self.clear_timer + dt } else { 0.0 };
    }

    pub(crate) fn cue(&mut self, cue: Cue) {
        if !self.cues.contains(&cue) {
            self.cues.push(cue);
        }
    }

    pub(crate) fn burst(&mut self, pos: Vec2, color: Rgb, count: usize, speed: f32, life: f32, size: f32) {
        self.fx.spawn_burst(ParticleProps {
            pos,
            color,
            count,
            speed,
            seed: self.rng.unit() * 100.0,
            life,
            size,
        });
    }

    pub(crate) fn heal(&mut self, pilot: usize, amount: f32) {
        if self.players[pilot].alive() {
            self.players[pilot].health =
                (self.players[pilot].health + amount).min(self.players[pilot].loadout.max_health());
        }
    }

    /// Damages the player, harder each wave but never too much at once, unless
    /// invulnerable, shielded or done with the wave. Reports whether it landed.
    pub(crate) fn hurt_player(&mut self, pilot: usize, damage: f32) -> bool {
        let safe: bool = self.players[pilot].invulnerable > 0.0 || self.demo || self.wave_clearing();
        if damage <= 0.0 || safe || !self.players[pilot].alive() {
            return false;
        }

        self.players[pilot].invulnerable = HURT_INVULNERABILITY;
        if self.players[pilot].aegis {
            self.players[pilot].aegis = false;
            self.players[pilot].aegis_timer = self.players[pilot].loadout.aegis_time().unwrap_or_default();
            self.fx
                .spawn_ring(self.players[pilot].pos, 70.0, self.ship_color(pilot));
            self.burst(self.players[pilot].pos, (255, 255, 255), 20, 240.0, 0.4, 6.0);
            self.cue(Cue::Blocked);
            return false;
        }

        let taken: f32 = (damage * ferocity(self.wave)).min(self.players[pilot].loadout.max_health() * WORST_HIT);
        self.players[pilot].health -= taken;
        self.players[pilot].stats.taken += taken;
        self.players[pilot].wounds.push((taken, WOUND_TIME));
        if self.players[pilot].loadout.holds(Relic::Voltaic) {
            self.zap(pilot);
        }
        self.turn_hourglass(pilot);
        if !self.players[pilot].alive()
            && self.players[pilot].failsafe
            && self.players[pilot].loadout.has(Upgrade::Failsafe)
        {
            self.players[pilot].failsafe = false;
            self.players[pilot].health = self.players[pilot].loadout.max_health() * 0.3;
            self.players[pilot].invulnerable = 1.5;
            self.fx.spawn_ring(self.players[pilot].pos, 300.0, (255, 230, 140));
            self.fx
                .spawn_popup(self.players[pilot].pos - Vec2::Y * 50.0, "FAILSAFE!".into(), (255, 230, 140));
        }
        self.players[pilot].hurt = 1.0;
        self.freeze = self.freeze.max(0.08);
        self.jolt(pilot, 12.0);
        self.burst(self.players[pilot].pos, self.ship_color(pilot), 16, 280.0, 0.5, 6.0);
        self.cue(Cue::Hurt);

        if !self.players[pilot].alive() {
            self.players[pilot].revive = 0.0;
            self.players[pilot].boosting = false;
            self.jolt(pilot, 25.0);
            self.fx
                .spawn_ring(self.players[pilot].pos, 220.0, self.ship_color(pilot));
            self.burst(self.players[pilot].pos, self.ship_color(pilot), 80, 500.0, 1.2, 10.0);
            self.burst(self.players[pilot].pos, EXHAUST_COLOR, 50, 350.0, 1.4, 10.0);
            self.cue(Cue::Explosion);
        }

        true
    }
}

/// Of two things touching a ship, each with how hard it hurts and how fast time
/// runs for it, the one that hurts more.
fn worst(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    if b.0 > a.0 { b } else { a }
}

/// Whether one of `enemy`'s beams is on `pos`.
fn swept(enemy: &Enemy, pos: Vec2, (paces, domes): (&Paces, &[(Vec2, f32)])) -> bool {
    let reach: f32 = (BEAM_WIDTH + PLAYER_SIZE) / 2.0;
    enemy
        .beam_paths(paces, domes, 0.0)
        .iter()
        .any(|path: &Vec<Vec2>| near_path(pos, path, reach))
}

/// Whether `pos` is closer than `reach` to any piece of `path`.
fn near_path(pos: Vec2, path: &[Vec2], reach: f32) -> bool {
    path.windows(2)
        .any(|piece: &[Vec2]| distance_to_segment(pos, piece[0], piece[1]) < reach)
}

#[cfg(test)]
pub mod tests;
