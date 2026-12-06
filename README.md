<p align="center"><img src="docs/site/logo.svg" width="210" alt="the crabshell logo, a pixel hermit crab out of its shell"></p>

# crabshell

a rust replacement for quickshell: your whole desktop shell is a rust crate, for sway, hyprland, niri and other wlroots compositors. [the site](docs/site/index.html) has the full docs, and [the design doc](docs/design.md) has every decision

### ai disclosure

ai agents write the code, the tests and most of the docs, and other agents review each step against [the design doc](docs/design.md). a person sets the direction, makes the design calls, reads the reviews and checks the results by hand on a real desktop

### get started

you need

~ rust 1.99 or newer\
~ sway, hyprland, niri or another compositor with layer-shell, like labwc\
~ linux 5.3 or newer\
~ pkg-config, and fontconfig, libpulse, libxkbcommon and libpam with their development files: `pkg-config libfontconfig1-dev libpulse-dev libxkbcommon-dev libpam0g-dev` on debian or ubuntu\
~ pulseaudio or pipewire-pulse for the volume, a d-bus session bus for the tray, a notification daemon like mako for build errors, and curl for http and the weather

```sh
cargo install --locked crabshell-cli
crabshell init
crabshell run
```

`init` writes a cargo project to `~/.config/crabshell` and never overwrites one. pass `--template hyprland`, `--template niri` or `--template minimal` if you aren't on sway (the default is `sway`), and `--path <clone>` to build against a clone of this repository instead. prebuilt linux binaries for `crabshell` are attached to each github release, and a nix flake (`flake.nix`) and aur `PKGBUILD` live in the repo; see [packaging/README.md](packaging/README.md). the first run compiles the toolkit, which takes a few minutes, then a bar shows up at the top of every monitor with your workspaces, the tray, the volume and the clock. stop any other bar first

