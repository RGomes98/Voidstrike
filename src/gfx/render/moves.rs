//! What the moves of bosses look like: jets, gas, pulls and cataclysms.

use super::*;

/// The layers of a cataclysm's wall of fire, how far behind its front each is,
/// and how quickly the shield over a safe spot settles once the wall is past.
const SWEEP_LAYERS: [(f32, Rgb); 3] = [(0.0, (255, 235, 150)), (28.0, (255, 140, 40)), (56.0, (200, 50, 20))];
const SHIELD_FADE: f32 = 520.0;

/// Draws a cataclysm coming: the map going red but for the safe spots, the more
/// the closer it is; and the safe spots still, while its fire sweeps the map.
pub(super) fn draw_cataclysm(world: &World, canvas: &mut Canvas, view: Camera2d, visible: Vec2) {
    let charge: Option<f32> = world
        .enemies
        .iter()
        .filter_map(|e: &Enemy| e.cast)
        .find(|c: &Cast| c.attack == Attack::Cataclysm)
        .map(|c: Cast| c.charge());
    if let Some(charge) = charge {
        let reach: Vec2 = visible + Vec2::splat(4.0 * CELL);
        let blink: f32 = 0.85 + 0.15 * (world.time * (6.0 + 10.0 * charge)).sin();
        canvas.rect(
            view.position - reach / 2.0,
            reach,
            Color::rgba(0.6, 0.05, 0.02, 0.35 * charge * blink),
        );
    }
    let charge: f32 = charge.unwrap_or(1.0);
    for zone in &world.fallout.zones {
        let hold: f32 = shielding(world, *zone);
        canvas.disc(*zone, ZONE_RADIUS, Color::rgba(0.15, 0.9, 0.45, 0.22 + 0.3 * hold));
        canvas.ring(*zone, ZONE_RADIUS, opaque(GREEN).with_alpha(0.9));
        canvas.ring(*zone, ZONE_RADIUS * (1.0 - charge), opaque(GREEN).with_alpha(0.5));
        if hold > 0.01 {
            let edge: f32 = ZONE_RADIUS + 6.0 * hold;
            canvas.band(
                *zone,
                (edge - 4.0 * PIXEL * hold, edge),
                opaque(GREEN).lerp(Color::WHITE, 0.4).with_alpha(hold),
            );
            let ripple: f32 = ZONE_RADIUS * (1.0 + 0.35 * (1.0 - hold));
            canvas.ring(*zone, ripple, opaque(GREEN).with_alpha(0.6 * hold));
        }
    }
}

/// Draws the jets of plasma a boss spins, as its beams are: the way each will
/// go blinking while it gives warning, then each a bright beam with a glow at
/// its nozzle and where it ends.
pub(super) fn draw_jets(
    canvas: &mut Canvas,
    art: &Art,
    boss: &Enemy,
    (paces, domes, time): (&Paces, &[(Vec2, f32)], f32),
) {
    let Some(cast) = boss
        .cast
        .filter(|c: &Cast| matches!(c.attack, Attack::Spiral | Attack::Breath))
    else {
        return;
    };
    let color: Color = opaque(boss.kind.stats().color);
    for ((nozzle, angle), path) in boss.jets().into_iter().zip(boss.jet_paths(paces, domes)) {
        if !cast.active {
            let blink: f32 = if (time * 14.0).fract() < 0.5 { 0.25 } else { 0.6 };
            canvas.line(nozzle, nozzle + from_angle(angle) * JET_LENGTH, PIXEL, color.with_alpha(blink));
            continue;
        }
        let throb: f32 = 1.0 + 0.15 * (time * 30.0).sin();
        dial::draw_beam(canvas, &path, (BEAM_WIDTH * throb, color));
        draw_glow(canvas, art, nozzle, 0.8, color.with_alpha(0.7));
        draw_glow(canvas, art, path[path.len() - 1], 0.6, color.with_alpha(0.6));
    }
}

