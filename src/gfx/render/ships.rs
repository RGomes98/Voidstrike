//! The ships, what each one's ability looks like, and what they leave behind.

use super::*;

/// How long the flash of a shot lasts, in seconds.
const FLASH_TIME: f32 = 0.05;

/// Draws a dome: springing up past its size and settling as it rises, a shell
/// of light with facets running round it and a honeycomb inside, a wave of light
/// running out across its cells, flickering as it ends.
pub(super) fn draw_dome(world: &World, canvas: &mut Canvas, dome: &Device) {
    const FACETS: usize = 12;
    const CELL: f32 = 18.0;

    let time: f32 = world.time;
    let ending: bool = dome.timer < 0.8 && (time * 16.0).fract() < 0.5;
    let strength: f32 = if ending { 0.35 } else { 1.0 };
    let color: Color = opaque(world.ship_color(dome.owner));
    let risen: f32 = (dome.held / DOME_SPRING).min(1.0);
    let reach: f32 = dome.reach * (1.0 + 2.2 * (risen - 1.0).powi(3) + 1.2 * (risen - 1.0).powi(2));
    let at = |angle: f32, away: f32| -> Vec2 { dome.pos + from_angle(angle) * (reach * away) };
    canvas.disc(dome.pos, reach, color.with_alpha(0.03 * strength));

    let (cols, rows): (i32, i32) = ((reach / (CELL * 1.5)) as i32 + 1, (reach / (CELL * 1.732)) as i32 + 1);
    for i in -cols..=cols {
        for j in -rows..=rows {
            let shift: f32 = if i % 2 != 0 { 0.5 } else { 0.0 };
            let middle: Vec2 = dome.pos + Vec2::new(i as f32 * CELL * 1.5, (j as f32 + shift) * CELL * 1.732);
            let away: f32 = (middle - dome.pos).length();
            if away > reach - CELL {
                continue;
            }
            let wave: f32 = (away * 0.045 - time * 3.0).sin().max(0.0).powi(3);
            let tone: Color = color.with_alpha((0.06 + 0.3 * wave) * strength * risen);
            for k in 0..6 {
                let (a, b): (f32, f32) = (TAU * k as f32 / 6.0, TAU * (k + 1) as f32 / 6.0);
                let corner = |angle: f32| -> Vec2 { middle + from_angle(angle) * (CELL * 0.9) };
                canvas.line(corner(a), corner(b), PIXEL, tone);
            }
        }
    }

    canvas.ring(dome.pos, reach, color.with_alpha(0.8 * strength));
    canvas.ring(dome.pos, reach * 0.93, color.with_alpha(0.25 * strength));
    for i in 0..FACETS {
        let angle: f32 = TAU * i as f32 / FACETS as f32 + time * 0.25;
        let wave: f32 = 0.5 + 0.5 * (angle * 3.0 + time * 4.0).sin();
        canvas.line(at(angle, 0.93), at(angle, 1.0), PIXEL, color.with_alpha(0.7 * strength));
        canvas.square(at(angle + 0.13, 0.965), 2.0 * PIXEL, color.with_alpha(wave * strength));
    }
}

/// How long a dome takes to spring up.
const DOME_SPRING: f32 = 0.3;

/// Draws a copy of a ship: a vanguard's wingman, or what a chrono left of itself,
/// a ghost of light in the middle of a dial running out, torn by lines of static.
pub(super) fn draw_copy(world: &World, canvas: &mut Canvas, art: &Art, copy: &Decoy) {
    const TICKS: usize = 24;
    let ship: Ship = world.players[copy.owner].loadout.ship;
    let color: Color = opaque(world.ship_color(copy.owner));
    let sprite: &Sprite = art.ship(ship, copy.facing);
    if ship != Ship::Chrono {
        canvas.image(sprite, copy.pos, 1.0, color.with_alpha(0.8));
        return;
    }
    let left: f32 = (copy.timer / COPY_TIME).clamp(0.0, 1.0);
    let time: f32 = world.time;
    let jump: f32 = if (time * 7.0).fract() < 0.15 { 2.0 * PIXEL } else { 0.0 };
    draw_glow(canvas, art, copy.pos, 1.0, color.with_alpha(0.3));
    for (off, tint) in [
        (-jump - PIXEL, Color::rgb(0.4, 0.7, 1.0)),
        (jump + PIXEL, Color::rgb(1.0, 0.75, 0.4)),
    ] {
        canvas.image(sprite, copy.pos + Vec2::X * off, 1.0, tint.with_alpha(0.35));
    }
    canvas.image(sprite, copy.pos, 1.0, color.with_alpha(0.65));
    for k in 0..TICKS {
        let share: f32 = k as f32 / TICKS as f32;
        let out: Vec2 = from_angle(share * TAU - PI / 2.0);
        let big: bool = k % 6 == 0;
        let (inner, shade): (f32, f32) = (if big { 33.0 } else { 37.0 }, if share < left { 0.9 } else { 0.12 });
        canvas.line(copy.pos + out * inner, copy.pos + out * 42.0, PIXEL, color.with_alpha(shade));
    }
    let hand: Vec2 = from_angle(left * TAU - PI / 2.0);
    canvas.line(
        copy.pos + hand * 22.0,
        copy.pos + hand * 40.0,
        2.0 * PIXEL,
        Color::WHITE.with_alpha(0.9),
    );
}

