//! What a run is made of between fights: the relics, the routes and the stalls
//! of a voyage, its rules, and the start and end of each wave with the cards
//! and upgrades it pays out.

use super::*;

impl World {
    /// The relics a boss leaves the ship `pilot` to choose one of.
    pub fn relics_for(&mut self, pilot: usize) -> Vec<Relic> {
        let crew: bool = self.players.len() > 1;
        let player: &mut Player = &mut self.players[pilot];
        let (ship, held, passed): (Ship, &[Relic], &[Relic]) =
            (player.loadout.ship, &player.loadout.relics, &player.passed.1);
        let relics: Vec<Relic> = crate::run::relic::offer(ship, held, passed, crew, &mut self.rng);
        player.passed.1 = relics.clone();
        relics
    }

    /// Makes up with points for a relic that is due to whoever has every one
    /// there is for them already.
    pub fn make_up_for_relics(&mut self) {
        let crew: bool = self.players.len() > 1;
        for player in &mut self.players {
            if crate::run::relic::left(player.loadout.ship, &player.loadout.relics, crew).is_empty() {
                player.loadout.points += SPARE_RELIC;
            }
        }
    }

    /// Gives the ship `pilot` a relic, unless it has it already or it is another
    /// ship's.
    pub fn take_relic(&mut self, pilot: usize, relic: Relic) -> bool {
        let loadout: &mut Loadout = &mut self.players[pilot].loadout;
        let fits: bool = relic.ship().is_none_or(|ship: Ship| ship == loadout.ship);
        if loadout.holds(relic) || !fits {
            return false;
        }
        loadout.relics.push(relic);
        true
    }

    /// Calls in an enemy of that `kind` a little ahead of the first ship, guarded
    /// another way than its own if it is a boss and `guard` says so, and making no
    /// other move than `attack` if there is one.
    #[cfg(test)]
    pub fn summon(&mut self, kind: EnemyKind, (guard, attack): (Option<Guard>, Option<Attack>)) {
        self.guard = guard.filter(|g: &Guard| kind.guard() != Some(*g));
        let player: &Player = &self.players[0];
        let ahead: Vec2 = player.pos + from_angle(player.facing) * SUMMON_DISTANCE;
        let edge: Vec2 = crate::common::ARENA_SIZE - Vec2::splat(CELL);
        let pos: Vec2 = Vec2::new(ahead.x.clamp(CELL, edge.x), ahead.y.clamp(CELL, edge.y));
        self.spawn(kind, pos);
        self.guard = None;
        if let Some(attack) = attack.filter(|_: &Attack| kind.is_boss()) {
            for boss in self.enemies.iter_mut().filter(|e: &&mut Enemy| e.kind == kind) {
                boss.attacks = vec![attack; kind.phases() as usize];
            }
        }
    }

    /// Gets rid of every enemy and of everything that is out to hurt the ships.
    #[cfg(test)]
    pub fn clear_arena(&mut self) {
        self.enemies.clear();
        self.husks.clear();
        self.portals.clear();
        self.arrivals.queue.clear();
        self.hazards.clear();
        self.asteroids.clear();
        self.blasts.clear();
        self.bullets.retain(|b: &Bullet| b.friendly);
    }

    /// Sets course for a sector beyond known space.
    pub fn embark(&mut self, sector: Sector) {
        match &mut self.voyage {
            Some(voyage) => voyage.enter(sector),
            None => self.voyage = Some(Voyage::new(sector)),
        }
    }

    /// Whether the run is out past the campaign, beyond known space or after its
    /// last wave, where bosses are any of them, guarded and moving every which way.
    pub fn wild(&self) -> bool {
        self.wave > FINAL_WAVE || self.voyage.is_some()
    }

    /// Whether there is a way to choose, now that the boss of a sector is down.
    pub fn at_crossroads(&self) -> bool {
        self.event == WaveEvent::Boss && self.crossroads.crossing.is_none()
    }

