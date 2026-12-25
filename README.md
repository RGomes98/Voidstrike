<div align="center">

# VOIDSTRIKE

**Seven ships. Twenty-five waves. One arcade machine that never ends.**

<img src="docs/media/boss.webp" alt="The Leviathan diving out of a portal after a Vanguard" width="100%">

[![Play in your browser](https://img.shields.io/badge/Play-in%20your%20browser-orange?style=for-the-badge)](https://redixel-web.vercel.app/?play=voidstrike)
[![Download](https://img.shields.io/badge/Download-Windows%20·%20macOS%20·%20Linux%20·%20Android-blue?style=for-the-badge)](https://github.com/RGomes98/Voidstrike/releases/latest)
[![Built with Redixel](https://img.shields.io/badge/Built%20with-Redixel-red?style=for-the-badge)](https://github.com/Redixel-Team/Redixel)

</div>

Voidstrike is a roguelite space shooter drawn and heard like an old arcade cabinet.
Pick a ship and fight through 25 waves of a campaign, with a boss at the end of every fifth.
Spend the points from each wave on the ship's upgrade tree, and pick a card after every wave to fuse your weapons into something new.
Then go beyond known space, alone or with up to three friends.

It runs in the browser with nothing to install, and on Windows, macOS, Linux and Android.

## Seven ships, seven ways to fight

<table>
<tr>
<td width="50%"><img src="docs/media/ship_vanguard.webp" alt="A charged comet through a line of foes, then a boost after it" width="100%"><br><b>Vanguard</b><br>A charged comet through a line of foes, then a boost after it</td>
<td width="50%"><img src="docs/media/ship_bulwark.webp" alt="Full Circle: the shockwave goes out all around, into the swarm closing in" width="100%"><br><b>Bulwark</b><br>Full Circle: the shockwave goes out all around, into the swarm closing in</td>
</tr>
<tr>
<td width="50%"><img src="docs/media/ship_phantom.webp" alt="Dragged in by the Warden's pull, and out of it with a warp jump" width="100%"><br><b>Phantom</b><br>Dragged in by the Warden's pull, and out of it with a warp jump</td>
<td width="50%"><img src="docs/media/ship_sentinel.webp" alt="The Reaper rams the dome, and bounces off it" width="100%"><br><b>Sentinel</b><br>The Reaper rams the dome, and bounces off it</td>
</tr>
<tr>
<td width="50%"><img src="docs/media/ship_engineer.webp" alt="Twin turrets, firing missiles and scattering rivets" width="100%"><br><b>Engineer</b><br>Twin turrets, firing missiles and scattering rivets</td>
<td width="50%"><img src="docs/media/ship_lamprey.webp" alt="The maw, held: every foe around is sucked into it" width="100%"><br><b>Lamprey</b><br>The maw, held: every foe around is sucked into it</td>
</tr>
<tr>
<td width="50%"><img src="docs/media/ship_chrono.webp" alt="The time field, held under the Reaper's barrage" width="100%"><br><b>Chrono</b><br>The time field, held under the Reaper's barrage</td>
<td width="50%"></td>
</tr>
</table>

Every ship has its own weapon, a charged shot of it and an ability.

| Ship         | Weapon                                   | Charged shot                                              | Ability                                       |
| :----------- | :--------------------------------------- | :-------------------------------------------------------- | :-------------------------------------------- |
| **Vanguard** | Pulse laser                              | Comet                                                     | Boost                                         |
| **Bulwark**  | Hammer cannon                            | Shockwave                                                 | Ramming shield                                |
| **Phantom**  | Needlers                                 | Phase blades                                              | Warp jump                                     |
| **Sentinel** | Shield disc that hops from foe to foe    | Mirror: sends shots, beams and breath back                | Dome that takes every blow for those under it |
| **Engineer** | Riveter: rivets stay where they hit      | Recall: every rivet flies home through what is in the way | Turret                                        |
| **Lamprey**  | Tongue lash                              | Hook: swallows weak foes whole, drains bosses             | Maw: sucks every foe into its mouth           |
| **Chrono**   | Echo gun: shots fire again by themselves | Time debt: what is done inside it is done again           | Time field that slows whatever can hurt you   |

## Cards and fusions

<img src="docs/media/cards.webp" alt="The card table after a wave, a fusion picked, and the next wave fought with the fused weapon" width="100%">

After every wave you are dealt cards:

- **steel** tunings;
- **solar** fusions of weapons and tricks of the ship;
- **void** masteries and ascensions.

Each ship learns its own five tricks, and no card repeats what a relic or another card already does.

## Bosses fought in phases

Five bosses guard the campaign: the Overlord, the Hive, the Reaper, the Warden and the Nemesis.
Beyond it, the Twins and the Leviathan join them.
Each boss gains a move with every phase.
Some come guarded, behind generators, eggs, armor or a mirror, and the game tells you how to get through.

## Co-op for up to four

<img src="docs/media/coop.webp" alt="Sentinel, Lamprey, Bulwark and Chrono fighting one wave together" width="100%">

Host a game, or join one with the address and the code its host sees.
From a browser, scan the QR code the host shows instead.
Every ship in a crew is a different one.
Online play works between the desktop and the browser.

## AETERNUM

<img src="docs/media/aeternum.webp" alt="A dark sector beyond known space, overrun by a horde" width="100%">

Win the campaign and AETERNUM opens: sectors without end, each with its own rules, mutations, stops and bosses that are made up on the spot.

## Controls

|               | Keyboard and mouse                    | Touch          |
| :------------ | :------------------------------------ | :------------- |
| Move          | WASD or arrows                        | Left stick     |
| Aim and shoot | Mouse, left button                    | Right stick    |
| Charged shot  | Hold the right button, let go to fire | Charge button  |
| Ability       | Space                                 | Ability button |
| Swap weapon   | Q or mouse wheel                      | Swap button    |
| Upgrade tree  | Tab                                   |                |
| Pick a card   | 1, 2, 3                               | Tap            |
| Pause         | P                                     |                |

## Development

```sh
cargo run --release
```

Run it from the repository root, because `config/config.json` is read relative to the working directory (see `config/CONFIG.md`).

Voidstrike builds against a tagged release of Redixel, pinned in `Cargo.toml`.
To move to a newer one, change the tag and run `cargo update -p redixel`.
To build against a local checkout of the engine:

```sh
cargo run --config 'patch."https://github.com/Redixel-Team/Redixel".redixel.path="../Redixel/crates/redixel"'
```

This rewrites `Cargo.lock`, so restore it with `git checkout Cargo.lock` before committing.

To throw broken network messages at the game, run `cargo +nightly fuzz run -s none to_host`, or `to_crew`, with [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz); `fuzz/` pins the engine too, so change its tag along with the game's and copy `Cargo.lock` over `fuzz/Cargo.lock`.

Pushing a `v*` tag builds the game for Windows, macOS, Linux and Android and attaches it to a release, with that version's section of [CHANGELOG.md](CHANGELOG.md) as its notes.
The release fails before building anything unless the tag is the version in `Cargo.toml` and that section exists.
A pull request that changes `src/` or `assets/` has to change `CHANGELOG.md` too, or carry the `skip-changelog` label.
The macOS build is not signed, so open it the first time with a right click and _Open_.
The Linux build needs ALSA (`libasound2`), and runs on distributions as old as Ubuntu 20.04, Debian 10 and RHEL 8.

| Path      | What it holds                                                                                       |
| :-------- | :-------------------------------------------------------------------------------------------------- |
| `src/`    | The game                                                                                            |
| `assets/` | What the game loads: the sprite atlases and the audio                                               |
| `config/` | The desktop configuration                                                                           |
| `docs/`   | How the game is designed ([design.md](docs/design.md)), and the clips on this page in `docs/media/` |

## License

The code is under the Apache License 2.0 (`LICENSE`).
The art, music and sound are under CC BY-NC-SA 4.0 (`LICENSE-ASSETS`).
