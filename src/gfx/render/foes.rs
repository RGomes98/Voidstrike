//! The enemies and bosses: their bodies, what guards them and what ails them.

use super::*;

/// How often crawling enemies take a step, in seconds.
const STEP_TIME: f32 = 0.2;

/// Draws a leviathan's body, from the sting of its tail up to its neck, each
/// stretch thinner than the one before and lights pulsing down it in a wave. Its
/// body is gone into the void where it dove, while it is down there.
fn draw_body(canvas: &mut Canvas, art: &Art, enemy: &Enemy, time: f32) {
    let diving: bool = enemy.airborne();
    let count: usize = enemy.trail.len();
    for (k, piece) in enemy.trail.iter().enumerate().rev() {
        if diving && (*piece - enemy.burrow).length() < 40.0 {
            continue;
        }
        let ahead: Vec2 = if k == 0 { enemy.pos } else { enemy.trail[k - 1] };
        let angle: f32 = (ahead - *piece).y.atan2((ahead - *piece).x);
        let thinness: usize = if k + 1 == count { 3 } else { 3 * k / count.max(1) };
        let sprite: &Sprite = art.serpent_body(thinness, angle);
        canvas.image(sprite, *piece, 1.0, Color::WHITE);
        let pulse: f32 = 0.5 + 0.5 * (time * 5.0 - k as f32 * 0.7).sin();
        canvas.blend(Blend::Additive);
        draw_glow(canvas, art, *piece, 0.5, Color::rgba(0.45, 1.0, 0.95, 0.45 * pulse));
        if enemy.flash > 0.0 && k + 1 == count {
            canvas.image(sprite, *piece, 1.0, Color::WHITE);
        }
        canvas.blend(Blend::Alpha);
    }
}

/// Draws a leviathan's head, turned the way it goes, its jaws gaping as it
/// readies a move and roaring as it breathes; and while it dives, the hole it
/// went down into closing and the one it will come up out of opening.
fn draw_serpent(canvas: &mut Canvas, art: &Art, enemy: &Enemy, time: f32) {
    let color: Color = opaque(enemy.kind.stats().color);
    if let Some(cast) = enemy.cast.filter(|c: &Cast| c.attack == Attack::Dive) {
        let (going, coming): (f32, f32) = if cast.active {
            (1.0 - cast.progress() * 2.5, (cast.progress() - 0.4) / 0.6)
        } else {
            (cast.charge(), 0.0)
        };
        for (spot, open) in [(enemy.burrow, going), (enemy.mark, coming)] {
            if open > 0.0 {
                let open: f32 = open.min(1.0);
                canvas.blend(Blend::Additive);
                draw_glow(canvas, art, spot, 2.5 * open, color.with_alpha(0.5 * open));
                canvas.blend(Blend::Alpha);
                canvas.sized(art.portal(time * 1.5), spot, PORTAL_SIZE * 2.4 * open, color);
            }
        }
        if cast.active {
            return;
        }
    }
    let neck: Vec2 = enemy.trail.first().copied().unwrap_or(enemy.pos - Vec2::Y);
    let angle: f32 = match enemy.jets().first() {
        Some(&(_, breath)) => breath,
        None => (enemy.pos - neck).y.atan2((enemy.pos - neck).x),
    };
    let gaping: usize = match enemy.cast {
        Some(cast) if cast.attack == Attack::Breath && cast.active => 2,
        Some(_) => 1,
        None if (time * 0.4 + enemy.id as f32 * 0.3).fract() < 0.08 => 1,
        None => 0,
    };
    let head: &Sprite = art.serpent_head(gaping, angle);
    canvas.image(head, enemy.pos, 1.0, Color::WHITE);
    if enemy.flash > 0.0 {
        canvas.blend(Blend::Additive);
        canvas.image(head, enemy.pos, 1.0, Color::WHITE);
        canvas.blend(Blend::Alpha);
    }
}

/// Draws a boss leaping, or thrown back off a dome, `height` up: drawn bigger the
/// higher it is, over a shadow on the ground that shrinks as it rises.
fn draw_leap(canvas: &mut Canvas, enemy: &Enemy, (sprite, tint): (&Sprite, Color), height: f32) {
    let size: f32 = enemy.kind.stats().size;
    let up: f32 = height / LEAP_HEIGHT;
    let ground: Vec2 = enemy.pos + Vec2::Y * (size * 0.3);
    canvas.disc(
        ground,
        size * 0.55 * (1.0 - 0.45 * up),
        Color::rgba(0.0, 0.0, 0.0, 0.5 - 0.25 * up),
    );
    let grown: f32 = if up > 0.35 { 2.0 } else { 1.0 };
    let feet: Vec2 = enemy.pos + Vec2::Y * (sprite.size.y / 2.0 - height);
    canvas.image(sprite, feet - Vec2::Y * (sprite.size.y * grown / 2.0), grown, tint);
}