/// Draws where enemies still take a phantom to be: its shape breaking up into
/// shreds of smoke, and a question over every enemy fooled by it.
pub(super) fn draw_unseen(world: &World, canvas: &mut Canvas, art: &Art, pilot: usize) {
    const SHREDS: usize = 14;
    const FOOLED: f32 = 620.0;
    let player: &Player = &world.players[pilot];
    let (ghost, left): (Vec2, f32) = player.warp.unseen;
    if left <= 0.0 {
        return;
    }
    let color: Color = opaque(world.ship_color(pilot));
    let fade: f32 = (left / 0.5).min(1.0);
    let flicker: f32 = 0.45 + 0.2 * (world.time * 30.0).sin();
    draw_glow(canvas, art, ghost, 0.8, color.with_alpha(0.2 * fade));
    for k in 0..SHREDS {
        let own: f32 = k as f32 * 2.399;
        let rise: f32 = (world.time * 0.9 + k as f32 * 0.173).fract();
        let at: Vec2 = ghost + from_angle(own + rise * 1.5) * (20.0 + 30.0 * rise);
        canvas.square(at, PIXEL * (2.0 - rise), color.with_alpha(0.45 * (1.0 - rise) * fade));
    }
    let sprite: &Sprite = art.ship(player.loadout.ship, player.facing);
    for (k, strength) in [(1.0, 0.35), (-1.0, 0.35), (0.0, flicker + 0.3)] {
        let torn: f32 = k * PIXEL * (1.0 + (world.time * 9.0).sin());
        canvas.image(
            sprite,
            ghost + Vec2::X * torn,
            1.0,
            Color::WHITE.lerp(color, 0.3).with_alpha(strength * fade),
        );
    }
    for enemy in &world.enemies {
        let taken_in: bool = !enemy.kind.is_rooted() && !enemy.illusion && (enemy.pos - ghost).length() < FOOLED;
        if taken_in && (!enemy.kind.is_boss() || left > UNSEEN_BOSS) {
            let above: f32 = enemy.pos.y - enemy.kind.stats().size / 2.0 - 36.0;
            let bob: f32 = (world.time * 8.0 + enemy.pos.x).sin() * PIXEL;
            canvas.text_centered("?", enemy.pos.x, above + bob, Style::Small, color.with_alpha(fade));
        }
    }
}

/// Draws the grudge a bulwark's shield holds: embers gathering round the ship one
/// by one, redder and beating faster the bigger it is, flaring once it is whole.
pub(super) fn draw_grudge(world: &World, canvas: &mut Canvas, art: &Art, pilot: usize) {
    const EMBERS: usize = 12;
    let player: &Player = &world.players[pilot];
    let grudge: f32 = player.grudge;
    if grudge <= 0.0 {
        return;
    }
    let beat: f32 = 0.6 + 0.4 * (world.time * (6.0 + 10.0 * grudge)).sin();
    let glow: Color = opaque(world.ship_color(pilot)).lerp(Color::rgb(1.0, 0.25, 0.15), grudge);
    draw_glow(canvas, art, player.pos, 0.7 + grudge, glow.with_alpha(0.55 * grudge * beat));
    let lit: usize = (grudge * EMBERS as f32).ceil() as usize;
    for k in 0..lit {
        let turn: f32 = TAU * k as f32 / EMBERS as f32 + world.time * (0.8 + 2.0 * grudge);
        let at: Vec2 = player.pos + from_angle(turn) * 39.0;
        let tail: Vec2 = player.pos + from_angle(turn - 0.22) * 39.0;
        canvas.line(tail, at, PIXEL, glow.with_alpha(0.5));
        canvas.square(at, 2.0 * PIXEL, glow.lerp(Color::WHITE, 0.4 * beat));
    }
    if grudge >= 1.0 {
        for k in 0..6 {
            let out: Vec2 = from_angle(TAU * k as f32 / 6.0 - world.time * 1.5);
            let reach: f32 = 48.0 + 9.0 * beat;
            canvas.line(player.pos + out * 45.0, player.pos + out * reach, 2.0 * PIXEL, glow);
        }
    }
}

