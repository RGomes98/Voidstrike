//! An enemy or boss: what it is in the middle of, what it suffers and how it is hurt.
//! `guard` has what keeps bosses from being hurt, `beams` the light and plasma they turn
//! on the ships, and `step` what each does.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use redixel::prelude::Vec2;

use crate::{
    common::{BEAM_LENGTH, ENEMY_FIRE_RANGE, FINAL_WAVE, Rng, STUN_REST, STUN_TIME, from_angle},
    foes::{
        boss::{ATTACK_REST, Attack, Cast, FIRST_ATTACK},
        kind::{EnemyKind, EnemyStats, Guard},
        wave::{pace, toughness},
    },
    ships::device::stop_at_domes,
    world::{
        arena::{Arena, FlowField, Slide},
        pace::{Paces, catch_up},
    },
};

mod beams;
mod guard;
mod step;

/// How long an enemy has to be left alone before it heals, if it does, in seconds.
const REGROWTH_REST: f32 = 2.5;

/// How much tougher and more valuable an elite is.
const ELITE_HEALTH: f32 = 2.2;
pub const ELITE_SCORE: u32 = 3;

/// How long a boss is untouchable for between two phases.
pub const SHIFT_TIME: f32 = 2.0;

/// How long an egg takes to hatch, how much of a hive's damage each one soaks
/// up, and the least that gets through.
const HATCH_TIME: f32 = 8.0;
const EGG_COVER: f32 = 0.18;
const EGG_LIMIT: f32 = 0.25;

/// How many eggs a hive lays at once, how long until the next, and how many it
/// looks after at a time.
const CLUTCH: u32 = 2;
const CLUTCH_REST: f32 = 10.0;
pub const MAX_EGGS: u32 = 4;

/// How long a boss thrown back off a dome flies for, and how high it goes.
const BOUNCE_TIME: f32 = 0.55;
pub const BOUNCE_HEIGHT: f32 = 60.0;
/// How long a reaper winds up before ramming, before ramming again, and how fast
/// it rams; how long it still turns towards its target once on its way; and how
/// often it only pretends to, once it is at its fiercest.
const REAPER_WINDUP: f32 = 0.45;
const REAPER_AGAIN: f32 = 0.3;
const REAPER_SPEED: f32 = 1050.0;
const REAPER_TURN: f32 = 0.15;
const REAPER_FEINT: f32 = 0.25;
const REAPER_EXPOSURE: (f32, f32) = (0.45, 2.0);

/// How many pieces trail behind a leviathan's head, how far apart, and how big
/// each is.
const SEGMENTS: usize = 13;

/// How far a leviathan's breath sweeps to each side, and how fast.
const BREATH_SWEEP: f32 = 0.9;
const BREATH_RATE: f32 = 1.6;
pub const SEGMENT_GAP: f32 = 38.0;
pub const SEGMENT_SIZE: f32 = 54.0;

/// Which way a leviathan breathing `cast` points its head and its breath, as it
/// sweeps from side to side.
fn breath_angle(cast: &Cast, late: f32) -> f32 {
    cast.facing + BREATH_SWEEP * ((cast.elapsed() - late) * BREATH_RATE).sin()
}

/// How far to each side of where it faces a mirror covers, in radians, and how
/// fast it turns to face the ships.
pub const MIRROR_SPAN: f32 = 1.2;
const MIRROR_TURN: f32 = 0.3;

/// How far to each side the gap in a warden's armor opens, how fast it goes
/// around, both in radians, and how long until its beams come on.
pub const ARMOR_GAP: f32 = 1.1;
const ARMOR_SPIN: f32 = 0.36;
pub const BEAM_WARNING: f32 = 1.5;

/// What an enemy is in the middle of, and for how much longer.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    Roam,
    Windup(f32),
    Rush(f32),
}