/// Draws twins bound to each other, and where one that went down is coming back.
pub(super) fn draw_twins(world: &World, canvas: &mut Canvas) {
    let color: Color = opaque(EnemyKind::Twin.stats().color);
    let twins: Vec<Vec2> = world
        .enemies
        .iter()
        .filter(|e: &&Enemy| e.kind == EnemyKind::Twin)
        .map(|e: &Enemy| e.pos)
        .collect();
    for pair in twins.windows(2) {
        let pulse: f32 = 0.35 + 0.25 * (world.time * 6.0).sin();
        canvas.line(pair[0], pair[1], 2.0 * PIXEL, color.with_alpha(pulse));
    }
    for revival in &world.revivals {
        let left: f32 = (revival.timer / TWIN_REVIVAL).clamp(0.0, 1.0);
        canvas.ring(revival.pos, 90.0, color.with_alpha(0.4));
        canvas.ring(revival.pos, 90.0 * left, color.with_alpha(0.9));
        if let Some(twin) = twins.first() {
            canvas.line(*twin, revival.pos, PIXEL, color.with_alpha(0.25));
        }
    }
}

/// Draws the mirror a boss turns towards the ships, glinting.
fn draw_mirror(canvas: &mut Canvas, boss: &Enemy, time: f32) {
    const PANES: usize = 18;
    let radius: f32 = boss.kind.stats().size * 0.85;
    for i in 0..=PANES {
        let off: f32 = MIRROR_SPAN * (2.0 * i as f32 / PANES as f32 - 1.0);
        let dir: Vec2 = from_angle(boss.turn + off);
        let glint: f32 = 0.5 + 0.5 * (time * 4.0 - i as f32 * 0.6).sin();
        let pane: Color = Color::rgb(0.75, 0.9, 1.0).lerp(Color::WHITE, glint);
        canvas.square(boss.pos + dir * radius, 4.0 * PIXEL, pane.with_alpha(0.85));
    }
}

/// Draws the eyes of enemies, glowing in the dark.
pub(super) fn draw_eyes(world: &World, canvas: &mut Canvas) {
    canvas.blend(Blend::Additive);
    for enemy in world.enemies.iter().filter(|e: &&Enemy| !e.kind.is_rooted()) {
        let size: f32 = enemy.kind.stats().size;
        let eye: f32 = if enemy.kind.is_boss() { 4.0 } else { 2.0 } * PIXEL;
        for side in [-1.0, 1.0] {
            let spot: Vec2 = enemy.pos + Vec2::new(side * size * 0.2, -size * 0.1);
            canvas.square(spot, eye, opaque(enemy.kind.stats().color));
        }
    }
    canvas.blend(Blend::Alpha);
}

/// Draws the glow around elites and bosses, breathing in and out and flickering,
/// but not around one up in the air or down in the void.
pub(super) fn draw_auras(world: &World, canvas: &mut Canvas, art: &Art) {
    let shown = |e: &&Enemy| (e.elite || e.kind.is_boss()) && !e.airborne();
    for enemy in world.enemies.iter().filter(shown) {
        let scale: f32 = if enemy.kind.is_boss() { 2.0 } else { 1.0 };
        let color: Color = opaque(enemy.kind.stats().color).with_alpha(0.3);
        canvas.halo(&art.glow, enemy.pos, GLOW_SIZE * scale, color, (world.time, enemy.id as f32));
    }
}

/// Draws what ties a boss to the pylons or eggs that protect it, and the bubble
/// or the stars around it.
pub(super) fn draw_wards(world: &World, canvas: &mut Canvas, boss: &Enemy) {
    let size: f32 = boss.kind.stats().size;
    let shielded: bool = boss.needs_pylons() && boss.wards > 0;

    for ward in world.enemies.iter().filter(|e: &&Enemy| e.kind.is_rooted()) {
        let color: Color = opaque(ward.kind.stats().color);
        let flow: f32 = (world.time * 1.5).fract();
        canvas.line(ward.pos, boss.pos, PIXEL, color.with_alpha(0.25));
        for i in 0..6 {
            let along: f32 = (i as f32 + flow) / 6.0;
            canvas.square(ward.pos.lerp(boss.pos, along), 2.0 * PIXEL, color.with_alpha(0.8));
        }
    }
    if shielded || boss.shifting > 0.0 {
        let color: Color = if shielded {
            opaque(EnemyKind::Pylon.stats().color)
        } else {
            Color::WHITE
        };
        let pulse: f32 = 0.5 + 0.2 * (world.time * 9.0).sin();
        for ring in 0..2 {
            let radius: f32 = size * (0.72 + 0.08 * ring as f32);
            canvas.ring(boss.pos, radius, color.with_alpha(pulse / (1.0 + ring as f32)));
        }
    }
    if boss.dizzy > 0.0 {
        for i in 0..5 {
            let dir: Vec2 = from_angle(world.time * 4.0 + TAU * i as f32 / 5.0);
            let spot: Vec2 = boss.pos + Vec2::new(dir.x * size * 0.6, dir.y * 12.0 - size * 0.65);
            canvas.square(spot, 3.0 * PIXEL, Color::rgb(1.0, 0.85, 0.2));
        }
    }
}

