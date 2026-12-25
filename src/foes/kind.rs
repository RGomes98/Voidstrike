//! The kinds of enemies and bosses there are, what each is like, and the ways bosses
//! guard themselves.

use crate::common::{BOSS_EVERY, Rgb, Rng};

/// - `Skitter`: runs straight at the player.
/// - `Spitter`: keeps its distance, strafes, and shoots.
/// - `Burster`: runs in and blows up, hurting other enemies too.
/// - `Behemoth`: slow and tough, firing in fans.
/// - `Amoeba`: breaks into three `Spore`s.
/// - `Gorer`: winds up, then rams.
/// - `Gazer`: takes aim from afar, then fires a single fast shot.
/// - `Mender`: stays back and heals the others, bosses aside.
/// - `Pylon`: stays put, making a boss untouchable.
/// - `Egg`: stays put, shielding a hive, and heals it as it hatches.
/// - `Overlord`, `Hive`, `Reaper`, `Warden`, `Nemesis`: bosses, which hover over
///   walls.
/// - `Twin`: a boss that comes as a pair, each bringing the other back unless both
///   go down close together.
/// - `Leviathan`: a boss with a long armored body trailing behind it, hurt only in
///   its head and the tip of its tail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EnemyKind {
    Skitter,
    Spitter,
    Burster,
    Behemoth,
    Amoeba,
    Spore,
    Gorer,
    Gazer,
    Mender,
    Pylon,
    Egg,
    Overlord,
    Hive,
    Reaper,
    Warden,
    Nemesis,
    Twin,
    Leviathan,
}

/// What keeps a boss from being hurt just so.
///
/// - `Generators`: untouchable while its pylons stand.
/// - `Eggs`: shielded by the eggs it lays, which heal it as they hatch.
/// - `Ram`: hurt half as much while it flies, until it is baited into a rock and
///   reels.
/// - `Armor`: wears armor with a single gap, and sweeps the map with beams.
/// - `Mirror`: turns a mirror towards the ships that sends back whatever hits it.
/// - `Phase`: fades out of reach now and then, flickering first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Guard {
    Generators,
    Eggs,
    Ram,
    Armor,
    Mirror,
    Phase,
}

impl Guard {
    pub const ALL: [Guard; 6] = [
        Guard::Generators,
        Guard::Eggs,
        Guard::Ram,
        Guard::Armor,
        Guard::Mirror,
        Guard::Phase,
    ];

    /// Whether a boss of that `kind` can guard itself this way, other than its own,
    /// and still be fair: ramming takes rocks, the nemesis hits too hard to also
    /// hide behind armor, eggs or a mirror all fight long, and a reaper's moment of
    /// reeling is no time to fade away.
    pub fn suits(self, kind: EnemyKind, rocky: bool) -> bool {
        let unfair: bool = match self {
            Guard::Ram => !rocky,
            Guard::Armor | Guard::Eggs | Guard::Mirror => kind == EnemyKind::Nemesis,
            Guard::Phase => kind == EnemyKind::Reaper,
            Guard::Generators => false,
        };
        kind.is_boss() && Some(self) != kind.guard() && !unfair
    }

    /// What a boss guarded this way is called, before what it is.
    pub(super) fn epithet(self) -> &'static str {
        match self {
            Guard::Generators => "WARDED",
            Guard::Eggs => "BROODING",
            Guard::Ram => "RAMPAGING",
            Guard::Armor => "IRONCLAD",
            Guard::Mirror => "MIRRORED",
            Guard::Phase => "PHASING",
        }
    }
}

/// What an enemy is worth and how it fights, before wave scaling.
///
/// `fire_interval` of zero means it never shoots; `cost` is what it takes out
/// of a wave's budget.
pub struct EnemyStats {
    pub health:        f32,
    pub speed:         f32,
    pub size:          f32,
    pub contact:       f32,
    pub shot_damage:   f32,
    pub fire_interval: f32,
    pub score:         u32,
    pub cost:          u32,
    pub color:         Rgb,
}

const SKITTER: EnemyStats = EnemyStats {
    health:        40.0,
    speed:         290.0,
    size:          24.0,
    contact:       10.0,
    shot_damage:   0.0,
    fire_interval: 0.0,
    score:         10,
    cost:          1,
    color:         (255, 110, 110),
};

