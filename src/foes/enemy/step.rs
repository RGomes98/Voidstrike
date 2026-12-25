//! What an enemy does from one step to the next: steering, ramming, shooting, calling in
//! others, and the moves bosses take turns making.

use super::*;

/// How close a burster gets before lighting its fuse, and how long the fuse burns.
const FUSE_RANGE: f32 = 80.0;
const FUSE_TIME: f32 = 0.6;

/// How long a gazer's aim stays put before it fires, leaving time to dodge.
const GAZER_LOCK: f32 = 0.3;

/// How long a reaper rams for, how long it reels from hitting a rock, and how
/// much of a hit it takes while flying and while reeling.
const REAPER_RUSH: f32 = 0.6;
const DIZZY_TIME: f32 = 3.0;

/// How many mines a boss lays at once, how many copies of itself it calls up,
/// and how many pillars it raises and how far apart.
const MINEFIELD: usize = 7;
const CLONES: u32 = 2;
const PILLARS: usize = 5;
const PILLAR_SPACING: f32 = 70.0;

/// How close the ships can get to a bounty before it runs.
const FLEE_RANGE: f32 = 650.0;
/// How much faster than its kind a bounty runs.
const QUARRY_SPEED: f32 = 1.25;

/// How far into a dive a leviathan stops following the ship it will come up
/// under, as a share of it, and how fast its body pours down after it.
const DIVE_LOCK: f32 = 0.65;
const SINK_SPEED: f32 = 700.0;
/// How far a coiling leviathan circles a ship at first and at last, and how fast
/// it goes round, in radians a second.
const COIL_REACH: (f32, f32) = (380.0, 120.0);
const COIL_SPIN: f32 = 2.6;

/// How far a leviathan weaves to each side of its way, and how fast.
const WEAVE: f32 = 0.8;
const WEAVE_RATE: f32 = 2.2;

/// How far ahead of a wall a ramming enemy brakes, how much of its speed it keeps
/// as it does, and how long one that lost sight of its target as it wound up waits
/// to try again.
const RAM_BRAKE: f32 = 50.0;
const RAM_SKID: f32 = 0.3;
const RAM_RETRY: f32 = 0.4;

/// How wide a gap a boss that rams has to see a ship through to go for it.
const RAM_SIGHT: f32 = 30.0;

/// How close it gets to one it lost sight of, looking for a way through.
const RAM_CLOSE: f32 = 150.0;

/// How close behind a ship a rock has to be for a reaper to be baited into it, and
/// how long after reeling it falls for that no more.
const BAIT_REACH: f32 = 180.0;
const WARY_TIME: f32 = 8.0;

impl Enemy {
    /// The special move it makes: how close it has to be, how long it winds up,
    /// and how long it rests afterwards.
    fn special(&self) -> Option<(f32, f32, f32)> {
        match self.kind {
            _ if self.guard == Some(Guard::Ram) => Some((600.0, REAPER_WINDUP, 2.6)),
            EnemyKind::Nemesis if self.gauntlet() => Some((700.0, 0.6, 2.2)),
            EnemyKind::Gorer => Some((430.0, 0.6, 1.6)),
            EnemyKind::Gazer => Some((ENEMY_FIRE_RANGE, 1.1, 1.8)),
            _ => None,
        }
    }

