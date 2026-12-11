<p align="center"><img src="docs/site/logo.svg" width="350" alt="the crabshell logo, a pixel hermit crab out of its shell"></p>

# crabshell

a rust replacement for quickshell for sway, hyprland, niri and other wlroots compositors. your whole desktop shell is a rust crate.

a still bar uses 23.4 MiB of ram (vs quickshell's 125.2 MiB) and sleeps when idle except for the clock. the counter example lands its first frame in 12.9 ms. full docs live at [w0x7y.dev/crabshell](https://w0x7y.dev/crabshell/).

### ai disclosure

ai agents write the code, tests and most of the docs. other agents review each step against [docs/design.md](docs/design.md). a person sets the direction, makes the design calls, reads the reviews and checks the results on a real desktop.

### get started

needs rust 1.99+, linux 5.3+, a layer-shell compositor, `pkg-config` and dev libraries for fontconfig, libpulse, libxkbcommon and libpam. see [the install guide](https://w0x7y.dev/crabshell/docs/install.html) for distro packages, compositor startup or an optional systemd user service. see [packaging/README.md](packaging/README.md) for prebuilt binaries, nix and the aur.

> [!IMPORTANT]
> the commands below use the sway template. for hyprland or niri, change the `init` line to `crabshell init --template hyprland` or `crabshell init --template niri`. use `crabshell init --template minimal` for another layer-shell compositor.

```sh
cargo install --locked crabshell-cli
crabshell init
crabshell run
```

the first build can take a few minutes. when it finishes, a bar appears at the top of each monitor.

saving `~/.config/crabshell/src/main.rs` rebuilds and swaps the shell in about a second without blanking the bar. if an edit fails to build, the old shell keeps running. three quick crashes trigger a fallback to `last-good` if a previous build is available. see [the cli docs](https://w0x7y.dev/crabshell/docs/cli.html) for `check`, `ipc`, `use`, `preview` and `measure`.

> [!WARNING]
> **updating crabshell?**
>
> - installing a newer `crabshell-cli` does not auto-upgrade your shell config: your config is its own rust crate whose `Cargo.lock` pins the library version.
> - for compatible `1.x` updates, run `cargo update` in `~/.config/crabshell` and edit `Cargo.toml` or restart `crabshell run` (the watcher tracks `Cargo.toml` and `src/`, not `Cargo.lock`).
> - for major updates, edit the version in `~/.config/crabshell/Cargo.toml` yourself after checking [CHANGELOG.md](CHANGELOG.md), so a breaking release never silently breaks your desktop shell. see [the update guide](https://w0x7y.dev/crabshell/docs/install.html#update).

### base desktops

six complete hyprland shells live in [desktops/](desktops/):

~ [rime](desktops/rime/) - frosted-glass top islands, dark and light themes, wallpaper picker, launcher, control center and lock screen (gpu)

![rime on hyprland, showing its floating top bar and dashboard](docs/site/img/desktop-rime.jpg)

~ [caelestia-ink](desktops/caelestia-ink/) - warm paper theme, vertical left bar, stacked clock and hot screen edges (gpu)

![caelestia-ink with a cream frame, stacked clock and open dashboard drawer](docs/site/img/desktop-caelestia-ink.jpg)

~ [glyph-dots](desktops/glyph-dots/) - monochrome dot-matrix bar, sliding dashboard and a-z launcher (cpu)

![glyph-dots with a monochrome top bar and open dot-matrix dashboard](docs/site/img/desktop-glyph-dots.jpg)

~ [notch-island](desktops/notch-island/) - dynamic top-center notch with lazy panes and live alt+tab previews (cpu)

![notch-island with the top-center notch expanded to show the calendar](docs/site/img/desktop-notch-island.jpg)

~ [retroism-95](desktops/retroism-95/) - 90s beveled taskbar, start menu, floating dialogs and four color schemes (cpu)

![retroism-95 with a silver taskbar, pixel lake wallpaper and open start menu](docs/site/img/desktop-retroism-95.jpg)

~ [zenities-pixel](desktops/zenities-pixel/) - pixel-art bar and panels with 7x7 hand-drawn icons (cpu)

![zenities-pixel with a pixel-art top bar and open control center](docs/site/img/desktop-zenities-pixel.jpg)

to try rime on hyprland, `crabshell use` backs up your current config and replaces the active files. `crabshell use --restore` puts your previous config back.

```sh
git clone --depth 1 https://github.com/w0x7y/crabshell
crabshell use crabshell/desktops/rime
```

if `crabshell run` is already active, it builds and switches to rime automatically. otherwise, start it with `crabshell run`.

screenshots, keybinds and hyprland rules are on [the desktops page](https://w0x7y.dev/crabshell/docs/desktops.html) and in [desktops/README.md](desktops/README.md).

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

widget properties take values or closures, with a `Signal` for properties the widget writes back to, such as the text in `TextInput`. crabshell normally repaints only the areas that changed and repaints the whole window when more than half is dirty. more examples live in [crates/crabshell/examples/](crates/crabshell/examples/) and on [the examples page](https://w0x7y.dev/crabshell/docs/examples.html).

### what it has

~ bars, docks, launchers, popups, floating windows, hot edges, popovers, rounded screen corners, lock screens and greetd greeters\
~ sway, hyprland (lua and hyprlang), niri and `ext-workspace-v1` workspaces, toplevels and live window captures\
~ tray, audio and pipewire graph, audio spectrum, notifications, network, bluetooth, battery, mpris, clipboard, polkit, system stats, weather, http and screen reader support\
~ gradients, shadows, masks, canvas, image filters, custom wgsl shaders, spring and keyframe animations, wallpaper crossfades and live json themes\
~ ~20 MiB cpu renderer by default, plus an opt-in gpu backend (`--features gpu`) per window

### more

~ [docs](https://w0x7y.dev/crabshell/) - full guides and api reference\
~ [porting from quickshell](https://w0x7y.dev/crabshell/docs/from-quickshell.html) - mapping guide and [agent skill](skills/port-quickshell-to-crabshell/) (`npx skills add w0x7y/crabshell`)\
~ [performance](https://w0x7y.dev/crabshell/docs/performance.html) and [known limits](https://w0x7y.dev/crabshell/docs/limits.html) - memory/cpu costs and compositor caveats\
~ [CHANGELOG.md](CHANGELOG.md) - breaking changes and fixes between releases\
~ [docs/design.md](docs/design.md) - architecture decisions and per-crate rules in [docs/crates/](docs/crates/)\
~ [AGENTS.md](AGENTS.md) - running tests, headless suites and formatting

_license: [mit](./LICENSE-MIT) or [apache-2.0](./LICENSE-APACHE), your choice_