impl EnemyKind {
    pub const ALL: [EnemyKind; 18] = [
        EnemyKind::Skitter,
        EnemyKind::Spitter,
        EnemyKind::Burster,
        EnemyKind::Behemoth,
        EnemyKind::Amoeba,
        EnemyKind::Spore,
        EnemyKind::Gorer,
        EnemyKind::Gazer,
        EnemyKind::Mender,
        EnemyKind::Pylon,
        EnemyKind::Egg,
        EnemyKind::Overlord,
        EnemyKind::Hive,
        EnemyKind::Reaper,
        EnemyKind::Warden,
        EnemyKind::Nemesis,
        EnemyKind::Twin,
        EnemyKind::Leviathan,
    ];

    /// The balance table.
    pub fn stats(self) -> EnemyStats {
        match self {
            EnemyKind::Skitter => SKITTER,
            EnemyKind::Spitter => EnemyStats {
                health: 50.0,
                speed: 180.0,
                contact: 8.0,
                shot_damage: 10.0,
                fire_interval: 1.4,
                score: 20,
                cost: 2,
                color: (206, 112, 255),
                ..SKITTER
            },
            EnemyKind::Burster => EnemyStats {
                health: 30.0,
                contact: 0.0,
                score: 20,
                cost: 2,
                color: (255, 80, 200),
                ..SKITTER
            },
            EnemyKind::Behemoth => EnemyStats {
                health:        200.0,
                speed:         95.0,
                size:          36.0,
                contact:       20.0,
                shot_damage:   12.0,
                fire_interval: 2.2,
                score:         50,
                cost:          4,
                color:         (110, 205, 125),
            },
            EnemyKind::Amoeba => EnemyStats {
                health: 90.0,
                speed: 150.0,
                size: 30.0,
                contact: 12.0,
                score: 30,
                cost: 3,
                color: (90, 220, 200),
                ..SKITTER
            },
            EnemyKind::Spore => EnemyStats {
                health: 14.0,
                speed: 310.0,
                size: 18.0,
                contact: 6.0,
                score: 5,
                cost: 0,
                color: (120, 240, 220),
                ..SKITTER
            },
            EnemyKind::Gorer => EnemyStats {
                health: 70.0,
                speed: 170.0,
                size: 30.0,
                contact: 18.0,
                score: 30,
                cost: 3,
                color: (255, 90, 60),
                ..SKITTER
            },
            EnemyKind::Gazer => EnemyStats {
                health: 45.0,
                speed: 150.0,
                contact: 6.0,
                shot_damage: 24.0,
                score: 35,
                cost: 3,
                color: (235, 225, 110),
                ..SKITTER
            },
            EnemyKind::Mender => EnemyStats {
                health: 60.0,
                speed: 190.0,
                contact: 5.0,
                score: 40,
                cost: 3,
                color: (190, 245, 210),
                ..SKITTER
            },
            EnemyKind::Pylon => EnemyStats {
                health: 80.0,
                speed: 0.0,
                size: 36.0,
                contact: 8.0,
                score: 40,
                cost: 0,
                color: (90, 220, 255),
                ..SKITTER
            },
            EnemyKind::Egg => EnemyStats {
                health: 30.0,
                speed: 0.0,
                size: 27.0,
                contact: 0.0,
                score: 15,
                cost: 0,
                color: (225, 240, 120),
                ..SKITTER
            },
            EnemyKind::Overlord => EnemyStats {
                health:        1050.0,
                speed:         130.0,
                size:          76.0,
                contact:       25.0,
                shot_damage:   12.0,
                fire_interval: 1.3,
                score:         500,
                cost:          0,
                color:         (255, 80, 140),
            },
            EnemyKind::Hive => EnemyStats {
                health:        1350.0,
                speed:         90.0,
                size:          84.0,
                contact:       25.0,
                shot_damage:   9.0,
                fire_interval: 0.16,
                score:         700,
                cost:          0,
                color:         (190, 220, 60),
            },
            EnemyKind::Reaper => EnemyStats {
                health:        1500.0,
                speed:         150.0,
                size:          72.0,
                contact:       28.0,
                shot_damage:   12.0,
                fire_interval: 1.1,
                score:         900,
                cost:          0,
                color:         (150, 130, 255),
            },
            EnemyKind::Warden => EnemyStats {
                health:        1200.0,
                speed:         35.0,
                size:          78.0,
                contact:       14.0,
                shot_damage:   10.0,
                fire_interval: 0.42,
                score:         1200,
                cost:          0,
                color:         (255, 200, 70),
            },
            EnemyKind::Nemesis => EnemyStats {
                health:        1600.0,
                speed:         140.0,
                size:          84.0,
                contact:       18.0,
                shot_damage:   12.0,
                fire_interval: 0.9,
                score:         3000,
                cost:          0,
                color:         (255, 60, 90),
            },
            EnemyKind::Twin => EnemyStats {
                health:        700.0,
                speed:         170.0,
                size:          66.0,
                contact:       18.0,
                shot_damage:   11.0,
                fire_interval: 1.0,
                score:         900,
                cost:          0,
                color:         (80, 225, 205),
            },
            EnemyKind::Leviathan => EnemyStats {
                health:        2600.0,
                speed:         230.0,
                size:          96.0,
                contact:       24.0,
                shot_damage:   12.0,
                fire_interval: 1.4,
                score:         1500,
                cost:          0,
                color:         (70, 140, 255),
            },
        }
    }