    /// Runs the AI for one step against a player at `target`.
    pub fn step(&mut self, dt: f32, target: Vec2, arena: &Arena, flow: &FlowField) -> Intent {
        let stats: EnemyStats = self.kind.stats();
        let to_target: Vec2 = target - self.pos;
        let toward: Vec2 = to_target.normalise();
        let distance: f32 = to_target.length();
        let ram: bool = self.guard == Some(Guard::Ram);
        let clear: bool = match self.kind.is_boss() {
            true => !ram || arena.clear_path(self.pos, target, RAM_SIGHT),
            false => arena.clear_path(self.pos, target, stats.size),
        };
        let mut intent: Intent = Intent::default();
        if self.bounce > 0.0 {
            self.bounce = (self.bounce - dt).max(0.0);
            let flown: f32 = 1.0 - self.bounce / BOUNCE_TIME;
            self.pos = self.hop.0.lerp(self.hop.1, flown * (2.0 - flown));
            self.vel = Vec2::ZERO;
            intent.landed = self.bounce == 0.0;
            return intent;
        }

        self.flash = (self.flash - dt).max(0.0);
        self.burn = (self.burn - dt).max(0.0);
        self.chill = (self.chill - dt).max(0.0);
        self.venom_time = (self.venom_time - dt).max(0.0);
        self.stun_rest = (self.stun_rest - dt).max(0.0);
        self.deflect_rest = (self.deflect_rest - dt).max(0.0);
        self.beam_rest = (self.beam_rest - dt).max(0.0);
        if self.stun > 0.0 || self.shifting > 0.0 || self.dizzy > 0.0 {
            self.stun = (self.stun - dt).max(0.0);
            self.shifting = (self.shifting - dt).max(0.0);
            self.dizzy = (self.dizzy - dt).max(0.0);
            self.vel = Vec2::ZERO;
            return intent;
        }
        self.wary = (self.wary - dt).max(0.0);

        self.step_fuse(dt, clear && distance < FUSE_RANGE);
        if self.kind.is_rooted() {
            self.vel = Vec2::ZERO;
            return intent;
        }
        self.turn += self.beam_spin() * dt;
        if self.mirrored() {
            let off: f32 = (toward.y.atan2(toward.x) - self.turn + PI).rem_euclid(TAU) - PI;
            self.turn += off.clamp(-MIRROR_TURN * dt, MIRROR_TURN * dt);
        }
        self.calm_clock += dt;
        if self.step_cast(dt, target, arena, &mut intent) {
            let still: bool = self.cast.is_some_and(|c: Cast| {
                matches!(
                    c.attack,
                    Attack::Cataclysm | Attack::Slam | Attack::Pull | Attack::Dive | Attack::Coil
                )
            });
            let drift: Vec2 = if still {
                Vec2::ZERO
            } else {
                self.orbit(toward, distance, 280.0) * (stats.speed * 0.5)
            };
            self.vel = self.vel.lerp(drift, (dt * 8.0).min(1.0));
            self.shift(arena, self.vel * dt);
            if self.cast.is_some_and(|c: Cast| c.submerged()) {
                self.sink(dt);
            } else {
                self.follow();
            }
            let spinning: bool = self.cast.is_some_and(|c: Cast| c.attack == Attack::Spiral && c.active);
            if !spinning && !self.airborne() {
                self.fire(dt, target, arena, &stats, &mut intent);
            }
            self.summon(dt, &mut intent);
            return intent;
        }
        if ram && matches!(self.mode, Mode::Windup(_)) {
            let edge: Vec2 = target + toward * BAIT_REACH;
            self.baited = self.wary <= 0.0 && Self::meets_rock(arena, target, edge);
        }
        self.step_special(dt, toward, clear, distance, &mut intent);

        let heading: Vec2 = match self.kind {
            EnemyKind::Spitter if clear => self.orbit(toward, distance, 240.0),
            EnemyKind::Gazer if clear => self.orbit(toward, distance, 520.0),
            EnemyKind::Mender if clear => self.orbit(toward, distance, 420.0),
            _ if self.quarry && distance < FLEE_RANGE => -toward,
            _ if self.quarry => self.orbit(toward, distance, FLEE_RANGE),
            EnemyKind::Leviathan => {
                let side: Vec2 = Vec2::new(-toward.y, toward.x);
                (toward + side * (WEAVE * (self.calm_clock * WEAVE_RATE).sin())).normalise()
            }
            kind if kind.is_boss() && !clear => self.orbit(toward, distance, RAM_CLOSE),
            kind if kind.is_boss() => self.orbit(toward, distance, 280.0),
            _ if clear || !flow.is_stale(self.pos) => toward,
            _ => flow.direction(self.pos),
        };

        self.vel = match self.mode {
            Mode::Rush(_) if self.guard == Some(Guard::Ram) => self.aim * REAPER_SPEED,
            Mode::Rush(_) => self.aim * 820.0,
            Mode::Windup(_) => self.vel.lerp(Vec2::ZERO, (dt * 8.0).min(1.0)),
            Mode::Roam => {
                let lit: f32 = if self.fuse.is_some() { 0.4 } else { 1.0 };
                let chilled: f32 = match self.chill > 0.0 {
                    true if self.kind.is_boss() => 0.75,
                    true => 0.45,
                    false => 1.0,
                };
                let quick: f32 = 1.0 + (self.pace - 1.0) * 0.5;
                let running: f32 = if self.quarry { QUARRY_SPEED } else { 1.0 };
                let speed: f32 = stats.speed * quick * lit * chilled * running;
                self.vel.lerp(heading * speed, (dt * 8.0).min(1.0))
            }
        };
        self.crash(dt, arena, &stats, &mut intent);
        self.brake(arena, &stats);
        self.shift(arena, self.vel * dt);
        self.follow();

        if self.mode == Mode::Roam && !self.quarry {
            self.fire(dt, target, arena, &stats, &mut intent);
        }
        self.summon(dt, &mut intent);
        intent
    }