/// Draws a ship riding its comet: a bow of fire ahead of it, and streaks of speed
/// tearing past on both sides.
pub(super) fn draw_rider(world: &World, canvas: &mut Canvas, art: &Art, pilot: usize) {
    const STREAKS: usize = 10;
    let player: &Player = &world.players[pilot];
    if !player.riding {
        return;
    }
    let color: Color = opaque(WeaponType::Pulse.color());
    let way: Vec2 = player.vel.normalise();
    let side: Vec2 = Vec2::new(-way.y, way.x);
    draw_glow(canvas, art, player.pos, 1.6, color.with_alpha(0.5));
    for (near, width, shade) in [(34.0, 3.0, 0.95), (42.0, 2.0, 0.6), (50.0, 1.0, 0.35)] {
        let tip: Vec2 = player.pos + way * near;
        for wing in [-1.0, 1.0] {
            let back: Vec2 = player.pos - way * 12.0 + side * (wing * near * 0.95);
            let tone: Color = Color::WHITE.lerp(color, 1.0 - shade);
            canvas.line(tip, back, width * PIXEL, tone.with_alpha(shade));
        }
    }
    for k in 0..STREAKS {
        let gone: f32 = (world.time * 4.0 + k as f32 * 0.37).fract();
        let aside: f32 = ((k as f32 * 0.618).fract() - 0.5) * 110.0;
        let from: Vec2 = player.pos + side * aside + way * (60.0 - 200.0 * gone);
        canvas.line(from, from - way * 42.0, PIXEL, color.with_alpha(0.7 * (1.0 - gone)));
    }
}

/// Draws the disc running round the edge of a dome, and the cut of light it drags
/// along the rim behind it.
pub(super) fn draw_sentry(world: &World, canvas: &mut Canvas, art: &Art, dome: &Device) {
    const CUT: usize = 14;
    let Some(at) = world.sentry(dome) else { return };
    let color: Color = opaque(world.ship_color(dome.owner));
    let out: Vec2 = (at - dome.pos).normalise();
    let angle: f32 = out.y.atan2(out.x);
    canvas.blend(Blend::Additive);
    for k in 0..CUT {
        let (a, b): (f32, f32) = (k as f32 * 0.075, (k + 1) as f32 * 0.075);
        let gone: f32 = k as f32 / CUT as f32;
        let (from, to): (Vec2, Vec2) = (
            dome.pos + from_angle(angle - a) * dome.reach,
            dome.pos + from_angle(angle - b) * dome.reach,
        );
        let tone: Color = Color::WHITE.lerp(color, (gone * 2.0).min(1.0));
        canvas.line(from, to, PIXEL * (5.0 - 4.0 * gone), tone.with_alpha(0.8 * (1.0 - gone)));
    }
    canvas.blend(Blend::Alpha);
    let disc: Bullet = Bullet {
        size: SENTRY_SIZE,
        ..Bullet::new(WeaponType::Disc, at, Vec2::X)
    };
    draw_disc(canvas, art, &disc, (color, world.time * 1.6));
}