/// Draws the walls of fire a cataclysm sends out as rings sweeping across the
/// map, a few close behind one another.
pub(super) fn draw_sweeps(world: &World, canvas: &mut Canvas, art: &Art, (view, visible): (Camera2d, Vec2)) {
    let seen: f32 = visible.length() / 2.0 + CREST_STEP;
    for &(from, front) in &world.fallout.sweeps {
        for (layer, (back, color)) in SWEEP_LAYERS.into_iter().enumerate() {
            let radius: f32 = (front - back).max(1.0);
            let crests: usize = ((TAU * radius / CREST_STEP).ceil() as usize).max(6);
            let look: usize = (front / 60.0) as usize + layer * 5;
            for k in 0..crests {
                let angle: f32 = k as f32 / crests as f32 * TAU;
                let pos: Vec2 = from + from_angle(angle) * radius;
                let sheltered: bool = world
                    .fallout
                    .zones
                    .iter()
                    .any(|z: &Vec2| (*z - pos).length() < ZONE_RADIUS);
                if sheltered || (pos - view.position).length() > seen {
                    continue;
                }
                canvas.image(art.crest(look + k, angle), pos, 1.0, opaque(color));
            }
        }
    }
}

/// How hard the shield over a safe spot at `zone` is holding off a wall of fire
/// sweeping past it, from 0 to 1.
fn shielding(world: &World, zone: Vec2) -> f32 {
    world
        .fallout
        .sweeps
        .iter()
        .map(|&(from, front): &(Vec2, f32)| {
            let gap: f32 = front - (zone - from).length();
            if gap < -ZONE_RADIUS {
                0.0
            } else {
                (-(gap + ZONE_RADIUS).max(0.0) / SHIELD_FADE).exp()
            }
        })
        .fold(0.0, f32::max)
}

/// How deep in a boss's smog `ship` is, from 0 outside it to 1 well inside it,
/// thinning with the smog.
pub(super) fn smothered(world: &World, ship: Vec2) -> f32 {
    world
        .fallout
        .clouds
        .iter()
        .map(|cloud: &Cloud| {
            let deep: f32 = (1.0 - (cloud.pos - ship).length() / cloud.radius).clamp(0.0, SMOG_EDGE) / SMOG_EDGE;
            deep * (cloud.life / 0.8).min(1.0)
        })
        .fold(0.0, f32::max)
}

/// Draws a boss's smog: lumpy puffs, lit from above, swelling out from where
/// its canister burst, drifting around inside it, thinning out at the end.
/// `thick` is how much of it shows: all of it, edge and all, under the ships,
/// and a thinner layer of it over them.
pub(super) fn draw_cloud(canvas: &mut Canvas, cloud: &Cloud, (time, domes): (f32, &[(Vec2, f32, f32)]), thick: f32) {
    const PUFFS: usize = 16;
    const SWELL: f32 = 0.7;
    let fade: f32 = (cloud.life / 0.8).min(1.0);
    let swell: f32 = 1.0 - (1.0 - ((CLOUD_LIFE - cloud.life) / SWELL).clamp(0.0, 1.0)).powi(3);
    let radius: f32 = cloud.radius * swell;
    for i in 0..PUFFS {
        let own: f32 = i as f32 * 0.618;
        let angle: f32 = own * TAU + time * (0.3 + 0.2 * own.fract());
        let away: f32 = radius * (0.2 + 0.7 * (own * 1.7).fract());
        let size: f32 = radius * (0.25 + 0.15 * (own * 2.3).fract());
        let pos: Vec2 = shoved(cloud.pos + from_angle(angle) * away, size, domes);
        crate::gfx::effects::draw_puff(
            canvas,
            (pos, size * 0.85),
            Color::rgba(0.2, 0.38, 0.18, 0.3 * fade * thick),
            own,
        );
    }
    if thick >= 1.0 {
        canvas.ring(cloud.pos, radius, Color::rgba(0.55, 0.7, 0.4, 0.5 * fade));
    }
}

/// Draws a canister of poison on its way down: a ring where it will burst,
/// closing in as it falls, its shadow on the ground, and the canister itself up
/// in the air.
pub(super) fn draw_shell(canvas: &mut Canvas, shell: &Shell) {
    const GAS: Color = Color::rgb(0.47, 0.67, 0.31);
    let along: f32 = shell.progress();
    let ground: Vec2 = shell.from.lerp(shell.to, along);
    let height: f32 = 4.0 * SHELL_ARC * along * (1.0 - along);
    canvas.ring(shell.to, CLOUD_RADIUS, GAS.with_alpha(0.45));
    canvas.ring(shell.to, CLOUD_RADIUS * (1.0 - along), GAS.with_alpha(0.9));
    canvas.disc(ground, 10.0 + 8.0 * along, Color::rgba(0.0, 0.0, 0.0, 0.4));
    let up: Vec2 = ground - Vec2::Y * height;
    canvas.square(up, 5.0 * PIXEL, Color::rgb(0.15, 0.2, 0.1));
    canvas.square(up, 3.0 * PIXEL, GAS);
}

