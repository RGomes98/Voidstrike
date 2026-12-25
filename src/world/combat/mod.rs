//! The fighting between ships and enemies, step by step, and how hard a ship hits:
//! `fire` has what ships let off, `flight` how it flies and `hits` what it does.

use std::f32::consts::{PI, TAU};

use redixel::prelude::Vec2;

use crate::{
    common::{ARENA_SIZE, CHARGE_FULL_BONUS, PLAYER_SIZE, Rgb, Rng, distance_to_segment, from_angle, squares_overlap},
    foes::{
        enemy::{Enemy, SEGMENT_SIZE},
        kind::EnemyKind,
    },
    gfx::effects::{Burn, CRIT_COLOR, CRIT_WORD, Effects},
    run::{deck::Ascent, relic::Relic, upgrade::Upgrade},
    ships::{
        combo::{Combo, Traits},
        quirk::{Flaw, Quirk},
        ship::Ship,
        weapon::{Bullet, CRYO_COLOR, Split, WeaponStats, WeaponType},
    },
    world::{Blast, Cue, Decoy, GRAVITON_AHEAD, GRAVITON_LIFE, Player, World, pace::Paces},
};

mod fire;
mod flight;
mod hits;

/// How far ahead of the ship's middle its guns are.
pub const MUZZLE: f32 = 27.0;

/// How far around a wraith that reaches a ship goes off, and its color.
const SEEKER_BLAST: f32 = 80.0;
pub const SEEKER_COLOR: Rgb = (200, 120, 255);

/// How hard, and from how far, a plasma bolt drags enemies along.
const GRAVITY_PULL: f32 = 900.0;
const GRAVITY_REACH: f32 = 170.0;

/// How far a shield disc looks for the next foe to go on to, and how hard it
/// turns onto it; how far apart split discs fly, how big and how hard each is;
/// how long a saw-edged one grinds a foe, how often it bites and how hard.
const DISC_REACH: f32 = 260.0;
const DISC_HOMING: f32 = 14.0;
const SPLIT_FAN: f32 = 0.16;
const SPLIT_SIZE: f32 = 0.75;
const SPLIT_SHARE: f32 = 0.6;
const SAW_TIME: f32 = 0.4;
const SAW_BITE: f32 = 0.1;
const SAW_SHARE: f32 = 0.35;

/// How fast a phase blade flies.
const BLADE_SPEED: f32 = 760.0;
/// How long phase blades dance round their ship before they fly off, how far out,
/// how fast they get there, how fast they turn, in radians a second, and how far
/// ahead at least they are thrown to cross.
const DANCE_TIME: f32 = 0.7;
pub const DANCE_REACH: f32 = 72.0;
const DANCE_OUT: f32 = 0.15;
const DANCE_SPIN: f32 = 11.0;
const DANCE_AHEAD: f32 = 280.0;

/// How far lightning reaches from the ship, and then from enemy to enemy.
const ARC_REACH: f32 = 340.0;
const ARC_JUMP: f32 = 200.0;
const ARC_JUMPS: usize = 3;

/// How far a singularity pulls from, and how hard.
const WELL_REACH: f32 = 300.0;
const WELL_PULL: f32 = 1800.0;

/// How quickly it stops moving.
const WELL_DRAG: f32 = 2.5;

/// How many sparks fall into it each second.
pub(crate) const WELL_SPARKS: f32 = 6000.0;

/// How far a bullet may move between two checks for a hit.
const HIT_STEP: f32 = 20.0;

/// `facing` turned towards `aim`, the short way round, by at most `most`.
pub(crate) fn spin(facing: f32, aim: f32, most: f32) -> f32 {
    let off: f32 = (aim - facing + PI).rem_euclid(TAU) - PI;
    facing + off.clamp(-most, most)
}

impl World {
    /// The enemy nearest to `pos` that is within `reach` and not in `skipped`.
    fn nearest_enemy(&self, pos: Vec2, reach: f32, skipped: &[u32]) -> Option<usize> {
        (0..self.enemies.len())
            .filter(|&i: &usize| !skipped.contains(&self.enemies[i].id))
            .map(|i: usize| (i, (self.enemies[i].pos - pos).length()))
            .filter(|&(_, distance): &(usize, f32)| distance < reach)
            .min_by(|a: &(usize, f32), b: &(usize, f32)| a.1.total_cmp(&b.1))
            .map(|(i, _): (usize, f32)| i)
    }

    /// What everything the player does is multiplied by right now. Bonuses add
    /// up rather than multiply each other.
    pub fn damage_multiplier(&self, pilot: usize) -> f32 {
        let desperate: bool = self.players[pilot].health < self.players[pilot].loadout.max_health() * 0.4;
        let mut factor: f32 = 1.0 + self.players[pilot].loadout.damage_bonus();
        if desperate && self.players[pilot].loadout.has(Upgrade::Meltdown) {
            factor += 0.6;
        }
        if self.players[pilot].charge.level >= 1.0 && self.players[pilot].loadout.has(Upgrade::Overdrive) {
            factor += 0.4;
        }
        if self.players[pilot].warp.ambush > 0.0 {
            factor += self.players[pilot].loadout.ambush_bonus();
        }
        if self.players[pilot].mouth.gorged > 0.0 {
            factor += 0.25;
        }
        factor * self.might(pilot)
    }

    /// What everything a ship does is multiplied by for how far it ascended.
    pub fn might(&self, pilot: usize) -> f32 {
        self.players[pilot].loadout.ascension(Ascent::Guns)
    }

    /// What everything the player does with `weapon` is multiplied by right now.
    fn weapon_multiplier(&self, pilot: usize, weapon: WeaponType) -> f32 {
        self.damage_multiplier(pilot) + self.players[pilot].loadout.weapon_bonus(weapon) * self.might(pilot)
    }

    /// Moves every bullet and resolves what it hits, in steps short enough for
    /// the fastest not to skip over anything.
    pub(crate) fn step_combat(&mut self, dt: f32, trail_due: bool) {
        let fastest: f32 = self.bullets.iter().map(|b: &Bullet| b.vel.length()).fold(0.0, f32::max);
        let steps: usize = ((fastest * dt / HIT_STEP).ceil() as usize).max(1);

        self.step_wells(dt);
        self.step_lashes(dt);
        self.step_leeches(dt);
        self.step_mirrors(dt);
        for step in 0..steps {
            self.step_bullets(dt / steps as f32, trail_due && step == 0);
            self.resolve_hits();
        }
    }
}