/// Draws a boss's armor, with its gap, and the beams it sweeps the map with.
pub(super) fn draw_armor(canvas: &mut Canvas, boss: &Enemy, (paces, domes, time): (&Paces, &[(Vec2, f32)], f32)) {
    const PLATES: usize = 56;

    if boss.mirrored() {
        draw_mirror(canvas, boss, time);
    }
    if !boss.armored() {
        return;
    }

    let color: Color = opaque(boss.kind.stats().color);
    let radius: f32 = boss.kind.stats().size * 0.82;
    for i in 0..PLATES {
        let off: f32 = TAU * i as f32 / PLATES as f32 - PI;
        if off.abs() < ARMOR_GAP {
            continue;
        }
        let dir: Vec2 = from_angle(boss.turn + off);
        let glint: f32 = 0.6 + 0.4 * (time * 5.0 + i as f32 * 0.5).sin();
        canvas.square(boss.pos + dir * radius, 4.0 * PIXEL, color.with_alpha(0.75));
        canvas.square(
            boss.pos + dir * (radius + 6.0),
            2.0 * PIXEL,
            Color::WHITE.with_alpha(0.5 * glint),
        );
    }
    for side in [-ARMOR_GAP, ARMOR_GAP] {
        let dir: Vec2 = from_angle(boss.turn + side);
        canvas.square(boss.pos + dir * radius, 6.0 * PIXEL, Color::WHITE);
    }

    for (beam, path) in boss.beams().iter().zip(boss.beam_paths(paces, domes, radius)) {
        let dir: Vec2 = from_angle(boss.turn + beam);
        let (from, to): (Vec2, Vec2) = (boss.pos + dir * radius, boss.pos + dir * BEAM_LENGTH);
        if boss.beam_rest <= 0.0 {
            let throb: f32 = 1.0 + 0.2 * (time * 30.0).sin();
            dial::draw_beam(canvas, &path, (BEAM_WIDTH * throb, opaque(HOSTILE_COLOR)));
        } else if boss.beam_rest < BEAM_WARNING && (time * 12.0).fract() < 0.5 {
            canvas.line(from, to, PIXEL, opaque(HOSTILE_COLOR).with_alpha(0.7));
        }
    }
}

pub(super) fn draw_enemy(world: &World, canvas: &mut Canvas, art: &Art, (enemy, clocks): (&Enemy, &Clocks)) {
    let time: f32 = clocks.enemy(enemy, world.time);
    let stats: EnemyStats = enemy.kind.stats();
    let fuse_blink: bool = enemy
        .fuse
        .is_some_and(|fuse: f32| fuse < 1.5 && (fuse * 12.0).fract() < 0.5);
    let leaping: bool = enemy.cast.is_some_and(|c: Cast| c.attack == Attack::Slam);
    let warning: Option<f32> = enemy
        .cast
        .filter(|c: &Cast| !c.active && !leaping)
        .map(|c: Cast| c.left);
    let shiver: Vec2 = match (enemy.mode, warning) {
        (Mode::Windup(left), _) | (_, Some(left)) => Vec2::X * ((left * 60.0).sin() * PIXEL),
        _ => Vec2::ZERO,
    };

    let shift_blink: bool = enemy.shifting > 0.0 && (enemy.shifting * 10.0).fract() < 0.5;
    let sprite: &Sprite = if enemy.flash > 0.0 || fuse_blink || shift_blink {
        art.enemy_hit(enemy.kind)
    } else {
        let stepping: bool = ((time / STEP_TIME) as u32 + enemy.id).is_multiple_of(2);
        art.enemy(enemy.kind, stepping)
    };
    let tint: Color = if enemy.lag > 0.0 {
        Color::rgb(0.72, 0.68, 1.0)
    } else if enemy.stun > 0.0 || enemy.chill > 0.0 {
        Color::rgb(0.4, 0.75, 1.0)
    } else if enemy.burn > 0.0 {
        Color::rgb(1.0, 0.6, 0.35)
    } else if enemy.venom > 0.0 {
        Color::rgb(0.6, 1.0, 0.4)
    } else {
        Color::WHITE
    };
    if enemy.kind == EnemyKind::Leviathan {
        draw_body(canvas, art, enemy, time);
        draw_serpent(canvas, art, enemy, time);
        return;
    }
    let fading: bool = enemy.flickering() && (time * 14.0).fract() < 0.5;
    let tint: Color = if enemy.phased() {
        tint.with_alpha(0.25 + 0.1 * (time * 3.0).sin())
    } else if fading {
        tint.with_alpha(0.55)
    } else {
        tint
    };
    if enemy.lag > 0.0 {
        for k in [3.0, 2.0, 1.0] {
            let apart: Vec2 = enemy.vel * (0.07 * k) + Vec2::X * ((time * 9.0 + k).sin() * PIXEL);
            let ghost: Color = Color::rgb(0.45, 0.35, 1.0).with_alpha(0.34 - 0.08 * k);
            canvas.image(sprite, enemy.pos - apart, 1.0, ghost);
        }
    }
    match enemy.cast.filter(|_: &Cast| leaping) {
        Some(cast) => draw_leap(canvas, enemy, (sprite, tint), cast.height()),
        None if enemy.bounce > 0.0 => draw_leap(canvas, enemy, (sprite, tint), enemy.bounce_height()),
        None => canvas.image(sprite, enemy.pos + shiver, 1.0, tint),
    }

    if enemy.health < enemy.max_health && !enemy.kind.is_boss() {
        let pos: Vec2 = snapped(enemy.pos - Vec2::new(stats.size / 2.0, stats.size / 2.0 + 15.0));
        let size: Vec2 = Vec2::new(stats.size, 2.0 * PIXEL);
        canvas.bar(pos, size, enemy.health / enemy.max_health, opaque(stats.color));
    }
}

