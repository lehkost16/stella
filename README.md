# World Flipper ★5 Desktop Pet (Rust Native)

Pure Rust native, cross-platform minimalist transparent desktop pet featuring all **234 playable ★5** World Flipper characters from `jpcdn`, authentic animations, and original Japanese dialogue. Zero Qt, zero GTK, zero Hyprland hardcoding.

- **Zero-Border 1:1 Physical-Pixel Wayland Overlay**: Uses native `wlr-layer-shell` + `wp_fractional_scale_v1` + `wp_viewporter` so original nearest-neighbor pixels and CJK text render 1:1 to physical display pixels with zero borders, zero tiling, and click-through everywhere outside the pet. Falls back seamlessly to `winit + wgpu` on GNOME / X11 / macOS / Windows (or `--compact`).
- **Zero-Waste Performance**: Shaped text buffer caching, cropped frame caching, dirty-rect shm blitting, and 0% idle redraw skipping.
- **Minimalist Matte Light & Dark UI**: Clean fixed-size solo companion (`neutral`, `walk_front`, `skill_ready`, `kachidoki`, `special_land → special_pose`), free 2D desktop roaming & pinball launch, curated short Japanese lines (strictly separated from skill cut-ins), whisper-clean hover dock (`< • 角色名 > | ⚡ ↗ ↻ ☀ ×`), and translucent 1-row character strip.

## Build, Install & Run
```bash
cargo build --release
cargo test

# Install locally (~/.local/bin + ~/.local/share/worldflipper-rs/assets)
install -Dm755 target/release/worldflipper-rs ~/.local/bin/worldflipper-rs
mkdir -p ~/.local/share/worldflipper-rs && cp -a assets ~/.local/share/worldflipper-rs/

worldflipper-rs                # Borderless transparent desktop pet
worldflipper-rs --theme light  # Start in airy Light matte theme
worldflipper-rs --compact      # Compact movable window fallback
worldflipper-rs --render-preview preview.png
```

## Controls
- **Left-click pet**: Cheer (`kachidoki`) + cycle curated short Japanese lines (gives mid-air bounce boost while flying).
- **Left-drag & release on pet**: Pull slingshot & launch pinball-bouncing across your desktop.
- **Double-click pet (or `Space`)**: Play full `special_land → special_pose` pixel cut-in (dialogue stays cleared).
- **Right-click pet (or click name on dock)**: Open compact translucent 1-row character strip (element/★ filter, scroll pages, type to search, right-click card to favorite, `★抽` random).
- **Hover dock**: `< • 角色名 > | ⚡必杀 · ↗弹射 · ↻自动轮播(30s) · ☀浅/深色 · ×退出`.