    /// The ways on from there.
    pub fn routes(&mut self) -> [Sector; 2] {
        let number: u32 = Sector::number_of(self.wave + 1);
        let without: Option<Stop> = self.crossroads.boss_relic.then_some(Stop::Altar);
        if self.voyage.is_none() && self.wave < FINAL_WAVE {
            return Sector::stopovers(number, without, &mut self.rng);
        }
        Sector::routes(number, without, &mut self.rng)
    }

    /// Remakes the flaw of every weapon carried, at a workshop.
    pub fn rework(&mut self) {
        for pilot in 0..self.players.len() {
            let Some(quirk) = self.players[pilot].arms.quirk else {
                continue;
            };
            let others: Vec<Flaw> = Flaw::ALL.into_iter().filter(|f: &Flaw| *f != quirk.flaw).collect();
            let flaw: Flaw = others[self.rng.index(others.len())];
            self.players[pilot].arms.quirk = Some(Quirk { flaw, ..quirk });
            let pos: Vec2 = self.players[pilot].pos;
            self.fx.spawn_popup(
                pos - Vec2::Y * 40.0,
                format!("-{} BECOMES -{}", quirk.flaw.name(), flaw.name()),
                (255, 210, 80),
            );
        }
        self.cue(Cue::Pickup);
    }

    /// Takes a share of every ship's hull for good, at an altar.
    pub fn sacrifice(&mut self) {
        for pilot in 0..self.players.len() {
            let loadout: &mut Loadout = &mut self.players[pilot].loadout;
            loadout.sacrificed = (loadout.sacrificed + ALTAR_TOLL).min(ALTAR_LIMIT);
            let most: f32 = loadout.max_health();
            self.players[pilot].health = self.players[pilot].health.min(most);
            let pos: Vec2 = self.players[pilot].pos;
            self.fx.spawn_ring(pos, 140.0, (255, 90, 80));
        }
    }

    /// What a merchant has for the ship of `pilot`: cards from its deck, and a
    /// repair.
    pub fn wares(&mut self, pilot: usize) -> Vec<Ware> {
        let mut wares: Vec<Ware> = self.hand(pilot, false).into_iter().map(Ware::Card).collect();
        wares.push(Ware::Repair);
        wares
    }

    /// Buys `ware` for the ship of `pilot` with points of its tree, if it has
    /// enough. Reports whether it did.
    pub fn buy(&mut self, pilot: usize, ware: Ware) -> bool {
        let price: u32 = ware.price();
        let loadout: &mut Loadout = &mut self.players[pilot].loadout;
        if loadout.points < price {
            return false;
        }
        loadout.points -= price;
        match ware {
            Ware::Card(card) => self.play(pilot, card),
            Ware::Repair => self.heal(pilot, self.players[pilot].loadout.max_health() * REPAIR_SHARE),
        }
        true
    }

    /// What is different about the current sector.
    pub fn rules(&self) -> &[Rule] {
        self.voyage.as_ref().map_or(&[], |v: &Voyage| &v.sector.rules)
    }

    pub fn ruled_by(&self, rule: Rule) -> bool {
        self.rules().contains(&rule)
    }

    /// How far enemies have mutated a certain way.
    pub(super) fn mutated(&self, mutation: Mutation) -> f32 {
        let level: u32 = self.voyage.as_ref().map_or(0, |v: &Voyage| v.level(mutation));
        level.min(MUTATION_LIMIT) as f32
    }

    /// Jumps to a new map and begins wave `wave` there. What was left lying
    /// around comes along: health as if collected, and weapons to the ship's side.
    /// Whether the boss just beaten pays a relic, as it does about half the time.
    pub fn roll_boss_relic(&mut self) -> bool {
        self.crossroads.boss_relic = self.rng.unit() < BOSS_RELIC;
        self.crossroads.boss_relic
    }