/// Draws the tongues of lampreys out: a chain from the mouth that stretches and
/// thins, thickest near its tip, swaying as it whips, quivering while stuck in a
/// foe, and going limp as it comes back with nothing; a hook's tip is barbed.
pub(super) fn draw_tongues(world: &World, canvas: &mut Canvas, art: &Art) {
    const LINKS: usize = 12;
    let flesh: Color = Color::rgb(1.0, 0.43, 0.63);
    let dark: Color = flesh.lerp(Color::BLACK, 0.45);
    for lash in world.lashes.iter().filter(|l: &&Lash| l.tip > 2.0) {
        let mouth: Vec2 = world.mouth(lash.owner);
        let dir: Vec2 = from_angle(lash.angle);
        let side: Vec2 = Vec2::new(-dir.y, dir.x);
        let (sway, beat): (f32, f32) = match lash.phase {
            Reach::Out => (3.0, 30.0),
            Reach::Stuck(_) => (2.5, 95.0),
            Reach::Reel(_) => (1.5, 50.0),
            Reach::Back(spent) => (
                9.0 * (1.0 - spent / 0.18).max(0.0) * if lash.held.is_none() { 1.0 } else { 0.3 },
                22.0,
            ),
        };
        let at = |s: f32| -> Vec2 {
            mouth
                + dir * (lash.tip * s)
                + side * (sway * (std::f32::consts::PI * s).sin() * (lash.age * beat + s * 6.0).sin())
        };
        let mut last: Vec2 = mouth;
        for k in 1..=LINKS {
            let s: f32 = k as f32 / LINKS as f32;
            let next: Vec2 = at(s);
            let wide: f32 = (1.5 + 2.5 * s) * PIXEL;
            canvas.line(last, next, wide + PIXEL, dark);
            canvas.line(last, next, wide, flesh);
            last = next;
        }
        canvas.disc(last, 3.5 * PIXEL, dark);
        canvas.disc(last, 2.5 * PIXEL, flesh);
        if lash.hook.is_some() {
            for out in [side, -side] {
                canvas.line(last, last - dir * 9.0 + out * 7.0, 2.0 * PIXEL, Color::WHITE);
            }
            draw_glow(canvas, art, last, 0.4, flesh.with_alpha(0.5));
        }
    }
    for pilot in 0..world.players.len() {
        let Some(leech) = world.players[pilot].mouth.leech else {
            continue;
        };
        let Some(boss) = world.enemies.iter().find(|e: &&Enemy| e.id == leech.boss) else {
            continue;
        };
        let mouth: Vec2 = world.mouth(pilot);
        let gap: Vec2 = boss.pos - mouth;
        let bite: Vec2 = mouth + gap.normalise() * (gap.length() - boss.kind.stats().size * 0.3).max(0.0);
        let throb: f32 = 1.0 + 0.3 * (world.time * 14.0).sin();
        canvas.line(mouth, bite, 5.0 * PIXEL * throb, dark);
        canvas.line(mouth, bite, 3.5 * PIXEL * throb, flesh);
        canvas.disc(bite, 4.0 * PIXEL, dark);
        for k in 0..3 {
            let along: f32 = (world.time * 2.5 + k as f32 / 3.0).fract();
            let drop: Vec2 = bite.lerp(mouth, along);
            canvas.square(drop, 2.0 * PIXEL, Color::rgb(0.75, 0.05, 0.2));
        }
    }
}

