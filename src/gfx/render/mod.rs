//! Draws the map and everything on it, back to front, each kind of thing in a part of
//! its own.

use std::f32::consts::{PI, TAU};

use redixel::prelude::{Blend, Camera2d, Color, Layer, Vec2};

use crate::{
    common::{
        ARENA_SIZE, ASTEROID_WARNING, BEAM_LENGTH, BEAM_WIDTH, BLAST_RADIUS, ENEMY_BULLET_SIZE, GUARD_RADIUS, PIXEL,
        PLAYER_SIZE, Rgb, SPAWN_WARNING, VIEW_SIZE, from_angle, opaque,
    },
    foes::{
        boss::{
            Attack, CLOUD_LIFE, CLOUD_RADIUS, Cast, Cloud, JET_LENGTH, LEAP_HEIGHT, SHELL_ARC, SLAM_LOCK, Shell,
            ZONE_RADIUS,
        },
        enemy::{ARMOR_GAP, BEAM_WARNING, Enemy, MIRROR_SPAN, Mode},
        genesis::Weather,
        kind::{EnemyKind, EnemyStats},
    },
    gfx::{
        art::{Art, Place, Sprite},
        dial,
        effects::CREST_STEP,
        light::Lightmap,
        render::{
            backdrop::{draw_backdrop, draw_beyond, draw_darkness, draw_fence, draw_rocks, draw_veil, draw_weather},
            clocks::{Clocks, mote, pull_progress, pull_spot, speck},
            foes::{draw_ailments, draw_armor, draw_auras, draw_bounty, draw_enemy, draw_eyes, draw_twins, draw_wards},
            map::{draw_beacon, draw_hole, draw_pickup, draw_warnings},
            moves::{draw_cataclysm, draw_cloud, draw_jets, draw_pull, draw_shell, draw_sweeps, smothered},
            ships::{
                draw_charge, draw_copy, draw_dome, draw_grudge, draw_maws, draw_mirrors, draw_muzzle, draw_player,
                draw_rider, draw_sentry, draw_tongues, draw_unseen,
            },
            shots::{draw_bullet, draw_disc, draw_lag, draw_rivets, heading, is_debt, is_missile},
        },
    },
    run::{relic::Relic, sector::Rule, upgrade::Upgrade},
    ships::{
        device::{COPY_TIME, Device, DeviceKind, SENTRY_SIZE},
        mirror::MIRROR_RAY_WIDTH,
        ship::Ship,
        tongue::{HOOK_REEL, Lash, Reach},
        weapon::{Bullet, HOSTILE_COLOR, WeaponType},
    },
    ui::{
        font::Style,
        hud::{BADGE_CORNER, GOLD, GREEN, RED, draw_badge},
        view::{Canvas, snapped},
    },
    world::{
        Asteroid, BASTION_REACH, BEACON_SIZE, Beacon, Decoy, HOLE_CORE, Pickup, Player, REVIVE_RADIUS, SLAM_RADIUS,
        Strike, TWIN_REVIVAL, UNSEEN_BOSS, World,
        arena::{self, CELL, Edge},
        combat::DANCE_REACH,
        pace::Paces,
    },
};

mod backdrop;
pub mod clocks;
mod foes;
mod map;
mod moves;
mod ships;
mod shots;

/// How dark a boss's smog makes everything round a ship inside it, how wide
/// the clearing about the ship stays, and how far in the smog is at its thickest.
const SMOG_MURK: Color = Color::rgba(0.013, 0.038, 0.013, 0.25);
const SMOG_CLEARING: f32 = 0.8;
const SMOG_EDGE: f32 = 0.35;
/// How much of a boss's smog shows over the ships in it.
const SMOG_OVER: f32 = 0.4;

