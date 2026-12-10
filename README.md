<p align="center"><img src="docs/site/logo.svg" width="350" alt="the crabshell logo, a pixel hermit crab out of its shell"></p>

# crabshell

a rust replacement for quickshell for sway, hyprland, niri and other wlroots compositors. your whole desktop shell is a rust crate.

a still bar uses 23.4 MiB of ram (vs quickshell's 125.2 MiB) and sleeps when idle except for the clock; the counter example lands its first frame in 12.9 ms. full docs live at [w0x7y.dev/crabshell](https://w0x7y.dev/crabshell/).

### ai disclosure

ai agents write the code, tests and most of the docs, and other agents review each step against [docs/design.md](docs/design.md). a person sets the direction, makes the design calls, reads the reviews and checks the results on a real desktop.

### get started

needs rust 1.99+, linux 5.3+, a layer-shell compositor, `pkg-config`, and dev libraries for fontconfig, libpulse, libxkbcommon and libpam. see [the install guide](https://w0x7y.dev/crabshell/docs/install.html) for distro packages, compositor startup or an optional systemd user service, and [packaging/README.md](packaging/README.md) for prebuilt binaries, nix and the aur.

```sh
cargo install --locked crabshell-cli
crabshell init
crabshell run
```

pass `--template hyprland`, `--template niri` or `--template minimal` to `init` if you aren't on sway. saving `~/.config/crabshell/src/main.rs` rebuilds and swaps the shell in about a second without blanking the bar; broken edits stay on the old shell, and three quick crashes fall back to `last-good`. see [the cli docs](https://w0x7y.dev/crabshell/docs/cli.html) for `check`, `ipc`, `use`, `preview` and `measure`.

> [!WARNING]
> **updating crabshell?**
>
> - installing a newer `crabshell-cli` does not auto-upgrade your shell config: your config is its own rust crate whose `Cargo.lock` pins the library version.
> - for compatible `1.x` updates, run `cargo update` in `~/.config/crabshell` and edit `Cargo.toml` or restart `crabshell run` (the watcher tracks `Cargo.toml` and `src/`, not `Cargo.lock`).
> - for major updates, edit the version in `~/.config/crabshell/Cargo.toml` yourself after checking [CHANGELOG.md](CHANGELOG.md), so a breaking release never silently breaks your desktop shell. see [the update guide](https://w0x7y.dev/crabshell/docs/install.html#update).

### base desktops

six complete hyprland shells live in [desktops/](desktops/):

~ [rime](desktops/rime/) - frosted-glass top islands, dark and light themes, wallpaper picker, launcher, control center and lock screen (gpu)\
~ [caelestia-ink](desktops/caelestia-ink/) - warm paper theme, vertical left bar, stacked clock and hot screen edges (gpu)\
~ [glyph-dots](desktops/glyph-dots/) - monochrome dot-matrix bar, sliding dashboard and a-z launcher (cpu)\
~ [notch-island](desktops/notch-island/) - dynamic top-center notch with lazy panes and live alt+tab previews (cpu)\
~ [retroism-95](desktops/retroism-95/) - 90s beveled taskbar, start menu, floating dialogs and four color schemes (cpu)\
~ [zenities-pixel](desktops/zenities-pixel/) - pixel-art bar and panels with 7x7 hand-drawn icons (cpu)

try one without losing your config (`crabshell use --restore` puts it back):

```sh
git clone --depth 1 https://github.com/w0x7y/crabshell
crabshell use crabshell/desktops/rime
crabshell run
```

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

every widget property takes a value or a closure, and only what changed repaints. more examples live in [crates/crabshell/examples/](crates/crabshell/examples/) and on [the examples page](https://w0x7y.dev/crabshell/docs/examples.html).

### what it has

~ bars, docks, launchers, popups, floating windows, hot edges, popovers, rounded screen corners, lock screens and greetd greeters\
~ sway, hyprland (lua and hyprlang), niri and `ext-workspace-v1` workspaces, toplevels and live window captures\
~ tray, audio and pipewire graph, audio spectrum, notifications, network, bluetooth, battery, mpris, clipboard, polkit, system stats, weather, http and screen reader support\
~ gradients, shadows, masks, canvas, image filters, custom wgsl shaders, spring and keyframe animations, wallpaper crossfades and live json themes\
~ ~20 MiB cpu renderer by default, plus an opt-in gpu backend (`--features gpu`) per window

### contributing

cargo keeps debug and release builds, test binaries, and incremental compiler data in `target/`. changing features or toolchains can leave several builds of the same dependencies there. each checkout or worktree can have its own copy.

run `du -sh target` from the repo root to check its size. point `du` at your configured target directory if you moved it. stop any builds using that directory, then use `cargo clean --dry-run` to see what would go and `cargo clean` to reclaim the space. `cargo clean --release` clears just the release build. cargo rebuilds what it needs next time. see the [cargo clean docs](https://doc.rust-lang.org/cargo/commands/cargo-clean.html).

for an automatic heads-up, run this from the repo root in a weekly dev job. it warns at 20 GiB and leaves cleanup for when you can afford a rebuild.

```sh
if [ -d target ]; then
  du -sm target | awk '$1 >= 20480 { printf "Crabshell target/ uses %s MiB. Try cargo clean --dry-run.\n", $1 > "/dev/stderr" }'
fi
```

### more

~ [docs](https://w0x7y.dev/crabshell/) - full guides and api reference\
~ [porting from quickshell](https://w0x7y.dev/crabshell/docs/from-quickshell.html) - mapping guide and [agent skill](skills/port-quickshell-to-crabshell/) (`npx skills add w0x7y/crabshell`)\
~ [performance](https://w0x7y.dev/crabshell/docs/performance.html) and [known limits](https://w0x7y.dev/crabshell/docs/limits.html) - memory/cpu costs and compositor caveats\
~ [CHANGELOG.md](CHANGELOG.md) - breaking changes and fixes between releases\
~ [docs/design.md](docs/design.md) - architecture decisions and per-crate rules in [docs/crates/](docs/crates/)\
~ [AGENTS.md](AGENTS.md) - running tests, headless suites and formatting

_license: [mit](./LICENSE-MIT) or [apache-2.0](./LICENSE-APACHE), your choice_
