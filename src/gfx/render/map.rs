//! What is on the map besides ships and enemies: pickups, a beacon, a black hole, and
//! the warnings of what is about to hit it.

use super::*;

/// Draws the beacon of an escort: a glowing core, pulsing rings, and how much is
/// left of it.
pub(super) fn draw_beacon(canvas: &mut Canvas, art: &Art, beacon: &Beacon, time: f32) {
    const CORE: Color = Color::rgb(0.47, 0.86, 1.0);
    let left: f32 = (beacon.health / beacon.max).clamp(0.0, 1.0);
    let pulse: f32 = (time * 1.5).fract();
    canvas.blend(Blend::Additive);
    canvas.halo(&art.glow, beacon.pos, GLOW_SIZE * 1.7, CORE.with_alpha(0.38), (time, 0.0));
    canvas.ring(
        beacon.pos,
        BEACON_SIZE * (0.8 + 1.6 * pulse),
        CORE.with_alpha(0.6 * (1.0 - pulse)),
    );
    canvas.blend(Blend::Alpha);
    canvas.disc(beacon.pos, BEACON_SIZE * 0.55, Color::rgb(0.1, 0.16, 0.26));
    canvas.disc(
        beacon.pos,
        BEACON_SIZE * 0.35,
        CORE.lerp(Color::WHITE, 0.3 + 0.3 * (time * 4.0).sin()),
    );
    canvas.ring(beacon.pos, BEACON_SIZE * 0.55, CORE);
    let bar: Vec2 = Vec2::new(BEACON_SIZE * 1.4, 2.0 * PIXEL);
    let corner: Vec2 = snapped(beacon.pos - Vec2::new(bar.x / 2.0, BEACON_SIZE * 0.9));
    let color: Color = if left > 0.35 { CORE } else { opaque(RED) };
    canvas.bar(corner, bar, left, color);
}

/// Draws a black hole, and what it draws in from all around.
pub(super) fn draw_hole(canvas: &mut Canvas, art: &Art, hole: Vec2, (time, clocks): (f32, &Clocks)) {
    let time: f32 = clocks.at(hole, time);
    canvas.blend(Blend::Additive);
    canvas.halo(&art.glow, hole, GLOW_SIZE * 2.8, Color::rgba(0.4, 0.1, 0.9, 0.45), (time, 0.0));
    for i in 0..HOLE_SPECKS {
        let own: f32 = clocks.specks.get(i).copied().unwrap_or(time * HOLE_FALL);
        let (spot, fallen): (Vec2, f32) = speck(i, own);
        canvas.square(hole + spot, 2.0 * PIXEL, Color::rgba(0.6, 0.3, 1.0, fallen));
    }
    canvas.blend(Blend::Alpha);
    canvas.image(art.hole(time), hole, 1.0, Color::WHITE);
}

/// Draws what is about to happen: enemies coming through portals, asteroids
/// falling, and gazers and rammers taking aim.
pub(super) fn draw_warnings(world: &World, canvas: &mut Canvas, (art, clocks): (&Art, &Clocks)) {
    for portal in &world.portals {
        let progress: f32 = 1.0 - portal.timer / SPAWN_WARNING;
        let color: Color = opaque(portal.kind.stats().color);
        let scale: f32 = if portal.kind.is_boss() { 2.0 } else { 1.0 } * (0.3 + 0.7 * progress);
        draw_glow(canvas, art, portal.pos, scale * 1.4, color.with_alpha(0.5 * progress));
        canvas.sized(art.portal(progress), portal.pos, PORTAL_SIZE * scale, color);
    }

    for asteroid in &world.asteroids {
        let left: f32 = (asteroid.timer / ASTEROID_WARNING).clamp(0.0, 1.0);
        let reach: f32 = BLAST_RADIUS * 0.8;
        canvas.ring(asteroid.pos, reach, Color::rgba(1.0, 0.3, 0.1, 0.6));
        canvas.ring(asteroid.pos, reach * left, Color::rgba(1.0, 0.6, 0.2, 0.9));
        draw_asteroid_trail(canvas, art, asteroid, clocks.at(asteroid.pos, world.time));
    }

    for hazard in &world.hazards {
        let left: f32 = (hazard.timer / hazard.lead).clamp(0.0, 1.0);
        let color: Color = match hazard.strike {
            Strike::Bolt => Color::rgb(0.5, 0.7, 1.0),
            Strike::Rift => Color::rgb(0.67, 0.35, 1.0),
            Strike::Exhaust => Color::rgb(1.0, 0.45, 0.12),
        };
        draw_glow(
            canvas,
            art,
            hazard.pos,
            hazard.radius / 50.0,
            color.with_alpha(0.35 * (1.0 - left)),
        );
        canvas.ring(hazard.pos, hazard.radius, color.with_alpha(0.55));
        canvas.ring(hazard.pos, hazard.radius * left, color.with_alpha(0.9));
    }

    for enemy in world.enemies.iter().filter(|e: &&Enemy| e.kind.is_boss()) {
        let Some(cast) = enemy.cast.filter(|c: &Cast| c.attack == Attack::Slam) else {
            continue;
        };
        let locked: bool = cast.charge() >= SLAM_LOCK;
        let blink: f32 = if locked {
            0.85
        } else {
            0.35 + 0.35 * (clocks.enemy(enemy, world.time) * 16.0).sin().abs()
        };
        let color: Color = if locked { opaque(RED) } else { Color::WHITE };
        let left: f32 = 1.0 - (cast.charge() / SLAM_LOCK).min(1.0);
        canvas.ring(enemy.mark, SLAM_RADIUS, color.with_alpha(blink));
        canvas.ring(enemy.mark, SLAM_RADIUS * (0.2 + 0.8 * left), color.with_alpha(0.9));
    }

    for enemy in &world.enemies {
        if let Mode::Windup(left) = enemy.mode {
            let reach: f32 = if enemy.kind == EnemyKind::Gazer { 900.0 } else { 320.0 };
            let end: Vec2 = if enemy.kind.is_boss() {
                enemy.pos + enemy.aim * reach
            } else {
                world.arena.raycast(enemy.pos, enemy.aim, reach)
            };
            let blink: f32 = if (left * 14.0).fract() < 0.5 { 0.25 } else { 0.6 };
            canvas.line(enemy.pos, end, PIXEL, opaque(HOSTILE_COLOR).with_alpha(blink));
        }
    }
}

