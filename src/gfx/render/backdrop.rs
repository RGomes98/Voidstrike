//! What lies behind and beyond the map, its rocks and its fence, and the weather and
//! the dark that hide it.

use super::*;

/// The backdrop, from the farthest layer to the nearest, and how fast each
/// scrolls compared to the map.
const NEBULA: (Layer, f32) = (Layer(-5), 0.08);
const SCENERY: (Layer, f32) = (Layer(-4), 0.14);
const FAR_STARS: (Layer, f32) = (Layer(-3), 0.25);
const NEAR_STARS: (Layer, f32) = (Layer(-2), 0.4);
const DEBRIS: (Layer, f32) = (Layer(-1), 0.65);

/// How long the dashes of the fence around the map are, gap included, and how
/// fast they run along it.
const FENCE_DASH: f32 = 48.0;
const FENCE_SPEED: f32 = 36.0;

/// How close the ship comes before the fence shows, how far to each side of it
/// the fence lights up, and how long each step of its fading is.
const FENCE_REVEAL: f32 = 4.0 * CELL;
const FENCE_SPAN: f32 = 4.0 * CELL;
const FENCE_STEP: f32 = 4.0 * PIXEL;

/// How dark space beyond the map gets, and how close the ship comes before it
/// starts to darken.
const BEYOND_SHADE: f32 = 0.35;
const BEYOND_REVEAL: f32 = 2.0 * FENCE_REVEAL;

/// Hides everything but what is around the `ship`.
pub(super) fn draw_darkness(canvas: &mut Canvas, art: &Art, ship: Vec2, view: Camera2d, visible: Vec2) {
    draw_veil(canvas, art, ship, (view, visible), (1.0, 1.0));
}

/// Draws the dark all round `ship` but for a clearing about it, `scale` times
/// the darkness picture's size, `thick` of the way to as dark as it gets.
pub(super) fn draw_veil(
    canvas: &mut Canvas,
    art: &Art,
    ship: Vec2,
    (view, visible): (Camera2d, Vec2),
    (scale, thick): (f32, f32),
) {
    let size: Vec2 = snapped(art.darkness.size * scale);
    let corner: Vec2 = snapped(ship - size / 2.0);
    let far: Vec2 = visible + size + Vec2::splat(2.0 * ship.length() + view.position.length());
    let black: Color = Color::rgba(0.0, 0.0, 0.0, DARKEST * thick);

    canvas.image_at(&art.darkness, corner, size, Color::WHITE.with_alpha(thick));
    for side in [-far.y, size.y] {
        canvas.rect(corner + Vec2::new(-far.x, side), Vec2::new(size.x + 2.0 * far.x, far.y), black);
    }
    for side in [-far.x, size.x] {
        canvas.rect(corner + Vec2::X * side, Vec2::new(far.x, size.y), black);
    }
}

/// Draws what drifts through a sector: near things faster than far ones.
pub(super) fn draw_weather(
    canvas: &mut Canvas,
    (weather, accent): (Weather, Rgb),
    view: Camera2d,
    visible: Vec2,
    time: f32,
) {
    let (count, drift, size, color): (usize, Vec2, Vec2, Rgb) = match weather {
        Weather::Clear => return,
        Weather::Snow => (110, Vec2::new(-40.0, 90.0), Vec2::ONE, (230, 240, 255)),
        Weather::Embers => (80, Vec2::new(30.0, -110.0), Vec2::ONE, (255, 140, 50)),
        Weather::Dust => (110, Vec2::new(-260.0, 24.0), Vec2::new(2.0, 1.0), accent),
        Weather::Spores => (50, Vec2::new(20.0, -24.0), Vec2::splat(2.0), accent),
        Weather::Rain => (90, Vec2::new(-90.0, 900.0), Vec2::new(1.0, 7.0), (140, 180, 230)),
    };

    let area: Vec2 = visible + Vec2::splat(60.0);
    for i in 0..count {
        let own = |factor: f32| -> f32 { (i as f32 * factor).fract() };
        let near: f32 = 0.6 + 0.8 * own(0.367);
        let sway: Vec2 = from_angle(time * (0.6 + own(0.71)) + own(0.23) * TAU) * 14.0;
        let free: Vec2 = Vec2::new(own(0.618) * area.x, own(0.7549) * area.y) + drift * (time * near) + sway;
        let seen: Vec2 = free - view.position * near;
        let spot: Vec2 = Vec2::new(seen.x.rem_euclid(area.x), seen.y.rem_euclid(area.y)) - area / 2.0;
        let faint: f32 = 0.15 + 0.4 * own(0.911);
        canvas.rect(snapped(view.position + spot), size * PIXEL, opaque(color).with_alpha(faint));
    }
}

