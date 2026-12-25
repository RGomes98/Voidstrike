//! The beams and jets of plasma a boss turns on the ships, and how fields bend them and
//! domes stop them.

use super::*;

impl Enemy {
    /// Where the jets of plasma of a boss spinning them come out and point:
    /// one more for each phase, from two up, turning together.
    pub fn jets(&self) -> Vec<(Vec2, f32)> {
        (0..self.jet_count())
            .map(|i: usize| {
                let angle: f32 = self.jet_angle(i, 0.0);
                (self.pos + from_angle(angle) * (self.kind.stats().size * 0.45), angle)
            })
            .collect()
    }

    fn jet_count(&self) -> usize {
        match self.cast.map(|c: Cast| c.attack) {
            Some(Attack::Breath) => 1,
            Some(Attack::Spiral) => 1 + self.phase.clamp(1, 3) as usize,
            _ => 0,
        }
    }

    /// Where its jet `i` pointed `late` seconds ago.
    fn jet_angle(&self, i: usize, late: f32) -> f32 {
        match self.cast {
            Some(cast) if cast.attack == Attack::Breath => breath_angle(&cast, late),
            Some(cast) => {
                let spin: f32 = cast.facing + crate::foes::boss::JET_SPIN * (cast.elapsed() - late);
                spin + TAU * i as f32 / self.jet_count() as f32
            }
            None => 0.0,
        }
    }

    /// The way each of its jets goes, bent where it goes through a field, as far
    /// as the first dome in its way.
    pub fn jet_paths(&self, paces: &Paces, domes: &[(Vec2, f32)]) -> Vec<Vec<Vec2>> {
        let beams: usize = self.beams().len();
        (0..self.jet_count())
            .map(|i: usize| self.line_path((paces, domes), beams + i, 0.0).0)
            .collect()
    }

    /// Where each of its beams and jets that is on leans on a dome, which of
    /// `domes` it is, and where on its rim.
    pub fn leaning_on_domes(&self, paces: &Paces, domes: &[(Vec2, f32)]) -> Vec<(usize, Vec2)> {
        let beams: usize = if self.beam_rest <= 0.0 { self.beams().len() } else { 0 };
        let jets: usize = if self.cast.is_some_and(|c: Cast| c.active) {
            self.jet_count()
        } else {
            0
        };
        let all: usize = self.beams().len();
        (0..beams)
            .chain(all..all + jets)
            .filter_map(|k: usize| {
                let (path, dome): (Vec<Vec2>, Option<usize>) = self.line_path((paces, domes), k, 0.0);
                dome.map(|dome: usize| (dome, path[path.len() - 1]))
            })
            .collect()
    }

    /// Where its line `k`, of its beams and then its jets, comes out and how far
    /// it reaches.
    fn line(&self, k: usize) -> (Vec2, f32) {
        let beams: usize = self.beams().len();
        if k < beams {
            return (self.pos, BEAM_LENGTH);
        }
        let length: f32 = self.cast.map_or(0.0, |c: Cast| c.jet_length());
        (self.jets()[k - beams].0, length)
    }

    /// Where its line `k` pointed `late` seconds ago, time running at `pace` for it.
    fn line_angle(&self, k: usize, late: f32, pace: f32) -> f32 {
        let beams: &[f32] = self.beams();
        match beams.get(k) {
            Some(beam) => self.turn + beam - self.beam_spin() * pace * late,
            None => self.jet_angle(k - beams.len(), late * pace),
        }
    }

    /// The way its line `k` goes from `start` away out to its end, or to the first
    /// dome in its way, and which of `domes` that is.
    fn line_path(&self, (paces, domes): (&Paces, &[(Vec2, f32)]), k: usize, start: f32) -> (Vec<Vec2>, Option<usize>) {
        let ((from, length), pace): ((Vec2, f32), f32) = (self.line(k), paces.around(self));
        let kept: &[f32] = self.bends.get(k).map_or(&[], |b: &Vec<f32>| b.as_slice());
        let path: Vec<Vec2> = Paces::path(from, (start, length), |late: f32| self.line_angle(k, late, pace), kept);
        stop_at_domes(path, domes, self.pos)
    }

    /// Bends each of its beams and jets as far as the fields they go through hold
    /// their light back, and lets them straighten out again no faster than it
    /// catches up.
    pub fn step_bends(&mut self, paces: &Paces, dt: f32) {
        let (lines, pace): (usize, f32) = (self.beams().len() + self.jet_count(), paces.around(self));
        self.bends.resize(lines, Vec::new());
        for k in 0..lines {
            let (from, length): (Vec2, f32) = self.line(k);
            let now: Vec<f32> =
                paces.lateness(from, length, |late: f32| self.line_angle(k, late, pace), &self.bends[k]);
            catch_up(&mut self.bends[k], &now, dt);
        }
    }

    /// How fast its beams turn, in radians a second.
    pub fn beam_spin(&self) -> f32 {
        if !self.armored() || self.stun > 0.0 || self.shifting > 0.0 || self.dizzy > 0.0 {
            return 0.0;
        }
        self.strafe * ARMOR_SPIN * (0.75 + 0.25 * self.phase as f32)
    }

    /// The way each of its beams goes from `start` away out to its end, bent where
    /// it goes through a field, as far as the first dome in its way.
    pub fn beam_paths(&self, paces: &Paces, domes: &[(Vec2, f32)], start: f32) -> Vec<Vec<Vec2>> {
        (0..self.beams().len())
            .map(|k: usize| self.line_path((paces, domes), k, start).0)
            .collect()
    }

    /// The angles its beams sweep the map at.
    pub fn beams(&self) -> &'static [f32] {
        match (self.kind, self.phase) {
            _ if !self.armored() || self.shifting > 0.0 => &[],
            (EnemyKind::Warden, 2) => &[PI - FRAC_PI_2 * 0.6, PI + FRAC_PI_2 * 0.6],
            (EnemyKind::Warden, 3) => &[PI, PI - FRAC_PI_2 * 0.9, PI + FRAC_PI_2 * 0.9],
            _ => &[PI],
        }
    }
}