/// Draws the maws of lampreys: while one is held open, rings closing in on it
/// and arms of a pink whirl sucking everything into its mouth; the mouth itself,
/// a round lamprey's mouth ringed with teeth turning, gaping as the maw opens or
/// a hooked foe is reeled in and snapping shut on what it swallows; those foes
/// going down it, and the lump of them going down the ship.
pub(super) fn draw_maws(world: &World, canvas: &mut Canvas, art: &Art) {
    const MOTES: usize = 40;
    const ARMS: usize = 3;
    const ARM_DOTS: usize = 14;
    let flesh: Color = Color::rgb(1.0, 0.43, 0.63);
    world.fx.draw_swallowed(canvas, art);
    for pilot in (0..world.players.len()).filter(|&p: &usize| world.players[p].alive()) {
        let player: &Player = &world.players[pilot];
        let mouth: Vec2 = world.mouth(pilot);
        let facing: Vec2 = from_angle(player.facing);
        if player.mouth.gulp > 0.0 {
            let lump: Vec2 = mouth - facing * ((1.0 - player.mouth.gulp) * 22.0);
            canvas.disc(lump, 3.0 * PIXEL * player.mouth.gulp + PIXEL, flesh.lerp(Color::BLACK, 0.3));
        }
        let opening: f32 = player.mouth.maw;
        if opening > 0.0 {
            let reach: f32 = world.maw_reach(pilot);
            canvas.blend(Blend::Additive);
            for k in 0..3 {
                let fall: f32 = (world.time * 1.1 + k as f32 / 3.0).fract();
                let radius: f32 = 10.0 + reach * (1.0 - fall).powf(1.3);
                canvas.ring(player.pos, radius, flesh.with_alpha(0.3 * fall * opening));
            }
            for arm in 0..ARMS {
                for j in 0..ARM_DOTS {
                    let inward: f32 = j as f32 / ARM_DOTS as f32;
                    let far: f32 = 8.0 + reach * (1.0 - inward).powf(1.2);
                    let turn: f32 = world.time * 3.2 + arm as f32 * TAU / ARMS as f32 + inward * 4.5;
                    let tone: Color = flesh.lerp(Color::WHITE, inward * 0.5);
                    canvas.square(
                        player.pos + from_angle(turn) * far,
                        PIXEL * (1.0 + 2.0 * inward),
                        tone.with_alpha((0.25 + 0.6 * inward) * opening),
                    );
                }
            }
            for i in 0..MOTES {
                let fall: f32 = (world.time * 1.4 + i as f32 * 0.137).fract();
                let far: f32 = 14.0 + reach * (1.0 - fall).powf(1.5);
                let turn: f32 = i as f32 * 2.399 + fall * 3.0 + world.time * 1.5;
                let from: Vec2 = player.pos + from_angle(turn) * far;
                let to: Vec2 = player.pos + from_angle(turn + 0.25) * (far * 0.82);
                canvas.line(from, to, PIXEL * (1.0 + fall), flesh.with_alpha(0.7 * fall * opening));
            }
            canvas.blend(Blend::Alpha);
        }
        let (gape, clash): (f32, f32) = jaw(world, pilot);
        if gape > 0.02 || clash > 0.0 {
            draw_mouth(canvas, mouth, player.facing, (gape, clash, world.time));
        }
    }
}

/// How wide the mouth of the lamprey `pilot` gapes, from 0 to 1, as its maw is
/// open or a foe is reeled in on its hook, snapping shut as it swallows; and how
/// brightly its teeth flash as they clash.
fn jaw(world: &World, pilot: usize) -> (f32, f32) {
    let player: &Player = &world.players[pilot];
    let reeling: f32 = world
        .lashes
        .iter()
        .filter(|l: &&Lash| l.owner == pilot && l.held.is_some())
        .map(|l: &Lash| match l.phase {
            Reach::Stuck(_) => 0.35,
            Reach::Reel(spent) => 0.35 + 0.65 * (spent / HOOK_REEL).min(1.0),
            _ => 0.0,
        })
        .fold(0.0, f32::max);
    let latched: f32 = if player.mouth.leech.is_some() { 0.7 } else { 0.0 };
    let open: f32 = player.mouth.maw.max(reeling).max(latched);
    if player.mouth.gulp <= 0.6 {
        return (open, 0.0);
    }
    let bitten: f32 = (1.0 - player.mouth.gulp) / 0.4;
    let gape: f32 = open.max(1.0 - bitten) * (1.0 - 0.9 * (PI * bitten).sin());
    let clash: f32 = if (0.35..0.75).contains(&bitten) {
        1.0 - (bitten - 0.35) / 0.4
    } else {
        0.0
    };
    (gape, clash)
}

/// Draws a lamprey's mouth at `mouth`, turned along `facing`, gaping that much:
/// a fleshy lip round a dark throat, ringed by two rows of teeth turning against
/// each other, flashing white as they clash.
fn draw_mouth(canvas: &mut Canvas, mouth: Vec2, facing: f32, (gape, clash, time): (f32, f32, f32)) {
    let flesh: Color = Color::rgb(1.0, 0.43, 0.63);
    let gap: f32 = 12.0 * gape;
    canvas.disc(mouth, gap + 2.0 * PIXEL, flesh.lerp(Color::BLACK, 0.35));
    canvas.disc(mouth, gap + PIXEL, flesh);
    canvas.disc(mouth, gap, Color::rgba(0.15, 0.0, 0.05, 0.97));
    for (ring, count, spin) in [(0.9, 12, 0.6), (0.55, 8, -1.1)] {
        for k in 0..count {
            let angle: f32 = facing + TAU * k as f32 / count as f32 + time * spin;
            let out: Vec2 = from_angle(angle);
            canvas.square(mouth + out * (gap * ring), PIXEL * 1.5, Color::WHITE);
            canvas.square(mouth + out * (gap * ring - PIXEL * 1.5), PIXEL, Color::rgb(1.0, 0.85, 0.9));
        }
    }
    if clash > 0.0 {
        canvas.blend(Blend::Additive);
        canvas.ring(mouth, 6.0 + 10.0 * (1.0 - clash), Color::WHITE.with_alpha(clash));
        canvas.disc(mouth, 4.0 * PIXEL * clash, Color::WHITE.with_alpha(0.8 * clash));
        canvas.blend(Blend::Alpha);
    }
}

