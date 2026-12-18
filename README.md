# Voidstrike

A roguelite space shooter with an arcade look and sound, built on the
[Redixel](https://github.com/Redixel-Team/Redixel) engine: seven ships, each with
its own weapon, charged shot and ability, a campaign of sectors ending in bosses
fought in phases, AETERNUM beyond it, and co-op for up to four ships.

Play it in the browser at the Redixel showcase.

## Running

```sh
cargo run --release
```

Run it from the repository root: `config/config.json` is read relative to the
working directory (see `config/CONFIG.md`).

## The engine

Voidstrike builds against a tagged release of Redixel, pinned in `Cargo.toml`.
To move to a newer one, change the tag and run `cargo update -p redixel`.

To build against a local checkout of the engine while working on both:

```sh
cargo run --config 'patch."https://github.com/Redixel-Team/Redixel".redixel.path="../Redixel/crates/redixel"'
```

This rewrites `Cargo.lock` to the local engine; restore it with
`git checkout Cargo.lock` before committing.

## Layout

| Path      | What it holds                                                     |
| :-------- | :---------------------------------------------------------------- |
| `src/`    | The game                                                          |
| `assets/` | What the game loads: the sprite atlases and the audio             |
| `config/` | The desktop configuration                                         |
| `tools/`  | Where the art, music and sound come from, and the capture and balance tools |
| `docs/`   | How to use the tools, and how the game is designed                |

## License

The code is under the Apache License 2.0 (`LICENSE`); the art, music and sound
under CC BY-NC-SA 4.0 (`LICENSE-ASSETS`).
