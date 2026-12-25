//! What keeps a boss from being hurt just so: pylons, armor, eggs, mirrors, rams and
//! fading out of reach.

use super::*;

/// How long a phasing boss stays in reach, flickers before fading, and stays out
/// of reach, in seconds.
const PHASE_SOLID: f32 = 4.0;
pub const PHASE_FLICKER: f32 = 0.8;
const PHASE_GONE: f32 = 2.0;

impl Enemy {
    /// Whether it is the nemesis, guarding itself one way after another.
    pub(super) fn gauntlet(&self) -> bool {
        self.kind == EnemyKind::Nemesis && self.guard.is_none()
    }

    /// Whether pylons protect it, if there are any.
    pub fn needs_pylons(&self) -> bool {
        self.guard == Some(Guard::Generators) || (self.gauntlet() && self.phase == 1)
    }

    /// Whether it wears armor with a single gap in it.
    pub fn armored(&self) -> bool {
        self.guard == Some(Guard::Armor) || (self.gauntlet() && self.phase == 2)
    }

    /// Whether it lays eggs that shield it.
    pub fn broods(&self) -> bool {
        self.guard == Some(Guard::Eggs)
    }

    /// Whether `from` faces the gap in its armor.
    fn faces_gap(&self, from: Vec2) -> bool {
        let gap: Vec2 = from - self.pos;
        let off: f32 = (gap.y.atan2(gap.x) - self.turn + PI).rem_euclid(TAU) - PI;
        gap.length_sq() < 1.0 || off.abs() < ARMOR_GAP
    }

    /// Whether its armor or its mirror stops whatever comes from `from`. Neither
    /// covers the tip of a leviathan's tail.
    pub fn deflects(&self, from: Vec2) -> bool {
        let bare: bool = self
            .trail
            .last()
            .is_some_and(|tail: &Vec2| (from - *tail).length() < 1.5 * SEGMENT_SIZE);
        !bare && ((self.armored() && !self.faces_gap(from)) || (self.mirrored() && self.faces_mirror(from)))
    }

    /// Whether it turns a mirror towards the ships.
    pub fn mirrored(&self) -> bool {
        self.guard == Some(Guard::Mirror)
    }

    /// Whether `from` faces its mirror.
    fn faces_mirror(&self, from: Vec2) -> bool {
        let gap: Vec2 = from - self.pos;
        let off: f32 = (gap.y.atan2(gap.x) - self.turn + PI).rem_euclid(TAU) - PI;
        off.abs() < MIRROR_SPAN
    }

    /// Where it is in fading in and out of reach, for a boss that does: how long
    /// until it fades, flickering for the last of it, or else how long until it is
    /// back. None for one that never fades.
    fn phase_cycle(&self) -> Option<f32> {
        (self.guard == Some(Guard::Phase)).then(|| self.calm_clock.rem_euclid(PHASE_SOLID + PHASE_GONE))
    }

    /// Whether it is out of reach, shots and all going through it.
    pub fn phased(&self) -> bool {
        self.phase_cycle().is_some_and(|t: f32| t >= PHASE_SOLID)
    }

    /// Whether it is about to fade out of reach.
    pub fn flickering(&self) -> bool {
        self.phase_cycle()
            .is_some_and(|t: f32| (PHASE_SOLID - PHASE_FLICKER..PHASE_SOLID).contains(&t))
    }

    /// The share of the damage coming from `from` that gets through.
    pub(super) fn exposure(&self, from: Vec2) -> f32 {
        match self.guard {
            _ if self.shifting > 0.0 || self.deflects(from) || self.phased() || self.airborne() || self.barrier => 0.0,
            _ if self.needs_pylons() && self.wards > 0 => 0.0,
            Some(Guard::Eggs) => (1.0 - EGG_COVER * self.wards as f32).max(EGG_LIMIT),
            Some(Guard::Ram) if self.dizzy > 0.0 => REAPER_EXPOSURE.1,
            Some(Guard::Ram) => REAPER_EXPOSURE.0,
            _ => 1.0,
        }
    }