to start it with sway, add `exec ~/.cargo/bin/crabshell run` to your sway config; hyprland takes `exec-once` (from 0.57, `hl.exec_cmd` inside `hl.on("hyprland.start", ...)`), and niri takes `spawn-sh-at-startup "~/.cargo/bin/crabshell run"` (from niri 25.08; `spawn-at-startup` passes its arguments without a shell, so it doesn't expand `~`). `cargo` has to be on the `PATH` your session starts with

### base desktops

six complete, ready-to-run hyprland desktop shells live in [desktops/](desktops/) so you don't have to start from an empty bar:

~ [rime](desktops/rime/), frosted-glass floating top islands with dark and light variants, slanted wallpaper picker, launcher, control center, notifications and lock screen (gpu)\
~ [caelestia-ink](desktops/caelestia-ink/), warm ink-on-paper frame with a left vertical bar, stacked clock, concave drawer fillets and hot screen edges (gpu)\
~ [glyph-dots](desktops/glyph-dots/), monochrome dot-matrix bar, sliding left control dashboard and a-z dotted app launcher (cpu)\
~ [notch-island](desktops/notch-island/), top-center dynamic island notch that morphs into every view with lazy panes and live alt+tab previews (cpu)\
~ [retroism-95](desktops/retroism-95/), late-1990s beveled silver taskbar, cascading start menu, instant popups, draggable floating dialogs and four color schemes (cpu)\
~ [zenities-pixel](desktops/zenities-pixel/), compact pixel-art bar and stepped-motion panels with departure mono and hand-drawn 7x7 icons (cpu)

to install and run one (or swap between them while `crabshell run` is running):

```sh
git clone --depth 1 https://github.com/w0x7y/crabshell
crabshell use crabshell/desktops/rime
crabshell run
```

replace `rime` with any desktop name above, or copy `desktops/<name>` straight to `~/.config/crabshell`. `crabshell use --restore` puts your previous config back, and all six answer the same `shell` ipc keybinds; see [desktops/README.md](desktops/README.md) and [the base desktops page](docs/site/docs/desktops.html) for screenshots, binds and optional hyprland rules

### edit it

change `~/.config/crabshell/src/main.rs` while `crabshell run` runs. each save rebuilds it and swaps the bar in about a second (or waits until unlock if the session is locked). if the edit doesn't build, the old bar stays and the error shows in the terminal and a notification. a crashing bar restarts, and after three quick crashes `crabshell run` goes back to the last build that worked. `crabshell check` checks a config without running it. for colors, fonts and spacing that update live with no rebuild at all, load a json theme through `cx.json_file` (see the `theme` example)

to try someone else's config, `crabshell use <dir>` backs yours up to `~/.local/state/crabshell/backups`, moves in what theirs builds from and waits for `crabshell run` to swap it in. `crabshell use --restore` puts yours back. `crabshell preview <dir>` builds a config, runs it in a private headless sway and saves a screenshot, without touching your session; add `--ipc <target> <function> [args...]` to shoot it again after a call. it needs sway, or labwc and wlr-randr, plus grim and dbus-daemon, even if you run hyprland. `crabshell measure <dir>` runs a config the same way and reports its first frame, its wakeups while idle and its memory

crabshell is young and changes its api whenever that makes it better, so a new release can break your config. before upgrading, read that release's breaking changes at the end of [the design doc](docs/design.md) and update your config to match

### a config

```rust
use crabshell::prelude::*;

fn main() {
  crabshell::run(|cx| cx.per_output(bar));
}

fn bar(cx: &Cx, output: &Output) -> PanelWindow {
  let count = cx.signal(0_u32);
  PanelWindow::new(output)
    .anchors(Edge::Top | Edge::Left | Edge::Right)
    .height(30)
    .child(
      Row::new()
        .padding(4, 8)
        .child(
          Button::new(Text::new(move || format!("clicked {} times", count.get())))
            .on_click(move |_| count.update(|n| *n += 1)),
        )
        .child(Spacer::new())
        .child(Text::new(output.name())),
    )
}
```

every widget property takes a value or a closure. a closure runs again when a signal it reads changes, and only what changed is redrawn. `per_output` builds windows for every monitor, now and later. the [examples](crates/crabshell/examples/) show the rest. from a clone, `cargo run --release -p crabshell --example launcher` runs one, and so do `counter`, `bar`, `hyprland`, `effects`, `desktop`, `motion`, `control`, `dashboard`, `notes`, `system`, `overview`, `theme`, `lock` and `greeter`. to try the optional gpu renderer, add `--features gpu` and `CRABSHELL_RENDERER=gpu`

### features

~ windows: bars, docks, launchers, popups, floating windows with title bars you draw, lock screens and greetd greeters\
~ window helpers: hot screen edges that open a panel when the pointer touches them, panels you drag by a handle, popovers that slide or pop open and close on escape, and rounded screen corners, which sway and hyprland don't draw\
~ compositors: sway, hyprland, niri and ext-workspace-v1 workspaces, toplevels and live captures, with exact window capture ids on hyprland 0.57, typed hyprland commands that speak lua or hyprlang, and the workspaces that hold windows on sway\
~ services: tray, audio and pipewire's link graph, notifications, network, bluetooth, battery, media players, clipboard, system stats, system info, weather, http and screen reader support\
~ audio visualizer: a cava-style spectrum of any sink or app, asleep while nothing plays (a source is read all the time)\
~ drawing and motion: variable font axes, gradients, shadows, masks, canvas with blurred shadows, image filters with a color wash, halftone, dither and pixel art kept on disk once made, freedesktop thumbnails, video (via external `ffmpeg`), custom wgsl shaders with capture input, 3d card stacks, keyframe, spring and path animations, a full-screen wallpaper with crossfades, and a slanted wallpaper picker\
~ settings: `cx.saved_state` keeps values across restarts in `$XDG_STATE_HOME/<config>/state.json`\
~ desktop widgets: `cx.desktop_visible` says when nothing covers the desktop, so meters and animations can pause\
~ live updates: reloads that never blank the bar, plus json themes that update with no rebuild\
~ rendering: ~20 MiB cpu renderer by default (with optional hinting and 1x subpixel aa), plus an optional gpu backend (`--features gpu`)

### costs and limits

a still bar uses about 23 MiB and wakes once a minute for its clock. these cost far more, and [what costs memory and cpu](docs/site/docs/performance.html) has the rest

~ the gpu renderer holds about 53 MiB on an amd integrated gpu and, with nvidia's driver, about 180 MiB at its peak drawing a 1080p wallpaper in a test (350–490 MiB before 0.16), against about 20 MiB on the cpu, and nvidia's driver wakes the shell about 4 times a second. give it only the window that needs it, like `.renderer(RenderBackend::Gpu)` on a wallpaper picker: the device opens on a thread of its own with that window, which draws on the cpu until it is ready, and closes with it, leaving 84 to 95 MiB behind\
~ a full-screen animated shader at 20–30 fps took 7–18% of a core, on top of the gpu renderer's memory\
~ a 1080p video wallpaper at 24 fps took about 90% of a core, and its ffmpeg held 540 MiB. use still images for wallpapers\
~ a screen-sized canvas whose whole drawing changes every frame repaints the whole screen: nine wide strokes around a 1080p screen take 11 ms a frame at scale 1 and 33 ms at scale 2 on the cpu. one that changes in one place, like a drawer opening, repaints only there\
~ while anything animates, the shell draws once per frame of the fastest monitor, 144 times a second at 144 hz\
~ an 8K wallpaper (7680×4320) shows, halved as it decodes, but a png, jpeg or webp over 16384 pixels a side or a file over 32 MiB is refused. a jpeg or webp decodes whole before it shrinks, so one whose decoded picture passes 96 MiB (about 33.5 million pixels at 3 bytes a pixel) is refused too. gifs keep 8192 pixels a side and 24 million pixels

some things it can't do, from [known limits](docs/site/docs/limits.html)

~ a floating window can't choose or learn where it opens. hyprland tiles it unless its size is fixed (`fit_content` or `min_size` equal to `max_size`), and animates it and draws its border unless a window rule for app id `crabshell` turns that off\
~ a title bar you draw has no resize edges; add buttons that call `cx.start_resize`\
~ key releases reach only a window holding the keyboard, and a compositor bind on alt+tab takes the tab before the shell sees it\
~ on hyprland, a hot edge that appears under a still pointer waits for the pointer to move\
~ `cx.hyprland().focus_window`, global shortcuts and closing a panel by clicking outside it work on hyprland only\
~ a shell can't move other programs' windows, so the compositor animates workspace switches (crabshell draws none), and hyprland and sway don't minimize\
~ `crabshell preview` and `crabshell measure` need sway, or labwc and wlr-randr, plus dbus-daemon, and preview grim, even on hyprland\
~ the test suites run on sway and labwc; hyprland (0.42 and later) and niri are checked by hand

### docs

~ [the site](docs/site/index.html), with getting started and the full docs. open it in a browser\
~ [the design doc](docs/design.md), with every decision and every rule settled while building each crate\
~ [what costs memory and cpu](docs/site/docs/performance.html) and [known limits](docs/site/docs/limits.html)

### numbers

on headless sway with one 1920×1080 output, the counter example uses 20.6 MiB and draws its first frame in 12.9 ms, and the v0.1 bar uses 23.4 MiB, 19% of quickshell's 125.2 MiB. neither wakes while idle, except the bar's clock once a minute. a reload rebuilds a one-line edit in 1.0 s and never leaves the screen without a bar (112 screenshots through reloads). quickshell drawing the [phase 0 test bar](spike/RESULTS.md) used 125 MiB and took 219 ms to its first frame. the [design doc](docs/design.md#performance-targets) has the latest numbers

### crates

~ [crabshell](crates/crabshell/), `run()`, `per_output`, windows, the session lock, the prelude and the examples\
~ [crabshell-reactive](crates/crabshell-reactive/), signals, memos, effects and owners\
~ [crabshell-ui](crates/crabshell-ui/), widgets, styles, layout, text and focus\
~ [crabshell-render](crates/crabshell-render/), drawing on the cpu with tiny-skia (plus an optional `gpu` feature using vello on wgpu), and damage tracking\
~ [crabshell-wayland](crates/crabshell-wayland/), the event loop, windows, input and monitors\
~ [crabshell-services](crates/crabshell-services/), workspaces, audio, the tray, d-bus services, programs, files and logins\
~ [crabshell-cli](crates/crabshell-cli/), the `crabshell` command: `init`, `check`, `ipc`, `use`, `preview`, `measure`, `setup` and `run`\
~ [desktops](desktops/), six complete hyprland base desktops (`rime`, `caelestia-ink`, `glyph-dots`, `notch-island`, `retroism-95`, `zenities-pixel`) ready to copy or install with `crabshell use`\
~ [spike](spike/) and [baseline](baseline/), the phase 0 prototype and the quickshell bar it was measured against

### development

[AGENTS.md](AGENTS.md) has the test and formatting commands. `cargo test --workspace` needs `dbus-daemon` and `dbus-monitor`, and its golden images expect noto sans as your `sans-serif`, plus dejavu sans. ci runs it, with fmt and clippy, on pushes to main and on pull requests. the headless suites run only on your machine, each against a private sway started from a copy of `sway`, so nothing reaches your session. they need `sway`, `swaymsg`, `grim`, `labwc`, `wl-copy`, `wl-paste`, `pipewire` and `pactl`. everything is indented with 2 spaces

_license: [mit](./LICENSE-MIT) or [apache-2.0](./LICENSE-APACHE), your choice_