    pub fn is_boss(self) -> bool {
        self as usize >= EnemyKind::Overlord as usize
    }

    /// Whether it stays wherever it is put.
    pub fn is_rooted(self) -> bool {
        matches!(self, EnemyKind::Pylon | EnemyKind::Egg)
    }

    /// How many phases it fights in.
    pub fn phases(self) -> u32 {
        match self {
            EnemyKind::Overlord | EnemyKind::Hive => 2,
            EnemyKind::Reaper | EnemyKind::Warden | EnemyKind::Nemesis | EnemyKind::Leviathan => 3,
            _ => 1,
        }
    }

    /// The boss that ends `wave`, if one does: those of the campaign in turn.
    pub(super) fn boss_of(wave: u32) -> Option<EnemyKind> {
        let bosses: &[EnemyKind] = &Self::ALL[EnemyKind::Overlord as usize..=EnemyKind::Nemesis as usize];
        (wave > 0 && wave.is_multiple_of(BOSS_EVERY)).then(|| bosses[(wave / BOSS_EVERY - 1) as usize % bosses.len()])
    }

    /// One of the bosses of the campaign, any of them.
    pub fn campaign_boss(rng: &mut Rng) -> EnemyKind {
        let bosses: &[EnemyKind] = &Self::ALL[EnemyKind::Overlord as usize..=EnemyKind::Nemesis as usize];
        bosses[rng.index(bosses.len())]
    }

    pub(super) fn any_boss(rng: &mut Rng) -> EnemyKind {
        let bosses: &[EnemyKind] = &Self::ALL[EnemyKind::Overlord as usize..];
        bosses[rng.index(bosses.len())]
    }

    /// How it guards itself, for a boss that has a single way to. The nemesis
    /// goes through several.
    pub fn guard(self) -> Option<Guard> {
        match self {
            EnemyKind::Overlord => Some(Guard::Generators),
            EnemyKind::Hive => Some(Guard::Eggs),
            EnemyKind::Reaper => Some(Guard::Ram),
            EnemyKind::Warden => Some(Guard::Armor),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_boss_of_the_game_is_a_different_one() {
        let bosses: Vec<Option<EnemyKind>> = (1..=5).map(|i: u32| EnemyKind::boss_of(i * BOSS_EVERY)).collect();
        assert_eq!(bosses.last(), Some(&Some(EnemyKind::Nemesis)));
        for (i, boss) in bosses.iter().enumerate() {
            assert!(boss.is_some_and(EnemyKind::is_boss));
            assert!(!bosses[..i].contains(boss));
        }
    }

    #[test]
    fn only_fair_mixes_are_allowed() {
        let bosses = EnemyKind::ALL.into_iter().filter(|k: &EnemyKind| k.is_boss());
        let count = |rocky: bool| -> usize {
            bosses
                .clone()
                .flat_map(|kind: EnemyKind| Guard::ALL.map(|guard: Guard| guard.suits(kind, rocky)))
                .filter(|fair: &bool| *fair)
                .count()
        };
        assert_eq!((count(true), count(false)), (34, 28));
        assert!(!Guard::Mirror.suits(EnemyKind::Nemesis, true) && !Guard::Phase.suits(EnemyKind::Reaper, true));
        assert!(!Guard::Armor.suits(EnemyKind::Nemesis, true) && !Guard::Eggs.suits(EnemyKind::Nemesis, true));
        assert!(!Guard::Ram.suits(EnemyKind::Hive, false) && !Guard::Generators.suits(EnemyKind::Skitter, true));
    }
}