    /// What it takes to hurt it, for a boss that will not be hurt just so.
    pub fn hint(&self) -> Option<&'static str> {
        match self.guard {
            _ if self.shifting > 0.0 => None,
            _ if self.needs_pylons() && self.wards > 0 => Some("DESTROY THE GENERATORS"),
            Some(Guard::Eggs) if self.wards > 0 => Some("BREAK ITS EGGS"),
            Some(Guard::Ram) if self.dizzy > 0.0 => Some("NOW! HIT IT!"),
            Some(Guard::Ram) => Some("BAIT IT INTO A ROCK"),
            _ if self.armored() => Some("SHOOT THROUGH THE GAP"),
            Some(Guard::Mirror) => Some("HIT IT FROM THE SIDES"),
            Some(Guard::Phase) if self.phased() => Some("WAIT FOR IT TO COME BACK"),
            _ if self.kind == EnemyKind::Twin => Some("DOWN BOTH TOGETHER"),
            _ if self.kind == EnemyKind::Leviathan => Some("HIT ITS HEAD OR ITS TAIL"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foes::enemy::tests::boss;

    #[test]
    fn each_boss_is_only_hurt_its_own_way() {
        let shot = |boss: &mut Enemy, from: Vec2| -> f32 {
            let before: f32 = boss.health;
            boss.hurt(10.0, from);
            before - boss.health
        };
        let front = |boss: &Enemy| -> Vec2 { boss.pos + from_angle(boss.turn) * 200.0 };
        let back = |boss: &Enemy| -> Vec2 { boss.pos - from_angle(boss.turn) * 200.0 };

        for (kind, phase) in [(EnemyKind::Overlord, 2), (EnemyKind::Nemesis, 1)] {
            let mut guarded: Enemy = boss(kind);
            guarded.phase = phase;
            guarded.wards = 1;
            let from: Vec2 = front(&guarded);
            assert_eq!(shot(&mut guarded, from), 0.0, "{kind:?}");
            guarded.wards = 0;
            assert_eq!(shot(&mut guarded, from), 10.0, "{kind:?}");
        }

        let mut hive: Enemy = boss(EnemyKind::Hive);
        let mut last: f32 = f32::MAX;
        for eggs in 0..=MAX_EGGS {
            hive.wards = eggs;
            let from: Vec2 = front(&hive);
            let dealt: f32 = shot(&mut hive, from);
            assert!(dealt > 0.0 && dealt < last, "{eggs} eggs let {dealt} through");
            last = dealt;
        }

        let mut reaper: Enemy = boss(EnemyKind::Reaper);
        let from: Vec2 = front(&reaper);
        assert!(shot(&mut reaper, from) < 5.0);
        reaper.dizzy = 1.0;
        assert!(shot(&mut reaper, from) > 15.0);

        for (kind, phase) in [(EnemyKind::Warden, 1), (EnemyKind::Nemesis, 2)] {
            let mut armored: Enemy = boss(kind);
            armored.phase = phase;
            let (gap, plate): (Vec2, Vec2) = (front(&armored), back(&armored));
            assert_eq!(shot(&mut armored, gap), 10.0, "{kind:?}");
            assert_eq!(shot(&mut armored, plate), 0.0, "{kind:?}");
        }
    }

    #[test]
    fn any_boss_can_guard_itself_another_boss_s_way() {
        let arena: Arena = Arena::with_walls(&[(16, 10)]);
        let target: Vec2 = Vec2::new(760.0, 500.0);
        let flow: FlowField = FlowField::new(&arena, target);
        let shot = |boss: &mut Enemy, from: Vec2| -> f32 {
            let before: f32 = boss.health;
            boss.hurt(10.0, from);
            before - boss.health
        };

        for kind in EnemyKind::ALL.into_iter().filter(|k: &EnemyKind| k.is_boss()) {
            for guard in Guard::ALL {
                let mut boss: Enemy = boss(kind);
                boss.guard = Some(guard);
                let (gap, plate): (Vec2, Vec2) = (
                    boss.pos + from_angle(boss.turn) * 200.0,
                    boss.pos - from_angle(boss.turn) * 200.0,
                );
                let both: String = format!("{kind:?} {guard:?}");
                assert_eq!(boss.name().contains(' '), kind.guard() != Some(guard), "{both}");
                match guard {
                    Guard::Generators => {
                        boss.wards = 1;
                        assert_eq!(shot(&mut boss, gap), 0.0, "{both}");
                        boss.wards = 0;
                        assert_eq!(shot(&mut boss, gap), 10.0, "{both}");
                    }
                    Guard::Eggs => {
                        boss.wards = 2;
                        assert!((0.1..10.0).contains(&shot(&mut boss, gap)), "{both}");
                        let laid: u32 = (0..200)
                            .map(|_: i32| boss.step(1.0 / 60.0, target, &arena, &flow).eggs)
                            .sum();
                        assert!(laid > 0, "{both}");
                    }
                    Guard::Ram => {
                        assert!(shot(&mut boss, gap) < 5.0, "{both}");
                        boss.special_timer = 0.0;
                        boss.pos = Vec2::new(500.0, 500.0);
                        let mut reeled: bool = false;
                        for _ in 0..120 {
                            boss.step(1.0 / 60.0, target, &arena, &flow);
                            reeled |= boss.dizzy > 0.0;
                        }
                        assert!(reeled, "{both}");
                        boss.dizzy = 1.0;
                        assert!(shot(&mut boss, gap) > 15.0, "{both}");
                    }
                    Guard::Armor => {
                        assert_eq!(shot(&mut boss, gap), 10.0, "{both}");
                        assert_eq!(shot(&mut boss, plate), 0.0, "{both}");
                    }
                    Guard::Mirror => {
                        assert_eq!(shot(&mut boss, gap), 0.0, "{both}");
                        assert!(boss.deflects(gap), "{both}");
                        assert_eq!(shot(&mut boss, plate), 10.0, "{both}");
                    }
                    Guard::Phase => {
                        assert_eq!(shot(&mut boss, gap), 10.0, "{both}");
                        boss.calm_clock = PHASE_SOLID - PHASE_FLICKER * 0.5;
                        assert!(boss.flickering() && !boss.phased(), "{both}");
                        boss.calm_clock = PHASE_SOLID + PHASE_GONE * 0.5;
                        assert!(boss.phased(), "{both}");
                        assert_eq!(shot(&mut boss, gap), 0.0, "{both}");
                    }
                }
                assert_eq!(boss.needs_pylons(), guard == Guard::Generators, "{both}");
                assert_eq!(boss.armored(), guard == Guard::Armor, "{both}");
            }
        }
    }

    #[test]
    fn a_ship_circling_a_mirrored_boss_gets_to_its_side() {
        let arena: Arena = Arena::open();
        for (range, slowest) in [(220.0, 280.0), (320.0, 280.0)] {
            for way in [1.0f32, -1.0] {
                let mut ship: Vec2 = crate::world::arena::center() + Vec2::X * range;
                let flow: FlowField = FlowField::new(&arena, ship);
                let mut boss: Enemy =
                    Enemy::new(0, EnemyKind::Overlord, crate::world::arena::center(), 5, &mut Rng::new(1));
                (boss.guard, boss.turn) = (Some(Guard::Mirror), 0.0);
                boss.attacks.clear();
                let mut seconds: f32 = 0.0;
                while boss.deflects(ship) && seconds < 9.0 {
                    let out: Vec2 = (ship - boss.pos).normalise();
                    ship += Vec2::new(-out.y, out.x) * (way * slowest / 60.0);
                    boss.step(1.0 / 60.0, ship, &arena, &flow);
                    seconds += 1.0 / 60.0;
                }
                assert!((0.8..7.0).contains(&seconds), "{range} {way}: {seconds}");
            }
        }
    }
}
