//! The bullets, each weapon's drawn its own way, and the rivets.

use super::*;

/// Enemy shots faster than this are drawn as streaks rather than balls.
const TRACER_SPEED: f32 = 800.0;

/// The ship's own pulse laser fires two bolts side by side. Smaller shots, such as
/// its drones', are single.
const TWIN_SIZE: f32 = 9.0;

/// A scatter cannon's pellets are no bigger than this, and its slugs are.
const SLUG_SIZE: f32 = 12.0;

pub(super) fn heading(bullet: &Bullet) -> f32 {
    bullet.vel.y.atan2(bullet.vel.x)
}

/// Whether it is the hourglass a debt of time is thrown in.
pub(super) fn is_debt(bullet: &Bullet) -> bool {
    bullet.friendly && bullet.charged && bullet.weapon == WeaponType::Echo
}

pub(super) fn is_missile(bullet: &Bullet) -> bool {
    bullet.friendly && bullet.weapon == WeaponType::Missiles
}

/// Draws where an enemy shot held back by a field was a moment ago, a dim smear
/// behind it that never looks like another shot.
pub(super) fn draw_lag(canvas: &mut Canvas, art: &Art, bullet: &Bullet) {
    let smear: Color = opaque(bullet.color()).lerp(Color::rgb(0.4, 0.2, 1.0), 0.75);
    let back: Vec2 = bullet.vel.normalise();
    for k in 1..4 {
        let pos: Vec2 = bullet.pos - back * (k as f32 * 8.0);
        let scale: f32 = bullet.size / ENEMY_BULLET_SIZE * (0.42 - 0.07 * k as f32);
        draw_glow(canvas, art, pos, scale, smear.with_alpha(0.5 - 0.12 * k as f32));
    }
}