/// Draws space: a nebula, whatever hangs in front of it, and the stars.
pub(super) fn draw_backdrop(canvas: &mut Canvas, art: &Art, place: &Place, view: Camera2d, visible: Vec2) {
    let far_view = |canvas: &mut Canvas, (layer, pace): (Layer, f32)| -> Camera2d {
        let camera: Camera2d = Camera2d {
            position: snapped(VIEW_SIZE / 2.0 + (view.position - arena::center()) * pace),
            ..view
        };
        canvas.camera(layer, camera);
        canvas.layer(layer);
        camera
    };

    let camera: Camera2d = far_view(canvas, NEBULA);
    draw_tiled(canvas, &place.nebula, camera, visible, Color::WHITE);

    far_view(canvas, SCENERY);
    let (scenery, pos): &(Sprite, Vec2) = &place.scenery;
    canvas.image(scenery, *pos, 1.0, Color::WHITE);

    let camera: Camera2d = far_view(canvas, FAR_STARS);
    draw_tiled(canvas, &art.stars_far, camera, visible, Color::WHITE);
    let camera: Camera2d = far_view(canvas, NEAR_STARS);
    draw_tiled(canvas, &art.stars_near, camera, visible, Color::WHITE);
    let camera: Camera2d = far_view(canvas, DEBRIS);
    draw_tiled(
        canvas,
        &art.debris,
        camera,
        visible,
        place.edge.lerp(Color::WHITE, 0.15).with_alpha(0.5),
    );
}

/// Covers everything `camera` sees with copies of `sprite`.
fn draw_tiled(canvas: &mut Canvas, sprite: &Sprite, camera: Camera2d, visible: Vec2, tint: Color) {
    let half: Vec2 = visible / 2.0 + Vec2::splat(CELL);
    let (min, max): (Vec2, Vec2) = (camera.position - half, camera.position + half);

    let mut y: f32 = (min.y / sprite.size.y).floor() * sprite.size.y;
    while y < max.y {
        let mut x: f32 = (min.x / sprite.size.x).floor() * sprite.size.x;
        while x < max.x {
            canvas.image_at(sprite, Vec2::new(x, y), sprite.size, tint);
            x += sprite.size.x;
        }
        y += sprite.size.y;
    }
}

/// Draws the rocks in view, each look of them in a single run.
pub(super) fn draw_rocks(world: &World, canvas: &mut Canvas, place: &Place, view: Camera2d, visible: Vec2) {
    let half: Vec2 = visible / 2.0 + Vec2::splat(2.0 * CELL);

    for large in [true, false] {
        let looks: &[Sprite] = place.rocks(large);
        for (look, sprite) in looks.iter().enumerate() {
            for rock in &world.arena.rocks {
                let gap: Vec2 = (rock.center - view.position).abs();
                let in_view: bool = gap.x < half.x && gap.y < half.y;
                if in_view && rock.large == large && rock.variant % looks.len() == look {
                    let drift: Vec2 = if place.loose { scatter(rock.variant) } else { Vec2::ZERO };
                    canvas.image(sprite, rock.center + drift, 1.0, Color::WHITE);
                }
            }
        }
    }
}

/// A couple of pixels in some direction, always the same for a given `seed`.
fn scatter(seed: usize) -> Vec2 {
    let offset = |factor: usize| -> f32 { ((seed * factor) % 5) as f32 - 2.0 };
    Vec2::new(offset(37), offset(53)) * PIXEL
}