/// What an enemy did this step beyond moving: the velocities of the bullets it
/// fired, what it called in, whether it healed the others, how many eggs it
/// laid, and whether it crashed or fired the player's own charged shot.
/// `volleys` are shots fired from elsewhere than itself, where from and how fast,
/// and `seekers` orbs let go that chase the ships. `begun` is a move it started
/// warning of, and `struck` one that landed. `mines` and `pillars` are where it
/// lays mines and raises pillars, and `clones` how many copies of itself it
/// calls up.
#[derive(Default)]
pub struct Intent {
    pub shots:   Vec<Vec2>,
    pub summons: Vec<EnemyKind>,
    pub heals:   bool,
    pub eggs:    u32,
    pub crashed: bool,
    pub landed:  bool,
    pub mimics:  bool,
    pub volleys: Vec<(Vec2, Vec2)>,
    pub seekers: Vec<Vec2>,
    pub begun:   Option<Attack>,
    pub struck:  Option<Attack>,
    pub mines:   Vec<Vec2>,
    pub pillars: Vec<Vec2>,
    pub clones:  u32,
}

/// How long an enemy still shows that it lagged behind after time catches up.
const LAG_TIME: f32 = 0.45;

/// What a weapon can leave an enemy suffering from, or time running slow for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ailment {
    Burn,
    Chill,
    Stun,
    Venom,
    Lag,
}

impl Ailment {
    pub const ALL: [Ailment; 5] = [
        Ailment::Burn,
        Ailment::Chill,
        Ailment::Stun,
        Ailment::Venom,
        Ailment::Lag,
    ];
}

/// - `venom`, `venom_time`: the damage venom does each second, and for how long.
/// - `lag`: for how long it still shows that time runs slow for it.
/// - `devoured`: swallowed whole, falling without bursting or splitting.
/// - `bends`: how long the light of each of its beams, then of its jets, is held
///   back at each piece of the way, by fields it goes through or went through.
/// - `phase`: how far into the fight a boss is, from 1, and `shifting` how much
///   longer it is untouchable for, having just moved on to another. `broke` is
///   set as it does.
/// - `guard`: what keeps a boss from being hurt just so, if one thing does.
/// - `wards`: how many pylons or eggs protect it.
/// - `dizzy`: how much longer a reaper reels for.
/// - `bounce`: how much longer a boss thrown back off a dome is in the air, and
///   `hop` from and to where it flies.
/// - `baited`: whether the ram it is on is at a ship before a rock, and `wary` how
///   much longer it falls for that no more.
/// - `turn`: where the gap in a warden's armor is, in radians, and `beam_rest`
///   how long until its beams come on.
/// - `deflect_rest`: how long until its armor sends another shot back.
/// - `quarry`: runs from the ships with a bounty on it.
/// - `illusion`: a boss's copy, bursting at a touch and harming nobody.
/// - `barrier`: a pillar a boss raised, which nothing hurts.
/// - `trail`: where the pieces of a leviathan's body are, from its neck to the
///   tip of its tail.
/// - `attacks`: the moves a boss takes turns making, one more for each phase, and
///   `cast` the one it is making; `mark` is where it aimed that.
/// - `slayer`: which ship last hurt it, of those in [`World::players`](crate::world::World::players).
#[derive(Clone)]
pub struct Enemy {
    pub id:                u32,
    pub kind:              EnemyKind,
    pub pos:               Vec2,
    pub vel:               Vec2,
    pub health:            f32,
    pub max_health:        f32,
    pub flash:             f32,
    pub burn:              f32,
    pub chill:             f32,
    pub stun:              f32,
    pub venom:             f32,
    pub venom_time:        f32,
    pub lag:               f32,
    pub bends:             Vec<Vec<f32>>,
    pub devoured:          bool,
    pub fuse:              Option<f32>,
    pub elite:             bool,
    pub mode:              Mode,
    pub aim:               Vec2,
    pub phase:             u32,
    pub shifting:          f32,
    pub broke:             bool,
    pub guard:             Option<Guard>,
    pub wards:             u32,
    pub dizzy:             f32,
    pub bounce:            f32,
    pub hop:               (Vec2, Vec2),
    pub baited:            bool,
    pub wary:              f32,
    pub turn:              f32,
    pub beam_rest:         f32,
    pub deflect_rest:      f32,
    pub pace:              f32,
    pub strafe:            f32,
    pub fire_timer:        f32,
    pub special_timer:     f32,
    pub summon_timer:      f32,
    pub clutch_timer:      f32,
    pub stun_rest:         f32,
    pub calm:              f32,
    pub volley:            u32,
    pub summoned:          bool,
    pub slayer:            usize,
    pub attacks:           Vec<Attack>,
    pub trail:             Vec<Vec2>,
    pub burrow:            Vec2,
    pub quarry:            bool,
    pub illusion:          bool,
    pub barrier:           bool,
    pub cast:              Option<Cast>,
    pub mark:              Vec2,
    pub attack_timer:      f32,
    pub(crate) calm_clock: f32,
    pub(crate) casts:      u32,
    pub rushes:            u32,
}