pub(super) fn draw_player(world: &World, canvas: &mut Canvas, art: &Art, pilot: usize) {
    let player: &Player = &world.players[pilot];
    if player.absent {
        return;
    }
    if !player.alive() {
        if world.players.len() > 1 {
            draw_wreck(world, canvas, art, pilot);
        }
        return;
    }

    let blinking: bool = player.invulnerable > 0.0 && !world.demo && (world.time * 20.0).sin() > 0.0;
    let cloaked: bool = player.warp.unseen.1 > 0.0;
    let alpha: f32 = match blinking {
        _ if cloaked => 0.45 + 0.1 * (world.time * 12.0).sin(),
        true => 0.35,
        false => 1.0,
    };
    let ship: Ship = world.players[pilot].loadout.ship;
    let color: Color = opaque(world.ship_color(pilot));
    canvas.image(art.ship(ship, player.facing), player.pos, 1.0, Color::WHITE.with_alpha(alpha));

    if ship == Ship::Bulwark && player.ability.active {
        let pulse: f32 = 0.75 + 0.2 * (world.time * 18.0).sin();
        canvas.image(&art.shield, player.pos, 1.0, color.with_alpha(pulse));
        if player.loadout.holds(Relic::Bastion) {
            canvas.ring(player.pos, GUARD_RADIUS * BASTION_REACH, color.with_alpha(0.6 * pulse));
        }
    }
    if player.aegis.up {
        canvas.ring(player.pos, 39.0, color.with_alpha(0.7));
    }
    if let Some(rock) = world.satellite(pilot) {
        canvas.image(art.asteroid(world.time), rock, 1.0, Color::WHITE);
    }
    if player.ability.energy < 1.0 {
        let pos: Vec2 = snapped(player.pos + Vec2::new(-PLAYER_SIZE, PLAYER_SIZE + 12.0));
        canvas.bar(pos, Vec2::new(2.0 * PLAYER_SIZE, PIXEL), player.ability.energy, color);
    }
}

/// Draws a ship waiting for an ally to bring it back, and how far along that is.
fn draw_wreck(world: &World, canvas: &mut Canvas, art: &Art, pilot: usize) {
    let player: &Player = &world.players[pilot];
    let color: Color = opaque(world.ship_color(pilot));
    let flicker: f32 = if (world.time * 3.0).fract() < 0.5 { 0.45 } else { 0.3 };
    canvas.image(
        art.ship(player.loadout.ship, player.facing),
        player.pos,
        1.0,
        Color::BLACK.lerp(color, flicker),
    );
    canvas.ring(player.pos, REVIVE_RADIUS, color.with_alpha(0.25));
    let revival: f32 = world.revival(pilot);
    if revival > 0.0 {
        canvas.ring(player.pos, REVIVE_RADIUS * revival, color.with_alpha(0.8));
    }
}

/// Draws the glow of a charged shot in store: steady while it builds up,
/// pulsing with sparks around it once full.
pub(super) fn draw_charge(world: &World, canvas: &mut Canvas, art: &Art, pilot: usize) {
    let player: &Player = &world.players[pilot];
    if player.charge.level <= 0.0 || !world.players[pilot].alive() {
        return;
    }

    let full: bool = player.charge.level >= 1.0;
    let pulse: f32 = if full {
        0.5 + 0.5 * (world.time * 9.0).sin()
    } else {
        0.0
    };
    let color: Color = opaque(player.weapon().color());
    let nose: Vec2 = world.muzzle(pilot);

    let halo: f32 = 0.08 + 0.1 * player.charge.level + 0.14 * pulse;
    draw_glow(
        canvas,
        art,
        player.pos,
        0.6 + player.charge.level * 0.6 + pulse * 0.2,
        color.with_alpha(halo),
    );
    draw_glow(
        canvas,
        art,
        nose,
        0.2 + player.charge.level * 0.3 + pulse * 0.1,
        color.with_alpha(0.6),
    );
    canvas.square(
        nose,
        3.0 + player.charge.level * 6.0 + pulse * 6.0,
        Color::rgba(1.0, 1.0, 1.0, 0.8),
    );

    if full {
        for i in 0..3 {
            let angle: f32 = world.time * 6.0 + TAU * i as f32 / 3.0;
            canvas.square(player.pos + from_angle(angle) * 36.0, 2.0 * PIXEL, color);
        }
    }
}