/// Draws the energy fence where the map ends, only where the ship comes near it: a
/// stretch of running dashes, brightest in front of the ship and fading away to
/// each side, and thicker once the ship is up against it.
pub(super) fn draw_fence(world: &World, canvas: &mut Canvas, place: &Place, view: Camera2d, visible: Vec2, me: usize) {
    let ship: Vec2 = world.players[me].pos;
    let start: f32 = ((world.time * FENCE_SPEED) % FENCE_DASH / PIXEL).floor() * PIXEL - FENCE_DASH;

    for edge in &world.arena.rim {
        let end: Vec2 = edge.from + edge.along * edge.length;
        let shown: Vec2 = (view.position - (edge.from + end) / 2.0).abs() - (end - edge.from) / 2.0;
        if shown.x > visible.x || shown.y > visible.y {
            continue;
        }

        let gap: f32 = (ship - edge.from).dot(edge.inward).abs();
        let against: bool = gap < PLAYER_SIZE;
        let width: f32 = if against { 2.0 * PIXEL } else { PIXEL };
        let tint: Color = if against {
            place.edge.lerp(Color::WHITE, 0.3)
        } else {
            place.edge
        };
        let strip = |from: f32, to: f32, width: f32| -> (Vec2, Vec2) {
            let corner: Vec2 = edge.from + edge.along * from + edge.inward.min(Vec2::ZERO) * width;
            (corner, edge.along * (to - from) + edge.inward.abs() * width)
        };
        let near: f32 = 1.0 - gap / FENCE_REVEAL;
        if near <= 0.0 {
            continue;
        }
        let middle: f32 = (ship - edge.from).dot(edge.along);
        let offset: f32 = edge.from.dot(edge.along);
        let mut from: f32 = ((middle - FENCE_SPAN).max(0.0) / FENCE_STEP).floor() * FENCE_STEP;
        while from < (middle + FENCE_SPAN).min(edge.length) {
            let to: f32 = (from + FENCE_STEP).min(edge.length);
            let taper: f32 = 1.0 - ((from + to) / 2.0 - middle).abs() / FENCE_SPAN;
            let lit: bool = (offset + from - start).rem_euclid(FENCE_DASH) < FENCE_DASH / 2.0;
            let glow: f32 = ((near * taper).max(0.0) * 4.0).ceil() / 4.0 * if lit { 1.0 } else { 0.35 };
            let (corner, size): (Vec2, Vec2) = strip(from, to, width);
            canvas.rect(corner, size, tint.with_alpha(glow));
            from = to;
        }
    }
}

/// Shades what `view` shows of space beyond the map, so that it reads as out of
/// reach: the closer the `ship` is to where it ends, the darker.
pub(super) fn draw_beyond(world: &World, canvas: &mut Canvas, ship: Vec2, view: Camera2d, visible: Vec2) {
    let gap: f32 = world
        .arena
        .rim
        .iter()
        .map(|edge: &Edge| edge.gap(ship))
        .fold(f32::MAX, f32::min);
    let near: f32 = (1.0 - gap / BEYOND_REVEAL).clamp(0.0, 1.0);
    if near <= 0.0 {
        return;
    }

    let shade: Color = Color::rgba(0.0, 0.0, 0.0, BEYOND_SHADE * near);
    for (corner, size) in &world.arena.beyond {
        let shown: Vec2 = (view.position - (*corner + *size / 2.0)).abs() - *size / 2.0;
        if shown.x < visible.x && shown.y < visible.y {
            canvas.rect(*corner, *size, shade);
        }
    }
    let reach: Vec2 = view.position.abs() + visible + ARENA_SIZE;
    canvas.rect(-reach, Vec2::new(reach.x, 2.0 * reach.y + ARENA_SIZE.y), shade);
    canvas.rect(
        Vec2::new(ARENA_SIZE.x, -reach.y),
        Vec2::new(reach.x, 2.0 * reach.y + ARENA_SIZE.y),
        shade,
    );
    canvas.rect(Vec2::new(0.0, -reach.y), Vec2::new(ARENA_SIZE.x, reach.y), shade);
    canvas.rect(Vec2::new(0.0, ARENA_SIZE.y), Vec2::new(ARENA_SIZE.x, reach.y), shade);
}