impl Enemy {
    /// Spawns an enemy with its health scaled for `wave`. What guards a boss stops
    /// growing with the end of the campaign, for a boss beyond it to be laying eggs
    /// no faster than they can be broken.
    pub fn new(id: u32, kind: EnemyKind, pos: Vec2, wave: u32, rng: &mut Rng) -> Self {
        let stats: EnemyStats = kind.stats();
        let grown: u32 = if kind.is_rooted() { wave.min(FINAL_WAVE) } else { wave };
        let health: f32 = stats.health * toughness(grown);

        Self {
            id,
            kind,
            pos,
            vel: Vec2::ZERO,
            health,
            max_health: health,
            flash: 0.0,
            burn: 0.0,
            chill: 0.0,
            stun: 0.0,
            venom: 0.0,
            venom_time: 0.0,
            lag: 0.0,
            bends: Vec::new(),
            devoured: false,
            fuse: (kind == EnemyKind::Egg).then_some(HATCH_TIME),
            elite: false,
            slayer: 0,
            mode: Mode::Roam,
            aim: Vec2::X,
            phase: 1,
            shifting: 0.0,
            broke: false,
            guard: kind.guard(),
            wards: 0,
            dizzy: 0.0,
            bounce: 0.0,
            hop: (pos, pos),
            baited: false,
            wary: 0.0,
            turn: rng.unit() * TAU,
            beam_rest: 2.0 * BEAM_WARNING,
            deflect_rest: 0.0,
            pace: if kind.is_boss() { 1.0 } else { pace(wave) },
            strafe: if rng.unit() < 0.5 { 1.0 } else { -1.0 },
            fire_timer: stats.fire_interval * (0.5 + rng.unit() * 0.5),
            special_timer: 1.0 + rng.unit(),
            summon_timer: 1.5 + rng.unit(),
            clutch_timer: 2.0,
            stun_rest: 0.0,
            calm: 0.0,
            volley: 0,
            summoned: false,
            attacks: Vec::new(),
            quarry: false,
            illusion: false,
            barrier: false,
            burrow: pos,
            trail: if kind == EnemyKind::Leviathan {
                (1..=SEGMENTS)
                    .map(|i: usize| pos + Vec2::Y * (SEGMENT_GAP * i as f32))
                    .collect()
            } else {
                Vec::new()
            },
            cast: None,
            mark: pos,
            attack_timer: FIRST_ATTACK,
            calm_clock: 0.0,
            casts: 0,
            rushes: 0,
        }
    }

    /// Makes it an elite.
    pub fn promote(&mut self) {
        self.elite = true;
        self.max_health *= ELITE_HEALTH;
        self.health = self.max_health;
    }

    /// Makes it that much quicker, or a boss only a little.
    pub fn hasten(&mut self, by: f32) {
        self.pace *= 1.0 + if self.kind.is_boss() { by * 0.25 } else { by };
    }

    /// Makes it weaker.
    pub fn sicken(&mut self, share: f32) {
        self.max_health *= share;
        self.health = self.max_health;
    }

    /// Stops it for a moment, unless it is a boss or was just stopped.
    pub fn freeze(&mut self) {
        if !self.kind.is_boss() && self.stun_rest <= 0.0 {
            self.stun = STUN_TIME;
            self.stun_rest = STUN_REST;
        }
    }

    /// The most and the least health it can have in its current phase.
    fn phase_span(&self) -> (f32, f32) {
        let phases: u32 = self.kind.phases();
        let share = |left: u32| -> f32 { self.max_health * left as f32 / phases as f32 };
        (share(phases + 1 - self.phase), share(phases - self.phase))
    }