/// Draws the flash of a shot just fired.
pub(super) fn draw_muzzle(world: &World, canvas: &mut Canvas, art: &Art, pilot: usize) {
    let player: &Player = &world.players[pilot];
    let cooldown: f32 = world.cooldown(pilot);
    if player.shoot_cooldown < cooldown - FLASH_TIME || !world.players[pilot].alive() {
        return;
    }

    let color: Color = opaque(player.weapon().color());
    let muzzle: Vec2 = world.muzzle(pilot);
    let dir: Vec2 = from_angle(player.facing);
    let side: Vec2 = Vec2::new(-dir.y, dir.x);
    draw_glow(canvas, art, muzzle, 0.5, color);
    canvas.line(muzzle - side * 12.0, muzzle + side * 12.0, PIXEL, color);
    canvas.line(muzzle, muzzle + dir * 21.0, 2.0 * PIXEL, color);
}

/// Draws the mirrors sentinels hold up: a disc of glass turned the way its ship
/// aims, a glint running across its face and its rim bright on the side it sends
/// things back from, flickering as it is lowered;
/// and the beams they send back, burning out the way they go.
pub(super) fn draw_mirrors(world: &World, canvas: &mut Canvas, art: &Art) {
    canvas.blend(Blend::Additive);
    for (from, to, pilot) in world.reflections() {
        let color: Color = opaque(world.ship_color(pilot));
        let flicker: f32 = 0.85 + 0.15 * (world.time * 40.0 + from.x).sin();
        canvas.line(from, to, MIRROR_RAY_WIDTH * flicker, color.with_alpha(0.45));
        canvas.line(from, to, MIRROR_RAY_WIDTH * 0.35, Color::WHITE.with_alpha(0.9));
        draw_glow(canvas, art, from, 0.5, color.with_alpha(0.8));
        draw_glow(canvas, art, to, 0.35, color.with_alpha(0.6));
    }
    canvas.blend(Blend::Alpha);
    for pilot in 0..world.players.len() {
        let Some((center, radius)) = world.mirror(pilot) else {
            continue;
        };
        let player: &Player = &world.players[pilot];
        let color: Color = opaque(world.ship_color(pilot));
        let fading: bool = player.mirror.left < 0.25 && (world.time * 20.0).fract() < 0.5;
        let strength: f32 = if fading { 0.4 } else { 1.0 };
        let facing: f32 = player.facing;
        canvas.disc(center, radius, color.lerp(Color::BLACK, 0.55).with_alpha(0.55 * strength));
        canvas.blend(Blend::Additive);
        draw_glow(canvas, art, center, radius / 40.0, color.with_alpha(0.35 * strength));
        canvas.ring(center, radius, color.with_alpha(0.9 * strength));
        canvas.ring(center, radius * 0.72, color.with_alpha(0.35 * strength));
        for k in 0..9 {
            let angle: f32 = facing - 0.9 + 1.8 * k as f32 / 8.0;
            canvas.square(
                center + from_angle(angle) * radius,
                2.0 * PIXEL,
                Color::WHITE.with_alpha(strength),
            );
        }
        let sweep: f32 = (world.time * 1.6).fract() * 2.0 - 1.0;
        let across: Vec2 = from_angle(facing + 0.8);
        let along: Vec2 = from_angle(facing + 0.8 + PI / 2.0);
        let middle: Vec2 = center + along * (sweep * radius * 0.7);
        let half: f32 = radius * (1.0 - sweep * sweep).max(0.0).sqrt() * 0.7;
        canvas.line(
            middle - across * half,
            middle + across * half,
            2.0 * PIXEL,
            Color::WHITE.with_alpha(0.6 * strength),
        );
        canvas.blend(Blend::Alpha);
    }
}
