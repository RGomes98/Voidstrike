//! What each wave is made of: how tough its enemies are, the event that sets it apart,
//! and who is in it.

use crate::{
    common::{
        BOSS_EVERY, DAMAGE_GROWTH, FINAL_WAVE, HEALTH_GROWTH, LATE_EXTRA, MAX_ALIVE, PACE_GROWTH, PACE_LIMIT, Rng,
        SWARM_EXTRA,
    },
    foes::kind::EnemyKind,
};

/// The wave elites start to mix in with the others, how much likelier each
/// wave makes them, and the likeliest they get.
const ELITE_WAVE: u32 = 6;
const ELITE_CHANCE: f32 = 0.0125;
const ELITE_LIMIT: f32 = 0.25;

/// How much tougher, or stronger, than in the first wave enemies are in `wave`.
fn grown(wave: u32, (early, late, beyond): (f32, f32, f32)) -> f32 {
    let early_waves: f32 = wave.clamp(1, BOSS_EVERY) as f32 - 1.0;
    let late_waves: f32 = wave.clamp(BOSS_EVERY, FINAL_WAVE) as f32 - BOSS_EVERY as f32;
    let extra_waves: i32 = wave.saturating_sub(FINAL_WAVE) as i32;
    (1.0 + early * early_waves + late * late_waves) * beyond.powi(extra_waves)
}

/// What enemy health is multiplied by in `wave`.
pub fn toughness(wave: u32) -> f32 {
    grown(wave, HEALTH_GROWTH)
}

/// What enemy damage is multiplied by in `wave`.
pub fn ferocity(wave: u32) -> f32 {
    grown(wave, DAMAGE_GROWTH)
}

/// How much quicker to move and shoot enemies are in `wave`.
pub(super) fn pace(wave: u32) -> f32 {
    (1.0 + PACE_GROWTH * wave.saturating_sub(BOSS_EVERY) as f32).min(PACE_LIMIT)
}

/// How likely an enemy of an ordinary `wave` is to be an elite.
pub fn elite_chance(wave: u32) -> f32 {
    ((wave + 1).saturating_sub(ELITE_WAVE) as f32 * ELITE_CHANCE).min(ELITE_LIMIT)
}

/// What sets a wave apart from the others.
///
/// - `Swarm`: a flood of small enemies.
/// - `Elite`: few enemies, but tough ones.
/// - `Asteroids`: rocks rain on everyone.
/// - `Ambush`: enemies show up all around the ships.
/// - `Hunt`: an elite runs off with a bounty, and gets away unless caught in time.
/// - `Escort`: a beacon has to be kept standing until the wave is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WaveEvent {
    None,
    Swarm,
    Elite,
    Asteroids,
    Boss,
    Ambush,
    Hunt,
    Escort,
}

impl WaveEvent {
    pub fn name(self) -> Option<&'static str> {
        match self {
            WaveEvent::None => None,
            WaveEvent::Swarm => Some("SWARM"),
            WaveEvent::Elite => Some("ELITE BROOD"),
            WaveEvent::Asteroids => Some("ASTEROID STORM"),
            WaveEvent::Boss => Some("WARNING! BOSS"),
            WaveEvent::Ambush => Some("AMBUSH"),
            WaveEvent::Hunt => Some("THE HUNT"),
            WaveEvent::Escort => Some("ESCORT"),
        }
    }

    /// How many enemies may be around at once in `wave`.
    pub fn max_alive(self, wave: u32) -> usize {
        let grown: usize = wave.clamp(BOSS_EVERY, FINAL_WAVE).abs_diff(BOSS_EVERY) as usize;
        let late: usize = LATE_EXTRA * grown / (FINAL_WAVE - BOSS_EVERY) as usize;
        let swarm: usize = if self == WaveEvent::Swarm { SWARM_EXTRA } else { 0 };
        MAX_ALIVE + late + swarm
    }

    fn roll(wave: u32, rng: &mut Rng) -> Self {
        if EnemyKind::boss_of(wave).is_some() {
            return WaveEvent::Boss;
        }
        if wave < 3 || rng.unit() < 0.45 {
            return WaveEvent::None;
        }

        const EVENTS: [WaveEvent; 6] = [
            WaveEvent::Swarm,
            WaveEvent::Elite,
            WaveEvent::Asteroids,
            WaveEvent::Ambush,
            WaveEvent::Hunt,
            WaveEvent::Escort,
        ];
        EVENTS[rng.index(EVENTS.len())]
    }

    fn budget(self, wave: u32) -> u32 {
        let usual: u32 = 4 + 2 * wave + wave.saturating_sub(BOSS_EVERY);
        match self {
            WaveEvent::None => usual,
            WaveEvent::Swarm => usual * 8 / 5,
            WaveEvent::Elite => usual / 2,
            WaveEvent::Boss => usual / 3,
            WaveEvent::Asteroids | WaveEvent::Hunt => usual * 4 / 5,
            WaveEvent::Ambush | WaveEvent::Escort => usual,
        }
    }
}