    /// Whether something going straight from `from` to `to` runs into a wall, other
    /// than one it starts out over.
    fn meets_rock(arena: &Arena, from: Vec2, to: Vec2) -> bool {
        let way: Vec2 = to - from;
        let steps: usize = (way.length() / (crate::world::arena::CELL / 4.0)).ceil() as usize;
        let solid = |k: usize| -> bool { arena.solid_at(from + way * (k as f32 / steps.max(1) as f32)) };
        (1..=steps).any(|k: usize| solid(k) && !solid(k - 1))
    }

    /// Has an enemy on its way to ramming a wall brake short of it, unless it is a
    /// reaper baited into that.
    fn brake(&mut self, arena: &Arena, stats: &EnemyStats) {
        if self.baited || !matches!(self.mode, Mode::Rush(_)) {
            return;
        }
        let nose: Vec2 = self.pos + self.aim * (stats.size / 2.0);
        let ahead: Vec2 = self.aim * RAM_BRAKE;
        let stops: bool = match self.kind.is_boss() {
            true => Self::meets_rock(arena, nose, nose + ahead),
            false => !arena.clear_path(self.pos, nose + ahead, stats.size),
        };
        if stops {
            self.mode = Mode::Rush(0.0);
            self.vel *= RAM_SKID;
        }
    }

    /// Has a reaper baited into a rock, or the edge of the map, reel from ramming it.
    fn crash(&mut self, dt: f32, arena: &Arena, stats: &EnemyStats, intent: &mut Intent) {
        if !self.baited || !matches!(self.mode, Mode::Rush(_)) {
            return;
        }

        let nose: Vec2 = self.pos + self.aim * (stats.size / 2.0);
        if arena.solid_at(nose + self.vel * dt) && !arena.solid_at(nose) {
            self.mode = Mode::Roam;
            self.dizzy = DIZZY_TIME;
            self.wary = WARY_TIME;
            self.rushes = 0;
            self.vel = Vec2::ZERO;
            intent.crashed = true;
        }
    }

    /// Has an enemy that rams from `before` into a dome at `center`, `reach`
    /// across, stop short of its rim, a boss reeling from it as from a rock;
    /// whether it did.
    pub fn ram_dome(&mut self, before: Vec2, (center, reach): (Vec2, f32)) -> bool {
        let rim: f32 = reach + self.kind.stats().size / 2.0;
        let rushing: bool = matches!(self.mode, Mode::Rush(_));
        if !rushing || (before - center).length() < rim || (self.pos - center).length() >= rim {
            return false;
        }
        self.pos = before;
        self.mode = Mode::Roam;
        self.vel = Vec2::ZERO;
        if self.kind.is_boss() {
            self.dizzy = DIZZY_TIME;
        }
        true
    }

    fn step_fuse(&mut self, dt: f32, in_reach: bool) {
        if self.kind == EnemyKind::Burster && self.fuse.is_none() && in_reach {
            self.fuse = Some(FUSE_TIME);
        }
        if let Some(fuse) = &mut self.fuse {
            *fuse -= dt;
        }
    }

    /// Runs the ramming and sniping moves: wind up, act, rest.
    fn step_special(&mut self, dt: f32, toward: Vec2, clear: bool, distance: f32, intent: &mut Intent) {
        let Some((range, windup, rest)) = self.special() else {
            return;
        };
        if self.gauntlet() && self.phase < 3 {
            return;
        }

        self.mode = match self.mode {
            Mode::Roam => {
                self.special_timer -= dt * self.pace;
                if self.special_timer <= 0.0 && clear && distance < range {
                    self.aim = toward;
                    Mode::Windup(windup)
                } else {
                    Mode::Roam
                }
            }
            Mode::Windup(left) if left > dt => {
                if self.kind == EnemyKind::Gazer && left > GAZER_LOCK {
                    self.aim = toward;
                }
                Mode::Windup(left - dt)
            }
            Mode::Windup(_) if !clear && (self.kind == EnemyKind::Gorer || self.guard == Some(Guard::Ram)) => {
                self.rushes = 0;
                self.special_timer = RAM_RETRY;
                Mode::Roam
            }
            Mode::Windup(_) => {
                let ram: bool = self.guard == Some(Guard::Ram);
                self.special_timer = rest * if ram { self.haste() } else { 1.0 };
                let feint: bool = ram && self.phase >= 3 && self.rushes == 0 && (self.volley % 4 == 3);
                match self.kind {
                    _ if feint => {
                        self.volley += 1;
                        self.special_timer = REAPER_FEINT * rest;
                        Mode::Roam
                    }
                    _ if ram => {
                        if self.rushes == 0 {
                            self.rushes = self.phase.saturating_sub(1).max(1);
                            self.volley += 1;
                        }
                        self.rushes -= 1;
                        self.aim = toward;
                        Mode::Rush(REAPER_RUSH)
                    }
                    EnemyKind::Gazer => {
                        intent.shots.push(self.aim * 1100.0);
                        Mode::Roam
                    }
                    EnemyKind::Nemesis => {
                        intent.mimics = true;
                        Mode::Roam
                    }
                    _ => Mode::Rush(0.5),
                }
            }
            Mode::Rush(left) if left > dt => {
                if self.guard == Some(Guard::Ram) && left > REAPER_RUSH - REAPER_TURN {
                    self.aim = self.aim.lerp(toward, 0.12).normalise();
                }
                Mode::Rush(left - dt)
            }
            Mode::Rush(_) if self.rushes > 0 => {
                self.aim = toward;
                Mode::Windup(REAPER_AGAIN)
            }
            Mode::Rush(_) => {
                if self.kind.is_boss() {
                    intent.shots.extend(Self::radial(16, 0.0, 260.0));
                }
                Mode::Roam
            }
        };
    }

