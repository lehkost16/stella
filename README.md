# Stella

Pure Rust native, cross-platform minimalist transparent pixel desktop companion (currently bundled with **234 playable ★5** World Flipper characters, extensible to additional sprite packs). Zero Qt, zero GTK, zero compositor hardcoding.

- **Zero-Border 1:1 Physical-Pixel Wayland Overlay**: Native `wlr-layer-shell` + `wp_fractional_scale_v1` + `wp_viewporter` so original nearest-neighbor pixels and CJK text render 1:1 to physical display pixels with zero borders, zero tiling, and click-through everywhere outside the character. Falls back seamlessly to `winit + wgpu` on GNOME / X11 / macOS / Windows (or `--compact`).
- **Automatic System Light/Dark Theme**: Reads the OS color scheme natively (FreeDesktop XDG Portal, `gsettings`, GTK/KDE configs, macOS/Windows) and tracks live system switches with zero idle overhead.
- **Zero-Waste Performance**: Shaped text buffer caching, cropped frame caching, per-slot dirty-rect shm blitting, and 0% idle redraw skipping.
- **Minimalist Matte UI**: Fixed-size solo pixel companion (`neutral`, `walk_front`, `skill_ready`, `kachidoki`, `special_land → special_pose`), free 2D desktop roaming, drag-to-place anywhere, right-drag slingshot pinball launch, curated short Japanese lines (separated from specials), sleek hover dock (`< • 角色名 > | ⚡ ↗ ↻ ×`), and a responsive 2-row translucent bottom character drawer (up to 20 characters per page on wide desktops).

## Build, Install & Run
```bash
cargo build --release
cargo test

# Install locally (~/.local/bin/stella + ~/.local/share/stella/assets)
install -Dm755 target/release/stella ~/.local/bin/stella
mkdir -p ~/.local/share/stella && cp -a assets ~/.local/share/stella/

stella                              # Borderless transparent desktop companion
stella --compact                    # Compact movable window fallback
stella --render-preview preview.png
```

## Controls
- **Left-click**: Cheer (`kachidoki`) + cycle curated short Japanese lines (gives mid-air bounce boost while flying).
- **Left-drag**: Pick up & place anywhere on the desktop (stays calmly where dropped before resuming 2D roaming).
- **Double-click (or `Space`)**: Play smooth `special_land → special_pose` pixel cut-in (dialogue stays cleared).
- **Right-click (or click name on dock)**: Open translucent 2-row character drawer right beside the character (element/★ filter, scroll pages, type to search, right-click card to favorite, `★抽` random).
- **Slingshot Launch**: Press & drag on the dock's `↗` button (laptop touchpad friendly) or right-drag on the character (mouse) to aim & launch; quick-click `↗` for instant random bounce.
- **Hover dock**: `< • 角色名 > | ⚡必杀 · ↗弹射/拉弓 · ↻自动轮播(30s) · ×退出`.