/// Draws the light a bullet gives off, which for most is all there is to it.
pub(super) fn draw_bullet(canvas: &mut Canvas, art: &Art, bullet: &Bullet, time: f32) {
    let color: Color = opaque(bullet.color());
    let speed: f32 = bullet.vel.length();
    let dir: Vec2 = bullet.vel.normalise();
    let time: f32 = if bullet.friendly {
        time
    } else {
        bullet.max_life - bullet.life
    };
    let pulse: f32 = (time * 14.0 + bullet.pos.x * 0.05).sin();

    if !bullet.friendly {
        if speed > TRACER_SPEED {
            canvas.bolt(bullet.pos, dir, 66.0, 2.0 * PIXEL, color);
        } else {
            let scale: f32 = bullet.size / ENEMY_BULLET_SIZE;
            draw_orb(canvas, art, bullet.pos, scale * (0.9 + 0.15 * pulse), color);
        }
        return;
    }

    match bullet.weapon {
        _ if bullet.well => {
            draw_glow(canvas, art, bullet.pos, 2.0, color.with_alpha(0.3));
            canvas.sized(art.portal(time * 2.0), bullet.pos, PORTAL_SIZE, color);
        }
        WeaponType::Flare if bullet.charged => draw_fireball(canvas, art, bullet, time),
        WeaponType::Flare => {
            let spent: f32 = 1.0 - bullet.life / bullet.max_life;
            canvas.sized(
                art.fire(spent, bullet.chills),
                bullet.pos,
                FIRE_SIZE * bullet.size / 18.0 * (1.0 + 0.1 * pulse),
                Color::WHITE,
            );
        }
        WeaponType::Missiles => {
            let flame: f32 = 15.0 + 6.0 * pulse;
            let nozzle: Vec2 = bullet.pos - dir * 15.0;
            canvas.bolt(nozzle - dir * flame, -dir, flame, 2.0 * PIXEL, Color::rgb(1.0, 0.4, 0.08));
            draw_glow(canvas, art, nozzle, 0.4, color.with_alpha(0.5));
        }
        WeaponType::Railgun => {
            let length: f32 = if bullet.charged { 210.0 } else { 105.0 };
            let thickness: f32 = if bullet.charged { bullet.size } else { 3.0 * PIXEL };
            canvas.bolt(bullet.pos, dir, length, thickness, color);
            draw_glow(canvas, art, bullet.pos, 0.2 + thickness / 60.0, color.with_alpha(0.4));
        }
        WeaponType::Hammer if bullet.charged => draw_shockwave(canvas, art, bullet),
        WeaponType::Needle if bullet.charged => draw_blade(canvas, art, bullet, time),
        _ if is_debt(bullet) => {
            draw_glow(canvas, art, bullet.pos, 0.9, color.with_alpha(0.4));
            for k in 1..6 {
                let back: Vec2 = bullet.pos - dir * (k as f32 * 13.0);
                let swing: f32 = (time * 18.0 - k as f32).sin() * 5.0;
                let grain: Vec2 = back + Vec2::new(-dir.y, dir.x) * swing;
                canvas.square(grain, PIXEL * 1.6, opaque(GOLD).with_alpha(1.0 - k as f32 / 6.0));
            }
        }
        WeaponType::Disc if bullet.charged => {
            let side: Vec2 = Vec2::new(-dir.y, dir.x) * (bullet.size * 0.62);
            let thick: Vec2 = dir * (bullet.size * 0.22);
            draw_glow(canvas, art, bullet.pos, 0.9, color.with_alpha(0.4));
            canvas.line(
                bullet.pos - side,
                bullet.pos + side,
                bullet.size * 0.44,
                color.lerp(Color::BLACK, 0.4),
            );
            canvas.line(bullet.pos - side + thick, bullet.pos + side + thick, 2.0 * PIXEL, Color::WHITE);
            canvas.line(bullet.pos - side - thick, bullet.pos + side - thick, PIXEL, color);
            canvas.square(bullet.pos + thick * 0.2, 2.0 * PIXEL, Color::WHITE);
        }
        WeaponType::Tongue if bullet.charged => {
            let side: Vec2 = Vec2::new(-dir.y, dir.x);
            let long: f32 = bullet.size * 3.4;
            draw_glow(canvas, art, bullet.pos, 1.1, color.with_alpha(0.45));
            canvas.bolt(bullet.pos + dir * 12.0, dir, long, bullet.size * 0.3, color);
            for out in [side, -side] {
                let tip: Vec2 = bullet.pos + dir * 18.0;
                canvas.line(
                    tip,
                    tip - dir * (bullet.size * 0.9) + out * (bullet.size * 0.7),
                    3.0 * PIXEL,
                    Color::WHITE,
                );
            }
        }
        _ if bullet.charged => draw_comet(canvas, art, bullet, time),
        WeaponType::Hammer => {
            let side: Vec2 = Vec2::new(-dir.y, dir.x) * (bullet.size * 0.6);
            draw_glow(canvas, art, bullet.pos, 0.6, color.with_alpha(0.4));
            canvas.bolt(bullet.pos, dir, bullet.size * 2.6, bullet.size * 0.9, color);
            canvas.line(bullet.pos - side, bullet.pos + side, 3.0 * PIXEL, Color::WHITE);
        }
        WeaponType::Needle => canvas.bolt(bullet.pos, dir, 30.0, PIXEL * 1.5, color),
        WeaponType::Disc => draw_disc(canvas, art, bullet, (color, time)),
        WeaponType::Rivet => {
            let side: Vec2 = Vec2::new(-dir.y, dir.x) * (1.5 * PIXEL);
            canvas.line(bullet.pos - dir * 9.0, bullet.pos, 2.0 * PIXEL, color.lerp(Color::BLACK, 0.3));
            canvas.line(bullet.pos - side, bullet.pos + side, 2.0 * PIXEL, Color::WHITE);
            if bullet.back {
                draw_glow(canvas, art, bullet.pos, 0.4, color.with_alpha(0.5));
            }
        }
        WeaponType::Tongue => {
            let side: Vec2 = Vec2::new(-dir.y, dir.x);
            draw_glow(canvas, art, bullet.pos, 0.5, color.with_alpha(0.4));
            canvas.bolt(bullet.pos, dir, 48.0, 2.0 * PIXEL, color);
            for (back, reach) in [(0.0, 9.0), (33.0, 7.0)] {
                for out in [side, -side] {
                    let root: Vec2 = bullet.pos - dir * back;
                    canvas.line(root, root - dir * 9.0 + out * reach, PIXEL, color);
                }
            }
        }
        WeaponType::Echo => {
            draw_glow(canvas, art, bullet.pos, 0.3, color.with_alpha(0.3));
            for (back, bow, alpha) in [(0.0, 12.0, 1.0), (12.0, 8.0, 0.4)] {
                for k in -3..=3 {
                    let turn: f32 = k as f32 * 0.36;
                    let spot: Vec2 = bullet.pos - dir * (back + bow) + from_angle(heading(bullet) + turn) * bow;
                    let tone: Color = if back > 0.0 {
                        color
                    } else {
                        color.lerp(Color::WHITE, 0.6)
                    };
                    canvas.square(spot, PIXEL, tone.with_alpha(alpha * (1.0 - turn.abs() * 0.5)));
                }
            }
        }
        WeaponType::Plasma => {
            draw_glow(canvas, art, bullet.pos, 0.6, color.with_alpha(0.4));
            draw_orb(canvas, art, bullet.pos, 1.1 + 0.15 * pulse, color);
            for i in 0..2 {
                let spot: Vec2 = from_angle(time * 14.0 + PI * i as f32) * 15.0;
                canvas.square(bullet.pos + spot, PIXEL, Color::WHITE);
            }
        }
        WeaponType::Scatter if bullet.size > SLUG_SIZE => {
            draw_glow(canvas, art, bullet.pos, 0.6, color.with_alpha(0.4));
            canvas.image(art.slug(heading(bullet)), bullet.pos, 1.0, Color::WHITE);
            canvas.line(bullet.pos, bullet.pos - dir * 54.0, 2.0 * PIXEL, color.with_alpha(0.5));
        }
        WeaponType::Pulse if bullet.size >= TWIN_SIZE => {
            let side: Vec2 = Vec2::new(-dir.y, dir.x) * 7.5;
            canvas.bolt(bullet.pos + side, dir, 42.0, 2.0 * PIXEL, color);
            canvas.bolt(bullet.pos - side, dir, 42.0, 2.0 * PIXEL, color);
        }
        _ => canvas.bolt(bullet.pos, dir, 27.0, 2.0 * PIXEL, color),
    }
}