    /// Runs the moves a boss takes turns making, against a ship at `target`, and
    /// says whether one is under way.
    fn step_cast(&mut self, dt: f32, target: Vec2, arena: &Arena, intent: &mut Intent) -> bool {
        if self.attacks.is_empty() || self.mode != Mode::Roam {
            return false;
        }
        let Some(mut cast) = self.cast else {
            self.attack_timer -= dt * self.pace;
            if self.attack_timer > 0.0 {
                return false;
            }
            let known: usize = (self.phase as usize).clamp(1, self.attacks.len());
            let attack: Attack = self.attacks[self.casts as usize % known];
            self.casts += 1;
            let toward: Vec2 = target - self.pos;
            self.cast = Some(Cast::new(attack, toward.y.atan2(toward.x)));
            self.mark = target;
            intent.begun = Some(attack);
            return true;
        };

        cast.left -= dt;
        self.step_serpent(&mut cast, target, dt);
        if cast.attack == Attack::Slam {
            if cast.charge() < crate::foes::boss::SLAM_LOCK {
                self.mark = target;
            }
            if cast.airborne() {
                let toward: Vec2 = (self.mark - self.pos) * (dt * 5.0).min(1.0);
                self.pos = arena.confine(self.pos + toward, self.kind.stats().size / 2.0);
            }
        }
        if cast.left > 0.0 {
            self.cast = Some(cast);
            return true;
        }

        let (_, lasting): (f32, f32) = cast.attack.timing();
        if !cast.active && lasting > 0.0 {
            cast.active = true;
            cast.left = lasting;
            self.cast = Some(cast);
            return true;
        }
        self.land(cast.attack, target, arena, intent);
        self.cast = None;
        self.attack_timer = ATTACK_REST * self.haste();
        true
    }

    /// Runs a leviathan's own moves: diving where it is and coming up under the
    /// ship it is after, circling a ship closer and closer, and turning its head
    /// to breathe at a ship, following it until the breath comes out.
    fn step_serpent(&mut self, cast: &mut Cast, target: Vec2, dt: f32) {
        match cast.attack {
            Attack::Breath => {
                if !cast.active {
                    let toward: Vec2 = target - self.pos;
                    cast.facing = toward.y.atan2(toward.x);
                }
                let neck: Vec2 = self.trail.first().copied().unwrap_or(self.pos);
                let goal: Vec2 = neck + from_angle(breath_angle(cast, 0.0)) * SEGMENT_GAP;
                self.pos += (goal - self.pos) * (dt * 10.0).min(1.0);
            }
            Attack::Dive if !cast.active => {
                self.mark = target;
                self.burrow = self.pos;
            }
            Attack::Dive if cast.progress() < DIVE_LOCK => self.mark = target,
            Attack::Coil if !cast.active => self.mark = target,
            Attack::Coil => {
                let spin: f32 = cast.facing + PI + COIL_SPIN * cast.elapsed();
                let reach: f32 = COIL_REACH.0 + (COIL_REACH.1 - COIL_REACH.0) * cast.progress();
                let goal: Vec2 = self.mark + from_angle(spin) * reach;
                self.pos += (goal - self.pos) * (dt * 6.0).min(1.0);
            }
            _ => {}
        }
    }

    /// Has a leviathan's body pour into the hole it dove into.
    fn sink(&mut self, dt: f32) {
        for piece in &mut self.trail {
            let gap: Vec2 = self.burrow - *piece;
            *piece += gap.normalise() * (SINK_SPEED * dt).min(gap.length());
        }
    }

