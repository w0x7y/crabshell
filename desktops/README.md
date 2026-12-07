# Base desktops

Six complete, ready-to-run Hyprland desktop shells you can copy into `~/.config/crabshell`, run as-is, or customize as a starting point. All six target Crabshell 0.16.2 and share the same IPC keybind interface so you can swap between them without changing your Hyprland binds.

| Desktop                           | Look and layout                                                                               | Renderer                   | Notable details                                                                                         |
| --------------------------------- | --------------------------------------------------------------------------------------------- | -------------------------- | ------------------------------------------------------------------------------------------------------- |
| [rime](rime/)                     | Frosted-glass floating top islands with dark (`rime`) and light (`rime-frost`) themes         | GPU (`features = ["gpu"]`) | Slanted `WallPicker`, spring animations, inline math + CSS color preview, reads `~/Pictures/Wallpapers` |
| [caelestia-ink](caelestia-ink/)   | Warm ink-on-paper frame around the screen with a left vertical bar and concave drawer fillets | GPU (`features = ["gpu"]`) | Hot-edge peeking drawers, stacked vertical clock, embedded wallpapers and fonts                         |
| [glyph-dots](glyph-dots/)         | Monochrome dot-matrix bar, sliding left control dashboard, and A-Z dotted app launcher        | CPU                        | Bundled `Doto` font, halftone icons, dot-matrix clock ripple and gauges                                 |
| [notch-island](notch-island/)     | Minimal top-center Dynamic Island notch that morphs into every view                           | CPU                        | Lazy-mounted panes, live Alt+Tab thumbnails, Status/Tray tab, embedded wallpapers and fonts             |
| [retroism-95](retroism-95/)       | Late-1990s beveled silver taskbar, cascading Start menu, and draggable floating dialogs       | CPU                        | Instant popups (no motion), four color schemes (Silver, Platinum, Cherry, Sand), pixel icons            |
| [zenities-pixel](zenities-pixel/) | Compact pixel-art top bar and stepped-motion dropdown panels                                  | CPU                        | Bundled `Departure Mono`, 7x7 hand-drawn pixel icons, pixelated wallpaper transitions                   |

## Install and switch

Install `crabshell-cli`, clone the repository, and activate any desktop with `crabshell use`:

```sh
cargo install --locked crabshell-cli
git clone --depth 1 https://github.com/w0x7y/crabshell
crabshell use crabshell/desktops/rime
crabshell run
```

Replace `rime` with `caelestia-ink`, `glyph-dots`, `notch-island`, `retroism-95`, or `zenities-pixel`.

- **Copy manually instead:** `cp -r crabshell/desktops/rime ~/.config/crabshell && crabshell run` (remove or back up any existing `~/.config/crabshell` first).
- **Try another desktop while running:** `crabshell use crabshell/desktops/notch-island` backs up your current config to `~/.local/state/crabshell/backups`, copies the new config in, and swaps it live.
- **Go back to your previous config:** `crabshell use --restore`.
- **Preview without touching your session:** `crabshell preview crabshell/desktops/rime` (needs `sway` or `labwc` + `wlr-randr`, `grim`, and `dbus-daemon`).

## Optional setup

> [!NOTE]
>
> - **Lock screen:** `sudo crabshell setup lock` writes `/etc/pam.d/crabshell` for PAM password checks.
> - **Greeter wallpaper sharing:** `sudo crabshell setup greeter` creates `/var/cache/crabshell-greeter`.
> - **Weather:** Every desktop ships with weather set to `UNSET` (no network requests on startup). Set your city in the UI or via `crabshell ipc weather set "London"`.
> - **Screenshots:** Install `grim`, `slurp`, and `wl-copy`.
> - **Updating Crabshell:** Each desktop pins its own `crabshell` version in `Cargo.toml` / `Cargo.lock` and won't auto-upgrade when you update `crabshell-cli`; edit `Cargo.toml` (or run `cargo update` and reload for patches) when you want to upgrade.

## Shared keybinds

All six desktops answer the same `crabshell ipc` commands. Add these binds to `~/.config/hypr/hyprland.lua` (Hyprland 0.57+):

```lua
local crab = "crabshell ipc "

hl.bind("SUPER + Space",     hl.dsp.exec_cmd(crab .. "shell launcher apps"))
hl.bind("SUPER + V",         hl.dsp.exec_cmd(crab .. "shell launcher clip"))
hl.bind("SUPER + A",         hl.dsp.exec_cmd(crab .. "shell toggle dash"))
hl.bind("SUPER + Z",         hl.dsp.exec_cmd(crab .. "shell toggle cc"))
hl.bind("SUPER + N",         hl.dsp.exec_cmd(crab .. "shell toggle notifs"))
hl.bind("SUPER + SHIFT + W", hl.dsp.exec_cmd(crab .. "shell toggle picker"))
hl.bind("SUPER + Escape",    hl.dsp.exec_cmd(crab .. "lock lock"))
hl.bind("ALT + Tab",         hl.dsp.exec_cmd(crab .. "shell switcher next"))
hl.bind("ALT + SHIFT + Tab", hl.dsp.exec_cmd(crab .. "shell switcher prev"))
```

For Hyprland 0.56 and older (`~/.config/hypr/hyprland.conf`), bind the same commands with `bind = SUPER, Space, exec, crabshell ipc shell launcher apps`, etc.

Check each desktop's own `README.md` for optional Hyprland `layer_rule` / `window_rule` snippets (for example, glass blur on [rime](rime/README.md) and `no_anim` on [retroism-95](retroism-95/README.md)).