/// Draws a boss drawing everything in like a black hole: a well of dark round
/// it, a thin ring of light at its edge, and dust spiralling in from all round.
/// Each grain starts short and thick, stretches out long and thin as it falls
/// faster, reddens as it nears the edge, and slides over it to be swallowed a
/// little at a time. It falls slowly as the boss gives warning and picks up
/// smoothly as it pulls.
pub(super) fn draw_pull(canvas: &mut Canvas, art: &Art, boss: &Enemy, clocks: &Clocks) {
    let Some(cast) = boss.cast.filter(|c: &Cast| c.attack == Attack::Pull) else {
        return;
    };
    let grown: f32 = cast.charge();
    let fallen: f32 = pull_progress(cast.since_start(), cast.attack.timing().0);
    let (horizon, reach): (f32, f32) = PULL_SPAN;
    let (short, long): (f32, f32) = PULL_STRETCH;
    let along = |radius: f32, turn: f32| -> Vec2 { pull_spot(boss.pos, radius, turn) };

    canvas.blend(Blend::Alpha);
    canvas.sized(&art.glow, boss.pos, reach * grown, Color::rgba(0.0, 0.0, 0.0, 0.5 * grown));
    canvas.blend(Blend::Additive);
    let dust: Color = opaque(boss.kind.stats().color).lerp(Color::WHITE, 0.45);
    let hot: Color = dust.lerp(Color::WHITE, 0.7);
    let red: Color = opaque((200, 40, 30));
    let strength: f32 = 0.35 + 0.65 * grown;
    canvas.band(boss.pos, (horizon - PIXEL, horizon + PIXEL), hot.with_alpha(0.6 * grown));
    let own: &[f32] = clocks.motes_of(boss).unwrap_or(&[]);
    for i in 0..PULL_MOTES {
        let (head, turn, phase): (f32, f32, f32) = mote(i, own.get(i).copied().unwrap_or(fallen));
        let close: f32 = (1.0 - (head - horizon) / (reach - horizon)).clamp(0.0, 1.0);
        let tail: f32 = (head + short + (long - short) * close * close).min(reach);
        let end: f32 = head.max(horizon);
        if tail <= end {
            continue;
        }
        let left: f32 = (tail - end) / (tail - head);
        let fade: f32 = (phase / 0.12).min(1.0) * left;
        let thick: f32 = PIXEL * (2.0 - close).max(1.0);
        let mut from: Vec2 = along(tail, turn);
        for k in 1..=PULL_BENDS {
            let radius: f32 = tail + (end - tail) * k as f32 / PULL_BENDS as f32;
            let near: f32 = 1.0 - (radius - horizon) / (reach - horizon);
            let shade: Color = if near < 0.7 {
                dust.lerp(hot, near / 0.7)
            } else {
                hot.lerp(red, (near - 0.7) / 0.3)
            };
            let to: Vec2 = along(radius, turn);
            let lit: f32 = 0.4 + 0.6 * k as f32 / PULL_BENDS as f32;
            canvas.line(from, to, thick, shade.with_alpha(strength * fade * lit));
            from = to;
        }
    }
}

/// Where a puff of gas `size` across at `pos` is pushed to by the domes that are
/// up, out to their rims, and swirling along them, as far as each is up.
fn shoved(pos: Vec2, size: f32, domes: &[(Vec2, f32, f32)]) -> Vec2 {
    domes
        .iter()
        .fold(pos, |pos: Vec2, &(center, reach, up): &(Vec2, f32, f32)| {
            let gap: Vec2 = pos - center;
            let edge: f32 = reach + size * 0.4;
            let far: f32 = gap.length();
            if far >= edge {
                return pos;
            }
            let out: Vec2 = if far > 1e-3 { gap / far } else { Vec2::X };
            let swirl: Vec2 = Vec2::new(-out.y, out.x) * ((edge - far) * 0.3);
            pos + (out * (edge - far) + swirl) * up
        })
}