/// Where a boss's pull swallows dust and how far out it draws it from, how much
/// of it, how far round it spirals on the way in and how far round the whole of
/// it turns each fall, how long a grain is from far out to the edge, in how many
/// bends it is drawn, and how many falls a second it makes at first and once
/// pulling, picking up over `PULL_RAMP` seconds.
const PULL_SPAN: (f32, f32) = (110.0, 820.0);
const PULL_MOTES: usize = 90;
const PULL_SPIRAL: f32 = 1.4;
const PULL_TURN: f32 = 0.6;
const PULL_STRETCH: (f32, f32) = (8.0, 240.0);
const PULL_BENDS: usize = 8;
const PULL_PACE: (f32, f32) = (0.35, 0.7);
const PULL_RAMP: f32 = 0.4;
/// How dark it gets out of the ship's sight.
pub const DARKEST: f32 = 246.0 / 255.0;

/// How big a glow, a ball of energy, a lick of fire and a portal usually are.
const GLOW_SIZE: f32 = 33.0 * PIXEL;
const ORB_SIZE: f32 = 9.0 * PIXEL;
const FIRE_SIZE: f32 = 13.0 * PIXEL;
const PORTAL_SIZE: f32 = 25.0 * PIXEL;

/// Draws the map and everything on it, as seen through a `view` that shows
/// `visible` of it. Lights share one run of additive draws under the ships and
/// another over them. `light` darkens and colors all that does not shine by itself.
pub fn draw_world(
    world: &World,
    canvas: &mut Canvas,
    (art, clocks, light): (&Art, &Clocks, &Lightmap),
    view: Camera2d,
    visible: Vec2,
    me: usize,
) {
    let place: &Place = art.place(world.wave);
    draw_backdrop(canvas, art, place, view, visible);

    canvas.camera(Layer::WORLD, view);
    canvas.layer(Layer::WORLD);
    draw_rocks(world, canvas, place, view, visible);
    draw_beyond(world, canvas, world.players[me].pos, view, visible);
    draw_fence(world, canvas, place, view, visible, me);
    draw_cataclysm(world, canvas, view, visible);
    for asteroid in &world.asteroids {
        let near: f32 = 1.0 - (asteroid.timer / ASTEROID_WARNING).clamp(0.0, 1.0);
        canvas.disc(asteroid.pos, 6.0 + 22.0 * near, Color::rgba(0.0, 0.0, 0.0, 0.15 + 0.3 * near));
    }
    for pickup in &world.pickups {
        draw_pickup(world, canvas, art, pickup);
    }
    if let Some(beacon) = &world.objective.beacon {
        draw_beacon(canvas, art, beacon, world.time);
    }

    if let Some(hole) = world.perils.hole {
        draw_hole(canvas, art, hole, (world.time, clocks));
    }
    for mine in &world.perils.mines {
        let lit: bool = (clocks.at(*mine, world.time) * 1.5 + mine.x * 0.013).fract() < 0.4;
        canvas.image(art.mine(lit), *mine, 1.0, Color::WHITE);
    }

    let dark: bool = world.ruled_by(Rule::Darkness);
    if !dark {
        draw_lights(world, canvas, (art, clocks), me);
    }

    for enemy in &world.enemies {
        draw_enemy(world, canvas, art, (enemy, clocks));
    }
    let hungry: bool = world.players[me].loadout.ship == Ship::Lamprey;
    for enemy in &world.enemies {
        draw_ailments(canvas, art, (enemy, hungry && World::edible(enemy)));
    }
    for quarry in world.enemies.iter().filter(|e: &&Enemy| e.quarry) {
        draw_bounty(canvas, art, quarry, world.time);
    }
    draw_rivets(world, canvas, art);
    for husk in &world.husks {
        draw_enemy(world, canvas, art, (husk, clocks));
    }
    for cloud in &world.fallout.clouds {
        draw_cloud(
            canvas,
            cloud,
            (clocks.of(Clocks::cloud(cloud)).unwrap_or(world.time), &clocks.domes),
            1.0,
        );
    }
    for shell in &world.fallout.shells {
        draw_shell(canvas, shell);
    }
    for pilot in (0..world.players.len()).filter(|&i: &usize| world.players[i].alive()) {
        for pos in world.drones(pilot) {
            canvas.image(&art.drone, pos, 1.0, Color::WHITE);
        }
    }
    draw_maws(world, canvas, art);
    draw_tongues(world, canvas, art);
    for pilot in 0..world.players.len() {
        draw_player(world, canvas, art, pilot);
    }
    draw_mirrors(world, canvas, art);
    for dome in &world.devices {
        draw_sentry(world, canvas, art, dome);
    }
    for turret in world.devices.iter().filter(|d: &&Device| d.kind == DeviceKind::Turret) {
        let ending: bool = turret.timer < 1.0 && (world.time * 12.0).fract() < 0.5;
        let tint: Color = if ending {
            Color::rgb(1.0, 0.5, 0.4)
        } else {
            Color::WHITE
        };
        canvas.image(art.turret(turret.facing), turret.pos, 1.0, tint);
        let left: Vec2 = snapped(turret.pos + Vec2::new(-18.0, 24.0));
        canvas.bar(
            left,
            Vec2::new(36.0, PIXEL),
            turret.timer / turret.life,
            opaque(world.ship_color(turret.owner)),
        );
    }
    for asteroid in &world.asteroids {
        canvas.image(
            art.asteroid(clocks.at(asteroid.pos, world.time)),
            asteroid.in_flight(),
            1.0,
            Color::WHITE,
        );
    }
    world.fx.draw_matter(canvas);
    for cloud in &world.fallout.clouds {
        draw_cloud(
            canvas,
            cloud,
            (clocks.of(Clocks::cloud(cloud)).unwrap_or(world.time), &clocks.domes),
            SMOG_OVER,
        );
    }
    let murk: f32 = smothered(world, world.players[me].pos);
    if murk > 0.0 {
        let ship: Vec2 = world.players[me].pos;
        canvas.rect(view.position - visible, visible * 2.0, SMOG_MURK.with_alpha(SMOG_MURK.a * murk));
        draw_veil(canvas, art, ship, (view, visible), (SMOG_CLEARING, murk));
    }
    if light.on {
        light.draw(canvas);
    } else if dark {
        draw_darkness(canvas, art, world.players[me].pos, view, visible);
    }
    if dark {
        draw_lights(world, canvas, (art, clocks), me);
        draw_eyes(world, canvas);
    }

    for glass in world.bullets.iter().filter(|b: &&Bullet| is_debt(b)) {
        canvas.image(art.hourglass(world.time), glass.pos, 1.0, Color::WHITE);
    }
    for bullet in world.bullets.iter().filter(|b: &&Bullet| is_missile(b)) {
        let sprite: &Sprite = if bullet.size < WeaponType::Missiles.stats().size {
            art.mini_missile(heading(bullet))
        } else {
            art.missile(heading(bullet))
        };
        canvas.image(sprite, bullet.pos, 1.0, Color::WHITE);
    }

    let paces: Paces = world.paces();
    canvas.blend(Blend::Additive);
    for pilot in 0..world.players.len() {
        draw_muzzle(world, canvas, art, pilot);
        draw_charge(world, canvas, art, pilot);
    }
    let core: f32 = world.players[me].loadout.rank(Upgrade::PowerCore) as f32;
    for bullet in &world.bullets {
        if bullet.friendly && core > 0.0 && !bullet.well {
            let glow: Color = opaque(bullet.color()).with_alpha(0.08 * core);
            draw_glow(canvas, art, bullet.pos, 0.3 + 0.08 * core, glow);
        }
        if !bullet.friendly && paces.at(bullet.pos) < 1.0 {
            draw_lag(canvas, art, bullet);
        }
        let lance: bool = bullet.charged && bullet.weapon == WeaponType::Railgun;
        if bullet.ghost && !lance && world.arena.solid_at(bullet.pos) {
            let flicker: f32 = 0.25 + 0.15 * (world.time * 24.0 + bullet.pos.x * 0.1).sin();
            let color: Color = opaque(bullet.color());
            canvas.ring(bullet.pos, bullet.size * 0.7, color.with_alpha(flicker + 0.2));
            draw_orb(canvas, art, bullet.pos, bullet.size / 12.0, color.with_alpha(flicker));
        } else {
            draw_bullet(canvas, art, bullet, world.time);
        }
    }
    draw_sweeps(world, canvas, art, (view, visible));
    for boss in world.enemies.iter().filter(|e: &&Enemy| e.kind.is_boss()) {
        draw_jets(canvas, art, boss, (&paces, &world.shields(), clocks.enemy(boss, world.time)));
    }
    draw_weather(canvas, place.weather, view, visible, world.time);
    if world.fx.glare() > 0.0 {
        let reach: Vec2 = visible + Vec2::splat(4.0 * CELL);
        canvas.rect(view.position - reach / 2.0, reach, Color::WHITE.with_alpha(world.fx.glare()));
    }
    canvas.blend(Blend::Alpha);
    world.fx.draw_popups(canvas);
}