    pub fn start_wave(&mut self, wave: u32) {
        self.crossroads.boss_relic = false;
        let heals: usize = self
            .pickups
            .iter()
            .filter(|p: &&Pickup| p.kind == PickupKind::Heal)
            .count();
        for pilot in 0..self.players.len() {
            self.heal(pilot, heals as f32 * HEAL_AMOUNT);
        }

        self.wave = wave;
        self.wave_time = 0.0;
        self.clear_timer = 0.0;
        self.arrivals.spawn_timer = SPAWN_INTERVAL * 2.0;
        self.arrivals.asteroid_timer = ASTEROID_INTERVAL * 3.0;
        self.bullets.clear();
        self.asteroids.clear();
        self.decoys.clear();
        self.wings.clear();
        self.devices.clear();
        self.echoes.clear();
        self.late.clear();
        self.blasts.clear();
        self.hazards.clear();
        self.husks.clear();
        self.fallout.clouds.clear();
        self.lashes.clear();
        self.rivets.clear();
        self.fallout.zones.clear();
        self.revivals.clear();
        self.embers.clear();
        self.hurled.clear();
        self.perils.mines.clear();

        let wild: bool = self.wild();
        let (event, mut roster): (WaveEvent, Vec<EnemyKind>) = plan_wave(wave, wild, &mut self.rng);
        let boss: Option<EnemyKind> = roster.iter().copied().find(|k: &EnemyKind| k.is_boss());
        self.guard = boss.filter(|_: &EnemyKind| wild).map(|kind: EnemyKind| self.mix(kind));
        if self.ruled_by(Rule::Swarm) {
            let common: Vec<EnemyKind> = roster.iter().copied().filter(|k: &EnemyKind| !k.is_boss()).collect();
            for _ in 0..(common.len() as f32 * SWARM_SHARE) as usize {
                roster.push(common[self.rng.index(common.len())]);
            }
        }
        let extra: usize = (roster.len() as f32 * CREW_ENEMIES * self.extra_ships()) as usize;
        let common: Vec<EnemyKind> = roster.iter().copied().filter(|k: &EnemyKind| !k.is_boss()).collect();
        for _ in 0..if common.is_empty() { 0 } else { extra } {
            roster.push(common[self.rng.index(common.len())]);
        }
        self.risk_wave = std::mem::take(&mut self.crossroads.risky);
        if self.risk_wave {
            roster.push(EnemyKind::campaign_boss(&mut self.rng));
        }
        roster.reverse();
        self.event = event;
        self.arrivals.queue = roster;
        self.crossroads.crossing = None;

        self.arena_seed = self.rng.state();
        self.arena = Self::lay_arena(self.voyage.as_ref(), &mut self.rng);
        let count: usize = self.players.len();
        for (i, player) in self.players.iter_mut().enumerate() {
            let spread: Vec2 = if count > 1 {
                from_angle(TAU * i as f32 / count as f32) * CELL
            } else {
                Vec2::ZERO
            };
            player.pos = center() + spread;
            player.vel = Vec2::ZERO;
            player.failsafe = true;
            player.hourglass = true;
        }
        self.flow = FlowField::toward(&self.arena, &self.ships());
        for pilot in 0..count {
            self.fx
                .spawn_ring(self.players[pilot].pos, 260.0, self.ship_color(pilot));
        }

        self.pickups.clear();
        self.arrivals.weapon_timer = FIRST_WEAPON_PICKUP;
        self.lay_rules();
        self.lay_event();
    }

    /// Sets up what the wave's event needs: the bounty of a hunt, or the beacon of
    /// an escort.
    pub(super) fn lay_event(&mut self) {
        self.objective.beacon = None;
        self.objective.hunt_timer = 0.0;
        match self.event {
            WaveEvent::Hunt => {
                let pos: Vec2 = self.free_spot();
                self.spawn(EnemyKind::Gorer, pos);
                if let Some(quarry) = self.enemies.last_mut() {
                    quarry.quarry = true;
                    if !quarry.elite {
                        quarry.promote();
                    }
                }
                self.objective.hunt_timer = HUNT_TIME;
            }
            WaveEvent::Escort => {
                let near: Vec2 = center() - Vec2::Y * (2.0 * CELL);
                let pos: Vec2 = if self.arena.blocked(near, BEACON_SIZE) {
                    center()
                } else {
                    near
                };
                let max: f32 = BEACON_HEALTH.0 + BEACON_HEALTH.1 * self.wave as f32;
                self.objective.beacon = Some(Beacon { pos, health: max, max });
            }
            _ => {}
        }
    }

