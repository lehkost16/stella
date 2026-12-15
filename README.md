# Stella

Pure Rust native, cross-platform minimalist transparent pixel desktop companion (currently bundled with **234 playable ★5** World Flipper characters, extensible to additional sprite packs). Zero Qt, zero GTK, zero compositor hardcoding.

- **Zero-Border Cross-Platform Transparent Overlay**:
  - **Linux (Wayland)**: Native `wlr-layer-shell` + `wp_fractional_scale_v1` + `wp_viewporter` (`1:1` physical pixels, zero borders, zero tiling, native `wl_region` click-through); falls back to `winit + wgpu` on GNOME/X11.
  - **Windows 10/11**: Native `WS_EX_LAYERED` + `UpdateLayeredWindow` (`AC_SRC_ALPHA` per-pixel alpha transparency, automatic `alpha == 0` click-through, taskbar-hidden, zero console window flash, zero GPU/DX12 transparency issues).
  - **macOS**: Native `winit + wgpu` Metal (`PostMultiplied` un-premultiplied compositing, shadowless overlay, CoreGraphics cursor click-through via `setIgnoresMouseEvents`).
- **Automatic System Light/Dark Theme**: Reads the OS color scheme natively (FreeDesktop XDG Portal, `gsettings`, GTK/KDE configs, macOS/Windows) and tracks live system switches with zero idle overhead.
- **Zero-Waste Performance**: Shaped text buffer caching, cropped frame caching, per-slot dirty-rect shm blitting, and adaptive 60 FPS (action/FX) / 30 FPS (stroll/hop) / 15–20 FPS (nap/look-around) / exact multi-second kernel sleep when idle.
- **Minimalist VPet Companion**: Fixed-size solo pixel companion (`neutral`, `walk_front`, `skill_ready`, `kachidoki`, `special_land → special_pose`), 3 switchable movement modes (**Edge** / **Free** / **Pinball**, persisted across restarts), cozy random VPet behaviors (napping with floating pixel `Z`, joyful hops with `♪`, curious glances with `?`, hover/click affection `♥`, wake-up `!`, subtle walking puffs), **36 tailored pure-pixel skill effects** (`6 elements × 6 original skill archetypes`: Front/Target/Burst/Heal/Orbit/Buff, zero oversized glow clutter), drag-to-place anywhere, right-drag slingshot pinball launch (auto-casts crisp `skill_ready` at the apex of high arcs, toggleable), curated short Japanese lines, sleek hover dock (`< • 角色名 > | ⚡ ↗ [模式] ↻ ×`), and a responsive 2-row translucent character drawer (up to 16 characters per page on wide desktops).

## Build, Install & Run
```bash
cargo build --release
cargo test

# Linux local install (~/.local/bin/stella + ~/.local/share/stella/assets)
install -Dm755 target/release/stella ~/.local/bin/stella
mkdir -p ~/.local/share/stella && cp -a assets ~/.local/share/stella/

# Windows (PowerShell): keep assets/ beside stella.exe (or under %LOCALAPPDATA%\stella\assets)
# cargo build --release
# copy target\release\stella.exe dist\ && xcopy /E /I assets dist\assets

# macOS: keep assets/ beside stella (or inside Stella.app/Contents/Resources/assets)
# cargo build --release && ./target/release/stella

stella                              # Borderless transparent desktop companion
stella --compact                    # Compact movable window fallback
stella --render-preview preview.png
```

## Controls
- **Left-click**: Cheer (`kachidoki`) + cycle curated short Japanese lines (gives mid-air bounce boost while flying).
- **Left-drag**: Pick up & place anywhere on the desktop (stays calmly where dropped before resuming 2D roaming).
- **Double-click**: Play smooth signature entry animation (`special_land → special_pose`, dialogue cleared).
- **Dock `⚡` (or `Space`)**: Left-click casts the character's crisp pure-pixel skill motion (`skill_ready` + compact element-specific pixel ring & particles); right-click toggles **pinball apex auto-cast** ON/OFF (triggers only at the top of a pinball arc, never while casually strolling).
- **Right-drag**: Immediately pull slingshot arrow & launch pinball-bouncing across your desktop (does not open the picker).
- **Click character name on dock**: Open translucent 2-row character drawer right beside the character (element/★ filter, scroll pages, type to search, right-click card to favorite, `★抽` random).
- **Hover dock**: `< • 角色名 > | ⚡施法(左放/右自动开关) · ↗弹射/拉弓 · [模式]贴边/自由/弹射(左正切/右反切, 键M) · ↻自动轮播(5m) · ×退出`.