    /// Takes `damage` from something at `from`, or however much of it gets
    /// through, and reports whether any did. A boss never loses more than is
    /// left of its current phase.
    /// What is left of it once dealt its last blow, shaking and flickering for
    /// `agony` seconds before it blows up: it stays put, and nothing ails it.
    pub fn husk(&self, agony: f32) -> Self {
        Self {
            vel: Vec2::ZERO,
            shifting: agony,
            mode: Mode::Windup(agony),
            burn: 0.0,
            chill: 0.0,
            stun: 0.0,
            venom: 0.0,
            ..self.clone()
        }
    }

    pub fn hurt(&mut self, damage: f32, from: Vec2) -> bool {
        let damage: f32 = damage * self.exposure(from);
        if damage <= 0.0 {
            return false;
        }

        self.calm = 0.0;
        self.health -= damage;
        let (_, floor): (f32, f32) = self.phase_span();
        if self.phase < self.kind.phases() && self.health <= floor {
            self.health = floor;
            self.phase += 1;
            self.shifting = SHIFT_TIME;
            self.broke = true;
            self.dizzy = 0.0;
            self.mode = Mode::Roam;
            self.beam_rest = SHIFT_TIME + BEAM_WARNING;
            self.cast = None;
            self.attack_timer = self.attack_timer.max(SHIFT_TIME + 1.5);
        }
        true
    }

    /// Heals by that share of its health every second, once left alone for a while.
    pub fn regrow(&mut self, share: f32, dt: f32) {
        self.calm += dt;
        if self.calm > REGROWTH_REST && self.health > 0.0 && !self.kind.is_boss() && !self.kind.is_rooted() {
            self.mend(self.max_health * share * dt);
        }
    }

    /// Gets `amount` of health back, short of undoing a phase.
    pub fn mend(&mut self, amount: f32) {
        let (ceiling, _): (f32, f32) = self.phase_span();
        self.health = (self.health + amount).min(ceiling).max(self.health);
    }

    /// What it is called: a boss with another's way of guarding itself goes by
    /// both.
    pub fn name(&self) -> String {
        let kind: String = format!("{:?}", self.kind).to_uppercase();
        match self.guard {
            Some(guard) if self.guard != self.kind.guard() => format!("{} {kind}", guard.epithet()),
            _ => kind,
        }
    }

    /// Has each piece of a leviathan's body keep up with the one before it.
    fn follow(&mut self) {
        let mut ahead: Vec2 = self.pos;
        for piece in &mut self.trail {
            let gap: Vec2 = *piece - ahead;
            if gap.length() > SEGMENT_GAP {
                *piece = ahead + gap.normalise() * SEGMENT_GAP;
            }
            ahead = *piece;
        }
    }

    /// Whether it is out of reach of shots and ships: up in the air leaping, or
    /// down in the void diving.
    pub fn airborne(&self) -> bool {
        self.bounce > 0.0 || self.cast.is_some_and(|c: Cast| c.airborne() || c.submerged())
    }

    /// Throws it back up off a dome, to come down at `to` and reel for `daze`
    /// once it does.
    pub fn throw_back(&mut self, to: Vec2, daze: f32) {
        self.hop = (self.pos, to);
        self.bounce = BOUNCE_TIME;
        self.cast = None;
        self.mode = Mode::Roam;
        self.dizzy = self.dizzy.max(daze);
    }

    /// How high it flies, thrown back off a dome.
    pub fn bounce_height(&self) -> f32 {
        let flown: f32 = 1.0 - self.bounce / BOUNCE_TIME;
        if self.bounce > 0.0 {
            BOUNCE_HEIGHT * 4.0 * flown * (1.0 - flown)
        } else {
            0.0
        }
    }

    /// What it is suffering from, and for how many more seconds.
    pub fn ailments(&self) -> impl Iterator<Item = (Ailment, f32)> {
        [self.burn, self.chill, self.stun, self.venom_time, self.lag]
            .into_iter()
            .zip(Ailment::ALL)
            .filter(|(left, _): &(f32, Ailment)| *left > 0.0)
            .map(|(left, ailment): (f32, Ailment)| (ailment, left))
    }