/// How many specks a black hole draws in, how far from it they start, and how
/// many times a second each one falls in.
const HOLE_SPECKS: usize = 60;
const HOLE_REACH: f32 = 380.0;
const HOLE_FALL: f32 = 0.3;

/// Draws the lights under the ships: warnings, explosions and auras.
fn draw_lights(world: &World, canvas: &mut Canvas, (art, clocks): (&Art, &Clocks), me: usize) {
    let ship: Ship = world.players[me].loadout.ship;

    canvas.blend(Blend::Additive);
    draw_warnings(world, canvas, (art, clocks));
    world.fx.draw_lights(canvas, art, ship);
    for decoy in &world.decoys {
        let tint: Color = opaque(world.ship_color(me)).with_alpha(0.7);
        canvas.image(art.ship(ship, decoy.facing), decoy.pos, 1.0, tint);
    }
    for dome in world.devices.iter().filter(|d: &&Device| d.kind == DeviceKind::Dome) {
        draw_dome(world, canvas, dome);
    }
    dial::draw_bent(world, canvas);
    for wing in &world.wings {
        draw_copy(world, canvas, art, wing);
    }
    for pilot in (0..world.players.len()).filter(|&p: &usize| world.players[p].alive()) {
        draw_unseen(world, canvas, art, pilot);
        draw_grudge(world, canvas, art, pilot);
        draw_rider(world, canvas, art, pilot);
    }
    draw_auras(world, canvas, art);
    for boss in world.enemies.iter().filter(|e: &&Enemy| e.cast.is_some()) {
        draw_pull(canvas, art, boss, clocks);
    }
    draw_twins(world, canvas);
    for &(pos, life, _) in &world.embers {
        let left: f32 = life / 1.4;
        let flicker: f32 = 0.8 + 0.2 * (world.time * 30.0 + pos.x).sin();
        canvas.disc(pos, 26.0 * left + 6.0, Color::rgba(1.0, 0.45, 0.1, 0.45 * left * flicker));
        canvas.disc(pos, 12.0 * left + 3.0, Color::rgba(1.0, 0.85, 0.4, 0.6 * left));
    }
    for (a, b) in world.tethers() {
        let (from, to): (Vec2, Vec2) = (world.players[a].pos, world.players[b].pos);
        let pulse: f32 = 0.55 + 0.35 * (world.time * 9.0).sin();
        canvas.line(from, to, 2.0 * PIXEL, opaque(world.ship_color(a)).with_alpha(pulse));
        canvas.line(from, to, PIXEL, Color::WHITE.with_alpha(pulse));
    }
    for enemy in world.enemies.iter().filter(|e: &&Enemy| e.kind.is_boss()) {
        draw_wards(world, canvas, enemy);
        draw_armor(
            canvas,
            enemy,
            (&world.paces(), &world.shields(), clocks.enemy(enemy, world.time)),
        );
    }
    canvas.blend(Blend::Alpha);
}

fn draw_glow(canvas: &mut Canvas, art: &Art, pos: Vec2, scale: f32, color: Color) {
    canvas.sized(&art.glow, pos, GLOW_SIZE * scale, color);
}

/// Draws a ball of energy.
fn draw_orb(canvas: &mut Canvas, art: &Art, pos: Vec2, scale: f32, color: Color) {
    canvas.sized(&art.orb, pos, ORB_SIZE * scale, color);
    canvas.sized(&art.orb, pos, ORB_SIZE * scale * 0.5, Color::rgba(1.0, 1.0, 1.0, 0.9));
}
