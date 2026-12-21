# HOI4 Mobile - Rust prototype

An independent, early-stage grand-strategy prototype. The current milestone is
deliberately small: a main menu, country selection, a local province-raster map
viewer, and province ID lookup. It is not yet a playable HOI4 replacement.

## Current milestone

- Rust application shell with a Vulkan (`wgpu`) renderer. Gameplay and UI
  modules use the local `vulkan` API (`crates/vulkan`) and render only through
  Vulkan on Windows and Android.
- Main menu and navigation to country select and the map viewer.
- Loads a local BMP province raster and HOI4 definition table (semicolon-delimited
  vanilla format, comma-delimited also accepted).
- Displays the source raster with nearest-neighbour filtering so province colours
  are not blurred.
- Supports zoom buttons, mouse-wheel zoom, drag-to-pan, and tapping/clicking to
  resolve a pixel to a province ID.
- Parses local Clausewitz state files, shows a selected province's state ID, and
  draws state boundaries as a translucent overlay when membership data is
  available.
- Does not bundle Paradox map assets or decompiled game code.

## Local map input

The prototype expects files at:

    data/hoi4/map/provinces.bmp
    data/hoi4/map/definition.csv
    data/hoi4/history/states/*.txt (optional, for province-to-state membership)

Put only data you are legally entitled to use in this local folder. It is ignored
by Git and should not be committed. Without those files, the app shows an explicit
empty-state message rather than inventing fake province data.

The Android file-picker / Storage Access Framework import flow is not implemented
yet; the loader currently uses relative filesystem paths. On Android, saves are
written to the app-private `getFilesDir()` directory.

## Run the desktop prototype

Install a current Rust toolchain and a Vulkan-capable GPU driver, then run:

    cargo run --release

The renderer forces the Vulkan backend. The selected adapter is logged at startup:

    [vulkan] adapter: AMD Radeon RX 5700 (Vulkan, DiscreteGpu)

Windows was used for the verification runs in this repository; the same backend
code is compiled for Android. Android packaging and on-device testing are still
pending: see [docs/vulkan-migration.md](docs/vulkan-migration.md) for the current
status and the remaining APK steps.

Testing:

    cargo check --all-targets
    cargo test --lib --bin hoi4-mobile

## Project notes

- [Vulkan backend status and Android packaging](docs/vulkan-migration.md)
- [HOI4 map tooling research](docs/research/hoi4_map_tooling.md)
- [AnalyticalEngine source audit](docs/research/analytical_engine.md)
- [AnalyticalEngine next steps](docs/research/analytical_engine_next_steps.md)
- [Architecture decision](docs/architecture_decision.md)

## Roadmap

1. Main menu and local raster viewer.
2. Province ID lookup, state membership parsing, state-border overlay, and basic
   zoom/pan (implemented in the prototype).
3. Improve touch gestures and add a true Android file-import flow.
4. Validate map completeness and cross-file references.
5. Add country ownership colours and further map layers.
6. Android packaging and on-device profiling on Mali G72 MP3.
7. Simulation and gameplay systems only after map foundations are stable.

This project is independent and is not affiliated with or endorsed by Paradox
Interactive.