/// Draws the rivets driven into enemies, walls and the ground, studs glinting now
/// and then, glowing if hot, blinking as they are about to give way, and the
/// wires sparking between those of ships that wire them.
pub(super) fn draw_rivets(world: &World, canvas: &mut Canvas, art: &Art) {
    let time: f32 = world.time;
    canvas.blend(Blend::Additive);
    for (from, to, owner) in world.wires() {
        let color: Color = opaque(world.ship_color(owner)).lerp(Color::WHITE, 0.4);
        let (along, side): (Vec2, Vec2) = (to - from, (to - from).normalise());
        let side: Vec2 = Vec2::new(-side.y, side.x);
        let mut last: Vec2 = from;
        for k in 1..=6 {
            let jitter: f32 = (time * 40.0 + k as f32 * 2.3 + from.x).sin() * 4.0 * if k == 6 { 0.0 } else { 1.0 };
            let next: Vec2 = from + along * (k as f32 / 6.0) + side * jitter;
            canvas.line(last, next, PIXEL, color.with_alpha(0.75));
            last = next;
        }
    }
    canvas.blend(Blend::Alpha);
    let steel: Color = opaque(WeaponType::Rivet.color()).lerp(Color::rgb(0.7, 0.75, 0.8), 0.6);
    for rivet in &world.rivets {
        if rivet.life < 1.0 && (rivet.life * 10.0).fract() < 0.5 {
            continue;
        }
        let hot: bool = world.players[rivet.owner].loadout.has(Upgrade::HotRivets);
        if hot {
            draw_glow(canvas, art, rivet.pos, 0.35, Color::rgba(1.0, 0.45, 0.1, 0.6));
        }
        let head: Color = if hot { Color::rgb(1.0, 0.6, 0.25) } else { steel };
        canvas.square(rivet.pos, 3.0 * PIXEL, head.lerp(Color::BLACK, 0.45));
        canvas.square(rivet.pos, 2.0 * PIXEL, head);
        let glint: bool = (time * 0.7 + rivet.pos.x * 0.013).fract() < 0.08;
        if glint {
            canvas.square(rivet.pos - Vec2::splat(PIXEL * 0.5), PIXEL, Color::WHITE);
        }
    }
}