/// Draws the fire trailing an asteroid: white-hot at the rock, then yellow, orange
/// and a dying red, licking from side to side as it thins out.
fn draw_asteroid_trail(canvas: &mut Canvas, art: &Art, asteroid: &Asteroid, time: f32) {
    const FLAMES: [Color; 4] = [
        Color::rgb(1.0, 0.85, 0.5),
        Color::rgb(1.0, 0.5, 0.08),
        Color::rgb(0.85, 0.16, 0.02),
        Color::rgb(0.3, 0.03, 0.02),
    ];
    const LENGTH: usize = 26;

    let rock: Vec2 = asteroid.in_flight();
    let side: Vec2 = Vec2::new(-Asteroid::TRAIL.y, Asteroid::TRAIL.x);
    draw_glow(canvas, art, rock, 1.1, FLAMES[1].with_alpha(0.5));

    for i in 0..LENGTH {
        let spent: f32 = i as f32 / LENGTH as f32;
        let color: Color = FLAMES[(spent * FLAMES.len() as f32) as usize];
        let lick: f32 = (time * 22.0 - i as f32 * 0.9).sin() * spent * 10.0;
        let flicker: f32 = 0.8 + 0.2 * (time * 40.0 + i as f32 * 2.3).sin();
        let center: Vec2 = rock + Asteroid::TRAIL * (6.0 + i as f32 * 6.0) + side * lick;
        canvas.square(
            center,
            42.0 * (1.0 - spent) * flicker,
            color.with_alpha(0.55 * (1.0 - spent * 0.6)),
        );

        if i % 4 == 2 {
            let stray: f32 = (i as f32 * 7.7).sin() * 18.0 * (1.2 - spent);
            canvas.square(center + side * stray, 2.0 * PIXEL * (1.0 - spent * 0.5), color);
        }
    }
}

pub(super) fn draw_pickup(world: &World, canvas: &mut Canvas, art: &Art, pickup: &Pickup) {
    let expiring: bool = pickup.life < 3.0 && (pickup.life * 8.0).fract() < 0.4;
    if expiring {
        return;
    }

    let phase: f32 = world.time * 4.0 + pickup.pos.x;
    let bob: Vec2 = Vec2::Y * (phase.sin() * 2.0 * PIXEL);
    let color: Color = opaque(pickup.color());

    canvas.blend(Blend::Additive);
    canvas.halo(
        &art.glow,
        pickup.pos + bob,
        GLOW_SIZE,
        color.with_alpha(0.32),
        (world.time, pickup.pos.x),
    );
    for i in 0..2 {
        let spot: Vec2 = from_angle(phase * 0.6 + PI * i as f32) * 39.0;
        canvas.square(pickup.pos + bob + spot, PIXEL, color);
    }
    canvas.blend(Blend::Alpha);
    canvas.image(art.pickup(pickup.kind), pickup.pos + bob, 1.0, Color::WHITE);
    if let Some(quirk) = pickup.quirk {
        draw_badge(canvas, art, quirk.perk, pickup.pos + bob + BADGE_CORNER);
        for (line, (label, color)) in quirk.labels().iter().zip([GREEN, RED]).enumerate() {
            let y: f32 = pickup.pos.y + 42.0 + line as f32 * 15.0;
            canvas.text_centered(label, pickup.pos.x, y, Style::Fine, opaque(color));
        }
    }
}
