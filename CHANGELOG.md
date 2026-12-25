# Changelog

What changed in each version of Voidstrike.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and the game follows [Semantic Versioning](https://semver.org/): while it is in
0.x, a new feature raises the middle number and a fix the last.

## [0.3.0]

### Added

- **Co-op:** the host's lobby shows a code beside the address, and whoever joins by address types it too, so nobody else on the network can pass for the host.
- **Co-op:** the join screen has keys for the letters of the code, and a button to go back.

### Changed

- **Co-op:** when joining by address fails, you stay on the join screen with what you typed, and it tells a wrong code from a host that did not answer.
- **Co-op:** in the browser, where joining takes the host's invite, the join screen says so instead of asking for an address.
- **Downloads:** a release only comes out when its name, the game's own version and its notes here agree.

### Fixed

- **Co-op:** a broken message from a guest's game can no longer leave their ship stuck for the rest of the run.
- **Co-op:** no broken message, from a guest's game or from the host's, can crash or freeze the game of whoever gets it.
- **Co-op:** the whole crew, and not only the host, sees a Burster blink before it blows up, and beams bend the way they really do where time runs slow.
- **Co-op:** a guest whose game stops answering, or sends far too much, no longer slows down or crashes the host's.
- **Co-op:** an invite works for guests whose clock is up to a day behind the host's.
- **Co-op:** on the title screen, the notice of a failed connection no longer covers the name of the game.

## [0.2.0]

### Added

- **Lighting:** ships, shots and explosions light the map up around them, and rocks cast shadows.
- **Lighting:** whatever is about to hurt you glows on its own, so it shows even where nothing else lights it.
- **Lighting:** in sectors of Darkness, the light of your own ship is about as far as you can see.
- **Options:** a Lighting switch, to play with the map evenly lit as before.

## [0.1.0]

The first release.

### Added

- **Ships:** seven of them, each with its own weapon, charged shot and ability: Vanguard, Bulwark, Phantom, Sentinel, Engineer, Lamprey and Chrono.
- **Campaign:** 25 waves, with a boss at the end of every fifth: the Overlord, the Hive, the Reaper, the Warden and the Nemesis, each gaining a move with every phase.
- **Cards:** after every wave, steel tunings, solar fusions and ship tricks, and void masteries and ascensions; each ship learns five tricks of its own.
- **Upgrade tree:** four upgrades of the ship's own and three general branches, paid with the points each wave earns.
- **AETERNUM:** sectors without end beyond the campaign, each with its own rules and mutations, where the Twins and the Leviathan join the bosses.
- **Co-op:** up to four ships, each a different one, online between the desktop and the browser.
- **Platforms:** play in the browser, or download it for Windows, macOS, Linux and Android.

[0.3.0]: https://github.com/RGomes98/Voidstrike/releases/tag/v0.3.0
[0.2.0]: https://github.com/RGomes98/Voidstrike/releases/tag/v0.2.0
[0.1.0]: https://github.com/RGomes98/Voidstrike/releases/tag/v0.1.0