/// Draws what an enemy suffers from over its head, flickering as it wears off.
pub(super) fn draw_ailments(canvas: &mut Canvas, art: &Art, (enemy, edible): (&Enemy, bool)) {
    const APART: f32 = 7.0 * PIXEL;
    const WEARING_OFF: f32 = 0.3;

    let count: f32 = enemy.ailments().count() as f32 + if edible { 1.0 } else { 0.0 };
    let top: Vec2 = enemy.pos - Vec2::Y * (enemy.kind.stats().size / 2.0 + 30.0);
    let aside = |i: usize| -> Vec2 { top + Vec2::X * ((i as f32 - (count - 1.0) / 2.0) * APART) };
    for (i, (ailment, left)) in enemy.ailments().enumerate() {
        if left > WEARING_OFF || (left * 20.0).fract() < 0.6 {
            canvas.image(art.ailment(ailment), aside(i), 1.0, Color::WHITE);
        }
    }
    if edible {
        draw_bite_mark(canvas, aside(count as usize - 1));
    }
}

/// The marks of the bite icon, row by row, `#` the teeth and `o` the gum, seven
/// across like the icons of the other ailments.
const BITE_MARK: [&str; 7] = [
    ".#.#.#.", "#######", "ooooooo", ".......", "ooooooo", "#######", ".#.#.#.",
];

/// Draws the bite icon over a foe a lamprey can swallow whole.
fn draw_bite_mark(canvas: &mut Canvas, at: Vec2) {
    let corner: Vec2 = snapped(at) - Vec2::splat(3.0 * PIXEL);
    canvas.square(snapped(at), 8.0 * PIXEL, Color::rgba(0.1, 0.0, 0.05, 0.75));
    for (row, line) in BITE_MARK.iter().enumerate() {
        for (col, mark) in line.chars().enumerate() {
            let tone: Color = match mark {
                '#' => Color::WHITE,
                'o' => Color::rgb(1.0, 0.43, 0.63),
                _ => continue,
            };
            canvas.square(corner + Vec2::new(col as f32, row as f32) * PIXEL, PIXEL, tone);
        }
    }
}

/// Draws a glow, `scale` times as big as usual.
/// Draws the mark of the quarry of a hunt, so that it reads as a prize: a gold
/// diamond bobbing over its head, outlined dark and catching the light, over a
/// golden glow that swells and ripples.
pub(super) fn draw_bounty(canvas: &mut Canvas, art: &Art, quarry: &Enemy, time: f32) {
    let gold: Color = opaque(GOLD);
    canvas.blend(Blend::Additive);
    canvas.halo(&art.glow, quarry.pos, GLOW_SIZE * 1.1, gold.with_alpha(0.3), (time, 0.0));
    canvas.blend(Blend::Alpha);
    let top: Vec2 = quarry.pos - Vec2::Y * (quarry.kind.stats().size * 0.75 + 6.0 * PIXEL + PIXEL * (time * 3.0).sin());
    canvas.diamond(top, 4.0 * PIXEL, Color::rgb(0.16, 0.1, 0.02));
    canvas.diamond(top, 3.0 * PIXEL, gold);
    canvas.square(top - Vec2::new(PIXEL, PIXEL), PIXEL, gold.lerp(Color::WHITE, 0.7));
}
