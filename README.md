# PixPet

Pure Rust native, cross-platform minimalist transparent pixel desktop pet (currently bundled with **234 playable ★5** World Flipper characters, extensible to additional sprite packs). Zero Qt, zero GTK, zero compositor hardcoding.

- **Zero-Border 1:1 Physical-Pixel Wayland Overlay**: Native `wlr-layer-shell` + `wp_fractional_scale_v1` + `wp_viewporter` so original nearest-neighbor pixels and CJK text render 1:1 to physical display pixels with zero borders, zero tiling, and click-through everywhere outside the pet. Falls back seamlessly to `winit + wgpu` on GNOME / X11 / macOS / Windows (or `--compact`).
- **Automatic System Light/Dark Theme**: Reads the OS color scheme natively (FreeDesktop XDG Portal, `gsettings`, GTK/KDE configs, macOS/Windows) and tracks live system switches with zero idle overhead.
- **Zero-Waste Performance**: Shaped text buffer caching, cropped frame caching, per-slot dirty-rect shm blitting, and 0% idle redraw skipping.
- **Minimalist Matte UI**: Fixed-size solo pixel companion (`neutral`, `walk_front`, `skill_ready`, `kachidoki`, `special_land → special_pose`), free 2D desktop roaming & pinball launch, curated short Japanese lines (separated from skill animations), sleek hover dock (`< • 角色名 > | ⚡ ↗ ↻ ×`), and a responsive 2-row translucent bottom character drawer (up to 20 characters per page on wide desktops).

## Build, Install & Run
```bash
cargo build --release
cargo test

# Install locally (~/.local/bin/pixpet + ~/.local/share/pixpet/assets)
install -Dm755 target/release/pixpet ~/.local/bin/pixpet
mkdir -p ~/.local/share/pixpet && cp -a assets ~/.local/share/pixpet/

pixpet                              # Borderless transparent desktop pet
pixpet --compact                    # Compact movable window fallback
pixpet --render-preview preview.png
```

## Controls
- **Left-click pet**: Cheer (`kachidoki`) + cycle curated short Japanese lines (gives mid-air bounce boost while flying).
- **Left-drag & release on pet**: Pull slingshot & launch pinball-bouncing across your desktop.
- **Double-click pet (or `Space`)**: Play full `special_land → special_pose` pixel cut-in (dialogue stays cleared).
- **Right-click pet (or click name on dock)**: Open translucent 2-row bottom character drawer (element/★ filter, scroll pages, type to search, right-click card to favorite, `★抽` random).
- **Hover dock**: `< • 角色名 > | ⚡必杀 · ↗弹射 · ↻自动轮播(30s) · ×退出`.
