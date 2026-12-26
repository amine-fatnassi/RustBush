<img src="design/logo/app-icon.png" width="72" alt="RustBush logo">

# RustBush

A light League of Legends companion for Windows, in native Rust. It uses FaceCheck's data servers, and OP.GG's statistics for ARAM builds, without Overwolf or a browser.

**[Download the latest version](https://github.com/amine-fatnassi/RustBush/releases/latest)**: run `RustBush-Setup`, no administrator needed.

![Home](design/screens/home.png)

| Champ select window | In-game overlay (Ctrl+X) |
|---|---|
| <img src="design/screens/champ-select-window.png" width="300" alt="Champ select window"> | <img src="design/screens/overlay-build.png" width="480" alt="In-game overlay"> |

More pictures are in [`design/screens`](design/screens).

## Use it

Start RustBush from the Start menu. It opens its window and stays in the tray; closing the window frees its memory. Set League to
**Borderless** or **Windowed**, or nothing can show over the game.

The installer isn't signed, so Windows may warn you when you open it. Uninstall it from Windows' settings like any other app.

- **Champ select**: a narrow window opens next to League with your build, picks and bans, both teams and matchup tips. The **Champ select window** button in the top bar opens it any time.
- **Pushing**: Push all, or runes, items and spells one by one. It can also push when you lock in. It never asks anything.
- **In the match**: nothing shows until you press **Ctrl+X**. It opens and closes the overlay: both teams, your build with your pace against the average one tier above you and objective timers, and matchup tips. Click a tab or press **Ctrl+T** to change page; clicks anywhere else still go to the game.
- **After it**: the full report opens.

Settings has four themes, and every key can be changed.

## Your rune pages

RustBush uses its own page (its name starts with `RB:`), or a free slot. If all your slots are taken it borrows the page you have
selected, keeps a copy, and puts it back once the match or draft is over. RustBush must be running in the tray to do that.

It never uploads anything about you by itself. Settings has a button to send your real rank to FaceCheck.

## Not included

- Jungle camp timers, fight damage and gold per minute: Riot's in-game API doesn't provide them.
- TFT, Arena, highlights, giveaways, ads and premium.

## Code

| | |
|---|---|
| `src/theme.rs` | the design kit: themes, type, icons, controls. `--ui --screen kit` shows it |
| `src/ui/` | one file per screen; `select.rs` also holds the champ select window |
| `src/raster.rs`, `src/window.rs` | drawing on the CPU, and the windows |
| `src/overlay.rs`, `src/tray.rs` | in-game overlay, and the tray process |
| `src/league.rs`, `src/net.rs` | League client and pushing; FaceCheck's servers and caching |

`cargo build --release` puts the program in `target/release`. `cargo test --release` runs the tests.
`installer/rustbush.iss` makes the setup wizard with Inno Setup 7, into `target/installer`.

`--ui --screen <name> --shot file.png --after 8` saves a picture of a screen; `--side` opens the champ select window. To test without League,
run `tools/mock-league.js` and set `RUSTBUSH_LEAGUE_DIR` and `RUSTBUSH_DATA` (required, so tests can't touch your settings).

Settings and cache live in `%LOCALAPPDATA%\RustBush`.
Fonts: Geist (OFL) and Lucide icons (ISC); licences are in `assets/fonts`.

## Legal

RustBush is an unofficial fan project. It isn't affiliated with FaceCheck, OP.GG or Overwolf.

RustBush isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or
managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.