    /// Has the move `attack` land, the ships being about `target`.
    fn land(&mut self, attack: Attack, target: Vec2, arena: &Arena, intent: &mut Intent) {
        intent.struck = Some(attack);
        let aim: Vec2 = (target - self.pos).normalise();
        match attack {
            Attack::Barrage => {
                const SHOTS: i32 = 17;
                const SPACING: f32 = 42.0;
                let side: Vec2 = Vec2::new(-aim.y, aim.x);
                let gap: i32 = 3 + (self.casts as i32 * 7) % (SHOTS - 6);
                let middle: Vec2 = self.pos + aim * 60.0;
                for i in (0..SHOTS).filter(|i: &i32| (i - gap).abs() > 1) {
                    let pos: Vec2 = middle + side * ((i - SHOTS / 2) as f32 * SPACING);
                    intent.volleys.push((pos, aim * 280.0));
                }
            }
            Attack::Seekers => {
                let heading: f32 = aim.y.atan2(aim.x);
                let count: u32 = 3 + self.phase.clamp(1, 3);
                for i in 0..count {
                    let out: f32 = heading + PI + TAU * (i as f32 + 0.5) / count as f32;
                    intent.seekers.push(from_angle(out) * 150.0);
                }
            }
            Attack::Slam => {
                self.pos = arena.confine(self.mark, self.kind.stats().size / 2.0);
                intent.shots.extend(Self::radial(16, 0.0, 260.0));
            }
            Attack::Pull => intent.shots.extend(Self::radial(28, 0.0, 300.0)),
            Attack::Minefield => {
                let turn: f32 = self.casts as f32 * 0.7;
                for i in 0..MINEFIELD {
                    let away: f32 = 120.0 + 60.0 * (i % 3) as f32;
                    intent
                        .mines
                        .push(target + from_angle(turn + TAU * i as f32 / MINEFIELD as f32) * away);
                }
            }
            Attack::Clones => intent.clones = CLONES,
            Attack::Walls => {
                let side: Vec2 = Vec2::new(-aim.y, aim.x);
                let middle: Vec2 = self.pos.lerp(target, 0.55);
                for i in 0..PILLARS {
                    let off: f32 = (i as f32 - (PILLARS - 1) as f32 / 2.0) * PILLAR_SPACING;
                    intent.pillars.push(middle + side * off);
                }
            }
            Attack::Dive => {
                self.pos = arena.confine(self.mark, self.kind.stats().size);
                self.trail.iter_mut().for_each(|piece: &mut Vec2| *piece = self.pos);
                intent.shots.extend(Self::radial(14, 0.0, 280.0));
            }
            Attack::Miasma | Attack::Cataclysm | Attack::Spiral | Attack::Rifts | Attack::Breath | Attack::Coil => {}
        }
    }

