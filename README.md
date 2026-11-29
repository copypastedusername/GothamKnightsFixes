# Gotham Knights Fixes

Control fixes for **Gotham Knights (PC, Steam)**: no camera rubber-banding, raw mouse input, responsive running and 180° turns, a faster Batcycle. Pick the fixes you want in the installer.

![installer](docs/installer.png)

## What changes

| | Stock | With the fix |
|---|---|---|
| Camera look | lags behind the mouse ("rubber") | 1:1, no lag at any frame rate |
| Mouse | sensitivity follows the camera FOV, aim acceleration x1.0 → x1.25 | constant sensitivity, no acceleration or smoothing (measured: same rotation for slow and fast moves) |
| Camera follow | 7 / 5 | 20 / 15 (tighter) |
| Turning while running | wide arcs | quicker, without twitching |
| 180° turn while running | 0.22 s running the wrong way + a 1.03 s animation with a stop | 0.02 s start, animation x1.5 |
| Stop after releasing keys | 0.1 s | 0.05 s |
| Batcycle top speed | 2000 (~72 km/h) | 2300 (~83 km/h), acceleration x1.4 |
| Wheelie | slower than riding (1800) | matches the bike |

Every value lives in `tune.txt` and applies while the game runs, no restart.

## Install

1. Download `GothamKnightsFixes-Setup-x.y.z.exe` from [Releases](../../releases).
2. Run it. It finds the game through Steam; otherwise click **Browse…** and pick the game folder.
3. Switch on the fixes you want and click **Install**. Start the game.

The UE4SS console window opens next to the game (switch off **UE4SS console** to hide it). After a launch the installer shows whether the mod loaded.

**Update:** run the new setup and click **Update**. Your `tune.txt` is kept; only the selected fixes change.
**Uninstall:** **Uninstall** removes exactly what was installed and restores files it replaced (for example another `dwmapi.dll`).

No Python or .NET needed: the installer is a single native executable.

### Co-op
- Camera and mouse are local to you.
- The Batcycle change applies **only to your own bike** (it gets a private copy of the config); teammates' bikes stay stock.
- The faster turn animation is a shared asset: teammates' turns also play faster on your screen (visual only).

### Known issues
- A game bug, not this mod: Alt+Tab toggles walk/run (walk is bound to Alt). Press left Alt again.
- Tested on the Steam build of November 2026. Epic: pick the folder manually, untested.
- A game update may break compatibility; uninstalling always returns the game to stock.

## How it works

The mod is a Lua script for [UE4SS](https://github.com/UE4SS-RE/RE-UE4SS). Stock UE4SS crashes in Gotham Knights because the game uses a modified Unreal Engine 4.25, so the installer ships UE4SS v3.0.1 patched for it ([`tools/patch_ue4ss_listeners.py`](tools/patch_ue4ss_listeners.py)).

## Building from source

Requirements: Python 3.10+ with `capstone` and `pefile`, Rust (stable, MSVC).

```
pip install capstone pefile
python installer/build_release.py
```

The script downloads UE4SS v3.0.1, verifies hashes, patches it, runs the tests and produces `dist/GothamKnightsFixes-Setup-<version>.exe`.

## Credits

- [UE4SS](https://github.com/UE4SS-RE/RE-UE4SS) (MIT): the scripting runtime this mod runs on.

Unofficial fan mod, not affiliated with WB Games. No game files are included.