    /// Runs what the wave's event keeps doing: a bounty getting away, and enemies
    /// wearing a beacon down.
    pub(super) fn step_event(&mut self, dt: f32) {
        if self.objective.hunt_timer > 0.0 {
            self.objective.hunt_timer -= dt;
            if self.objective.hunt_timer <= 0.0
                && let Some(index) = self.enemies.iter().position(|e: &Enemy| e.quarry)
            {
                let quarry: Enemy = self.enemies.swap_remove(index);
                self.blow_up(quarry.pos, Size::Medium, Burn::Dust, (255, 210, 80));
                self.fx.spawn_popup(quarry.pos, "ESCAPED".into(), (255, 210, 80));
                self.cue(Cue::Portal);
            }
        }

        let Some(beacon) = &mut self.objective.beacon else {
            return;
        };
        for enemy in self.enemies.iter() {
            let stats: EnemyStats = enemy.kind.stats();
            if squares_overlap(enemy.pos, stats.size, beacon.pos, BEACON_SIZE) {
                beacon.health -= stats.contact * 2.0 * dt;
            }
        }
        if beacon.health <= 0.0 {
            let pos: Vec2 = beacon.pos;
            self.objective.beacon = None;
            self.blow_up(pos, Size::Huge, Burn::Fire, (120, 200, 255));
            self.fx
                .spawn_popup(pos - Vec2::Y * 60.0, "BEACON LOST".into(), (255, 90, 80));
            self.fx.add_shake(16.0);
            self.cue(Cue::Explosion);
        }
    }

    /// Hurts the beacon of an escort by `damage`, if there is one at `pos`.
    pub(crate) fn hit_beacon(&mut self, pos: Vec2, size: f32, damage: f32) -> bool {
        match &mut self.objective.beacon {
            Some(beacon) if squares_overlap(pos, size, beacon.pos, BEACON_SIZE) => {
                beacon.health -= damage;
                true
            }
            _ => false,
        }
    }

    /// Rewards a beacon kept standing through the wave.
    pub(super) fn reward_escort(&mut self) {
        let Some(beacon) = self.objective.beacon.take() else {
            return;
        };
        let bonus: u32 = BEACON_BONUS * self.multiplier();
        self.score += bonus;
        self.fx
            .spawn_popup(beacon.pos - Vec2::Y * 60.0, format!("BEACON SAFE +{bonus}"), (120, 220, 255));
        self.fx.spawn_ring(beacon.pos, 300.0, (120, 220, 255));
        for pilot in 0..self.players.len() {
            self.heal(pilot, self.players[pilot].loadout.max_health() * BEACON_REPAIR);
        }
        self.cue(Cue::Heal);
    }

    /// The map of a wave, in known space or in the sector of `voyage`.
    pub(crate) fn lay_arena(voyage: Option<&Voyage>, rng: &mut Rng) -> Arena {
        match voyage {
            Some(voyage) => {
                let Sector { shape, .. } = voyage.sector;
                Arena::shaped(shape, Outline::Full, rng)
            }
            None => Arena::random(rng),
        }
    }

    /// Another way for a boss of that `kind` to guard itself than its own.
    fn mix(&mut self, kind: EnemyKind) -> Guard {
        let rocky: bool = self
            .voyage
            .as_ref()
            .is_none_or(|v: &Voyage| v.sector.shape != Shape::Open);
        let fits = |guard: &Guard| -> bool { guard.suits(kind, rocky) };
        let guards: Vec<Guard> = Guard::ALL.into_iter().filter(fits).collect();
        guards[self.rng.index(guards.len())]
    }