    /// What its move says to do about it, while it is coming.
    pub fn warning(&self) -> Option<&'static str> {
        self.cast.and_then(|cast: Cast| cast.attack.warning())
    }

    /// Steers to stay about `range` away while circling.
    fn orbit(&self, toward: Vec2, distance: f32, range: f32) -> Vec2 {
        if distance > range + 40.0 {
            toward
        } else if distance < range - 40.0 {
            -toward
        } else {
            Vec2::new(-toward.y, toward.x) * self.strafe
        }
    }

    fn enraged(&self) -> bool {
        self.phase > 1
    }

    /// What the time it takes between attacks is multiplied by.
    fn haste(&self) -> f32 {
        if self.enraged() { 0.7 } else { 1.0 }
    }

    /// `count` shots all around, the first along `angle`.
    fn radial(count: u32, angle: f32, speed: f32) -> impl Iterator<Item = Vec2> {
        (0..count).map(move |i: u32| from_angle(angle + TAU * i as f32 / count as f32) * speed)
    }

    /// `count` shots centered on `aim`.
    fn fan(count: u32, aim: f32, spread: f32, speed: f32) -> impl Iterator<Item = Vec2> {
        (0..count).map(move |i: u32| from_angle(aim + (i as f32 - (count - 1) as f32 / 2.0) * spread) * speed)
    }

    /// Shoots once reloaded, provided the player is in range and in sight.
    fn fire(&mut self, dt: f32, target: Vec2, arena: &Arena, stats: &EnemyStats, intent: &mut Intent) {
        self.fire_timer -= dt * self.pace;

        let in_range: bool = (target - self.pos).length() < ENEMY_FIRE_RANGE;
        let ready: bool = in_range && stats.fire_interval > 0.0 && self.fire_timer <= 0.0;
        let sees_target: bool = self.kind.is_boss() || arena.clear_path(self.pos, target, 10.0);
        if !ready || !sees_target {
            return;
        }

        self.fire_timer = match self.kind {
            EnemyKind::Nemesis if self.phase == 3 => 0.16,
            _ => stats.fire_interval * self.haste(),
        };
        self.volley += 1;
        if self.kind == EnemyKind::Spitter && self.volley.is_multiple_of(3) {
            self.strafe = -self.strafe;
        }

        let aim: f32 = (target.y - self.pos.y).atan2(target.x - self.pos.x);
        match self.kind {
            EnemyKind::Spitter => intent.shots.extend(Self::fan(1, aim, 0.0, 360.0)),
            EnemyKind::Behemoth => intent.shots.extend(Self::fan(3, aim, 0.22, 320.0)),
            EnemyKind::Overlord if self.volley.is_multiple_of(2) => {
                intent.shots.extend(Self::fan(5, aim, 0.16, 400.0));
            }
            EnemyKind::Overlord => intent.shots.extend(Self::radial(18, aim, 240.0)),
            EnemyKind::Hive => intent
                .shots
                .extend(Self::radial(2, self.volley as f32 * 0.3 % PI, 230.0)),
            EnemyKind::Reaper => intent.shots.extend(Self::fan(3, aim, 0.12, 440.0)),
            EnemyKind::Warden if self.volley.is_multiple_of(6) => {
                intent.shots.extend(Self::fan(3, aim, 0.15, 420.0));
            }
            EnemyKind::Warden => intent.shots.extend(Self::radial(4, self.volley as f32 * 0.2, 250.0)),
            EnemyKind::Nemesis if self.phase == 3 => {
                intent.shots.extend(Self::radial(3, self.volley as f32 * 0.23, 250.0));
            }
            EnemyKind::Nemesis if self.volley.is_multiple_of(2) => {
                intent.shots.extend(Self::fan(7, aim, 0.14, 380.0));
            }
            EnemyKind::Nemesis => intent.shots.extend(Self::radial(20, aim, 220.0)),
            EnemyKind::Twin => intent.shots.extend(Self::fan(3, aim, 0.18, 380.0)),
            EnemyKind::Leviathan => intent.shots.extend(Self::radial(6, self.volley as f32 * 0.4, 260.0)),
            _ => {}
        }
    }

    /// Calls in reinforcements, or for a mender heals the ones already there, and
    /// lays eggs if it broods.
    fn summon(&mut self, dt: f32, intent: &mut Intent) {
        if self.illusion {
            return;
        }
        if self.broods() {
            self.clutch_timer -= dt;
            if self.clutch_timer <= 0.0 {
                self.clutch_timer = CLUTCH_REST * self.haste();
                intent.eggs = CLUTCH;
            }
        }

        match self.kind {
            EnemyKind::Overlord if self.enraged() && !self.summoned => {
                self.summoned = true;
                intent.summons = vec![EnemyKind::Skitter; 4];
            }
            EnemyKind::Warden | EnemyKind::Nemesis | EnemyKind::Mender => {
                self.summon_timer -= dt;
                if self.summon_timer > 0.0 {
                    return;
                }

                let (rest, called): (f32, Vec<EnemyKind>) = match self.kind {
                    EnemyKind::Warden => (11.0, vec![EnemyKind::Spitter, EnemyKind::Skitter]),
                    EnemyKind::Nemesis if self.phase == 3 => (7.0, vec![EnemyKind::Spore; 4]),
                    EnemyKind::Nemesis => (9.0, vec![EnemyKind::Skitter; 2]),
                    _ => (2.0, Vec::new()),
                };
                self.summon_timer = rest * self.haste();
                intent.heals = self.kind == EnemyKind::Mender;
                intent.summons = called;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foes::enemy::tests::boss;

    #[test]
    fn a_stunned_enemy_neither_moves_nor_fires_and_cannot_be_stunlocked() {
        let arena: Arena = Arena::open();
        let target: Vec2 = Vec2::new(300.0, 300.0);
        let flow: FlowField = FlowField::new(&arena, target);
        let mut enemy: Enemy = Enemy::new(0, EnemyKind::Spitter, Vec2::new(800.0, 300.0), 1, &mut Rng::new(1));

        let mut still: u32 = 0;
        for _ in 0..600 {
            enemy.freeze();
            let before: Vec2 = enemy.pos;
            enemy.fire_timer = 0.0;
            let shots: usize = enemy.step(1.0 / 60.0, target, &arena, &flow).shots.len();
            if enemy.pos == before {
                still += 1;
                assert_eq!(shots, 0);
            }
        }
        assert!((100..300).contains(&still), "still for {still} steps");
    }

    /// How many times in a row a reaper in `phase` rams, and how long the first
    /// one lasts, in steps.
    fn rams(phase: u32) -> (u32, u32) {
        let arena: Arena = Arena::open();
        let target: Vec2 = Vec2::new(900.0, 500.0);
        let flow: FlowField = FlowField::new(&arena, target);
        let mut reaper: Enemy = boss(EnemyKind::Reaper);
        reaper.pos = Vec2::new(500.0, 500.0);
        reaper.phase = phase;
        reaper.special_timer = 0.0;
        let (mut rams, mut first, mut rushing): (u32, u32, bool) = (0, 0, false);
        for _ in 0..600 {
            reaper.step(1.0 / 60.0, target, &arena, &flow);
            let now: bool = matches!(reaper.mode, Mode::Rush(_));
            if now && !rushing {
                rams += 1;
            }
            if now && rams == 1 {
                first += 1;
            }
            rushing = now;
            if rams > 0 && reaper.rushes == 0 && reaper.mode == Mode::Roam {
                break;
            }
        }
        (rams, first)
    }

    #[test]
    fn a_reaper_rams_quickly_and_more_times_in_a_row_as_it_grows_fiercer() {
        for (phase, times) in [(1, 1), (2, 1), (3, 2)] {
            let (rams, first): (u32, u32) = rams(phase);
            assert_eq!(rams, times, "phase {phase}");
            assert!((first as f32) < 0.7 * 60.0, "{first} steps");
        }
    }

    #[test]
    fn a_reaper_reels_only_after_ramming_a_rock() {
        for (wall, reels) in [(true, true), (false, false)] {
            let arena: Arena = if wall {
                Arena::with_walls(&[(16, 10)])
            } else {
                Arena::open()
            };
            let target: Vec2 = Vec2::new(760.0, 500.0);
            let flow: FlowField = FlowField::new(&arena, target);
            let mut reaper: Enemy = boss(EnemyKind::Reaper);
            reaper.special_timer = 0.0;
            let mut dizzy: bool = false;
            for _ in 0..120 {
                reaper.step(1.0 / 60.0, target, &arena, &flow);
                dizzy |= reaper.dizzy > 0.0;
            }
            assert_eq!(dizzy, reels, "wall: {wall}");
        }
    }

    #[test]
    fn a_spitter_holds_fire_behind_a_wall() {
        let arena: Arena = Arena::with_walls(&[(4, 3), (5, 3), (4, 4), (5, 4)]);
        let target: Vec2 = Vec2::new(340.0, 190.0);
        let flow: FlowField = FlowField::new(&arena, target);
        let mut rng: Rng = Rng::new(1);

        let mut hidden: Enemy = Enemy::new(0, EnemyKind::Spitter, Vec2::new(100.0, 190.0), 1, &mut rng);
        hidden.fire_timer = 0.0;
        assert!(hidden.step(0.016, target, &arena, &flow).shots.is_empty());

        let mut exposed: Enemy = Enemy::new(1, EnemyKind::Spitter, Vec2::new(340.0, 330.0), 1, &mut rng);
        exposed.fire_timer = 0.0;
        assert_eq!(exposed.step(0.016, target, &arena, &flow).shots.len(), 1);
    }

    #[test]
    fn nobody_fires_from_out_of_range() {
        let arena: Arena = Arena::with_walls(&[(4, 3), (5, 3), (4, 4), (5, 4)]);
        let target: Vec2 = Vec2::new(60.0, 60.0);
        let flow: FlowField = FlowField::new(&arena, target);
        let pos: Vec2 = target + Vec2::X * (ENEMY_FIRE_RANGE + 50.0);

        for kind in EnemyKind::ALL {
            let mut enemy: Enemy = Enemy::new(0, kind, pos, 1, &mut Rng::new(1));
            enemy.fire_timer = 0.0;
            enemy.special_timer = 0.0;
            enemy.summon_timer = 9.0;
            assert!(enemy.step(0.016, target, &arena, &flow).shots.is_empty(), "{kind:?}");
        }
    }

    #[test]
    fn a_gazer_takes_aim_then_fires_once_and_a_gorer_rams() {
        let arena: Arena = Arena::with_walls(&[(4, 3), (5, 3), (4, 4), (5, 4)]);
        let target: Vec2 = Vec2::new(60.0, 60.0);
        let flow: FlowField = FlowField::new(&arena, target);

        for (kind, shots, rammed) in [(EnemyKind::Gazer, 1, false), (EnemyKind::Gorer, 0, true)] {
            let mut enemy: Enemy = Enemy::new(0, kind, target + Vec2::X * 300.0, 1, &mut Rng::new(1));
            enemy.special_timer = 0.0;

            let mut fired: usize = 0;
            let mut rushed: bool = false;
            for step in 0..120 {
                fired += enemy.step(1.0 / 60.0, target, &arena, &flow).shots.len();
                rushed |= matches!(enemy.mode, Mode::Rush(_));
                assert!(step > 20 || (fired == 0 && !rushed), "{kind:?} gave no warning");
            }
            assert_eq!((fired, rushed), (shots, rammed), "{kind:?}");
        }
    }

    #[test]
    fn a_gorer_brakes_before_a_wall_and_does_not_ram_what_went_behind_one() {
        let walls: Vec<(usize, usize)> = (0..12).map(|row: usize| (10, row)).collect();
        let arena: Arena = Arena::with_walls(&walls);
        let face: f32 = 10.0 * crate::world::arena::CELL;
        let (near, behind): (Vec2, Vec2) = (Vec2::new(face - 60.0, 200.0), Vec2::new(face + 200.0, 200.0));
        let flow: FlowField = FlowField::new(&arena, behind);
        let gorer = |mode: Mode| -> Enemy {
            let mut gorer: Enemy = Enemy::new(0, EnemyKind::Gorer, near, 1, &mut Rng::new(1));
            (gorer.mode, gorer.aim, gorer.special_timer) = (mode, Vec2::X, 9.0);
            gorer
        };

        let mut ramming: Enemy = gorer(Mode::Rush(0.5));
        ramming.pos.x = face - 240.0;
        for _ in 0..30 {
            ramming.step(1.0 / 60.0, behind, &arena, &flow);
            let gap: f32 = face - ramming.pos.x - ramming.kind.stats().size / 2.0;
            assert!(!matches!(ramming.mode, Mode::Rush(_)) || gap > 10.0, "{gap}");
        }
        assert_eq!(ramming.mode, Mode::Roam);

        let mut winding: Enemy = gorer(Mode::Windup(0.1));
        for _ in 0..20 {
            winding.step(1.0 / 60.0, behind, &arena, &flow);
            assert!(!matches!(winding.mode, Mode::Rush(_)));
        }
    }

    /// How often in a minute a boss in `phase` rams and reels, what share of it it
    /// reels for, and how many times in all it sets off at a ship behind a rock, on
    /// maps with rocks and against a ship running across its way.
    fn rampage(phase: u32) -> (f32, f32, f32, u32) {
        const MAPS: u64 = 12;
        let (mut reels, mut reeling, mut blind, mut rams): (u32, u32, u32, u32) = (0, 0, 0, 0);
        for seed in 0..MAPS {
            let mut rng: Rng = Rng::new(seed);
            let shape: crate::world::arena::Shape =
                [crate::world::arena::Shape::Islands, crate::world::arena::Shape::Field][seed as usize % 2];
            let arena: Arena = Arena::shaped(shape, crate::world::arena::Outline::Full, &mut rng);
            let mut ship: Vec2 = crate::world::arena::center();
            let mut boss: Enemy = Enemy::new(0, EnemyKind::Reaper, ship + Vec2::X * 300.0, 15, &mut rng);
            boss.phase = phase;
            boss.attacks.clear();
            let flow: FlowField = FlowField::new(&arena, ship);
            let mut way: f32 = 1.0;
            for step in 0..3600 {
                let out: Vec2 = (ship - boss.pos).normalise();
                let delta: Vec2 = (Vec2::new(-out.y, out.x) * way + out * 0.3).normalise() * (320.0 / 60.0);
                let slide: Slide = arena.slide(ship, 34.0, delta);
                if slide.hit_x || slide.hit_y || step % 200 == 0 {
                    way = -way;
                }
                ship = slide.pos;
                let (rushing, dizzy): (bool, bool) = (matches!(boss.mode, Mode::Rush(_)), boss.dizzy > 0.0);
                let from: Vec2 = boss.pos;
                boss.step(1.0 / 60.0, ship, &arena, &flow);
                let set_off: bool = !rushing && matches!(boss.mode, Mode::Rush(_));
                rams += u32::from(set_off);
                blind += u32::from(set_off && !arena.clear_path(from, ship, 2.0));
                reels += u32::from(!dizzy && boss.dizzy > 0.0);
                reeling += u32::from(boss.dizzy > 0.0);
            }
        }
        let a_minute = |count: u32| -> f32 { count as f32 / MAPS as f32 };
        (a_minute(rams), a_minute(reels), reeling as f32 / (3600 * MAPS) as f32, blind)
    }

    #[test]
    fn a_ramming_boss_goes_only_for_ships_in_sight_and_is_not_forever_reeling() {
        for phase in 1..=3 {
            let (rams, reels, share, blind): (f32, f32, f32, u32) = rampage(phase);
            assert!(rams > 8.0 && blind == 0, "phase {phase}: {rams} rams, {blind} blind");
            assert!(
                (0.5..4.0).contains(&reels) && share < 0.18,
                "phase {phase}: {reels} reels, {share}"
            );
        }
    }
}