/// The common enemies, in the order they first appear, and the wave they do.
const UNLOCKS: [(u32, EnemyKind); 8] = [
    (1, EnemyKind::Skitter),
    (2, EnemyKind::Spitter),
    (3, EnemyKind::Burster),
    (4, EnemyKind::Gorer),
    (6, EnemyKind::Amoeba),
    (7, EnemyKind::Behemoth),
    (8, EnemyKind::Gazer),
    (9, EnemyKind::Mender),
];

/// Decides what `wave` is like and who is in it, in spawn order. Each wave
/// fields skitters and up to three other kinds, so no two feel the same, and
/// always whichever kind it introduces. Out in the `wild`, beyond the campaign,
/// its boss is any of them rather than the campaign's next.
pub fn plan_wave(wave: u32, wild: bool, rng: &mut Rng) -> (WaveEvent, Vec<EnemyKind>) {
    let event: WaveEvent = WaveEvent::roll(wave, rng);
    let mut roster: Vec<EnemyKind> = EnemyKind::boss_of(wave)
        .map(|boss: EnemyKind| if wild { EnemyKind::any_boss(rng) } else { boss })
        .into_iter()
        .collect();

    let mut pool: Vec<EnemyKind> = vec![EnemyKind::Skitter];
    if event == WaveEvent::Swarm {
        pool.push(EnemyKind::Burster);
    } else {
        let mut others: Vec<EnemyKind> = UNLOCKS[1..]
            .iter()
            .filter(|(first, _): &&(u32, EnemyKind)| *first <= wave)
            .map(|(_, kind): &(u32, EnemyKind)| *kind)
            .collect();
        while others.len() > 3 {
            let newest: usize = usize::from(UNLOCKS.iter().any(|(first, _): &(u32, EnemyKind)| *first == wave));
            others.remove(rng.index(others.len() - newest));
        }
        pool.extend(others);
    }

    let mut budget: u32 = event.budget(wave);
    while budget > 0 {
        let kind: EnemyKind = pool[rng.index(pool.len())];
        let cost: u32 = kind.stats().cost;
        if cost <= budget {
            budget -= cost;
            roster.push(kind);
        }
    }

    (event, roster)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_spend_their_whole_budget_and_bring_a_boss_every_fifth() {
        let mut rng: Rng = Rng::new(3);
        for wave in 1..=40 {
            let (event, roster): (WaveEvent, Vec<EnemyKind>) = plan_wave(wave, wave > FINAL_WAVE, &mut rng);
            let spent: u32 = roster.iter().map(|k: &EnemyKind| k.stats().cost).sum();
            let bosses: usize = roster.iter().filter(|k: &&EnemyKind| k.is_boss()).count();

            assert_eq!(bosses, usize::from(wave % BOSS_EVERY == 0), "wave {wave}");
            assert_eq!(spent, event.budget(wave), "wave {wave}");
        }
    }

    #[test]
    fn the_first_waves_stay_gentle_and_then_every_one_is_harder() {
        for wave in 1..=BOSS_EVERY {
            assert!((toughness(wave) - (1.0 + 0.1 * (wave - 1) as f32)).abs() < 0.001);
            assert!((ferocity(wave) - (1.0 + 0.05 * (wave - 1) as f32)).abs() < 0.001);
            assert_eq!(elite_chance(wave), 0.0);
            assert_eq!(WaveEvent::None.max_alive(wave), MAX_ALIVE);
        }
        for wave in 1..80 {
            assert!(toughness(wave + 1) > toughness(wave) && ferocity(wave + 1) > ferocity(wave));
            assert!(elite_chance(wave + 1) >= elite_chance(wave));
            assert!(WaveEvent::None.max_alive(wave + 1) >= WaveEvent::None.max_alive(wave));
        }
        assert!(toughness(FINAL_WAVE + 10) > toughness(FINAL_WAVE) * 2.5);
        assert_eq!(WaveEvent::None.max_alive(FINAL_WAVE), MAX_ALIVE + LATE_EXTRA);
    }

    #[test]
    fn the_first_wave_is_only_skitters() {
        let (event, roster): (WaveEvent, Vec<EnemyKind>) = plan_wave(1, false, &mut Rng::new(1));
        assert_eq!(event, WaveEvent::None);
        assert!(roster.iter().all(|k: &EnemyKind| *k == EnemyKind::Skitter));
    }

    #[test]
    fn every_kind_and_event_turns_up_in_a_long_run() {
        let mut rng: Rng = Rng::new(5);
        let mut kinds: Vec<EnemyKind> = vec![EnemyKind::Spore, EnemyKind::Pylon, EnemyKind::Egg];
        let mut events: Vec<WaveEvent> = Vec::new();
        for wave in 1..=200 {
            let (event, roster): (WaveEvent, Vec<EnemyKind>) = plan_wave(wave, wave > FINAL_WAVE, &mut rng);
            events.push(event);
            kinds.extend(roster);
        }

        assert!(EnemyKind::ALL.iter().all(|k: &EnemyKind| kinds.contains(k)));
        for event in [
            WaveEvent::Swarm,
            WaveEvent::Elite,
            WaveEvent::Asteroids,
            WaveEvent::Boss,
            WaveEvent::Ambush,
            WaveEvent::Hunt,
            WaveEvent::Escort,
        ] {
            assert!(events.contains(&event), "{event:?}");
        }
    }
}