/// Draws a shield disc spinning on its way, faster and throwing sparks while
/// it grinds a foe.
pub(super) fn draw_disc(canvas: &mut Canvas, art: &Art, disc: &Bullet, (color, time): (Color, f32)) {
    let radius: f32 = disc.size / 2.0;
    let grinding: bool = disc.grind > 0.0;
    let spin: f32 = time * if grinding { 34.0 } else { 15.0 };
    draw_glow(canvas, art, disc.pos, 0.45, color.with_alpha(0.35));
    canvas.disc(disc.pos, radius, color.lerp(Color::BLACK, 0.5));
    canvas.ring(disc.pos, radius, color);
    canvas.ring(disc.pos, radius * 0.5, color.with_alpha(0.7));
    for k in 0..3 {
        let out: Vec2 = from_angle(spin + TAU * k as f32 / 3.0);
        canvas.line(
            disc.pos + out * (radius * 0.5),
            disc.pos + out * radius,
            2.0 * PIXEL,
            Color::WHITE,
        );
    }
    canvas.square(disc.pos, 2.0 * PIXEL, Color::WHITE);
    if grinding {
        for k in 0..4 {
            let fly: f32 = ((time * 7.0 + k as f32 * 0.29).fract()) * 18.0;
            let way: Vec2 = from_angle(spin * 0.5 + k as f32 * 1.9);
            canvas.square(
                disc.pos + way * (radius + fly),
                PIXEL,
                Color::rgb(1.0, 0.9, 0.6).with_alpha(1.0 - fly / 18.0),
            );
        }
    }
}

/// Draws the pulse laser's charged shot: a spearhead of energy pushing shockwaves
/// ahead of it, with two strands twisting around its wake.
fn draw_comet(canvas: &mut Canvas, art: &Art, bullet: &Bullet, time: f32) {
    const STRANDS: usize = 14;

    let size: f32 = bullet.size;
    let color: Color = opaque(bullet.color());
    let dir: Vec2 = bullet.vel.normalise();
    let side: Vec2 = Vec2::new(-dir.y, dir.x);
    let tip: Vec2 = bullet.pos + dir * (size * 0.5);

    draw_glow(canvas, art, bullet.pos, size / 38.0, color.with_alpha(0.3));
    for i in 0..STRANDS {
        let spent: f32 = i as f32 / STRANDS as f32;
        let twist: f32 = (time * 26.0 - i as f32 * 0.8).sin() * size * (0.25 + 0.45 * spent);
        let along: Vec2 = bullet.pos - dir * (spent * size * 3.4);
        let dot: f32 = size * 0.3 * (1.0 - spent);
        canvas.square(along + side * twist, dot, Color::WHITE.with_alpha(1.0 - spent));
        canvas.square(along - side * twist, dot, color.with_alpha(1.0 - spent));
    }

    canvas.bolt(tip, dir, size * 2.4, size * 0.6, color.with_alpha(0.8));
    for wave in 0..3 {
        let drift: f32 = (time * 5.0 + wave as f32 / 3.0).fract();
        let apex: Vec2 = tip + dir * (size * (0.7 - drift * 1.6));
        let reach: f32 = size * (0.4 + drift * 0.6);
        let fading: Color = color.with_alpha(1.0 - drift);
        canvas.line(apex, apex - dir * reach + side * reach, 2.0 * PIXEL, fading);
        canvas.line(apex, apex - dir * reach - side * reach, 2.0 * PIXEL, fading);
    }
}