    /// Whether a burster's fuse has burned out, or an egg has hatched.
    pub fn detonated(&self) -> bool {
        self.fuse.is_some_and(|fuse: f32| fuse <= 0.0)
    }

    /// Moves by `delta`: sliding along walls, or over them for a boss.
    pub fn shift(&mut self, arena: &Arena, delta: Vec2) {
        let size: f32 = self.kind.stats().size;

        if self.kind.is_boss() {
            self.pos = arena.confine(self.pos + delta, size / 2.0);
            return;
        }

        let slide: Slide = arena.slide(self.pos, size, delta);
        self.pos = slide.pos;
    }

    /// Keeps what it suffers from going at the usual speed of time even where that
    /// is slower for it, and marks it as lagging behind there.
    pub fn linger(&mut self, dt: f32, paces: &Paces) {
        self.lag = (self.lag - dt).max(0.0);
        let pace: f32 = paces.around(self);
        if pace < 1.0 {
            self.lag = LAG_TIME;
            let behind: f32 = dt * (1.0 - pace);
            self.flash = (self.flash - behind).max(0.0);
            self.burn = (self.burn - behind).max(0.0);
            self.venom_time = (self.venom_time - behind).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_enemy_shows_what_it_suffers_from_until_it_wears_off() {
        let mut enemy: Enemy = Enemy::new(0, EnemyKind::Spitter, Vec2::ZERO, 1, &mut Rng::new(1));
        assert_eq!(enemy.ailments().count(), 0);

        enemy.chill = 2.0;
        enemy.venom_time = 1.0;
        let shown: Vec<(Ailment, f32)> = enemy.ailments().collect();
        assert_eq!(shown, vec![(Ailment::Chill, 2.0), (Ailment::Venom, 1.0)]);
    }

    pub(super) fn boss(kind: EnemyKind) -> Enemy {
        Enemy::new(0, kind, Vec2::new(500.0, 500.0), 25, &mut Rng::new(1))
    }

    fn expose(enemy: &mut Enemy) -> Vec2 {
        enemy.shifting = 0.0;
        enemy.wards = 0;
        enemy.dizzy = 1.0;
        enemy.pos + from_angle(enemy.turn) * 200.0
    }

    #[test]
    fn no_hit_ever_skips_a_phase() {
        for kind in EnemyKind::ALL.into_iter().filter(|k: &EnemyKind| k.is_boss()) {
            let mut boss: Enemy = boss(kind);
            for phase in 1..=kind.phases() {
                assert_eq!(boss.phase, phase, "{kind:?}");
                assert!(boss.health > 0.0);
                let from: Vec2 = expose(&mut boss);
                assert!(boss.hurt(1e9, from));
                if phase < kind.phases() {
                    assert!(boss.broke && !boss.hurt(1e9, from), "{kind:?} can be hurt between phases");
                }
            }
            assert!(boss.health <= 0.0);
        }
    }

    #[test]
    fn what_guards_a_boss_stops_growing_with_the_campaign() {
        let health =
            |kind: EnemyKind, wave: u32| -> f32 { Enemy::new(0, kind, Vec2::ZERO, wave, &mut Rng::new(1)).max_health };
        for kind in [EnemyKind::Egg, EnemyKind::Pylon] {
            assert!(health(kind, FINAL_WAVE) > health(kind, 10));
            assert_eq!(health(kind, FINAL_WAVE + 15), health(kind, FINAL_WAVE));
        }
        assert!(health(EnemyKind::Spitter, FINAL_WAVE + 15) > health(EnemyKind::Spitter, FINAL_WAVE));
    }

    #[test]
    fn a_hive_heals_but_never_back_into_an_earlier_phase() {
        let mut hive: Enemy = boss(EnemyKind::Hive);
        let from: Vec2 = expose(&mut hive);
        hive.hurt(1e9, from);
        assert_eq!(hive.phase, 2);
        hive.mend(1e9);
        assert_eq!(hive.health, hive.max_health / 2.0);
    }
}