    /// Puts whatever the sector is known for on the map.
    fn lay_rules(&mut self) {
        self.perils.mine_timer = MINE_INTERVAL;
        self.perils.storm_timer = STORM_INTERVAL * 3.0;
        self.perils.hole = None;
        if self.ruled_by(Rule::BlackHole) {
            let roomy = |cell: &Vec2| -> bool { !self.arena.blocked(*cell, 3.0 * CELL) };
            let spots: Vec<Vec2> = self
                .arena
                .cells(false)
                .filter(|cell: &Vec2| (HOLE_AWAY.0..HOLE_AWAY.1).contains(&(*cell - center()).length()))
                .filter(roomy)
                .collect();
            if !spots.is_empty() {
                self.perils.hole = Some(spots[self.rng.index(spots.len())]);
            }
        }
        if self.ruled_by(Rule::Mines) {
            (0..MINES).for_each(|_: usize| self.lay_mine());
        }
    }

    /// The color of everything the ship itself gives off.
    pub fn ship_color(&self, pilot: usize) -> Rgb {
        self.players[pilot].loadout.ship.stats().color
    }

    /// Whether the wave just cleared is the one that wins the game.
    pub fn victorious(&self) -> bool {
        self.voyage.is_none() && self.wave == FINAL_WAVE && self.wave_cleared()
    }

    /// Rewards the wave just cleared, bringing back every wreck first.
    pub fn finish_wave(&mut self) {
        for pilot in 0..self.players.len() {
            if self.players[pilot].absent {
                continue;
            }
            if !self.players[pilot].alive() {
                self.raise(pilot);
            }
            self.players[pilot].loadout.points += 1;
            self.heal(pilot, self.players[pilot].loadout.repair());
        }
    }

    /// Whether the wave earns cards: the one with the boss of a sector does, and
    /// one halfway there.
    pub fn earns_cards(&self) -> bool {
        self.event == WaveEvent::Boss || self.risk_wave || self.wave % BOSS_EVERY == CARD_WAVE
    }

    /// The cards to choose from after the wave just cleared. Beyond known space a
    /// boss always leaves an ascension among them.
    pub fn deal(&mut self, pilot: usize) -> Vec<Card> {
        let boss: bool = self.event == WaveEvent::Boss || self.risk_wave;
        self.hand(pilot, self.voyage.is_some() && boss)
    }

    fn hand(&mut self, pilot: usize, ascends: bool) -> Vec<Card> {
        let best: Tier = self.voyage.as_ref().map_or(Tier::Void, |v: &Voyage| v.sector.prize);
        let prize: Option<Tier> = match self.event {
            _ if self.risk_wave => Some(Tier::Void),
            WaveEvent::Boss => Some(best),
            _ => None,
        };
        let player: &mut Player = &mut self.players[pilot];
        let hand: Vec<Card> = deck::deal(
            &player.loadout,
            player.arms.special,
            prize,
            &player.passed.0,
            ascends,
            &mut self.rng,
        );
        player.passed.0 = hand.clone();
        hand
    }

    /// Plays one of them.
    pub fn play(&mut self, pilot: usize, card: Card) {
        let before: f32 = self.players[pilot].loadout.max_health();
        self.players[pilot].loadout.play(card);
        self.heal(pilot, self.players[pilot].loadout.max_health() - before);
        self.players[pilot].passed.0.retain(|c: &Card| *c != card);
        if card == Card::Repair {
            self.heal(pilot, self.players[pilot].loadout.max_health() * CARD_REPAIR);
        }
    }

    /// Spends a point on `upgrade`, and reports whether that was possible.
    pub fn take_upgrade(&mut self, pilot: usize, upgrade: Upgrade) -> bool {
        let before: f32 = self.players[pilot].loadout.max_health();
        let taken: bool = self.players[pilot].loadout.take(upgrade);
        self.heal(pilot, self.players[pilot].loadout.max_health() - before);
        taken
    }

    /// Whether every enemy of the wave is dead and the dust has settled.
    pub fn wave_cleared(&self) -> bool {
        self.clear_timer >= WAVE_CLEAR_DELAY
    }

    /// How long ago the last enemy died, ahead of [`wave_cleared`](Self::wave_cleared),
    /// or zero.
    pub fn clear_time(&self) -> f32 {
        self.clear_timer
    }

    pub(super) fn wave_clearing(&self) -> bool {
        self.clear_timer > 0.0
    }
}