/// Draws a stretch of the hammer's charged shot: a wall of air, three deep.
fn draw_shockwave(canvas: &mut Canvas, art: &Art, bullet: &Bullet) {
    let dir: Vec2 = bullet.vel.normalise();
    let side: Vec2 = Vec2::new(-dir.y, dir.x) * (bullet.size * (1.4 + (1.0 - bullet.life / bullet.max_life) * 1.4));
    let color: Color = opaque(bullet.color());
    let left: f32 = (bullet.life / bullet.max_life).clamp(0.0, 1.0);

    draw_glow(canvas, art, bullet.pos, 1.1, color.with_alpha(0.25 * left));
    for (wall, (thickness, alpha)) in [(15.0, 1.0), (9.0, 0.6), (6.0, 0.3)].into_iter().enumerate() {
        let center: Vec2 = bullet.pos - dir * (wall as f32 * 18.0);
        let tone: Color = if wall == 0 { Color::WHITE } else { color };
        canvas.line(center - side, center + side, thickness, tone.with_alpha(alpha * left.sqrt()));
    }
}

/// Draws one of the needlers' charged shots: a spinning four-pointed blade.
fn draw_blade(canvas: &mut Canvas, art: &Art, bullet: &Bullet, time: f32) {
    let color: Color = opaque(bullet.color());
    if bullet.orbit > 0.0 {
        const WAKE: usize = 12;
        let out: Vec2 = Vec2::new(bullet.vel.y, -bullet.vel.x).normalise();
        let (middle, angle): (Vec2, f32) = (bullet.pos - out * DANCE_REACH, out.y.atan2(out.x));
        for k in 0..WAKE {
            let gone: f32 = k as f32 / WAKE as f32;
            let at = |step: usize| -> Vec2 { middle + from_angle(angle - step as f32 * 0.11) * DANCE_REACH };
            let tone: Color = Color::WHITE.lerp(color, (gone * 2.5).min(1.0));
            canvas.line(
                at(k),
                at(k + 1),
                PIXEL * (5.0 - 4.0 * gone),
                tone.with_alpha(0.75 * (1.0 - gone)),
            );
        }
    }
    draw_glow(canvas, art, bullet.pos, 0.9, color.with_alpha(0.4));
    for point in 0..4 {
        let spin: f32 = time * 24.0 + PI / 2.0 * point as f32;
        let tip: Vec2 = bullet.pos + from_angle(spin) * (bullet.size * 1.3);
        canvas.bolt(tip, from_angle(spin), bullet.size * 1.3, bullet.size * 0.4, color);
        let trail: Vec2 = bullet.pos + from_angle(spin - 0.5) * (bullet.size * 1.2);
        canvas.square(trail, 2.0 * PIXEL, color.with_alpha(0.6));
    }
}

/// Draws the solar flare's charged shot: a head of white fire dragging the
/// rest of its flames behind.
fn draw_fireball(canvas: &mut Canvas, art: &Art, bullet: &Bullet, time: f32) {
    const FLAMES: usize = 9;

    let dir: Vec2 = bullet.vel.normalise();
    let side: Vec2 = Vec2::new(-dir.y, dir.x);
    let scale: f32 = bullet.size / 18.0;
    draw_glow(canvas, art, bullet.pos, scale * 0.8, opaque(bullet.color()).with_alpha(0.3));

    for i in (0..FLAMES).rev() {
        let spent: f32 = i as f32 / FLAMES as f32;
        let sway: f32 = (time * 20.0 - i as f32 * 1.2).sin() * 9.0 * spent;
        let pos: Vec2 = bullet.pos - dir * (spent * bullet.size * 3.0) + side * sway;
        canvas.sized(
            art.fire(spent, bullet.chills),
            pos,
            FIRE_SIZE * scale * (1.0 - spent * 0.55),
            Color::WHITE.with_alpha(0.75),
        );
    }

    for i in 0..4 {
        let angle: f32 = time * 11.0 + PI / 2.0 * i as f32;
        let ember: Vec2 = from_angle(angle) * (bullet.size * 0.8);
        canvas.square(bullet.pos + ember, 2.0 * PIXEL, Color::rgb(1.0, 0.7, 0.2));
    }
}
