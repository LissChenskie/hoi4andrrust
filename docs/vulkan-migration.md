# Vulkan backend (Windows + Android)

## Status

- **Windows: working and verified.** The release build (`cargo build --release`)
  runs through the Vulkan backend and logs the selected adapter, for example:

      [vulkan] adapter: AMD Radeon RX 5700 (Vulkan, DiscreteGpu)

  Main menu, country select, and the map viewer were exercised on that build:
  textures, flags, panels, text, scissor clipping, mouse and keyboard input all
  render and respond through `wgpu`.
- **Android: code complete, packaging pending.** `cargo check --bin hoi4-mobile
  --target aarch64-linux-android` passes, including the native-activity entry
  point, lifecycle handling and app-private storage. An APK has **not** been
  built or run on a device yet because this machine has no Android SDK, NDK,
  `adb`, Gradle, or `cargo-ndk`.

## Architecture

Gameplay and UI modules call the Vulkan API (`use vulkan::prelude::*;`). The
crate at `crates/vulkan` implements that 2D API on top of `winit 0.29` and
`wgpu 0.19`.

- `crates/vulkan/src/render.rs`
  - wgpu instance restricted to `Backends::VULKAN`; this is deliberate so the
    Windows test path and Android use the same driver stack.
  - One 2D pipeline and one dynamic vertex buffer. Draw calls append triangles
    to a per-frame batch; batches split only when the texture or scissor
    changes. This keeps state changes low on the Mali G72 MP3.
  - Non-sRGB `Rgba8Unorm` swapchain format, `Fifo` present mode, alpha blending.
  - Map textures are uploaded once; the glyph atlas uploads only new glyphs and
    updates dirty subregions.
  - Scissor rectangles are supported for clipped UI panels.
- `crates/vulkan/src/window.rs`
  - `next_frame().await` is driven by `RedrawRequested` through a small custom
    executor; one poll per displayed frame, one present per frame.
  - Desktop: `run()` creates the window, device and renderer once.
  - Android: `run_android()` waits for `Resumed`, creates the window and (on the
    first resume) the device. `Suspended` drops the swapchain and window while
    keeping the device, textures and game state, so an app switch resumes into
    the same campaign.
- `crates/vulkan/src/input.rs`
  - Keyboard, mouse, wheel, touch and IME input exposed through the input
    functions used by the game.
- `crates/vulkan/src/platform.rs`
  - Soft-keyboard toggle and the Android app-private data path.
- `crates/vulkan/src/text.rs`
  - `fontdue` rasterisation into the shared glyph atlas.
- `src/platform_storage.rs`
  - Android saves go to `vulkan::platform::android::internal_data_path()` (`getFilesDir()`);
    desktop keeps the existing `data/` folder.

## Windows

```powershell
$env:CARGO_TARGET_DIR = "F:\CargoTarget"
cargo run --release
```

A Vulkan-capable GPU driver is required. The selected adapter is printed to
stderr at startup. There is no OpenGL/DX fallback: a machine without Vulkan
fails with a clear `no Vulkan adapter found` message.

Verification used in this repository:

```powershell
cargo check --all-targets
cargo test --lib --bin hoi4-mobile
cargo build --release
```

## Android

### Already working

```powershell
rustup target add aarch64-linux-android
cargo check --bin hoi4-mobile --target aarch64-linux-android
```

This compiles the whole game, the wgpu Vulkan backend, winit's Android backend
and the `android_main(app)` entry point. It does not require the NDK because no
linking is performed.

### Remaining packaging work

The APK needs a shared-library target and the Android build tools:

1. Install the Android SDK command-line tools, platform/build-tools and an NDK
   (r26 or newer), plus `cargo-ndk` and Gradle.
2. Build the native library for `arm64-v8a` (Mali G72 MP3 is 64-bit) with
   Vulkan enabled. The game executable currently uses `#![no_main]` on Android
   and exports `android_main`; for packaging it should be produced as a
   `cdylib` (for example through a small Android wrapper crate that includes
   `src/main.rs`, or by moving the shell entry into a library target).
3. Package a NativeActivity (or GameActivity) project that loads the `.so` and
   declares `android.app.lib_name`. Vulkan needs no Java-side GL setup, but the
   manifest must not request a GLES-only configuration.
4. Push the local `data/hoi4` files to the device. The Android entry point sets
   the working directory to the app's external files directory, so a debuggable
   build can load them directly:

   ```powershell
   adb push data /sdcard/Android/data/<package>/files/data
   adb install -r target\android\hoi4-mobile.apk
   adb logcat -s hoi4-mobile RustStdoutStderr
   ```

   For a distributable APK, extract the same files from the APK assets on first
   run instead. The first frame should log the Vulkan adapter, e.g.
   `Mali-G72 MP3`.

### Mali G72 MP3 checks

- Keep to the single-pipeline batch renderer; avoid per-frame buffer creation.
- Keep MSAA off (`sample_count = 1`), which is the current default.
- Watch `adb shell dumpsys gfxinfo` and `adb logcat` for `VK_ERROR_*` and surface
  loss; the renderer already reconfigures the swapchain on `Lost`/`Outdated`.
- The atlas is 2048x2048 with linear filtering; this is well within Mali limits.

## Files

- `Cargo.toml`: path dependency on the local `crates/vulkan`.
- `crates/vulkan/`: the Vulkan backend.
- `src/main.rs`: desktop `main` and Android `android_main` entry points.
- `src/platform_storage.rs`: Android `getFilesDir()` saves.
- `tools/audit/cargo-ac0ee26.lock`: pinned historical lock for the upstream audit
  snapshot; it deliberately still names the old upstream dependencies and is
  not used by the game build.
