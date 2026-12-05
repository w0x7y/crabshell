# Crabshell, a full Rust replacement for Quickshell

Nov 10, 2026 · @Idan Gilboa

Build a new shell toolkit in Rust instead of porting Quickshell, and make it a full replacement: everything Quickshell can do, Crabshell does. Configs are compiled Rust crates and the toolkit draws on the CPU. The first milestone, v0.1, is a bar for Sway and other wlroots compositors. It is a checkpoint that proves the approach works, not the scope; the phases after it bring the rest of Quickshell's features (see "Beyond v0.1"). The overview is for you. Every section after it is the spec that AI agents build from.

## Overview

Nothing from Quickshell carries over. Users write their shell as a Rust crate that links the toolkit, and a supervisor rebuilds and restarts the shell when they save. The project is called Crabshell. The `crabshell` crate and every `crabshell-*` name were free on crates.io and the AUR on 2026-11-10.

| Decision           | Choice                                                                    | What it costs                                                                                                                                                      |
| ------------------ | ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Config language    | Plain Rust, compiled                                                      | First build takes about 3 min, then under a second per one-line edit. Every user needs a Rust toolchain.                                                           |
| Config API         | Builder methods and fine-grained signals                                  | Users learn closures and `move`. Signals are `Copy`, so nobody clones handles.                                                                                     |
| Reload             | Supervisor rebuilds, saves state, starts the new shell beside the old one | Both shells run for about 80 ms per reload; nothing blinks.                                                                                                        |
| Styling            | Typed Rust styles, plus optional live JSON themes                         | Rust styles compile into constants; colors, fonts and spacing can also hot-reload from JSON via `cx.json_file`, `Color` serde and `Font::named` with zero rebuild. |
| Rendering          | Own CPU renderer by default, optional GPU (`vello` on `wgpu`)             | Default CPU keeps ~20 MiB idle RSS with gradients, shadows and compositor blur; opt-in `--features gpu` accelerates full-screen masks and `WallPicker`.            |
| Scope              | Everything Quickshell does, in milestones                                 | v0.1 is a bar with workspaces, clock, tray and volume. Notifications, launchers, lock screens, OSDs and the rest come in the phases after it.                      |
| Compositors        | Sway and other wlroots compositors first                                  | Hyprland came in Phase 12 and niri's IPC in Phase 18.                                                                                                              |
| C libraries        | Fine when the system ships them                                           | Links libpulse, fontconfig, libxkbcommon and libpam at runtime. Wayland itself is pure Rust.                                                                       |
| Quickshell configs | No compatibility, no migration                                            | Users rewrite their configs by hand.                                                                                                                               |
| License            | MIT or Apache-2.0                                                         | Agents write fresh code and never translate Quickshell's LGPL-3.0 source.                                                                                          |
| Team               | You plus AI agents, you new to Rust                                       | The spec spells out every rule, and each phase ends in a check you can run yourself.                                                                               |

### Better than Quickshell

- **Memory.** No QML engine, no JavaScript engine and no GPU context in v0.1. The target is 30 MB or less at idle for the v0.1 bar, checked in Phase 0, and every later feature keeps to the same budget.
- **Idle CPU.** With nothing changing on screen, the clock's once-a-minute tick is the only wakeup.
- **Startup.** The shell is a compiled binary. The first frame should land within 100 ms of launch.
- **Crashes.** Rust rules out memory bugs in the toolkit. A panic inside one config closure disables that binding and logs it, and the rest of the shell keeps running. If the process dies anyway, the supervisor restarts it and falls back to the last build that worked.
- **Config errors.** The compiler catches them before the shell runs, and rust-analyzer gives autocomplete and inline errors.

### Worse than Quickshell

- **Reload is slower.** Quickshell reloads QML in well under a second. Here every edit costs a rebuild plus a restart, measured at 1.0 s for a one-line edit (see Performance targets).
- **Configs need Rust.** That is a higher bar than QML for users, and for you while you learn.
- **No ecosystem.** There are no existing configs to copy from.

## At a glance

Your config compiles into the shell; `crabshell run` rebuilds and restarts it. Two processes, and everything inside the shell runs on one thread.

```text
+---------------------------------+               +---------------------------------+
| Config crate                    |    on save    | crabshell run, the supervisor   |
| ~/.config/crabshell/src/main.rs | ------------> | watches src/, runs cargo build  |
| plain Rust and typed styles     |               | restarts on crash, keeps        |
+---------------------------------+               | last-good                       |
                |                                 +---------------------------------+
                | compiled into the binary                        |
                |                                                 | starts it, socket: handoff, ready
+---------------|-------------------------------------------------|-----------------+
| Shell process,| built from the config crate                     |                 |
|               v                                                 v                 |
|  +--------------------------+                 +--------------------------+        |
|  | Config code              |                 | crabshell-services       |        |
|  | builder calls, closures  |                 | Sway IPC, tray (D-Bus),  |        |
|  | bindings read signals    |                 | pipewire-pulse, clock    |        |
|  +--------------------------+                 +--------------------------+        |
|               | creates bindings                          | set() on updates      |
|               |        +--------------------------+       |                       |
|               +------> | crabshell-reactive       | <-----+                       |
|                        | signals, memos, effects  |                               |
|                        | flushes once per turn    |                               |
|                        +--------------------------+                               |
|                                     | effects mark widgets dirty                  |
|                                     v                                             |
|                        +--------------------------+                               |
|          +-----------> | crabshell-ui             |                               |
|          |             | widgets and taffy layout |                               |
|          |             | dirty flags per widget   |                               |
|          |             +--------------------------+                               |
|          |                          | dirty areas to repaint                      |
|          | pointer, keys            v                                             |
|          | and text    +--------------------------+                               |
|          |             | crabshell-render         |                               |
|          |             | tiny-skia into shm       |                               |
|          |             | repaints dirty areas     |                               |
|          |             +--------------------------+                               |
|          |                          | buffers and damage                          |
|          |                          v                                             |
|          |             +--------------------------+                               |
|          +------------ | crabshell-wayland        |                               |
|                        | calloop, layer-shell,    |                               |
|                        | windows, input, frames   |                               |
|                        +--------------------------+                               |
+-------------------------------------^-|-------------------------------------------+
                                      | | buffers out, input events in
                                      | v
                        +--------------------------+
                        | Sway compositor          |
                        | layer-shell, shm, popups |
                        +--------------------------+
```

The supervisor only builds the config crate and swaps the running shell. Everything else, from a service update to the pixels on screen, happens on the shell's one thread.

## Writing a config

A config is a normal Cargo project in `~/.config/crabshell/`, created from a template by `crabshell init`. Build output goes to `~/.cache/crabshell/target`, so the config directory stays small.

```
~/.config/crabshell/
├── Cargo.toml
└── src/
    └── main.rs
```

The template's `Cargo.toml` compiles dependencies once with full optimization and without debug assertions or overflow checks, as release does, and the config itself at `opt-level = 1`, so edits rebuild fast and the shell still runs fast.

```toml
[package]
name = "my-shell"
version = "0.1.0"
edition = "2024"

[dependencies]
crabshell = "0.15"

[profile.dev]
opt-level = 1

[profile.dev.package."*"]
opt-level = 3
debug-assertions = false
overflow-checks = false
```

The whole v0.1 bar as a user writes it, with an Alt+Tab window switcher:

```rust
use crabshell::prelude::*;

const BAR: Style = Style::new()
    .background(Color::rgb(0x1e, 0x1e, 0x2e))
    .color(Color::rgb(0xcd, 0xd6, 0xf4))
    .font(Font::new("Inter", 13.0));
const WS: Style = Style::new().padding(2, 8).radius(4.0);
const WS_FOCUSED: Style = WS.background(Color::rgb(0x45, 0x47, 0x5a));
const TILE: Style = WS.width(160.0);
const TILE_PICKED: Style = WS_FOCUSED.width(160.0);

fn main() {
    // A key that works anywhere is bound in the compositor's config to
    // `crabshell ipc <target> <function>`, which calls a `cx.ipc` handler.
    // The window switcher wants these in ~/.config/sway/config:
    //   bindsym Mod1+Tab exec crabshell ipc switcher next
    //   bindsym Mod1+Shift+Tab exec crabshell ipc switcher prev
    crabshell::run(|cx| {
        cx.per_output(bar);
        switcher(cx);
    });
}

/// Alt+Tab: the windows in focus order; letting go of Alt focuses the pick.
fn switcher(cx: &Cx) {
    let switcher = cx.window_switcher();
    cx.popover(switcher.open(), Reveal::pop(), move |_cx, output| {
        PanelWindow::new(output)
            .fit_content(true)
            .style(BAR)
            .on_key(move |_cx, key| switcher.key(key))
            .child(Row::new().gap(4).padding(8, 8).children_keyed(
                move || switcher.windows().get(),
                |w| w.id,
                move |_cx, w| {
                    let id = w.get_untracked().id;
                    Button::new(Text::new(move || w.get().title).ellipsis(true))
                        .style(move || if switcher.picked().get() == Some(id) { TILE_PICKED } else { TILE })
                        .on_click(move |_| {
                            switcher.picked().set(Some(id));
                            switcher.accept();
                        })
                },
            ))
    });
}

fn bar(cx: &Cx, output: &Output) -> PanelWindow {
    let clock = cx.clock(Precision::Minute);
    let workspaces = cx.sway().workspaces();
    let sink = cx.audio().default_sink();
    let output_name = output.name();

    PanelWindow::new(output)
        .anchors(Edge::Top | Edge::Left | Edge::Right)
        .height(30)
        .exclusive_zone(30)
        .style(BAR)
        .child(
            Row::new()
                .gap(8)
                .padding(4, 8)
                .child(Row::new().gap(4).children_keyed(
                    move || {
                        workspaces.get().into_iter()
                            .filter(|w| w.output == output_name)
                            .collect::<Vec<_>>()
                    },
                    |w| w.id,
                    |_cx, ws| {
                        Button::new(Text::new(move || ws.get().name))
                            .style(move || if ws.get().focused { WS_FOCUSED } else { WS })
                            .on_click(move |cx| cx.sway().focus_workspace(&ws.get().name))
                    },
                ))
                .child(Spacer::new())
                .child(Tray::new().icon_size(18))
                .child(
                    Button::new(Text::new(move || match sink.get() {
                        Some(s) if s.muted => "muted".to_string(),
                        Some(s) => format!("vol {}%", s.volume_percent),
                        None => "no audio".to_string(),
                    }))
                    .on_click(|cx| cx.audio().toggle_mute())
                    .on_scroll(|cx, steps| cx.audio().change_volume(steps * 5)),
                )
                .child(Text::new(move || clock.get().strftime("%a %d %b  %H:%M").to_string())),
        )
}
```

API rules agents must keep:

- `crabshell::run` takes the root closure, starts the event loop and never returns.
- `cx.per_output(f)` calls `f` for every output that exists now or appears later. When an output goes away, its window and everything created inside `f` are dropped.
- `Signal<T>` (read and write) and `ReadSignal<T>` (what services hand out) are `Copy` handles, so closures capture them without cloning. `get()` returns a clone and subscribes the closure it runs in. `with(|v| ...)` reads by reference. `set()` and `update()` write.
- Every widget property takes a plain value or a closure. `.height(30)` sets it once. `.height(move || ...)` is a binding that re-runs when a signal it read changes.
- `children_keyed(items, key, view)` builds one child per item and reuses it while its key stays in the list. `view` receives a `Memo<T>` that updates when that item's value changes.
- Event handlers receive `&Cx` and run on the main thread.
- `Style` is `Copy` and every builder method is a `const fn`, so a theme is a set of constants. `Text` inherits `color`, `font`, `text_align`, `line_height`, `underline` and `strikethrough`, each from the nearest ancestor that sets it. Nothing else inherits.
- `cx.session_state("key", default)` returns a `Signal<T>` for any `T: Serialize + DeserializeOwned`. Its value survives reloads, and `cx.saved_state("key", default)` keeps one across restarts too. If an edit changes the type so the saved value no longer fits, it falls back to the default and logs once. The key `crabshell::services` is the shell's own.
- A service that isn't running gives `None` or an empty list. A missing Sway socket or audio server logs once and never panics.
- Containers store children as `Box<dyn Widget>`. Deeply nested `impl Widget` types slow compiles, and compile time is reload time.

API rules settled while building `crabshell` (Phase 2, step 4):

- The shell's methods on `Cx`, such as `cx.per_output`, come from the `ShellExt` trait, and the services', such as `cx.sway()`, from `ServicesExt`, since only the crate that defines a type can add methods to it. The prelude brings both in.
- `f` returns a `PanelWindow`, or a `Vec<PanelWindow>` for several windows or none.
- Call `per_output` from `root` or from inside another `per_output`'s `f`. A builder ends when the context it was registered with is disposed, and its windows go with it. Called from a plain effect, it adds another builder on every run.
- A panic in `f` is logged with the output and the call site, for example `per_output[DP-1] (called at src/main.rs:4)`. Whatever `f` built is dropped, and that output gets nothing until it is announced again. When the compositor closes a window, that output's bar is dropped the same way and logged at info.
- `cx.set_icon_theme` repaints every window whole.
- `run()` reads GTK's icon theme once, before the root closure, from `$XDG_CONFIG_HOME`, or `$HOME/.config` when that is unset or relative. A file that is missing or names no theme leaves it to the next. One over 64 KiB, not UTF-8, not a regular file, or naming a theme with a `/` is logged and skipped. The config's own `set_icon_theme` lands after it and wins.
- `crabshell::run` exits with 1 (`EXIT_ROOT_PANICKED`) when `root` panics, or when every `per_output` closure panics for the outputs there at startup and no other window was made. It exits with 2 (`EXIT_NO_COMPOSITOR`) when there is no compositor, a required protocol is missing, or the connection is lost. A logout is not a crash.
- When the first output is listed, the shell sends `wl_display.sync` and judges startup when it is answered, since the compositor answers after every output it announced before. If by then every `per_output` closure panicked and there is no window other than a popup, it logs `every per_output closure panicked at startup, so the shell has nothing to show; exiting`, stops the config's programs, removes its IPC socket and exits with 1. A closure that returns no windows didn't panic. A shell started with no outputs waits, and a closure that panics for an output announced later is only logged. `Shell::dispatch` never exits.
- `CRABSHELL_LOG` sets the log level, such as `debug`. Unset or empty means `info`, and a value that doesn't parse is warned about once.
- `cx.provide::<T>()` and `cx.service::<T>()` use one services map shared by every child context. `Shell` drives the loop by hand for tests, and dropping it frees everything it made.
- The prelude holds the widgets, styles, `Cx`, `Output`, the signal types, `ShellExt` and `IntoPanels`. Phase 3 adds `ServicesExt`, `Precision`, `Workspace` and `Sink`, and Phase 4 `PopupWindow`, `Menu`, `MenuEntry`, `MenuToggle`, `Tray`, and `TrayHost` with its item and menu types.

API rules settled while building `crabshell` (Phase 3, step 4):

- `Shell::new` calls `crabshell_services::provide` before `root`. Each service starts on first use, so a config that never calls `cx.sway()` opens no Sway connection.
- `crabshell::jiff` re-exports jiff, since `cx.clock()` hands out a `jiff::Zoned`.
- The shell logs `workspace switch on screen in X ms` at the first commit from any window after Sway's event. A switch no commit shows within 1 s is dropped. The log reads the Sway service only if a config started it.
- Linking libpulse costs every config about 2.1 MiB of RSS, even one with no volume widget.

API rules settled while building `crabshell` (Phase 5, step 1):

- `cx.session_state`'s signal lives under the root owner, so it outlasts the context that asked and any output. The same key gives the same signal. The same key with another type is logged and gets a signal under the asking context that isn't kept.
- `run` reads `$XDG_RUNTIME_DIR/crabshell/state.json` before `root` and removes it, so a shell started later, as after a crash, starts fresh. Without `XDG_RUNTIME_DIR`, nothing is saved, and that is logged.
- On `handoff`, the values are written to a new file beside `state.json` that then replaces it, in a directory only the user can read (a looser one is tightened, a symlink refused), and the shell says `saved`; on `exit` it exits with 0. A value whose `Serialize` fails or panics is logged and left out. A saved value whose `Deserialize` fails or panics is logged, and the default is used.
- The shell sends `ready` once every panel it shows has committed a frame, or, when it shows none, once the startup judgement passed. A panel waiting for its output, or refused by layer-shell, isn't waited for. An unknown command is logged and skipped. If the supervisor hangs up, the shell runs on alone.
- `Shell::new` starts with no saved values. Only `run` reads the file and follows the supervisor.

API rules settled in Phase 7, windows and input:

- A property that the widget itself writes back takes a `Signal`, not a value or a closure: `TextInput::new(text)`, `ScrollView::offset`, `ScrollView::offset_x` and `ListView::offset`. Typing and scrolling write the signal, and setting it changes what shows. Every other property still takes a value or a closure.
- A `cx.floating` window lives as long as the calling context, and its `visible` shows and hides it meanwhile. Without an `on_close`, a close from the compositor hides it until `visible` turns false and true again.
- A `PanelWindow`'s namespace is read once, when the window is shown, and a `PopupWindow`'s `edges`, `gravity` and `adjustment` when it opens.
- Keys go to the focused text field, then the focused button's `on_key`, then the window's `on_key`; a handler returns `true` when it used the key. Then Tab and Shift+Tab move the focus between buttons and fields, and Enter or Space clicks the focused button. A button's `on_press` runs while the pointer button is held, the time for `cx.start_move()` and `cx.start_resize(edges)` in a floating window.
- The prelude adds `KeyboardFocus`, `Margins`, `Region`, `Key`, `KeyEvent`, `Modifiers`, `Image`, `Fit`, `ScrollView`, `ListView`, `TextInput`, `FloatingWindow` and `Adjust`.

API rules settled in Phase 8, animation and effects:

- `cx.animate(target, transition)` returns a `ReadSignal` that follows the closure `target`, moving to each new value over the transition instead of jumping. It starts at the first value. `f32`, `Point` and `Color` implement `Animate`.
- `Transition` is a `const` value, and its default easing is `OutCubic`. A gradient takes up to six stops between its ends.
- A style change fades in over the new style's `transition`: background, gradient, shadow, color, border, radius and opacity. Other fields change at once. `Style::transition_for(Property, Transition)` gives one group its own transition; `Property` is `Background`, `Gradient`, `Shadow`, `Color`, `Border`, `Radius`, `Opacity` or `Transform`.
- `Shadow::inset()` draws the shadow inside the box, as CSS's `box-shadow: inset` does: over the background and under the border and content, everywhere inside the border except a hole of the box's shape, moved by `x` and `y`, shrunk by `spread` and blurred. It never reaches past the box, and `follow_content` and `cut_out` do nothing to it. A style has one shadow; a second comes from a box wrapped around the widget.
- `PanelWindow::blur` and `FloatingWindow::blur` name the region the compositor blurs behind the window.
- The prelude adds `Animate`, `Easing`, `Transition`, `Gradient`, `GradientShape` and `Shadow`.

API rules settled in Phase 9, desktop services:

- Each service hands out `ReadSignal`s of plain structs, such as `Vec<BluetoothDevice>`, and methods that take plain values, such as a device's path or a player's bus name.
- `cx.idle_monitor(timeout)` gives a `ReadSignal<bool>`, `true` while the user has been away for `timeout`.
- `Player::position_at(now)` works out where playback is, since MPRIS doesn't say as it moves.
- `cx.bluetooth_agent()` makes the shell BlueZ's pairing agent. One request shows at a time, as a `ReadSignal<Option<PairingRequest>>` whose `PairingKind` says what BlueZ wants.
- The prelude adds the services' types: `UPower`, `PowerDevice`, `DeviceKind`, `BatteryState`, `PowerProfiles`, `PowerProfile`, `Bluetooth`, `BluetoothAdapter`, `BluetoothDevice`, `Network`, `NetworkDevice`, `NetworkKind`, `NetworkState`, `WifiNetwork`, `Mpris`, `Player`, `PlaybackStatus`, `LoopStatus`, `Notifications`, `Notification`, `Urgency`, `Timeout`, `AudioNode` and `AudioStream`.

API rules settled in Phase 10, launchers and system integration:

- `Button::hovered(signal)` writes whether the pointer is over the button or anything inside it, inner buttons included, so an outer button can show controls on hover; `hover_style` still shows only on the deepest button. Buttons may share one signal, which is `true` while any of them has the pointer. `Shadow::cut_out()` leaves a shadow out under its box, as CSS always does, so translucent glass shows what is behind it.
- `cx.process(|| command)` runs a program. `command` returns a `std::process::Command` or a list such as `["uptime", "-p"]`, and runs again when a signal it read changes. `stopped()` starts nothing until the first `restart`, for a program run on demand. `cx.exec_detached(command)` starts a program that runs on its own, as a launcher does.
- `cx.file_view(path)`'s `text()` follows the file and its `write` replaces it. `cx.json_file(path, default)` gives a `Signal<T>` kept in step with a JSON file both ways.
- When the compositor offers `xdg-activation-v1`, `launch`, `launch_action` and `cx.exec_detached` ask it for an activation token first and start the program once it comes, or after 100 ms without one, so the compositor may focus the new window.
- A `cx.ipc(target, function, handler)` handler is `Fn(&[String]) -> Result<String, String>`. `crabshell ipc <target> <function> [args...]` calls it and prints its `Ok` text or reports its `Err`; `crabshell ipc` lists the handlers.
- `cx.quantize_colors(path, depth)` gives up to 2^`depth` main colors of an image, found off the loop's thread.
- `cx.toplevels()` gives `Toplevels`, a `Copy` handle whose requests take a window's `id`.
- `ScreencopyView::new(source)` shows an output by name or a window by its `Toplevel` id, once or `live`.
- The prelude adds `untrack`, `Process`, `IntoCommand`, `Socket`, `FileView`, `DesktopEntries`, `DesktopEntry`, `DesktopAction`, `Toplevels`, `Toplevel`, `ScreencopyView` and `CaptureSource`.

API rules settled in Phase 11, lock screen, greeter and polkit:

- `cx.session_lock(SessionLock::new()...)` gives a `ReadSignal<bool>`, `true` while the compositor says the session is locked. Turning `locked` false is the only unlock, and the signal turns false once the compositor has it, so a config may exit then. If the lock's context goes or the shell exits or crashes, the session stays locked. So keep `locked` in a `cx.json_file` under `$XDG_RUNTIME_DIR`: the shell after a reload or a crash locks again, and a reboot starts unlocked. `cx.session_state` covers a reload only.
- `cx.pam(service)` runs a file in `/etc/pam.d`, and `start(None)` authenticates the shell's own user. Take the password first, start on Enter and answer as soon as PAM asks: an attempt ended while PAM waits for an answer counts as a failed login where `pam_faillock` counts them.
- `cx.exit(code)` ends the shell with that status, as a greeter does once its session starts.
- `cx.polkit_agent()` makes the shell the session's polkit agent.
- The prelude adds `SessionLock`, `Pam`, `PamState`, `PamResult`, `PamMessage`, `Greetd`, `GreetState`, `GreetMessage`, `PolkitAgent`, `AuthRequest` and `AuthState`.

API rules settled in Phase 12, more compositors:

- `cx.sway()`'s `dispatch(command)` runs any Sway command as `swaymsg` does, and `on_event(kinds, handler)` calls `handler` with each event of the kinds given, with Sway's JSON, while the asking context lives.
- `cx.window_manager()` gives `WindowManager`, a `Copy` handle over `ext-workspace-v1` with Quickshell's names. `windowsets_on(output)` is what a bar on that output lists. A windowset's `can_` fields say which requests the compositor takes, and a request they leave out isn't sent.
- While `inhibit_shortcuts` is true and the window has the keyboard, the compositor's own shortcuts reach the window as keys. `shortcuts_inhibited(signal)` has the compositor write whether it honors that.
- `cx.global_shortcut(app_id, name, description)` gives a `ReadSignal<bool>`, true while the compositor's binding for it is held, as Hyprland's `bind = SUPER, D, global, crabshell:launcher`. Calls with the same app id and name share one registration.
- While a `focus_grab` signal is true, the windows given it, with their popups, hold the keyboard and pointer, and a click elsewhere has the compositor clear the grab and write `false`. Writing `false` ends it.
- `cx.hyprland()` gives `Hyprland`, a cheap clone, whose lists name each other by name, as `Workspace::output` does. `focus_workspace(target)` switches in the syntax Hyprland reads: Lua, with the name quoted as a Lua string, whenever its config is Lua, as it can be from 0.55 and always is from 0.57; otherwise `workspace X`, where a name with whitespace or a control character is logged and not sent. Whenever Hyprland's config is Lua, `dispatch(command)` runs a Lua expression inside the compositor, so never put window titles, classes or workspace names into it. `on_event(handler)` gets every raw event until the asking context goes.
- `on_event` on a Hyprland, niri or Sway handle whose context went logs that and does nothing.
- The prelude adds `Sway`, `SwayOutput`, `SwayEvent`, `SwayEventKind`, `WindowManager`, `Windowset`, `WindowsetProjection`, `Hyprland`, `HyprlandWorkspace`, `HyprlandMonitor`, `HyprlandToplevel` and `HyprlandEvent`.

API rules settled in Phase 13, parity:

- `cx.outputs()` lists every output before `per_output` builds for it, and follows every change the compositor tells. `scale` is the whole scale and `fractional_scale` the one windows draw at.
- `Style::padding_top` and the other sides set one side each and keep the others. A row's or column's own `.padding(v, h)` still wins on both sides of its axis, and `merge` takes the top style's whole padding.
- `Adjust::ALL` includes resizing, as Quickshell's `All` does. The default flips and slides. A popup the compositor resizes is drawn at the size it gives.
- A popup a click opened holds the pointer, so a click outside its mask reaches the shell's own window below, but over another program it closes the popup.
- `compositor_opacity` is the opacity Hyprland shows the whole window at, blur included, unlike a style's `opacity`, which Crabshell paints. `visible_mask` is a hint naming the part that holds anything to see, and must cover every pixel that isn't fully transparent.
- `cx.notifications().on_closed(...)` hears each notification that leaves the history, while the asking context lives.
- A saved network connection's `settings` hold no secrets. Read `saved_connections()` with `with`, since each `get` clones it.
- `on_split(marker, handler)` on a `Process` or `Socket` splits its output at `marker`; `on_line` is `on_split("\n", ...)`, and `""` hands over each read. A handler that sets another marker has the rest split at it. `FileView::error()` is cleared by a read or a write that works. A `cx.socket_server(path)` hands each client to `on_connection` as a `Socket` with a context of its own.
- A `cx.audio().peaks(target)` meter wakes the shell 25 times a second while its target plays, so build one only while it shows.
- The prelude adds `OutputInfo`, `TrayCategory`, `PerformanceDegradation`, `BluetoothAdapterState`, `BluetoothDeviceState`, `CloseReason`, `PamError`, `Connectivity`, `ConnectionFailReason`, `WifiMode`, `WifiSecurity`, `SavedConnection`, `FileError`, `FileErrorKind`, `SocketServer`, `AudioChannel` and `PeakTarget`.

API rules settled in Phase 14, time and motion:

- `cx.after(delay, f)` runs `f` once after `delay`, and `cx.interval(period, f)` every `period`, the first time one period in. Each gives a `Timer`, a `Copy` handle that goes with the asking context. `restart()` counts again from now and runs a one-shot that fired again. `stopped()` stops a timer before it ever fires, so `cx.after(delay, f).stopped()` waits for its first `restart()`.
- `Easing::Spline` takes several segments, for curves such as Material 3's emphasized one.
- `Transition::delay(ms)` waits before it moves, style fades included, and `Transition::alternate()` makes a cycle come back.
- `Easing::Steps(n)` holds still and jumps a `1/n` of the way at each `1/n` of the time, as CSS's `steps(n)`, landing on 1 when the time is up. `Transition::max_fps(fps)` shows at most `fps` frames a second, counted in real time; 0, the default, shows every frame.
- `cx.animate` starts at the target's first value, so nothing moves when a widget is built; `cx.animate_from(from, target, transition)` starts at `from` and moves to the target from the first tick. `Animation::jump()` lands a `cx.animation`, `cx.spring` or sequence on its target in the next flush, wherever it is called next to the change, and stops the move under way; a sequence lands on its last step, and a running `sequence_loop` plays on from there.
- `cx.set_animation_speed(speed)` plays every animation at `speed` times its pace from then on, for slow motion while debugging. It is one setting for the whole shell; timers, GIFs and `max_fps` keep real time.
- A button's style fades back to its own over `Style::transition_out` whenever it returns there from a hover, pressed or focus style, and over `transition` without it. Fades toward a state style, or between state styles, take the new style's `transition`. Only the button's own style's `transition_out` is read, and `merge` keeps the bottom style's.
- An `Animation`'s `running()` is true from a new target, through its delay, until it settles. An effect on it is where whatever follows an animation goes, as Qt's `onFinished`. `cx.animate` is `cx.animation`'s `value()`.
- `cx.animate` and `cx.animation` take the transition as a value or a closure, read untracked as each new target starts, so one animation can pick its curve by direction. `cx.cycle` keeps a fixed `Transition`.
- `cx.cycle(running, transition)` gives eased progress from 0 to 1 that repeats while `running` is true. `cx.spring` follows an `f32` on a spring that keeps its speed when the target moves; the default stiffness and damping are 700 and 0.9, Material 3's standard spatial spring. Its `running()` turns false at once when the value jumps. `cx.frames(running)` gives the time since `running` turned true, updated each frame.
- `Style::translate`, `scale`, `rotate` and `origin` move a widget and everything inside it where it is drawn and hit, never the layout, and they fade with the `transition`. Popups and anything else anchored to a widget keep its laid-out rectangle.
- `.exit(duration)` after `children_keyed` takes a value or a closure, read as each key leaves. The removed child stays at most that long while `cx.leaving()` is true, so its own `cx.animate` can move it out, and an exit of 0 removes it at once. A leaving child still takes input, so a handler can check `cx.leaving()`. To move a new child in, start its value with `cx.animate_from`.
- A removed child is freed at the first tick of the animation clock that finds nothing moving inside it, or at its exit, whichever comes first. Only motion made inside the item counts; motion stepped by `cx.interval`, a GIF, or an animation made outside the item doesn't hold it, so drive it with `cx.animate` or `cx.animation` in the item to keep it. A child with nothing moving goes at the first tick, which comes at once.
- `cx.leaving()` inside an item is true while that item leaves, and while any item of a list with an exit around it leaves.
- The prelude adds `Timer`, `Animation`, `Spring` and `std::time::Duration`.

API rules settled in Phase 15, layout, pointer and views:

- The layout fields of `Style` merge per field, and a number that isn't finite counts as unset. All but `z` change the layout at once; a `z` change repaints.
- Any of `left`, `top`, `right` and `bottom` takes a widget out of its parent's flow, as CSS's `position: absolute`: it is placed from those edges of the parent's padding box and no longer sizes the parent. `align_self` places a child across a row or column, or vertically in a stack's or grid's cell, and `justify_self` horizontally in a cell (an absolute child aligns in the parent's padding box instead); rows and columns ignore `justify_self`. `z` orders siblings for drawing and for the pointer, lowest first, keeping child order for equal ones; Tab keeps child order.
- `Grid` places children row by row into `columns` equal columns, 1 by default, with rows as tall as their content. A `wrap` row starts a new line for children that don't fit, and `reverse` runs a row right to left and a column bottom to top, so `Justify::Start` packs at the right or the bottom.
- Hidden through `visible`, a widget frees its space, isn't drawn, hit or reached by Tab, drops the focus, unhovers and lets go of a held press, and keeps its bindings and state. A field inside it can't take the focus, and when it shows again the first field in Tab order whose `focus` is still true takes it.
- After each layout that moves or resizes a widget, its laid-out rectangle is written to its `geometry` signal, in window logical pixels, with scroll offsets but not transforms. `mapped_geometry` writes the box where it is drawn, through its own and its ancestors' transforms, every frame of an animated transform whether or not anything reads it, so pass it only where it is used. A hidden widget writes neither. A window laid out from another's geometry catches up in the same loop iteration. Neither says where the window is on its output, since layer-shell and xdg-shell don't tell a client.
- `on_release` runs when the left button comes up after going down on the button, wherever the pointer is, before anything else the release runs. `on_double_click` replaces the second `on_click` when two clicks come within 400 ms and 5 logical pixels, timed by the compositor. `on_long_press` runs once the left button has been held 800 ms without moving 10 logical pixels, after which the release doesn't click.
- A drag starts when a held left button moves more than 10 logical pixels, or at the press for a button with no `on_click`, `on_double_click` or `on_long_press`, so a slider moves from the first touch. While it drags, the button gets every motion inside the window or out, it and the buttons around it stay hovered, and it doesn't click. It ends with `End` on release, on leaving the window, or when the button is turned off; a button removed or a window dropped mid-drag runs nothing more.
- `pointer_position(signal)` writes the pointer's place in the button's own coordinates while it is over the button or inside it, following a drag anywhere, and `None` when it leaves, only on a change.
- `on_wheel` gets every scroll event on both axes, positive down and right, unlike `on_scroll`, which keeps whole vertical steps with up positive. With both, both run, and either takes the scroll from a scroll view.
- A text field keeps the I-beam cursor, and a disabled button shows what is around it. While a button drags, the pointing hand and the open hand show as the grabbing hand until the release; any other shape stays.
- A disabled button runs no handler and shows no hover, pressed or focus style, Tab skips it, and the pointer passes through it to the button around it. `enabled` isn't inherited. Turning it off while held lets go, ending a drag with `End`, and drops the focus. `focus(...)` takes the keyboard focus whenever it turns true, unless the button is disabled or hidden.
- A touchscreen's first finger is a left-button pointer, so a tap clicks and a moving finger drags.
- `.displaced(transition)` after `children_keyed` takes a value or a closure, read untracked at each change of the list. When keys are added, leave once their exit ends, or move, each child whose place changes slides from where it was drawn to its new place through a translate, so it is hit where it is drawn and the window isn't laid out each frame. A new child shows in its place, a transition of 0 jumps, and other layout changes, such as a resize, still move children at once.
- While `Button::drag_data` holds a value, the button drags as one with `on_drag` does; while it holds `None`, it clicks, so `editing.get().then_some(id)` drags only in an edit mode. `on_drop` takes drops of its type only, and `drop_hovered` is `true` while a drag carrying such a value is over it. Releasing over it runs `on_drop` with a copy of the value; releasing anywhere else drops nothing. `Drag::dropped` is true at `End` only when the target's `on_drop` ran and returned. Once the pointer leaves the window, a drag carrying a value goes on as a Wayland drag that reaches buttons in the shell's other windows; the value is handed over in-process, so another program never gets it.
- `Slider` clamps its signal to `range` (0 to 1 by default), snaps it to `step` (0, continuous, by default) and writes it only on a change. A value set from outside moves the handle, past either end it shows at that end, and NaN shows at the start. A press moves the value there and drags with no threshold. The wheel moves a step a notch, or a twentieth of the range without a step, a touchpad one step per 15 pixels, and the arrow keys the same while it has the focus. The track is 120 by 4 and the handle 16 by 16 unless their styles set a size. `dragging` turns false when the slider goes while held.
- To bind a slider to an outside value, write the outside value into the slider's signal, and send the signal's value out only when it differs from the outside one, so neither side loops. The audio setters and `Brightness::set` show what they set at once and pass over their late echoes, so a held handle doesn't jump back to a late reply; another outside value needs `dragging` for that.
- A horizontal `ScrollView` takes sideways wheel and touchpad input and, with no sideways input, a turned wheel. One that scrolls `both` ways moves and springs back on each axis on its own, and `both` wins over `horizontal`.
- With `kinetic` and `overshoot`, both on by default, a fling keeps moving at most 2500 px/s, slowing by 1500 px/s², and a touchpad, drag or fling goes past either end, within a quarter of the box, then springs back. The offset signal stays within the content. A wheel notch still moves 48 px, at once unless `scroll_transition` glides it. `mouse_drag`, on by default, lets the mouse drag the content as a finger does; off, a mouse press that moves and comes up over a button clicks it.
- A `scroll_bar` handle shows while the child is longer than the box, cut to the view's rounded corners, `width` 6 by default. Dragging a handle scrolls. A press beside it pages toward the press, then after 300 ms pages again every 50 ms until the handle reaches the pointer or the button comes up. The bar takes the press over the view's own content, but not over a button drawn above the view from outside it.
- `ListView` rows are at least `row_height` tall and grow to fit their content, and each height, measured after layout, is kept by key; a row not built yet counts as `row_height`. A `current` past the end is scrolled to once the items reach it.
- `GridView` lays out cells of one size in as many columns as fit, at least one, building only the rows in view plus one each side. Horizontal, it fills each column top to bottom and counts its cells across again when resized or turned.
- A `highlight` moves to a new current item over its style's `transition`, place and size together. A change for the same item, as a row is measured, jumps at rest, and while a slide runs it turns the slide toward the new place. While a list or grid moves, a change of `current` scrolls nothing and only the highlight follows it, so `current` can follow the hovered row.
- Every `Option<T>` passes as a plain value, so `.drag_data(Some(id))` works, and so does `Transition`.
- `Window`'s pointer methods take the compositor's event times, which time double clicks and flings.
- A date shown without a clock waits for the next midnight with `cx.after`, re-armed each day in a fresh child context, so it wakes once a day instead of every minute.
- The prelude adds `Grid`, `Rect`, `Point`, `Drag`, `DragPhase`, `Wheel`, `WheelAxis`, `ScrollSource`, `CursorShape`, `Slider` and `GridView`.

API rules settled in Phase 16, drawing and effects:

- A `Canvas`'s paint closure runs in an effect, inside `catch_unwind` with no borrow held, once the canvas is first laid out, again when its laid-out size changes, and again when a signal it read changes. Each run replaces the drawing and repaints only the canvas's box, never the layout, and a drawing equal to the last repaints nothing. Coordinates are logical pixels from the canvas's top-left, and the drawing is cut to its box and corners. A panic is logged as `<path>/Canvas.paint` and disables the closure, so the last drawing stays, even through a resize.
- A fill uses the nonzero rule, and a gradient paint is laid over the canvas's box. Arc angles are in degrees, clockwise from 3 o'clock as an HTML canvas's go, a negative sweep runs counterclockwise, and a sweep is at most a whole turn. An odd dash pattern repeats, as `setLineDash` does, and a stroke width of 0 draws nothing. Paths and strokes are plain data, so a config can build them outside the closure.
- Corners are fitted as CSS fits them: when two corners on a side add up to more than its length, all four shrink by the one factor that makes the tightest side fit. Drawing, a clip's pointer test and `Region` all use `Radii::fit`, so they agree, and everything that draws a box follows each corner.
- `Gradient::sweep(angle, from, to)` runs once around the middle, clockwise from `angle` degrees with 0 at 12 o'clock, as CSS's `conic-gradient(from …)`, and fades into another sweep with as many colors.
- `Style::border_dash(on, off)` dashes the border along its middle line, in logical pixels, stretched or squeezed so a whole number of dashes fits each run from one square corner to the next, centered on both, or goes around a box with no square corner, with one dash centered on the end of the top-left corner. An `on` of 0 draws round dots `off` apart, middle to middle. The dash merges on its own, so a hover style can dash a border the style under it sets; with no border it draws nothing, and a fade takes the end style's dash at once.
- The `Color` helpers are `const fn`s. Hue is in degrees and the rest run from 0 to 1; `mix` blends each sRGB channel and the alpha, and `lighter` and `darker` add to the HSL lightness, as Sass's `lighten` does.
- A `tint` paints every pixel of an icon or image in its color, keeping the pixel's alpha times the tint's.
- `Image::brightness`, `contrast` and `saturation` follow CSS's filters, where 1 leaves the picture as it is. `blur` is a Gaussian's standard deviation in logical pixels, as CSS's `filter: blur()`; a `Shadow`'s blur is CSS's `box-shadow` blur, twice its deviation, so the same number blurs an image twice as much. A number that isn't finite counts as unchanged and one below 0 as 0. They apply once, in the order tint, brightness, contrast, saturation, blur, to the picture scaled to its box, and a change repaints without a layout.
- A GIF with more than one frame plays while it is drawn, at its own delays, and loops as its file says; a delay under 20 ms counts as 100 ms. `Image::playing` pauses it on its frame. A GIF with a `blur` shows its first frame, still.
- `Style::mask(Mask)` keeps the widget and everything inside it only where the mask is opaque, as Qt's `OpacityMask`, and nothing shows outside the widget's box. A gradient mask uses only its colors' alpha. `Mask::image` takes a `&'static str`, so a style stays `const`; a path made at run time is leaked once, outside the style's closure. The file is read through `Image`'s loaders and caps, and one that is missing or refused is logged once for its path and the widget drawn unmasked. A mask doesn't change where the pointer hits.
- `Shadow::follow_content()` casts the shadow from what the widget and its children draw, through their alpha, instead of from its box. With a mask it is cast by the masked shape, and cut out it is multiplied by one minus the content's alpha. A content shadow reaching more than 64 logical pixels past its content, its spread plus one and a half blurs, isn't drawn; it is logged once with the widget's path, and `Shadow::casts_from_content()` says whether a shadow is within that. It costs a blur each time the content repaints, so a box takes a box shadow. A fade takes the end style's mask, and whether its shadow follows the content, at once.
- An `ImageTransition` brings a new source in over the old picture over a `Transition`, so its delay and easing work as elsewhere; the default shows it at once. A wipe's angle is CSS's: 0 sweeps toward the top, 90 toward the right. Both pictures are drawn at the image's size, fit and filters. A new source mid-transition starts again from the picture most of the box shows, and going back to that picture shows it at once. A first source, a hidden image or a transition of 0 ms shows at once. A source that can't be loaded keeps the old picture, logged once, and the transition ends at its next tick. An empty source, such as `from_source`'s `None`, plays the transition backward on the old picture, so a crossfade fades it out and the box ends empty. While a large new picture is decoded off the loop's thread, the transition waits at its start with the old picture shown.
- Procfs files change without an inotify event, so a value read from one, such as the CPU's use, is sampled with `cx.interval` in a context that lives only while it shows. A `set` notifies even with the value a signal already has, so an effect that builds on a signal set to the same value reads it through a `cx.memo`.
- `IntoProp` is in the prelude, so a config's own widget can take `impl IntoProp<T>`, a value or a closure, as the toolkit's do.
- The prelude adds `Canvas`, `Pen`, `Path`, `Paint`, `Stroke`, `Cap`, `Join`, `Radii`, `Mask`, `ImageTransition` and `IntoProp`.

API rules settled in Phase 17, text:

- Letter spacing is logical pixels after each glyph, at least minus half the font's size, and a number that isn't finite counts as 0. Font features reach the shaper in order, so a later one can undo an earlier one. A slice of the named `FontFeature` constants works anywhere, but one built with `FontFeature::new` only inside a `const`.
- Any `text_align`, `Start` included, lays the text out across its content box, so a lone line sits in that box; with none, a lone line is as wide as it is. `Start` and `End` follow the text's direction, and `Justify` widens the spaces of every line but a paragraph's last. A line height is a multiple of the font size, 1.2 by default, rounded to whole pixels. Alignment and line height are layout properties, the decorations paint properties, and a fade takes the end style's text fields at once. `TextInput` and `TextArea` lay their text out with the alignment, line height and decorations they inherit or set.
- `ellipsis(true)` is `Elide::End` and `false` is `Elide::None`; whichever is called last wins.
- `cx.measure_text(text, font)` measures in logical pixels, shaped as a `Text` with that font is, with the same fonts and fallbacks. Each line break adds a line, and the width is the widest line's. It isn't reactive itself; a binding that calls it runs again when the signals it read change.
- `cx.add_font(bytes)` adds every face in the bytes without copying them. A bundled face serves its family at its own weight, a variable font's whole weight axis, and its slant, before fontconfig is asked, so a config whose text names only bundled families that cover its characters never starts fontconfig. Other weights and slants, and characters the bundled faces lack, still come through fontconfig, but a weight fontconfig has no face of the family for is drawn by a bundled face of that slant. Bold from a face too light for it is made up, as browsers do, so a one-weight pixel font still draws `Font::weight(700)` bold. Bytes that hold no font are logged and ignored. A font added after text was laid out shapes that text again and repaints every window whole.
- In `TextInput` and `TextArea`, a press places the caret, and a drag selects to the pointer wherever it goes and holds the pointer, so a scroll view around it doesn't scroll. A second press within 400 ms and 5 logical pixels selects the word, a third the line between line breaks, and a fourth starts again; a drag after them goes by whole words or lines. A password is selected whole on a double or triple click, and Shift with a press extends the selection.
- A selectable `Text` shows the I-beam, selects as a field does, drawn in a third of its color, and a press takes the keyboard focus, so Ctrl+C copies while the window has the keyboard. Tab doesn't stop on it. A press anywhere else, the focus moving or new text drops the selection; a span change that keeps the text keeps it. Inside a `Button`, a selectable text takes the press, so a button whose whole label is selectable never clicks.
- In a `TextArea`, Enter breaks the line and Ctrl+Enter runs `on_accept`, or without one goes on to the window. Line breaks are kept as `\n`, and `\r\n` and `\r` from a paste or an input method become `\n`. PageUp and PageDown move by the height of the scroll view around it or 10 lines. Tab, without Ctrl, Alt or Super, types a tab, drawn four spaces wide, and Shift+Tab and Ctrl+Tab move the focus. A `TextInput` keeps Tab for the focus.
- A text area is as tall as its lines, at least one, and as wide as its style allows, 200 by default; `wrap(false)` makes the area as wide as its longest line. In a `ScrollView`, a change that moves a focused field's caret out of the view, or the focus coming to a field outside it, scrolls the view the least that shows the caret, in the same layout, and writes the offset signal.
- What a `Span` doesn't set comes from the text, and `bold` sets weight 700 on the text's font.
- `parse_markup(body)` reads the Desktop Notifications spec's markup, never general HTML. Unknown tags go and their text stays, a stray `<` or a bad entity stays as text, a close tag nothing opened is dropped, and an unclosed tag lasts to the end of the body. `img` shows its `alt`, and its `src` is never read. A link is kept only for `http:`, `https:` or `mailto:`, and is underlined. A body over 64 KiB (`MARKUP_CAP`) is cut, logged once, and parsing takes time in step with the body however deep its tags nest.
- `Text::on_link` runs on a left click on a link span's glyphs. Over a link the cursor is the pointing hand and nothing else gets the click, not even a button around the text; elsewhere the text lets the pointer through. The release must land on the same span with the same link. In a selectable text, a press and release on a link that selected nothing opens it, and a drag selects. A handler that panicked leaves its links plain text, with no Tab stops.
- A link under the pointer, or holding the keyboard focus, is drawn underlined, and in `link_hover_color` when one is set. Only that link's area repaints.
- Tab stops on each shown link of a `Text` with an `on_link`, in text order, and Enter or Space opens the focused link. A focused link gets the hover look and no ring. A focused link whose span stops being a link loses the focus, so Tab starts again from the first stop.
- Crabshell drops the space cosmic-text 0.19 starts an elided wrapped line with, until an upgrade fixes it upstream.
- The prelude adds `FontFeature`, `TextAlign`, `Elide`, `TextMetrics`, `TextArea`, `Span` and `parse_markup`.

API rules settled in Phase 18, system and outside data:

- `cx.http_get(url)` runs the system's `curl`, so nothing waits on the network. A closure fetches again when the URL it gives changes, and an empty URL fetches nothing. `body()` keeps the last whole body through a failed fetch, and a fetch that works clears `error()`. Only `http:` and `https:` go out, redirects included.
- `cx.cover_art(url)` gives a `file://` URL's file, or an `http:` or `https:` picture downloaded into `$XDG_CACHE_HOME/crabshell/art`, and `None` while it downloads or after a failure.
- `cx.logind()`'s `delay_sleep_until(ready)` holds a sleep delay while the asking context lives and lets it go once `ready` reads true after sleep is announced. A lock screen locks before suspend this way: an effect sets its `locked` when `preparing_for_sleep()` turns true, and `delay_sleep_until` waits on the signal `cx.session_lock` gives. A power action asked for before logind is reached is dropped and logged.
- `cx.brightness()`'s `set` goes through logind, so it needs no root, and a value set before logind is reached is sent once it is.
- `cx.niri()` follows niri's event stream as `cx.hyprland()` follows Hyprland's. `focus_workspace` and `focus_window` take niri's ids, and `action(json)` sends any niri action written as JSON. `crabshell::serde_json` re-exports serde_json for it.
- `cx.clipboard()`'s `text()` follows every copy through `ext-data-control-v1`, whatever has the keyboard, and is `None` for a copy a password manager marks secret. `history()` keeps copies from its first call, newest first, at most 100 and 32 MiB, never a secret. An image entry is a `0600` file under `$XDG_RUNTIME_DIR/crabshell/clipboard`; orphaned files from dead PIDs are swept at shell startup too.
- A selection in a `TextInput`, `TextArea` or selectable `Text` becomes the primary selection, except a password's, and a middle click in a field pastes it at the click.
- `cx.folder_view(path)` lists one level, hidden entries included, sorted by name ignoring case, at most 10,000, and reads again 50 ms after a change.
- `cx.system_stats(period)` samples every `period`, at least 250 ms, on a timer that lives with the asking context. Each call samples on its own, so call it once above `per_output`. Reads run on a thread of their own, so a value starts empty and fills a moment later, and each sample wakes the loop twice. CPU use comes from the second sample, and `cpus` lists the online CPUs by number. Each reading in `temperatures` has a `name` with the chip and sensor label and `celsius` in degrees Celsius.
- `Icon::fallback(source)` draws when the icon's own source can't be found or loaded, refused files included. `cx.icon_path(name, size)` finds a file as `Icon` does and gives `None` for one `Icon` would refuse, so `.is_some()` is Quickshell's `hasThemeIcon`. It isn't reactive, but sees `cx.set_icon_theme` at once.
- `cx.locale()` gives the date names of `LC_ALL`, else `LC_TIME`, else `LANG`, read once from glibc through `locale -k LC_TIME`, and English until then or for a locale that isn't installed. `strftime` fills `%a %A %b %h %B %p` from it, and `^` uppercases a name. `months` is the form used inside a date; a calendar header takes `months_standalone`.
- `cx.audio().play_sound(path)` plays a PCM or float WAV file once as an event sound, and up to 4 wait for the audio connection. The shell's own sounds aren't in `streams()`.
- `drag_content(content)` drags as `drag_data` does and, outside its window, offers text as `text/plain;charset=utf-8` or URIs as `text/uri-list` to any program. `on_drop_content` takes text and URI drops from other programs and from the shell, URIs first, and `drop_hovered` covers them. They share a slot with `drag_data` and `on_drop`. Drags copy only and show no icon. A drag's `on_drag` keeps getting `Move` over its own window and none over another.
- The prelude adds `Http`, `HttpError`, `HttpErrorKind`, `Logind`, `Brightness`, `Backlight`, `Niri`, `NiriWorkspace`, `NiriWindow`, `NiriKeyboardLayouts`, `Clipboard`, `ClipboardEntry`, `ClipboardContent`, `FolderView`, `FolderEntry`, `SystemStats`, `Temperature`, `Locale` and `DragContent`.

API rules settled in Phase 19, the parity remainder:

- `cx.pipewire()` follows PipeWire's graph over its native protocol, connecting only once a config asks. `node_links(node)` takes an id or a closure and is a memo of the context `cx.pipewire()` was called on, so call it inside the row that shows it. `screencasts()` lists each `Video/Source` node with no `device.id` that links to another node.
- `network.add_connection(settings)` and `update_connection(uuid, settings)` take the JSON form `SavedConnection::settings` has, where an SSID or hardware address may be text. An update replaces every setting, and NetworkManager keeps the saved secrets only when it carries none. `network.scanner()` scans each Wi-Fi device every 10 s while the context that called `cx.network()` lives, so call it inside the popup that lists networks.
- Every widget takes `accessible_name(name)`, which a screen reader reads instead of what the widget shows; an icon button needs one to be read at all. While `org.a11y.Status` says a screen reader is on, the shell serves its widgets over AT-SPI; otherwise it holds no accessibility connection. `NO_AT_BRIDGE=1` turns this off. A screen reader reads a field's text, caret, selection, character and range bounds, and point offsets, edits writable fields through `EditableText` (a password field exposes only dots), and reads or sets a slider's value.
- `cx.reload()` asks `crabshell run` for a reload, as `Quickshell.reload` does; without the supervisor it is logged and nothing happens.
- The prelude adds `PipeWire`, `PwNode`, `PwLink`, `PwLinkState`, `PwLinkGroup` and `Scanner`.

API rules settled in 0.9, from porting a Quickshell config:

- Every widget takes `mask_region(region)`, a value or a closure of `Option<Region>`, and keeps itself and everything inside it only within the region, given in its own logical pixels from its top-left corner, and within its box, with antialiased edges. With a style's `mask` too, both apply. It doesn't change where the pointer hits; a window's `mask` is what lets clicks through. A new region repaints the widget's painted area, never the layout. A panic in its closure is logged as `<path>.mask_region` and keeps the last region.
- `Gradient::center(x, y)` centers a radial or sweep gradient at fractions of its box, 0.5, 0.5 by default, and `Gradient::radius(r)` gives a radial one a radius in logical pixels instead of reaching the farthest corner from its center. Past the radius the end color holds, and a radius of 0 or less leaves only the end color. Both are `const`, and a linear gradient ignores them.
- `cx.capture(source)` takes one frame of an output or a window as a `Copy` `Capture` that goes with its context. `ScreencopyView::of(capture)` views share that frame and capture nothing themselves. `capture.ready()` reads `true` once it holds a frame taken since the last `capture.refresh()`, and the views keep the old frame meanwhile. A frame, about 8 MB for a 1080p output, stays until the capture's context goes, so make a capture for a passing effect in a child context. A capture of an output holds the shell's own windows on it, so hide a view that covers it before a refresh.
- `.crop(rect)` on any screencopy view shows part of its frame, given in the source's logical pixels as an output's windows are placed. `.shown(signal)` on any screencopy view is written `true` once the compositor presented the frame that first drew its picture, and `false` while it has no picture, takes a new one or is hidden; give each view a signal of its own.
- `TextMetrics::ink` is the box the glyphs' ink covers, from the text's top-left, as Qt's `tightBoundingRect`: size an icon glyph by `ink.width` and move it left by `ink.x`. Blank text gives an empty rect at 0, 0.
- `TextInput` and `TextArea` take `max_length(n)` and `read_only(on)`. A limit cuts typing, pastes and input-method text between graphemes, and cuts text set from outside, writing the cut text back to the signal. While read-only, keys that would edit go on to the window's `on_key`; the caret, selection, Ctrl+C and `on_accept` still work, and input methods don't see the field.
- `selection_color(color)` and `selected_text_color(color)` color a field's selection and its selected text; `None` keeps the defaults, the text's color at a third of its alpha and the text's own color.
- `SessionLock::on_key(handler)` gets the keys a lock surface's focused field or button left, as `PanelWindow::on_key` does; Escape clearing the password is the usual one.
- `SessionLock::observe_keys(|cx, key| ...)` sees presses and repeats delivered to a lock surface before its focused widget, including a password field. It leaves the event for normal dispatch. Use it to animate feedback and never log typed keys.
- A panel's `width` or `height` may read a child's `geometry`, as in `.height(move || (body.get().height + 16.0).ceil() as u32)`. The panel is laid out at the size it asks for before it is shown, and again whenever that size changes, so its first frame and every later one are drawn at the content's size. Give that child `Style::new().shrink(0.0)`, so a panel smaller than its content can't squeeze it. A side a panel sends as non-zero keeps that size through any configure; only a side sent as 0 takes the compositor's.
- `cx.notifications().on_notification(handler)` hears each notification as it arrives or is replaced, before `popups()` shows it, while the asking context lives; `hide_popup` inside it keeps it out of the popups, for do not disturb. `set_default_timeout(duration)` sets what `Timeout::Default` means, 5 s until set, for popups that arrive after it. `hold_popup(id, held)` stops a popup's countdown, as for the pointer over it, and `popup_time_left(id)` gives the time left and the whole timeout for a countdown bar; it isn't a signal, so a binding that `cx.frames` ticks reads it.
- `DesktopEntry::command` is what `launch` runs, the program then its arguments, with field codes filled in as for a launch with no files, or empty for an `Exec` that can't be split.
- `Slider::limit(50.0)` caps what a drag, the wheel, the keys or a screen reader can set while the track shows the whole range, and `wheel_step(5.0)` moves 5 a notch or an arrow key while `step(1.0)` keeps drags on whole values. With a step, the wheel step rounds to whole steps, and a limit between steps stops at the step under it.
- `Button::pressed(signal)` is `true` from a left press or touch on the button until the release, wherever the pointer is then, as Qt's `MouseArea.pressed`.
- `Image::status(signal)` writes an `ImageStatus`, as Qt's `Image.status`: `Empty` for an empty path, `Loading` after each new source, and `Ready` or `Failed` once the picture is loaded, whether or not it shows. To fade a picture in, bind its opacity to `Ready`.
- `cx.sequence(initial, trigger, steps)` plays `steps` one after another each time `trigger`'s value changes, as Qt's `SequentialAnimation`; `trigger`'s first value plays nothing. `Step::to(value, transition)` moves from wherever the value is, and `Step::hold(ms)` keeps it there. Steps are `const`, so a shake lives in a `const` array. `cx.sequence_loop(initial, running, steps)` plays them round after round while `running` is true. Both give an `Animation` whose `running()` is true from each trigger, or while `running` holds for a loop, until the last step ends, holds included, so an effect on it runs what comes after, such as an unlock. A hold sleeps instead of drawing frames.
- The prelude adds `Capture`, `ImageStatus` and `Step`.

API rules settled in 0.9.1, from finishing that port:

- `cx.sequence_now(initial, steps)` plays `steps` once, starting when it is made, so a staggered entrance plays each time its widget is built: `Step::hold(index * 40)` and then a fade.
- `Button::on_any_press(|cx, button| ...)` runs at the press of any pointer button, as a click catcher that closes a panel needs. Only the innermost enabled button under the pointer gets it.
- `cx.notifications().restart_popup(id)` counts a popup's whole timeout again from now, as a replacement does; a held popup stays held.
- `SessionLock::refused(signal)` is written `true` when the compositor refuses the lock, as when another locker holds it, or ends it while `locked` is still true, and `false` once `locked` turns false, so a config can clear its own flag: `cx.effect(move || if refused.get() { locked.set(false) })`.
- The prelude adds `PointerButton`.

API rules settled in 0.9.2:

- `Image::from_source(source)` shows an `IconSource`, or a closure returning `Option<IconSource>` such as a notification's `image`: raw pixels, a file, or an icon name looked up at the box's larger side. `None` is `Empty`. Fit, filters, `transition` and `status` work as for a file. Pixels keep an `Icon`'s caps, 512 a side and `width * height * 4` bytes.

API rules settled in 0.9.3:

- An `Image` at opacity 0, or cut out by its mask region, still loads its picture at its drawn size, status or not, so binding opacity keeps pictures warm; `visible(false)` loads nothing without a status.
- A sequence's leading steps of 0 ms and no delay land in the flush that starts its play, so a jump-then-slide never shows the old value for a frame. A play of no time never turns `running()` true.

API rules settled in 0.9.4:

- `Image::decode_size((w, h))` caps the size a picture is made at in logical pixels (multiplied by the output scale) before filters run, then stretches it up to the box bilinearly, like Qt's `sourceSize`. A side of 0 leaves that side uncapped, a size at least the box's changes nothing, and `None`, the default, makes the picture at the box's size. The file is still read whole and the cache keeps the picture at the box's size, so it saves time, not memory.

API rules settled in 0.10, the slanted wallpaper picker:

- `Region::quad([(x, y); 4])` is the four-sided shape with those corners, given in order around it either way, in logical pixels that may fall between pixels, filled by the even-odd rule. A corner that isn't finite leaves no area. It joins other shapes as they do, so `mask_region` can cut a slanted card.
- `WallPicker::new(output, images).window(cx)` makes a full-output overlay of slanted picture cards: the focused one widens and slides to the middle. `images` takes a value or a closure of `Vec<PathBuf>`. `style` takes a `WallPickerStyle`, a `const` value with the card sizes, slant, gap and offset, the backdrop, placeholder, dim and outline colors, the slide, open and close transitions, how far cards `bloom` in from the middle, `wrap`, `wheel`, `click` and `keys`. `WallPickerKeys` lists the keys that go to the previous and next card, apply and close; the defaults are the arrows, Enter and Escape, with no wheel. `selected(signal)` shares the focused index, `on_apply(|cx, index|)` hears a choice and `on_close(|cx|)` a close key.
- `WallPicker::open(bool)` takes a value or a closure. The picker blooms in from its first layout and out when `open` turns false, taking no keys and letting clicks through meanwhile, then writes `false` to `shown(signal)`. Keep its window while a memo of `open || shown` is true; a plain effect over both builds it again on close.
- The picker reads `images`, `style` and `open` only in memos named `PanelWindow[<output>].images`, `.style` and `.open`, so a panic in one is logged with that name and the last value stays; an `open` that never gave a value counts as closed. `on_apply` and `on_close` are handlers logged as `PanelWindow[<output>].on_apply` and `.on_close`. Held keys apply and close once.
- The prelude adds `WallPicker`, `WallPickerStyle` and `WallPickerKeys`.

API rules settled in 0.11:

- `PanelWindow::fit_content(bool)` takes a value or a closure (`false` by default). While `true`, any side left at 0 and not anchored to both opposite edges is sized from the panel's content without wiring a `geometry` signal, clamped to 1..=16384 logical pixels; the panel grows and shrinks when its content does, and an unset `exclusive_zone` follows the fitted thickness. A panic in its closure is logged as `PanelWindow[<output>].fit_content` and leaves it off.
- `Tray::mask_region(region)` takes a value or a closure of `Option<Region>`, forwarding to its row so `Tray` supports `mask_region` like every other widget.
- A `Transition::delay` in `cx.animate` and `cx.animation` takes the step off the animation clock during its delay and sleeps on the timer instead of ticking frames, as a sequence's hold does; disposing its owner or replacing its target frees the sleeper so it never wakes.
- `WallPicker` mounts only the cards whose open place lands inside the window plus a one-card buffer on each side, and only the focused or sliding cards hold `focused_width` pictures while resting side cards hold `card_width` pictures. Under `Fit::Cover`, a waiting cached strip of another aspect ratio draws centered without stretching horizontally while the wider decode runs.
- `Color::parse(&str)` (`const fn`), `Display` (`#rrggbb` / `#rrggbbaa`), `FromStr` (`ColorParseError`) and `Serialize`/`Deserialize` (accepting hex strings or `{ r, g, b, a? }` objects) let palettes live in JSON files loaded through `cx.json_file` with zero rebuild.
- `Font::named(family, size)` interns runtime font family strings into a process-wide table capped at 128 distinct names (max 256 bytes each, rejecting empty or control-character strings and falling back to `"sans-serif"` with a one-time warning past the cap), keeping `Font` `Copy` and `Style` `const`.
- `cx.set_renderer(RenderBackend::Gpu)` switches window drawing to the optional GPU backend (`vello` on `wgpu`) when `crabshell` is built with `--features gpu` and a compatible GPU adapter is present, falling back to `RenderBackend::Cpu` with a warning otherwise. `CRABSHELL_RENDERER=cpu|gpu` overrides `cx.set_renderer` at startup (warning once on an invalid value).
- `cx.set_text_hinting(TextHinting)` sets the default hinting mode (`None` by default, `Normal` for pixel-snapped 1x text); `Font::hinting` overrides it per font (`const`). `cx.set_subpixel_order(SubpixelOrder)` turns on horizontal LCD subpixel antialiasing on 1x opaque untransformed CPU surfaces (`None` by default, `Auto` follows each output's `wl_output` subpixel geometry and rotation, or explicit `Rgb` / `Bgr`).
- `ShaderEffect::new(wgsl)` runs a custom WGSL `fn shade(uv: vec2<f32>) -> vec4<f32>` fragment shader on the GPU backend (`--features gpu`) with uniforms `time`, `progress`, `params`, `params2`, `color`, `color2` and optional `image` / `image2` textures (`tex0`, `tex1`), plus built-in presets `liquid_glass()`, `ink_ripple()`, `metallic_sheen()`, `phosphor_glow()` and `audio_ribbon()`. It never ticks on its own; invalid WGSL is caught in a validation error scope and logged once; on CPU it logs once and draws its style background and children.
- `Easing` adds `In`/`Out`/`InOut` forms of `Elastic` and `Bounce`. `Path::{length, sample, tangent}` measures and samples any path by arc length. `cx.path_animation(path, target, transition)` returns a `Copy` `PathAnimation` (`point()`, `angle()`, `progress()`, `running()`), and `cx.animation_controller(transition)` returns a `Copy` `AnimationController` (`play`, `reverse`, `pause`, `resume`, `stop`, `seek`, `at`) that drops its clock step immediately on `pause` or `stop`.
- `Button::on_pinch` delivers `Pinch` events (`PinchPhase::{Begin, Update, End, Cancel}`, `fingers`, `scale`, cumulative clockwise `rotation`, `delta`) from `zwp_pointer_gestures_v1`, bubbling up from an inner button without `on_pinch` to the nearest enclosing one.
- `SwipeView`, `PathView` and `TableView` (with `TableColumn`) build on the same single-keyed-child pattern as `ListView` and `GridView`, keeping virtualized item counts small and waking nothing when settled.
- `Style` adds `const` paint-only 3D fields `perspective`, `rotate_x`, `rotate_y`, `translate_z` and `transform_3d(Matrix4)`, producing a planar `Projective` homography rendered with inverse-homography bilinear sampling on CPU (cached once per frame across tiles) and a WGSL projective pass on GPU (`--features gpu`). Pointer hit-testing maps back through `Projective::invert()`.
- `Video::new(source)` (in `crabshell-services`, re-exported in the prelude) plays local video files (`.mp4`, `.webm`, `.mkv`, `.mov`, `.gif`) inside a widget box by streaming raw RGBA frames from an external `ffmpeg` process (zero LGPL linking, zero wakeups when unused, paused, hidden or finished). It supports `width`, `height`, `fit`, `playing`, `looping`, `fps` (default 30, clamped `1..=60`), `decode_size` (capped at 4096 a side and 16 MiB per frame), `style`, `visible`, `geometry`, `mapped_geometry`, `accessible_name` and `mask_region`. User closures run inside `catch_unwind` (logged as `Video.<prop>`), missing `ffmpeg` or unreadable files log once without retrying, and every `ffmpeg` process group stops when its owner drops or the shell exits.
- The prelude adds `ColorParseError`, `RenderBackend`, `TextHinting`, `SubpixelOrder`, `ShaderEffect`, `AnimationController`, `PathAnimation`, `Pinch`, `PinchPhase`, `SwipeView`, `PathView`, `TableColumn`, `TableView`, `Matrix4` and `Video`.

API rules settled in 0.12:

- `Font::axes(&'static [FontAxis])` sets custom variation axes and keeps `Font` a `Copy` value. Use `FontAxis::new(*b"opsz", 24.0)` for optical size. Unknown axes are ignored by the face. Set `wght` with `Font::weight`.
- `cx.hyprland().submap()` gives a signal for the named keybind submap, or `None` for the default or when unknown. A Hyprland window's optional `stable_id` can go straight into `CaptureSource::ToplevelIdentifier(id)`. When the compositor gives `at` and `size`, subtract its monitor's logical origin from `at` to place the window on that monitor.
- `SystemStats::network` gives `NetworkThroughput` in bytes per second, after two samples. `gpus` gives `GpuStats` with optional busy share and VRAM bytes. The default sampler leaves sleeping GPUs asleep.
- `ShaderEffect::capture(move || capture.frame())` uses an explicit screenshot for `tex0` and follows new `refresh()` results. `capture_crop` takes the source's logical rectangle. Both take a value or a closure. `image` is a fallback and `image2` stays in `tex1`. An output capture includes the shell's visible windows.
- `Image::width` and `height` set the picture's size, 64 by 64 by default, and style sizing doesn't: a stretched or sized style grows only the layout box, and the picture is drawn at `width` by `height`, centered in it. A full-screen wallpaper with a stretched style alone shows a 64 by 64 picture; give it the output's size from its `OutputInfo` instead.
- `Style::depth_sort(true)` orders overlapping child planes of equal `z` by their transformed center depth. The nearest draws and hits last. Each child draws as one plane, so intersecting cards need a different layout.

API rules settled in 0.13:

- `SystemStats::disks` gives a `DiskUsage` per mounted block-device filesystem, with `mount_point`, `device`, `filesystem` and `total`, `free` and `available` bytes, so a config shows disk use without running `df`. `free` counts the blocks kept for root; `available` is what a user can still write.
- The prelude adds `DiskUsage`.
- `IconSource::Bytes(&'static [u8])` shows an encoded file compiled into the config, such as `include_bytes!("../assets/wall.png")`, through `Image::from_source`, `Icon::new` and `ShaderEffect::image`. The format comes from the first bytes, and the bytes go through the same decoders, caps and decode worker as that file would. Two sources are equal when they are the same bytes in memory. Bytes can't outlive a reload, so a kept notification drops them, as it drops pixels. The new variant breaks an exhaustive `match` over `IconSource`.

API rules settled in 0.14:

- `Image::pixelate(size)`, `halftone(cell)` and `dither(levels)` give a picture a stylized look without the GPU or a shader, and run after the blur, in that order. `pixelate` fills blocks `size` logical pixels a side with each block's middle pixel. `halftone` redraws the picture as round dots `cell` logical pixels apart, each in its cell's average color, with an area that follows the cell's luminance in sRGB values, so white fills the cell and black leaves it clear; the picture is clear between the dots, and a `tint` or `saturation(0.0)` makes them one color. `dither` reduces each channel to `levels` evenly spaced values through an 8x8 Bayer matrix laid in logical pixels, or in blocks under `pixelate`. A size or cell that isn't finite or is at most 0 is off, as is a level count under 2 or over 255, and each is off by default. `Icon` has only a tint, so these are for `Image`, icon names through `Image::from_source` included.
- `cx.saved_state(key, default)` gives a `Signal<T>` for any `T: Serialize + DeserializeOwned` that survives restarts as well as reloads. It lives in `$XDG_STATE_HOME/<name>/state.json`, or `$HOME/.local/state` when `XDG_STATE_HOME` is unset or relative, where `<name>` is the file name of `argv[0]`, the config crate's binary; `crabshell run` starts `last-good` under the build's name, kept in `last-good.name`. The file is read at the first call, so a config that never calls it reads nothing. The same key gives the same signal under the root owner, and the same key with another type is logged and gets a signal of the asking context that isn't kept, as `cx.session_state` does; the two have separate keys.
- After a flush that changed any `cx.saved_state` value, one idle callback serializes them all, keys from the file not asked for yet included, and a thread started on the first write writes the newest through a per-process partial file, `fsync`ed and renamed over `state.json`, in a `0700` directory. The shell writes what waits and joins the thread before it exits or hands over for a reload. A file over 1 MiB (`MAX_STORED`), not a regular file or not parsing is logged once and the defaults are used; a file is moved to `state.json.bad` so no write destroys it. Values over 1 MiB aren't written, logged once. A value whose `Serialize` panics is logged and left out; a `Deserialize` that panics gives the default. Nothing wakes the loop while no value changes.
- `Point` is `Serialize` and `Deserialize`, so `cx.session_state` keeps one.
- `Wallpaper::new(path)` and `Wallpaper::from_source(source)` take what `Image::new` and `Image::from_source` take, a value or a closure, so a file path and `IconSource::Bytes` both work. `window(cx, output)` gives a `PanelWindow` on the background layer, anchored to every edge with an exclusive zone of -1, namespace `wallpaper`, whose picture is the output's logical size from `cx.outputs()`, so it follows a new mode or scale and is drawn at the window's scale. `Fit::Cover` and `Wallpaper::TRANSITION`, a 600 ms crossfade, are the defaults, and `fit` and `transition` change them. It keeps no state, so a wallpaper that survives restarts reads a `cx.saved_state` signal: `Wallpaper::new(move || wall.get())`. It calls no user code of its own; the source closure runs in the `Image`'s binding.
- `HotEdge::new(output, edge).window(cx)` gives a transparent `PanelWindow` one logical pixel thick along that edge of the output, in the overlay layer, taking no keys. Its exclusive zone is -1, so it reserves nothing and a bar's zone on the same edge doesn't push it off the edge; it takes clicks only on its one pixel. `on_enter` runs when the pointer touches the edge and stays for `dwell` (0, at once, by default), once per touch; leaving sooner runs nothing. `dwell` and `span((start, length))` take a value or a closure, and the span covers part of the edge, from its left or top end. Return the window from `per_output` beside the bar; a setting such as `.layer(Layer::Top)` may follow it. Its namespace is `crabshell-hot-edge`. A panic in `on_enter` is logged as `PanelWindow[<output>].on_enter` and turns it off.
- `PanelWindow::position(signal)` places the panel's top-left corner at the signal's `Point` on its output, in logical pixels, and anchors it to the top and left edges, so `anchors` and `margins` are ignored; its exclusive zone is -1 unless set, so other panels' zones don't shift it. It shows inside its output at whole pixels, and the signal keeps whatever was set. `cx.start_move()` from a button's `on_press` in such a panel drags it with the pointer until the left button comes up, writing the signal as it goes and keeping the panel inside the output; that press neither clicks nor drags the button. Give it a `cx.session_state` signal to keep the place across reloads. In a floating window, `cx.start_move()` still hands the move to the compositor.
- `cx.popover(open, reveal, build)` shows the panels `build` gives for each output, as `per_output` does, only while `open` is true or they are still moving out, then frees them with everything `build` made, so a closed popover holds no window, binding or timer and wakes nothing. `build` returns plain `PanelWindow`s, and each becomes `PanelWindow::popover(open, reveal)`: its style moves onto a `Stack` around its child, so the child's path gains `/Stack`, and that body slides in from an edge of the panel (`Reveal::slide(edge)`) or fades in growing from 90% (`Reveal::pop()`) over the reveal's `enter` transition, `Reveal::TRANSITION` (200 ms easing out) unless set, from its first frame, and back out over its `exit` on close; `reveal` takes a value or a closure. While open the panel takes the keyboard (`KeyboardFocus::Exclusive` unless set), Escape writes `false`, and `open` is its `focus_grab` unless it has one, so where the compositor has `hyprland-focus-grab-v1` a click elsewhere closes it; elsewhere Escape and the toggle close it. That grab is enough, and the bar whose button toggles it takes no `focus_grab`: on Hyprland 0.57, a bar given `.focus_grab(open)` closed a popover the instant it opened, while without it the bar's button and IPC opened and closed it and a click elsewhere still closed it. Moving out, it takes no keys and lets clicks through. The window's own `on_key` still gets every key but Escape.
- `cx.ipc_toggle(target, open)` registers `crabshell ipc <target> toggle`, `open` and `close`, each setting `open` only when that changes it. A button toggles it with `.on_click(move |_| open.update(|open| *open = !*open))`.
- `cx.desktop_visible(output)` gives a `ReadSignal<bool>` of the asking context, `true` while the output's shown workspace holds no window, `cx.idle_monitor` with a 5-minute timeout reads `false`, and no session lock of this shell holds the compositor. Windows come from `cx.hyprland()` (an active workspace on the monitor with `windows > 0`) when `HYPRLAND_INSTANCE_SIGNATURE` is set, else `cx.niri()` (a window on the output's active workspace) when `NIRI_SOCKET` is, else `cx.sway()` (a visible workspace in `occupied_workspaces()`) when `SWAYSOCK` is, else `cx.toplevels()`, where any window on the output that isn't minimized counts, a hidden workspace's included if the compositor keeps it there. A fullscreen window covers the workspace it is on; Sway's global fullscreen across outputs isn't seen. A lock another program holds isn't seen. The value is computed at once and written only on a change; the lock state is a root signal the shell sets after each dispatch that changed it, with a wakeup so its effects run. Nothing it uses polls, so it wakes the shell only when the compositor tells a change.
- `Sway::occupied_workspaces()` names the workspaces holding a window, tiling or floating, from `GET_TREE`, leaving out the scratchpad. The service subscribes to window events and asks for the tree only once a config calls it, and asks again after a `new`, `close` or `move` window event, never a `title` or `focus` one. A tree that doesn't parse is logged and the list kept; a lost connection empties it, as the other lists.
- `cx.hyprland()` adds typed commands, sent in the syntax Hyprland reads, as `focus_workspace` is: `exec(command)`, `exit()`, `close_window()`, `move_to_workspace(target)`, `toggle_special_workspace(name)` with `None` for the unnamed one, `toggle_fullscreen()` and `toggle_floating()`. `dispatch` passes its text unchanged, so the typed commands are the portable way.
- `cx.system_info()` gives a `ReadSignal<SystemInfo>` for a fetch-style card, read once per shell and shared: `os_name`, `os_pretty_name`, `os_id` and `os_version_id` from os-release, `kernel`, `hostname`, `user`, `cpu`, `memory_total` in bytes, `boot_time` and `packages`. It starts empty and fills a moment after the first call. Uptime is a clock's time minus `boot_time`, so nothing polls for it.
- `cx.weather(location, units)` gives a `ReadSignal<Weather>` from Open-Meteo, which needs no key: `current` (`CurrentWeather`), `hourly` for the next 24 hours, `daily` for the next 7 days, `place`, `fetched` and `error`. `Location` is `Coordinates { latitude, longitude }` or `Place(name)`, looked up once with Open-Meteo's geocoding; `Units` is `Metric` or `Imperial`. Each forecast's `Condition` comes from its WMO code, and `icon_name(is_day)` names its freedesktop icon. Callers asking for the same location and units share one forecast, fetched through `curl` at once and every 30 minutes while any of their contexts lives; a failed fetch keeps the forecast, sets `error` and tries again after a minute, then twice as long each time, up to 30 minutes. The last good reply is cached in `$XDG_CACHE_HOME/crabshell`, so a restart shows it at once and, within 30 minutes of that fetch, waits for it to age before fetching. The location goes to open-meteo.com, whose data is CC BY 4.0, so a config that shows it should credit open-meteo.com.
- `cx.audio().spectrum(target, bands)` gives a `ReadSignal<Vec<f32>>` of `bands` levels from 0 to 1 for a music visualizer, low frequencies first, spaced evenly in pitch from 50 Hz to 10 kHz. 0 is 60 dB below a full-scale sine. `target` is a `PeakTarget` or a closure, as `peaks` takes. At most 256 bands; 0 bands give an empty list and record nothing. All 0 while there is no target or nothing plays.
- A spectrum wakes the shell 40 times a second while its target plays. When a sink or stream stops playing, its bars fall to 0 within 0.6 s and nothing wakes; a source's spectrum records all the time, as its peaks do.
- The prelude adds `Wallpaper`, `HotEdge`, `Reveal`, `SystemInfo`, `Weather`, `CurrentWeather`, `HourlyWeather`, `DailyWeather`, `Condition`, `Location` and `Units`.

API rules settled in 0.15:

- `ScreenCorners::new(radius).color(color).windows(cx, output)` gives four `PanelWindow`s that round the output's corners, top left first and clockwise, for `per_output` to return beside the bar. Each is `radius` logical pixels square, anchored to its corner, in the overlay layer, with an exclusive zone of -1, an empty input region so every click reaches what is under it, no keyboard, and the namespace `crabshell-corners`. It paints the area between the screen's corner and a quarter circle of `radius` around the square's inner corner, antialiased at the window's scale, in `ScreenCorners::COLOR`, black, unless `color` sets another. `radius` and `color` take a value or a closure; a radius of 0 leaves four clear one-pixel windows, since layer-shell refuses a side of 0 there. The closures run in memos named `PanelWindow[<output>].radius` and `.color`, so a panic is logged with that path and the corners draw nothing.
- The prelude adds `ScreenCorners`.
- `FloatingWindow::title_bar(widget)` draws the window's own title bar, so each config gives it its own look. The widget goes above the child in a `Column`, stretched across the window, and a press on it that no button inside takes starts the compositor's move, as `cx.start_move()` does, so the compositor moves the window and the shell draws nothing while it moves. The bar sits in a `Button` around a growing `Stack`, so its path is `FloatingWindow/Column/Button[0]/Stack/…` and the child's starts `FloatingWindow/Column/`. That button is a Tab stop, which Enter or Space leaves alone. The child keeps its own height unless its style grows. The bar runs no user code of its own: the buttons in it run their handlers as any button does.
- `cx.close_window()` closes the floating window its widget is in as the compositor's close does: `on_close` runs, isolated and logged as `FloatingWindow.on_close`, or without one the window hides until `visible` turns false and true again. It is the title bar's X. In any other window it logs and does nothing.
- A floating window with a title bar asks the compositor for client-side decorations, so it draws no title bar or border of its own and there are never two; one without still asks for server-side ones. Sway grants client-side decorations only to a window it floats and keeps its own border on a tiled one.
- Sway and Hyprland float a new toplevel that has a parent, or whose minimum size is set on both sides and equals its maximum on at least one; anything else Hyprland tiles. A shell's floating window has no parent, so a window meant to float, such as one with a title bar, sets `min_size` and `max_size` to its size, or `fit_content` does that from its content; fixing only the width or only the height floats it too and leaves the other side resizable. Otherwise a compositor window rule matching its title floats it. Checked against Hyprland's `traitsFrom` and `CWindow::suggestsFloat` and Sway 1.12, whose headless test confirms it.
- A title bar has no resize edges, minimize or maximize buttons of its own; configs add buttons calling `cx.start_resize` or `cx.minimize`. A fixed size that floats a window on Hyprland also stops the user resizing it, and Hyprland draws no title bars, so there a window without `title_bar` has none. A compositor without `zxdg_decoration_manager_v1` may still draw its own above the config's. The bar adds a `Column`, `Button` and `Stack`, shows the arrow cursor rather than the pointing hand, and costs nothing while the window moves.
- `PanelWindow::on_key_release(handler)` gets each key let go while the window has the keyboard, as a `KeyEvent` with no `text` and `repeat` false, so an Alt+Tab switcher picks its window when Alt comes up. A key pressed before the window took the keyboard counts, since `wl_keyboard.enter` lists keys already held and the release then comes to the window; one let go while the keyboard is elsewhere is never told. Only the window's handler gets releases: no field, button, lock surface or default uses one, and `on_key` still sees only presses and repeats. Its `modifiers` are the ones the compositor last told, which may still hold the key let go, so a handler matches on `key`. A panic is logged as `PanelWindow[<output>].on_key_release` and turns it off. `FloatingWindow` takes it too. A compositor bind on Alt+Tab takes each Tab before the window, so a switcher's bind calls `crabshell ipc` to open it or move its pick, and the window sees only Alt's release.
- `FloatingWindow::app_id(value)` sets the toplevel's app id, which Sway shows as `app_id`, Hyprland as `class`, and compositors match window rules on. It takes a value or a closure and defaults to `"crabshell"`, the default layer-shell namespace too, so every floating window can be matched by a rule without code, and a config gives each kind of window its own, such as `"my-shell.settings"`, to tell them apart. A change after the window is shown is sent at once. An id holding a NUL byte is logged and replaced with the default, and a title's NUL bytes are dropped, since the bindings panic on either. `cx.toplevels()` lists the shell's own windows with their app id, as it does any other program's.
- `FloatingWindow::on_key(handler)` and `on_key_release(handler)` work as `PanelWindow`'s do, so Escape can call `cx.close_window()`. A floating window gets keys whenever the compositor gives it the keyboard, with no `keyboard_focus` setting. A panic is logged as `FloatingWindow.on_key` or `FloatingWindow.on_key_release` and turns that handler off.
- `FloatingWindow::fit_content(bool)` takes a value or a closure (`false` by default). While `true`, each side whose `width` or `height` is unset is sized from the window's content, title bar included, as `PanelWindow::fit_content` does, and that side's `min_size` and `max_size` are pinned to it, overriding the config's, so the user can't resize it and Sway and Hyprland float the window when both sides fit. The window grows and shrinks with its content, its first configure already asks for the fitted size, and on a fitted side it keeps its own size whatever the compositor gives. Maximized or fullscreen, it fits nothing and takes the compositor's size.
- `Key` names the modifier keys: `Shift`, `Ctrl`, `Alt` and `Logo` (Super), each for its left and right key, with Meta, what Shift makes of the Alt key in the usual keymaps, counted as `Alt`. AltGr is still `Other`.
- `cx.hyprland().focus_window(address)` focuses a window by its `HyprlandToplevel::address`, sent as `hl.dsp.focus({ window = "address:0x…" })` under Lua and `focuswindow address:0x…` in the old syntax. An address that isn't `0x` and 1 to 16 hex digits is logged and not sent, so a config needs no raw `dispatch` for a window switcher. It covers Hyprland alone: niri has its own `focus_window(id)` taking niri's ids, and Sway has no typed window focus. A switcher that holds the keyboard uses `cx.toplevels()` and `activate(id)` on every compositor: `focus_window` goes over Hyprland's socket and can arrive before the switcher lets go of the keyboard, and Hyprland refuses it then.
- `HotEdge::on_leave(handler)` runs when the pointer leaves the edge's window after `on_enter` ran for that touch, once per touch; a touch shorter than the dwell runs neither. Dropping the window with the pointer on it counts as leaving. A panic is logged as `PanelWindow[<output>].on_leave` and turns it off. A delay before closing is `HotEdge::close_delay`, from 0.16.
- The pointer anywhere on a `HotEdge`'s window counts as on the edge, whatever child the config gives the window, such as a visible handle or the drawer the edge opens, grown to hold it with `.width` or `.height`. A popup or another window over it counts as leaving. On Hyprland, a strip that appears or grows under a pointer that isn't moving runs nothing until the pointer moves, since Hyprland sends no `wl_pointer.enter` for it.
- Known limits of floating windows. xdg-shell lets a client neither choose nor learn where its window is, so a floating window opens where the compositor puts it, centered on Hyprland, and can't reopen where it was; `cx.start_move()` lets the user move it. Hyprland animates floating windows opening and closing and gives them its border, rounded corners and shadow, unless a window rule turns those off; the app id lets a rule match the shell's windows only:

```lua
-- Hyprland's Lua config: ~/.config/hypr/hyprland.lua
hl.window_rule({
    name = "crabshell-windows",
    match = { class = "crabshell" },
    no_anim = true,
    border_size = 0,
    rounding = 0,
    no_shadow = true,
})
```

API rules settled in 0.16:

- `IconSource::parse(text)` reads an icon string from another program, as a desktop entry's `Icon` key or a notification's `app_icon` writes it: an absolute path, or a local `file://` URI with its `%xx` escapes undone, gives `File`, a plain name gives `Name`, and anything else gives `None`. The notification server reads `app_icon` and `image-path` with it.
- `cx.app_icon(name, size)` gives an `Option<IconSource>` for an app, from a window's app id or X11 class, a desktop entry ID, a notification's `app_icon` or `desktop_entry`, or an icon name. The first that is there wins: a path or `file://` URI if it is a file, else `None`; the icon of the entry `cx.desktop_entries().lookup(name)` finds, its file or its name in the theme; `name`, then `name` lowercased; then each of those names with `-symbolic`. Every file is checked as `cx.icon_path(name, size)` checks it, so a file an `Icon` would refuse counts as missing, a path or an entry's file as much as a theme's. It reads the entries as a binding does, so a binding that found an icon from the app id alone before they load, a moment after the first frame, takes the entry's once they do. Like `cx.icon_path`, it doesn't follow the icon theme. A name starts `cx.desktop_entries()`; a path doesn't.
- `cx.notification_toplevel(&notification)` gives the id of the window in `cx.toplevels()` a notification most likely came from, for `activate`, or `None`. The first rule that matches any window decides, and among its windows the focused one wins, else the first listed. 1: the window's app id and the notification's `desktop_entry` or `app_name` lead to the same desktop entry, by `lookup` or by an entry's name equal to the app name ignoring ASCII case. 2: the app id equals the hint, with or without `.desktop`, or the app name, counting only letters and digits and ignoring case; a reverse-DNS app id's last part counts against the hint and the name, and the hint's last part against the whole app id, but two last parts never match each other, since the `desktop` in `org.telegram.desktop` says nothing. 3: the title holds the app name, three characters or more, as a whole word ignoring case. It reads the windows and the entries as a binding does and starts `cx.desktop_entries()`.
- `cx.toplevels().recent()` gives a `ReadSignal<Vec<u64>>` of every listed window's id, the most recently focused first, so a window switcher keeps no order of its own. The shell keeps it from the `activated` state wlr-foreign-toplevel-management sends, the same on every compositor, and a closed window leaves it. The windows not focused since the shell started follow the focused ones: on Hyprland in its own focus history, `HyprlandToplevel::focus_history_id`, so a fresh shell has the right order; elsewhere in list order.
- On Hyprland and Sway each `Toplevel` has the `workspace` it is on and its `rect`, a `Rect` in the compositor's layout in logical pixels, without borders and title bar, filled from the compositor's IPC, which the first `cx.toplevels()` then connects to; on niri only `workspace`, niri's workspace id as text, since its IPC gives no window rectangle; `None` elsewhere. `hidden` says the compositor keeps a window out of sight without minimizing it: Hyprland's `hidden`, a group's tab behind the one shown, and on Sway a window in the scratchpad. A Sway tab behind another isn't `hidden`, since telling it would mean reading the tree at every focus change; `false` elsewhere. On Hyprland, `hyprland_toplevel_mapping_manager_v1` gives each toplevel its `hyprland_address`, which pairs it with `cx.hyprland().toplevels()`. A Hyprland without that protocol leaves `hyprland_address`, `workspace` and `rect` `None`, and `recent()` puts the windows not focused since the start in list order. Sway's tree shares no identifier with the toplevels, so they pair by app id and title in order, and two windows with the same both may swap; a window with no match, as while Sway's tree catches up with a new title, keeps the place it last had. Neither compositor tells a resize, so a `rect` can lag one until the next window event.
- `cx.sway().windows()` gives `Vec<SwayWindow>` from Sway's tree, with Sway's `id`, `app_id` (an X11 window's class), `title`, `workspace` and `rect`, asked on first use. The prelude adds `SwayWindow`.
- `PopupWindow::anchor(rect)` sets the rectangle a popup hangs from, in the opening window's logical pixels as `geometry` gives them, in place of its widget's; a value or a closure, read when it opens, as `edges` is. The popup still belongs to the widget and closes when it goes. A panic in the closure is logged as `<path>/PopupWindow.anchor` and the widget's rectangle is used.
- `PopupWindow::on_close(handler)` runs `handler`, an `FnOnce()`, once when the popup's window goes, whatever closed it: `cx.close_popup()`, a click outside, the compositor, or its widget or output going. It runs before the popup's owner is disposed, so what `build` made is still there, but it gets no context, since the widget's owner may already be gone. A panic in it is logged as `<path>/PopupWindow.on_close panicked` and the shell runs on.
- `Reveal` is a `Copy` struct made with `Reveal::slide(edge)` or `Reveal::pop()`, with public `enter` and `exit` transitions, `Reveal::TRANSITION` (200 ms easing out) unless `const fn enter`, `exit` or `transition` (both) set another; `Transition::new(0)` shows or hides a popover at once. A panel animates in over `enter` and out over `exit`, read as each move starts, and a panic in a `reveal` closure is logged as `PanelWindow[<output>].reveal` and the panel pops.
- `cx.popover(open, reveal, build)` gives a `Popover`, a `Copy` handle. `shown()` is a `Memo<bool>`, `true` while `open` is or the panels still move out, and `false` once they are freed: after the exit transition's `ms` plus `delay`, or in the same flush for an exit of 0. `on_close(handler)` takes an `Fn(&Cx)` that runs with `cx.popover`'s context each time the panels are freed after a close, whatever closed it; a popover opened again while moving out never closed. A panic in it is logged as `cx.popover at <call site>: on_close panicked and is disabled` and the popover runs on. A panic in a `reveal` closure is logged as `memo cx.popover at <call site>: reveal panicked`, and the popover pops over `Reveal::TRANSITION`. Closing lets go of the keyboard, the focus grab and every click by itself, as before.
- `cx.popover_group(names)` takes an array of names and gives `[Signal<bool>; N]`, one `open` signal per name, each registered as `cx.ipc_toggle(name, open)` does. Setting a member `true` sets every other member `false`, in the same flush, so it closes as it would on Escape; two opened in one turn leave one open. Members stay separate popovers with their own layer surfaces rather than one full-screen overlay: the input region is then each open panel's own, the closed ones' windows are gone or take no clicks while moving out, focus and `hyprland-focus-grab-v1` work per window as for any popover on Sway and Hyprland, and no full-screen buffer is kept. While one member moves out and the next moves in, both show.
- An animation on a `Transition` sleeps off the clock until it next changes what it shows: through its delay, between the jumps of `Easing::Steps`, and between the frames `Transition::max_fps` allows. That covers `cx.animate`, `cx.animation`, `cx.cycle`, sequences, `AnimationController`, style fades, `.displaced` slides and image transitions. A sleeper wakes on the timer queue, a hundred-thousandth of the transition's time past a step so f32 rounding can't land it short. An `AnimationController`'s `progress()` updates only at those ticks.
- The animation clock runs at `cx.set_animation_speed`'s pace: `advance_animations` and the sleepers' wakeups map real time onto it from the real and clock times of the last speed change, so a value already moving goes on from where it is. Every animation counts on that clock and nothing else does. A speed that isn't finite and above 0 is logged and ignored.
- A jump is a counter signal on the `Animation` that its effect reads, so it takes effect in the next flush whichever side of the target change it was called on, and a jump with no change lands the move under way. A target whose new value equals where the value already is starts nothing on the clock.
- A style fade runs each `Property` group on its own clock. A change restarts only the groups whose target changed, from what showed, over that group's transition: its `transition_for`, else `transition_out` on the way back to a button's own style, else `transition`. The other groups keep their fades unless the new style gives them no fade, which lands them; a group at rest shows its style exactly, and a fade whose groups all rest ends. The clock step sleeps until the soonest group next needs a tick. `merge` keeps each group's transition from the top style that sets one.
- A second `.style()` call on a widget lays its fields over the earlier calls', as `merge` does, except that its `transition_out` wins too. Each call keeps its value or closure, so a constant base and a closure for the field that changes can sit side by side. The calls run as one binding, so a panic in any of them is logged at the widget's `.style` path and the style stays as it was. `Video` merges its calls too.
- `cx.logind().terminate_session()` ends the shell's own session, as `loginctl terminate-session` does, through logind's `Terminate` on `session/auto`.
- `Units::MetricMs` gives °C and wind in m/s; `Metric` keeps km/h.
- `HyprlandWorkspace::number()` gives a workspace's number, its id while above zero, and `None` for named and special ones; `is_special()` says whether its name starts with `special:`. `cx.hyprland().workspaces_on(monitor)` gives a `Memo` of one monitor's workspaces, special ones included, living with the asking context. `focus_relative_workspace(delta)` steps through the open workspaces as Hyprland's `e+1` and `e-1` do, in the syntax Hyprland reads; 0 does nothing.
- `cx.hyprland().keyboard_layouts()` gives `Option<HyprlandKeyboardLayouts>` for the main keyboard: `keyboard`, `layouts` (XKB codes such as `us`), `current_idx`, `None` on a Hyprland that doesn't report it (before about 0.51), and `current_name` such as `English (US)`. `next_keyboard_layout()` and `set_keyboard_layout(index)` switch it, as `hyprctl switchxkblayout current …` does.
- The prelude adds `HyprlandKeyboardLayouts`.
- `cx.gpu_stats(period)` gives a `ReadSignal<Vec<GpuStats>>`, sampled as `cx.system_stats` is while the asking context lives; `SystemStats` no longer has `gpus`. `GpuStats` adds `model` and `temperature` in °C to `card`, `load`, `vram_used` and `vram_total`. With NVIDIA's driver, load, VRAM and temperature come from one `nvidia-smi` the shell runs while any `cx.gpu_stats` lives, which can keep the card awake.
- `SystemStats::cpu_temp` gives the CPU package's temperature from the sensor its driver reports it on, and `SystemStats::sampled` is `false` only before the first sample arrives.
- `cx.network()` adds `active_connections()`, a `ReadSignal<Vec<ActiveConnection>>` of NetworkManager's `ActiveConnections` in its order, at most 64, without loopback's, each with `id`, `uuid`, `kind`, `state` as a `NetworkState`, and `vpn`, true for a VPN plugin's connection or WireGuard; `vpn_active()`, whether one with `vpn` is `Connected`; and `primary_interface()`, the `Interface` of the first device of `PrimaryConnection`, `None` for `/`. `set_radios_enabled(bool)` sets `WirelessEnabled` and `WwanEnabled`, as `nmcli radio all` does. `SavedConnection::ssid` is the `802-11-wireless` group's `ssid`, cut to 32 bytes and shown as `WifiNetwork::ssid` is, read before the settings' 1 MiB cap so it is there when `settings` is `null`.
- The prelude adds `ActiveConnection`.
- `Image::wash(color)` takes a value or a closure of `Option<Color>` and lays the color over the picture at the color's alpha, only where the picture is (source-atop on premultiplied pixels), keeping each pixel's alpha. It runs after the tint and the color filters and before the blur and the stylizing filters, so a dithered picture is dithered in the washed colors. `None`, the default, is off. `ImageFilters::wash` carries it to the renderer.
- `Wallpaper` takes the filters `Image` does, each a value or a closure: `wash`, `brightness`, `contrast`, `saturation`, `blur`, `pixelate`, `halftone` and `dither`. `tint`, which paints the whole picture one color, isn't one.
- A filtered picture of an image file, at least 256 by 256 pixels, is kept on disk in `$XDG_CACHE_HOME/crabshell/images` (`$HOME/.cache` when unset or relative) after it is first made, and read back exactly at the next start instead of decoding and filtering the file. Its key is the file's path, modification time and length, the picture's size, fit, filters and scale, and the Crabshell version. The kept pictures take at most 256 MiB; past that the ones used longest ago go. Bytes built into the config and pictures with no filter but `decode_size` or `thumbnail` aren't kept. `crabshell::run` turns it on; `Shell::new` and tests keep nothing on disk.
- `Image::thumbnail(size)` takes a value or a closure of `Option<(u32, u32)>` and reads a PNG, JPEG or WebP file's picture from its freedesktop thumbnail, as the Thumbnail Managing Standard lays them out in `$XDG_CACHE_HOME/thumbnails`, for a box of `size` logical pixels. The thumbnail is the smallest of `normal` (128), `large` (256), `x-large` (512) and `xx-large` (1024) that holds the longer side times the scale; the picture then fits the box and runs the filters as the file's would. A thumbnail whose `Thumb::URI`, `Thumb::MTime` or `Thumb::Size` doesn't match the file, that is broken or that is larger than its size is made from the file and kept, so file managers share it. A side past 1024 pixels at the scale, a GIF, an SVG, bytes and pixels read the file. `crabshell::run` turns it on with the disk cache; `Shell::new` and tests read the file. `None`, the default, reads the file. `ImageFilters::thumbnail` carries it to the renderer.
- `Image::preload(on)` takes a value or a closure of `bool`. On, the image takes no room (it measures 0 by 0 unless its style sets a size, and a row's or column's stretch still applies across), paints nothing and repaints nothing, and its picture is loaded at its `width` and `height` at the window's scale, with its fit and filters, in the loop turn that sets its source, size or `preload`, as a waiting `status` image's is, and tells its `status`. The renderer keeps that picture cached while the image preloads, so another image of the same source, size, fit and filters draws it at once. `image_preloads(id)` says which images preload, and `ImageView::preload` marks them in `WindowView::loading_images`. False, the default, draws the image.
- `FloatingWindow::focused(signal)` writes `true` when the compositor gives the window the keyboard and `false` when it goes elsewhere, the window hides or the window is dropped, only on a change, so a taskbar tells which of the shell's dialogs is active without tracking clicks. It follows `wl_keyboard` enter and leave, not `xdg_toplevel`'s `activated` state, so a shell popover that takes the keyboard takes it from the dialog too. The compositor tells no leave for a surface the shell destroyed, so `Window::unmapped` lets go of the keyboard itself.
- `cx.window_switcher()` gives a `WindowSwitcher`, a `Copy` handle shared by every caller and kept under the root owner, so a config draws only the tiles. `open()` is a `Signal<bool>` to pass to `cx.popover`; `windows()` a `Memo<Vec<Toplevel>>` of the ids `cx.toplevels().recent()` gave as it opened, in that order, with each window's current fields, so a new title shows and a closed window leaves, but the order holds while it is open and the last windows stay after a close for a popover moving out; `picked()` a `Signal<Option<u64>>` of the picked id, which a tile may write on hover or click. `step(by)` opens it picking the window `by` places along the focus order, 1 the one focused before and -1 the oldest, or moves the pick around the ends while open; with no window it stays closed. Setting `open` `true` from outside opens it as `step(1)` does. `accept()` closes it and calls `cx.toplevels().activate` on the pick, giving the id, and does nothing while closed; `cancel()` closes it. A picked window that closes passes the pick to the next one in the order, else the last, and the last window closing closes it. The first call registers `crabshell ipc switcher next`, `prev`, `toggle` (closes an open one, else `next`), `accept` and `close`, and has the platform tell it every key let go in any of the shell's windows through `Platform::watch_key_releases`, after the window's own `on_key_release`, so Alt's release accepts wherever its window is. That window must hold the keyboard before Alt comes up, as a popover's does; after a quick Alt+Tab let go before then, it stays open until Alt is pressed and let go again or Escape closes it.
- On niri, `cx.toplevels()` pairs each toplevel with `cx.niri().windows()` by app id and title, as on Sway, a missing app id or title counting as empty, and its `workspace` is the paired window's `workspace_id` as text, so it matches `NiriWorkspace::id`. A window with no match keeps the workspace it last had; `rect` stays `None` and `hidden` `false`. The first `cx.toplevels()` under niri starts `cx.niri()`.
- `crabshell init`'s `sway`, `hyprland` and `niri` templates hold an Alt+Tab switcher drawn from `cx.window_switcher()` in a popover, with the compositor binds it needs in a comment, and `init` prints those binds after it writes the config; `minimal` prints none. niri's binds go in the top-level `binds {}`, whose binds win over those of the `recent-windows` switcher niri has had since 25.11, so its own Alt+Tab steps aside without being turned off. The `sway` template is still this section's config word for word.
- `HotEdge::close_delay(delay)` waits that long after the pointer leaves the edge's window before `on_leave` runs, in a timer of its own made for that leave, freed when it runs or the pointer comes back; back sooner, the touch goes on and neither handler runs again. `HotEdge::enabled(on)` makes the window's mask empty while `false`, and the effect behind the handlers reads it with the pointer, so turning it off stops a dwell and ends an entered touch as a leave, after the close delay. Both take a value or a closure, read in memos named `PanelWindow[<output>].close_delay` and `.enabled`; a panic is logged there, leaving no delay and the edge on. A `.mask` set on the window later replaces the one `enabled` sets.
- `PanelWindow::reserve_edge(output, edge, px)` gives a panel anchored to `edge` and both its ends, one logical pixel thick, with an exclusive zone of `px` (a value or a closure), in the bottom layer, with an empty mask, no keyboard and the namespace `crabshell-reserve`, so a config holds space along an edge without an empty window of that size. Layer-shell keeps the zone apart from the surface's size. A panic in `px` is logged as `PanelWindow[<output>].exclusive_zone`, and the strip then reserves its own pixel.
- `PanelWindow::mask_content(on)`, a value or a closure, makes a `mask` of `None` the union of what the shown widgets draw themselves: each box with a background, gradient or border, and each text, icon, image, canvas, shader, screencopy view or field, at its painted rectangle in window coordinates (through transforms, as a bounding box), cut to every clipping widget and scroll view around it, rounded by its style's radii and widened to whole pixels. A widget whose style has opacity 0 takes nothing, with everything in it; a shadow takes nothing. A `mask` that gives a region wins, so a closed popover still lets every click through. The region is worked out when the platform reads the window's settings, and the platform sends it before each frame that has damage, so it rides that frame's commit and an idle window sends nothing. A panic in `on` is logged as `PanelWindow[<output>].mask_content` and leaves the whole window taking clicks.
- A panel whose content grows and shrinks, such as a morphing island, keeps a fixed `width` and `height` and a child that takes its own size with `align_self` and `justify_self`, with `mask_content(true)`: no configure round trip, no resize animation from the compositor, and clicks beside the content pass. That is the reserved surface size the 0.16 fix list asked for, so there is no `reserve` of its own.
- `PanelWindow::visible(on)` and `PanelWindow::exit(duration)` take a value or a closure, read in memos named `PanelWindow[<output>].visible` and `.exit`; a panic shows the window, and an exit that can't say is 0. The panel has a layer surface while `visible` is true and for `exit` after it turns false, read as it does; meanwhile it takes no keys and an empty mask, and turning true again keeps the surface. Hidden, the platform drops the surface and its popups and keeps the `Window`, with its bindings and state, and makes a new surface when it wants one again. `Window::wants_surface` says which. The wait is `crabshell_ui::linger`, a hidden helper `cx.popover` uses too: a child context whose one-shot timer frees itself once it ran, so neither leaves anything to wake.
- `PanelWindow::shown(signal)` is written `true` at the frame callback of the first frame the window's current surface showed, and `false` once that surface is gone, whether hidden, dropped with its owner or output, or closed by the compositor, at the answer of a `wl_display.sync` sent after the destroy in the same iteration. A new surface's frames come after that answer, so a quick hide and show writes `false` then `true`. Only a change is written. A hidden panel isn't waited for before `ready`. Animations have `Animation::running()` for when they settle and screencopy views `shown(signal)` for when their picture is on screen, so the fix list's `on_settled` and `on_presented` are those; `shown` is its `on_hidden`.
- Disposing an owner takes everything under it out of use at once: it counts as disposed, nothing new can be created under it, and its effects don't run, even in a flush a `Drop` starts. Then it frees one node at a time with no borrow held, children before their owner and siblings newest first, as Rust drops a scope's locals, so a `Drop` still reads the signals made before it in its owner and above it.
- In a `TextInput` or `TextArea`, Delete with nothing selected and the caret at the end of the text deletes nothing, so it goes on to the window's `on_key` as an unused key does.
- `Button::on_hover(handler)` runs, outermost first, for each button on the path to the hovered one that the pointer wasn't over at its last motion, when a `wl_pointer` motion moves it to a new place. Entering the window, a motion to the same place, a layout, a scroll or a change of `visible` moves the hover and `hovered` but runs nothing, and leaving the window forgets the path. A panic in it is logged as `<path>.on_hover`, the button's path, and disables the handler.
- `cx.on_change(value, handler)` is an effect, named with the context's path and `.on_change`, that runs `handler` untracked with each `Some` that `value` gives unlike the last `Some` it gave. The first `Some` is the value at startup and runs nothing, and `None` runs nothing and is passed over, so a value that goes and comes back unchanged runs nothing either.
- `Slider::track`, `fill` and `handle` take a closure that builds a widget with the slider's context. It is laid over that part's box out of the flow, stretched to it, so it never changes the slider's size; the track's goes before the fill among the track's children, so it draws under it. Only the body for the orientation shown builds its parts, again each time `vertical` turns. A panic in one is logged as a list item's build at its layer's path, under `<path>/Slider[n]/`, and that part shows nothing.
- A volume or mute set through `cx.audio()` shows at once in `default_sink`, `sinks`, `sources`, `default_source` and `streams`. Until a read of that node's list echoes the last set, the node goes, or 250 ms (`SETTLE`) have passed since it, reads that disagree show the set instead; a read of another list leaves it standing. Every set is still sent: libpulse commands are local and cheap.
- `Brightness::set` shows the value in `devices` at once, and a read that disagrees shows it instead until one echoes it or 250 ms have passed. One `SetBrightness` call per backlight is unanswered at a time; the latest value set meanwhile waits and goes when it is answered, refused or timed out, so throttling needs no timer.
- `ScrollView::ensure_visible(rect)` takes an `Option<Rect>` in the child's own coordinates before scrolling. Each time it changes to `Some`, the next placing scrolls each axis the view scrolls along the least that shows the rect, measured from where a running glide goes or else from the offset shown; a rect longer than the box shows its start, and one past an end shows that end. `ScrollView::scroll_transition(t)`, instant by default, makes those moves and each wheel notch glide on the animation clock, and a notch during a glide adds to where it goes. A view not drawn when the rect changed, not yet shown or hidden, jumps instead, in the same layout, so no frame shows it elsewhere. A press, a touchpad, a drag or a write to the offset stops a glide where it is, and a `max_fps` or `Steps` transition sleeps between its frames as any animation does.
- `cx.pipewire().sources_in_use()` gives the `Audio/Source` nodes linked to a program's stream, paused or flowing, for a microphone-in-use sign. It lives in `cx.pipewire()` beside `screencasts()`, not in `cx.audio()`, since libpulse doesn't show the graph.
- `cx.mpris().position(id)` takes a player's id, as a value or a closure, and gives a `ReadSignal<Duration>` that moves on at each whole second of playback while that player plays, from a timer on the loop that runs only then, and jumps at once when the player seeks, pauses or changes track. Its signal and timer go with the context `cx.mpris()` was called on, so a view asks for it inside the window that shows it. A panic in the closure is logged as `effect cx.mpris().position (called at <file:line>)`.
- `cx.output_info(name)` takes an output's name as a value or a closure and gives a `Memo<Option<OutputInfo>>` of that entry of `cx.outputs()`, `None` while there is none; a panic in the closure is logged as `memo cx.output_info (called at <file:line>)`. `cx.focused_output()` gives a `Memo<Option<String>>`, the output with the keyboard focus: Hyprland's focused monitor, niri's focused workspace's output or Sway's focused output, picked by `HYPRLAND_INSTANCE_SIGNATURE`, `NIRI_SOCKET` and `SWAYSOCK` in that order, as `cx.desktop_visible` picks; elsewhere the first output of the window wlr-foreign-toplevel-management says is activated, `None` while none is. Neither has a work area: no protocol tells a client what other programs' exclusive zones leave.
- `SystemInfo::face` is the user's picture, the first file of `~/.face`, `~/.face.icon` and `/var/lib/AccountsService/icons/<user>`, with a relative `HOME` and a user name holding `/` skipped; `SystemInfo::desktop` is `XDG_CURRENT_DESKTOP`, else `XDG_SESSION_DESKTOP`, whole and cut to 256 bytes. The user's name was already `SystemInfo::user`, and `cx.cover_art` already took `file://` URLs, so neither got a new API.
- `cx.night_light(kelvin)` takes an `Option<u32>` as a value or a closure, read as a binding, and tints every output toward that temperature while it is `Some`, clamped to 1000 to 10000 K, where 6500 shows colors as they are. `None` or its context going gives the outputs their own ramps back. The last value set wins, so a shell has one night light.
- `cx.desktop_entries().loaded()` gives a `ReadSignal<bool>`, `false` until the first read of the list is done, a moment after the first frame, and `true` from then on, so a launcher tells "no apps" from "not read yet". The list stays off the first frame: a read took 2 ms warm and 54 ms with a cold cache for 107 entries on 2026-12-05, half the first frame's budget.
- `DesktopEntries::search(query)` gives the apps a launcher shows for `query`, best first, leaving out `no_display`. Each character of the trimmed query must appear in order, ignoring case; a match scores 10 a character, 8 more right after the one before, 16 more at the text's start, 12 at a word's start and 10 at a lowercase-to-uppercase hump, less one a character skipped between two matches and half one a character before the first, up to 6, and less 0.05 a character the text is longer than the query. The name counts whole, the generic name at 0.7, each keyword and the file name of `command`'s program at 0.55, and the best counts. Each launch through `launch` or `launch_action` of an app that starts adds 0.4, up to 20 launches. An empty query gives every app, most launched first, then by name. It reads the list and the counts as a binding does. The counts are `cx.saved_state("crabshell::launches", BTreeMap<String, u32>)`, so they survive restarts, are written only after a launch, and a config asking for that key with another type is refused; under `Shell::new` without services they live as long as the shell.
- `cx.pam(service)` logs once per service when neither `/etc/pam.d` nor `/usr/lib/pam.d` holds its file, since libpam then uses `other`, which usually refuses every password. `crabshell` is the exception: while its file is missing and `login`'s is there, each attempt runs through `login` instead, chosen at each `start` so the setup command takes effect without a restart, and the line names `sudo crabshell setup lock` and says that `login`'s `pam_faillock` counts each failure toward a lockout. The lock example and the docs use `crabshell`. A greeter authenticates through greetd's own PAM service, not `cx.pam`.
- `DesktopEntries::matched(query, text)` gives `Option<Vec<usize>>`, the byte offset in `text` of each character `query` matched, in order, placed as `search` scores them, so a launcher can highlight those characters of a name; `None` when it doesn't match, and no offsets for an empty query. Each offset starts a character of `text`.
- `sudo crabshell setup lock` prints the rules and their target, refuses without root naming the sudo command, refuses when there is no `login` service to include in `/etc/pam.d` or `/usr/lib/pam.d`, and writes `/etc/pam.d/crabshell`, mode 644, owned by root, through a partial file renamed into place: `auth include login` and `account include login`. `login` is in every distribution's `pam.d`, with Arch's `system-local-login` and Debian's `common-auth` behind it, as swaylock and hyprlock use it, and `include` takes only its auth and account lines, `pam_faillock` and Debian's 3 s `pam_faildelay` included. A file with the same rules is left as it is; one with other rules is kept and refused, so the user can't edit the lock screen's rules from the config folder and an admin's edit isn't lost.
- `sudo crabshell setup greeter [--group NAME]` needs `SUDO_USER`, not `root`, prints what it makes, refuses without root, and makes `/var/cache/crabshell-greeter` owned by that user and the group (`greeter`, greetd's, unless `--group` names another), mode 2750, so the group reads it and the files the shell copies there take its group. A folder already there gets its owner and mode set again; anything else at that path is refused.
- `cx.share_wallpaper(path)` takes a value or a closure and copies the picture into that folder as `wallpaper.<extension>`, mode 640, with its modification time, through a partial file renamed into place, then points the link `wallpaper` at it and removes older pictures. It runs as an effect named `cx.share_wallpaper (called at <file:line>)`: a change of path copies on a thread of its own, one at a time and only the newest, and the start copies only when the folder doesn't hold that picture by name, size and modification time; nothing runs in between. A link without an extension names its target's. A file that isn't regular, past 32 MiB or not a PNG, JPEG, WebP, GIF or SVG by its extension is logged and skipped, an empty path does nothing, and a missing folder is logged once with `sudo crabshell setup greeter`. A folder made while the shell runs is used from the next change or start.
- `cx.shared_wallpaper()` gives the picture `wallpaper` names, as a path in the folder, for a greeter: `None` with a line naming `sudo crabshell setup greeter` when the folder is missing, with an info line when nothing was shared yet, and with a warning when it leads out of the folder or isn't a file of up to 32 MiB. The greeter example shows it under a translucent screen, and its plain background without it.
- Hyprland 0.57.2 implements `ext-background-effect-v1`, so `blur` on a window needs no layer rule there. Hyprland still animates every layer window opening and closing over the shell's own animations, and no protocol turns that off, so `crabshell init --template hyprland` writes `hl.layer_rule({ name = "crabshell", match = { namespace = "^crabshell" }, no_anim = true })` in a comment and prints it with the binds.
- `WindowSwitcher::key(event)` handles a key pressed in the switcher's window, for its `on_key`, while the switcher is open: Enter accepts, Escape cancels, Tab, Right and Down `step(1)`, and Shift+Tab, Left and Up `step(-1)`, whatever other modifiers are held. It gives whether it used the key; closed, it uses none and opens nothing, and it runs no user code.
- `PanelWindow::focused(signal)` is `FloatingWindow::focused` for a panel, Qt Quick's attached `Window.active`: `true` when the compositor gives its layer surface the keyboard (`wl_keyboard` enter) and `false` at the leave, which comes once `keyboard_focus` turns `None`, as it does while a popover moves out, when `visible` drops the surface, or when the window is dropped, only on a change. It writes a signal and runs no user code.
- `ScrollView::wheel_step(px)` takes a value or a closure, read in a binding named `<path>.wheel_step`, and sets the logical pixels one wheel notch scrolls, in place of the fixed 48, along the main axis and, in a horizontal view, sideways for an upright wheel. A notch's fraction scrolls that fraction of it, a `scroll_transition` glides each notch that far and notches during a glide add up, and a touchpad's pixels aren't scaled. A step that isn't a positive finite number scrolls 48; a closure that panics is logged at its path and leaves the step it had, 48 at first.
- Every widget's `measured(signal)` writes its natural size, a `Signal<Size>`: its border box laid out alone at max-content on both axes, with its own style's sizes, minimums and maximums, as if it were shown even while hidden, whatever its parent's stretch, shrink or clip. Hidden widgets inside it take no room. Each measured widget keeps a taffy tree of its own with a copy of its subtree's taffy styles, synced in each layout after the first pass and before taffy's, and marked dirty where a node's `revision` moved, so an unchanged subtree costs a walk and a cache hit and the window's tree and caches are never touched. Measuring a text lays its buffer out; placing lays each shown one out again in its box. The size, rounded as `geometry`'s, is written with the tree released, only when it changes; a widget that goes is forgotten at the next layout. It runs no user code.
- `cx.icon_path(name, size)` takes an absolute path or a local `file://` URI too, and gives that file only if it is one an `Icon` draws, checked as a theme's file is: decoded once, its verdict kept for the path and a refusal logged once. A missing file gives `None` without a log. `IconLookup::file(path)` is the same check for a path.
- `Shadow::follow_content()` with a blur of 0 is a hard copy of what the widget draws, moved by whole buffer pixels, so it gives embossed text (a light copy a pixel down and right, as Windows 95 grays a label out) and hard drop shadows without a second `Text`. The text takes no background of its own, or its box casts the shadow. That is the fix list's `text_shadow`, so there is no style field for it.
- `Image::min_dot(diameter)` and `Wallpaper::min_dot` take a value or a closure, in logical pixels, and give every halftone dot whose cell isn't wholly clear at least that diameter, so dark parts and thin strokes keep a dot; the dot is still cut to its cell. A number that isn't finite or is at most 0 is none, the default. `ImageFilters::min_dot` carries it to the renderer, and a panic in the closure is logged as `<path>.min_dot`.
- `Region::opacity(a)` shows a region, with what is joined to it so far, `a` as much, clamped to 0 to 1, a number that isn't finite counting as 1, and multiplies an earlier one; `Region::alpha()` reads it. Where `mask_region` draws, a joined region counts that much in its join, so `wall.subtract(hole.opacity(0.4))` leaves 60% of the wall in the hole and a window's hole fades without a second copy of the wallpaper. Both renderers multiply each region's coverage by it before the join. Pointer input is all or nothing, so `rects` and a window's `mask` count the region whole. `Style::mask` already takes a gradient's alpha (`Mask::gradient`), and an image mask's opacity would be the style's `opacity`, so the fix list's `Mask::image(..).opacity(a)` is this.
- `Path::rounded_polygon(points, radius)` and `Path::rounded_polygon_corners(corners)`, a radius each, build the closed polygon with every corner rounded by a circular arc touching both its edges, as a design tool's corner radius does: one `arc` per corner, joined by the edges' straight lines. An arc takes at most half of each edge beside it, so a radius too large shrinks to fit. A corner where the edges run straight on or straight back, a point repeating the one before, and a radius not above 0 stay sharp; fewer than three points, or a number that isn't finite, give an empty path.

### Keybinds

A shell window gets keys only while it has the keyboard, so a key that works anywhere is bound in the compositor's config, which tells the shell one of two ways. On any compositor the binding runs `crabshell ipc <target> <function>`, which calls the handler a config registered with `cx.ipc`:

```rust
let open = cx.signal(false);
cx.ipc("launcher", "toggle", move |_| {
    open.update(|open| *open = !*open);
    Ok(String::new())
});
```

```text
# Sway: ~/.config/sway/config
bindsym $mod+d exec crabshell ipc launcher toggle

# Hyprland before 0.57: ~/.config/hypr/hyprland.conf
bind = SUPER, D, exec, crabshell ipc launcher toggle

-- Hyprland's Lua config, the only one from 0.57: ~/.config/hypr/hyprland.lua
hl.bind("SUPER + D", hl.dsp.exec_cmd("crabshell ipc launcher toggle"))

// niri: ~/.config/niri/config.kdl
binds {
    Mod+D { spawn "crabshell" "ipc" "launcher" "toggle"; }
}
```

For a signal that opens something, `cx.ipc_toggle("launcher", open)` registers `toggle`, `open` and `close` in one call.

A window switcher binds Alt+Tab and Alt+Shift+Tab to the functions `cx.window_switcher()` registers, and the shell accepts when Alt comes up:

```text
# Sway: ~/.config/sway/config
bindsym Mod1+Tab exec crabshell ipc switcher next
bindsym Mod1+Shift+Tab exec crabshell ipc switcher prev

# Hyprland before 0.57: ~/.config/hypr/hyprland.conf
bind = ALT, Tab, exec, crabshell ipc switcher next
bind = ALT SHIFT, Tab, exec, crabshell ipc switcher prev

-- Hyprland's Lua config, the only one from 0.57: ~/.config/hypr/hyprland.lua
hl.bind("ALT + Tab", hl.dsp.exec_cmd("crabshell ipc switcher next"))
hl.bind("ALT + SHIFT + Tab", hl.dsp.exec_cmd("crabshell ipc switcher prev"))

// niri: ~/.config/niri/config.kdl, winning over niri's own Alt+Tab
binds {
    Alt+Tab { spawn "crabshell" "ipc" "switcher" "next"; }
    Alt+Shift+Tab { spawn "crabshell" "ipc" "switcher" "prev"; }
}
```

On Hyprland, `cx.global_shortcut(app_id, name, description)` registers a shortcut over `hyprland-global-shortcuts-v1` and gives a `ReadSignal<bool>`, true while the key is held. The `global` dispatcher binds it as `app_id:name`:

```rust
let held = cx.global_shortcut("crabshell", "launcher", "Show the launcher");
cx.effect(move || {
    if held.get() {
        open.update(|open| *open = !*open);
    }
});
```

```text
# Hyprland before 0.57: ~/.config/hypr/hyprland.conf
bind = SUPER, D, global, crabshell:launcher

-- Hyprland's Lua config, the only one from 0.57: ~/.config/hypr/hyprland.lua
hl.bind("SUPER + D", hl.dsp.global("crabshell:launcher"))
```

Sway and niri don't offer that protocol, so there the signal stays `false` and that is logged. Their default configs already bind `Mod+D` to an app launcher, so a config's keybind replaces that line or takes another key.

## Process model and reload

Two processes run. The `crabshell` CLI, installed once per machine, is the supervisor. The shell is the user's own compiled binary, which links the `crabshell` library.

Started without the supervisor on glibc, `crabshell::run` first starts the program again, with `GLIBC_TUNABLES` fixing malloc's `mmap` threshold at 131072 unless it sets one already, as the supervisor does; otherwise a freed wallpaper's memory stays in use. So code in `main` before `run` runs twice: keep `main` to the `run` call. In secure mode, as a setuid program, or when it can't start again, it logs why and runs on as it is. The logged time to the first frame counts from the first start, about 3 ms more.

The CLI has seven commands; v0.1 had the first three:

- `crabshell init [--template NAME] [--path DIR]` copies a starter config into `~/.config/crabshell/` (`sway`, `hyprland`, `niri` or `minimal`; default `sway`). It refuses if the directory already exists.
- `crabshell run` builds the config, starts the shell, watches for edits and supervises.
- `crabshell check` runs `cargo check` and prints errors, for editors and scripts.
- `crabshell ipc [<target> <function> [args...]]` calls a running shell's `cx.ipc` handlers, or lists them (Phase 10).
- `crabshell use <dir>` backs up the config and puts the config crate at `<dir>` in its place, and the running `crabshell run` reloads it (0.14). `--restore` puts the newest backup back, and `--list` lists the backups.
- `crabshell preview [<dir>] [--output PATH] [--size WxH] [--scale S] [--ipc TARGET FUNCTION]...` builds a config, runs it in a private headless Sway and saves screenshots of it (0.14).
- `sudo crabshell setup lock` writes `/etc/pam.d/crabshell` for the lock screen's PAM, and `sudo crabshell setup greeter [--group NAME]` makes `/var/cache/crabshell-greeter` for the wallpaper the greeter shows (0.16).

What `crabshell run` does:

1. Sets `CARGO_TARGET_DIR=~/.cache/crabshell/target` and runs `cargo build` in the config directory.
2. Listens on a Unix socket in `$XDG_RUNTIME_DIR/crabshell/`, then starts the built binary with the socket's path in `CRABSHELL_CONTROL`. The shell connects and writes `ready` once every panel it shows has committed its first frame, or, with none shown, once its startup judgement passed. (A path rather than an inherited descriptor: adopting a raw descriptor number is `unsafe` in Rust, and the crates forbid `unsafe`.)
3. Watches `src/` and `Cargo.toml` with the `inotify` crate, debounced by 300 ms. (`notify` is CC0-1.0, which the license policy doesn't allow.)
4. On a change, runs `cargo build` again. If the build fails, the running shell stays up. The supervisor prints the full error and sends the first error line as a desktop notification over `org.freedesktop.Notifications`.
5. If the build succeeds, the supervisor writes `handoff` to the socket. The shell writes every `cx.session_state` value to `$XDG_RUNTIME_DIR/crabshell/state.json`, answers `saved` and keeps running. The supervisor starts the new binary beside it, which reads that file, and once the new shell says `ready` writes `exit` to the old one. The new shell gets 10 s to say `ready`; if it ends or misses that, the old one keeps running and the supervisor sends a notification, as for a failed build. Once the old shell has gone, the supervisor writes `alone` to the new one. If the shell holds a session lock, the swap waits until the session unlocks.
6. If the shell exits with any other code or dies from a signal, the supervisor restarts it after 1 s, doubling the wait each time up to 30 s. Three crashes within 60 s of a new build make it start `~/.cache/crabshell/last-good` instead and send a notification.
7. A binary that has run for 60 s after it said `ready` is copied to `last-good`. A lock-only config or a hidden launcher says `ready` once its startup judgement passes. A shell that never says it, such as one waiting for its first output, is never copied.

Rules settled while building `crabshell-cli` (Phase 5, step 2):

- The config lives in `$XDG_CONFIG_HOME/crabshell` and builds in `$XDG_CACHE_HOME/crabshell/target`, falling back to `~/.config` and `~/.cache`. A relative path in either variable is ignored, as the XDG spec says.
- `crabshell init` refuses if the directory exists at all, even empty, so it never overwrites a config. It creates the directory with a call that fails if it appeared meanwhile, and removes a half-written config if a write fails, so a retry isn't blocked. `--template NAME` picks `sway` (default), `hyprland`, `niri` or `minimal`, refusing unknown names with exit 2. Without `--path` the config depends on `crabshell` from crates.io. `crabshell init --path DIR` builds against the Crabshell checkout at `DIR` instead. A `DIR` without `crates/crabshell/Cargo.toml` is refused.
- The template in `crates/crabshell-cli/template/` is "Writing a config"'s two blocks word for word, and a test compares them, so the doc and the template can't drift apart.
- The template line `--path` replaces is built from the CLI's own major and minor version, which the library shares, so a release bump that misses the template fails a test.
- `crabshell check` runs `cargo check` on the config from the config's own directory, so another project's `.cargo/config.toml` or `rust-toolchain.toml` doesn't apply, with the cache's target directory. Its output passes straight through, and it exits with cargo's status. `CARGO`, when set, names the cargo to run.
- A bad command line, including an argument that isn't UTF-8, prints the usage and exits with 2. A command that fails explains why and exits with 1. A `--path` that isn't UTF-8 is refused, and control characters in it are escaped in the TOML.

Rules settled while building `crabshell run` (Phase 5, step 3):

- The supervisor runs on one thread, on a calloop loop like the shell's. It learns the shell exited from a pidfd (`rustix`'s `pidfd_open`, so Linux 5.3 or later), which sleeps until then instead of polling. A shell that is up and quiet wakes the supervisor once, 60 s after it says `ready`. The 60 s count from its first `ready` after each start, and a later `ready` changes nothing.
- The build's program is the one `executable` in cargo's `--message-format=json` output, so a config can name its package anything. A config that builds more than one program is refused.
- The control socket is `$XDG_RUNTIME_DIR/crabshell/control-<supervisor pid>.sock`, in a directory made private the way the shell's `state.json` directory is. It is removed when `run` ends. Without `XDG_RUNTIME_DIR`, `run` refuses to start. The supervisor logs `ready` with the milliseconds since the shell started, and doesn't wait for it.
- Exit status 0 or 2 stops `run` with 0, since 2 means the session is gone. Any other end restarts the shell. A program that can't be started counts as a crash.
- A crash counts toward the fallback only within 60 s of the newest build's first start. Starting `last-good` resets the wait to 1 s. `last-good` that keeps crashing restarts with the same growing wait. Only a build is ever copied to `last-good`, from the running shell's `/proc/<pid>/exe`, so it is the program that ran even if a newer build replaced the file. The copy goes through `last-good.partial` and a rename.
- If the first build fails, `run` starts `last-good` when there is one, and otherwise exits with 1.
- SIGINT and SIGTERM end the shell with SIGTERM, then `run` with 0. Waiting to restart, `run` ends at once. signalfd needs the two signals blocked, and a child inherits that mask, so they are unblocked while the shell spawns.
- Logs go to stderr with a `crabshell:` prefix. The shell's stdout and stderr pass straight through.

Rules settled while building the watcher and reload (Phase 5, step 4):

- The watcher starts before the first build, so an edit saved during it isn't lost. It sees `Cargo.toml` in the config directory and every file under `src/`, including directories made later and what a symlink there points at. A directory moved out of `src/` stops being watched, and a lost-events overflow rescans `src/`. Other files in the config directory, such as `Cargo.lock`, are ignored, and so are hidden files, `~` backups, Emacs's `#name#` auto-saves and Vim's `4913` probe. A build starts 300 ms after the last change.
- Cargo's progress goes to stderr as it builds. The compiler's warnings and errors print when it ends, and the notification's body is the first error's message, such as `this file contains an unclosed delimiter`. A build that fails before the compiler runs says `cargo failed; its message is above`.
- A build whose program cargo calls fresh, at the same path as the newest build, changes nothing, so the shell isn't reloaded. That holds while `last-good` runs too: the fresh build is the one that kept crashing.
- To reload, the supervisor writes `handoff`, and starts the newest build once the shell answers `saved`. A shell that never said `can-hand-off`, or never connected, gets SIGTERM without saving, and one that hasn't answered or ended 5 s after the ask, or exited 5 s after `exit`, gets SIGKILL.
- A new build starts over: no crashes counted, and it replaces `last-good` if that was running.
- Each notification opens its own session-bus connection, which closes after the call, so an idle supervisor stays asleep. A server gets 25 s to answer, timed by a loop timer. A failure, such as no notification server, is logged. The body escapes `&`, `<` and `>`, since servers read it as markup. The supervisor notifies when an edit doesn't build, when the first build fails and `last-good` starts, and when it falls back to `last-good`.
- The supervisor logs each build's duration, and the time from the old shell's `saved` to the new one's `ready`.
- A build blocks the loop. A signal that arrives meanwhile is handled when it ends.
- Every crate's tests run their buses on a private `dbus-daemon` whose config lists no service directories, since `--session` would start real services, such as the desktop's notification daemon. `crabshell-cli`'s other tests get a session bus address that leads nowhere, and none of its tests passes on the desktop's `DISPLAY`, `XAUTHORITY`, `WAYLAND_DISPLAY` or `SWAYSOCK`: libpulse alone reads X's root window, which would start the desktop's Xwayland.

Rules settled for IPC and the supervisor (Phase 10):

- The shell serves `cx.ipc` handlers at `$XDG_RUNTIME_DIR/crabshell/ipc-<display>.sock`, named for the last part of `WAYLAND_DISPLAY` (`wayland-0` without it), in the directory the shell makes private for `cx.session_state`'s file. It binds only at the first registration, replaces a file already there, and removes it at exit only if its device and inode are still its own, so an old shell never removes a newer one's. A newer registration under the same names replaces the older and outlives the older one's owner.
- One request per connection: a line of JSON, `{"target","function","args"}` or `{"list":true}`, answered with `{"ok"}` or `{"error"}`. Requests are capped at 64 KiB and replies at 1 MiB; at most 16 connections are open, each closed 5 s after it opened. Connections are edge-triggered, so one waiting for its request sleeps. An accept that fails while a connection waits, as with no file descriptors left, rests the listener for 1 s instead of spinning. A panicking handler, or the drop of one replaced, is logged with where it was registered; the handler is disabled and the client told.
- `crabshell ipc` finds the socket the same way, gives the exchange 5 s, reads the reply to its newline, and exits 0, 1 for an error or no shell, or 2 for bad arguments.
- The supervisor starts the shell with glibc's `mmap` threshold fixed at 128 KiB (`GLIBC_TUNABLES=glibc.malloc.mmap_threshold=131072`, added to the user's own unless that sets it). Without it, glibc raises the threshold to the size of each large block freed, so a second decoded wallpaper's buffers stay in the heap: 41 MiB for a 4K image, measured. The shell's own spawns take it back out, and the supervisor's socket variable too.
- Before it exits for a reload or a lost compositor, the shell stops every program `cx.process` started, since `exit` skips the drops that would. On SIGTERM or SIGINT, as from `crabshell run` on Ctrl-C or a session ending, it does the same and removes its IPC socket, then dies by that signal as before. The handlers come from `signal-hook` and only write to a pipe the loop reads: blocking the signals for a signalfd would block them in every program the shell starts too, which inherit the mask.
- `cx.exit(code)` does the same, then exits with `code`. glibc's `exit` drops the services as well, which stops the programs, but Rust doesn't promise that, so the stop stays explicit.

Rules settled for the reload handoff (Phase 19):

- An edit or `cx.reload()` while the new shell isn't ready ends it, asks the old shell to save again, and starts the newest build beside it once it has. A new shell that fails leaves the old one running, and the next crash starts the newest build afresh, counting toward `last-good`. The 10 s deadline holds only while the old shell runs.
- The supervisor learns which shell a control connection belongs to from `SO_PEERCRED`, and writes `alone` when the old shell's connection closes after `exit`, about 1 ms after it exits. A shell started beside an old one gets `CRABSHELL_BESIDE=1`, which `cx.process` programs don't inherit, and only such a shell waits for `alone`.
- The new shell says `ready` only once it has taken the notifications over, so none is lost or doubled. SIGTERM during a swap ends both shells, then `run`.
- Told to stop, the supervisor sends each shell SIGTERM and SIGKILL 5 s later. If the old shell exits while the new one is being replaced, the newest build starts at once rather than as a crash's restart.
- A program `cx.process` starts in the new shell waits for `alone` too, so the old shell's run is never doubled.
- A shell reports `locked` and `unlocked` on the control socket as a session lock begins (`State::Asked` / `State::Locked`) and once the compositor confirms its unlock (`wl_display.sync`). While locked, the shell refuses `handoff` and `exit` by answering `locked`, and the supervisor cancels any reload kill timer and defers the reload (or ends an unready new shell quietly without notifying, or holds `exit` if the new shell is already ready) until `unlocked`.

Rules settled for `crabshell use` (0.14):

- The supervisor watches one directory and can't be told to watch another, so `use` moves the new config's files into the config directory. It copies the new config into a hidden `.crabshell-use-new` there, parks each old entry it replaces or lacks in `.crabshell-use-old`, renames each new entry into place with `src` and `Cargo.toml` last, then removes both. The supervisor builds 300 ms after its last change, by when every file has arrived.
- `target/` and `.git/` at the top of either directory are never copied, backed up or replaced.
- From a config crate it copies only the top-level entries the build reads: `Cargo.toml`, `Cargo.lock`, `build.rs`, `src/` and `assets/`, and any other that a `path = "..."` or `build = "..."` in `Cargo.toml`, or a plain string literal in an `include_bytes!` or `include_str!` under `src/`, resolves into; a path outside the directory, or one built with `concat!`, adds nothing. It logs the names it left out. The old config's other entries are backed up and removed as before, and `--restore` puts a backup back whole.
- First it copies the config to `$XDG_STATE_HOME/crabshell/backups/<YYYYMMDD-HHMMSS>` in UTC (`~/.local/state` without the variable), in a directory only the user can read. It compares the copy with the config byte for byte and only then renames it from `.partial`; a copy that doesn't match switches nothing. Crabshell never removes a backup, since one may be the only copy of the user's config: `use --list` lists them, oldest first, and old ones go with `rm -r`.
- `--restore` puts the newest backup back the same way, backing up what it replaces first, so a second `--restore` goes back again.
- It refuses a directory without a `Cargo.toml` that depends on `crabshell` and a `src/main.rs`, the config directory or one inside or around it, and any switch while the supervisor's cargo runs. The files move, so a path dependency in the new `Cargo.toml` must be absolute or inside the new config.
- It finds the supervisor by its control socket's name and follows it through its children in `/proc`: cargo while it builds, then the new shell beside the old one. It exits 0 once the new shell has replaced every old one, and 1 when 7 s pass with neither, saying whether the build failed or the new shell didn't start. The supervisor is unchanged and the control socket gets no new message. With no supervisor running, `use` only switches the files.

Rules settled for `crabshell preview` (0.14):

- It runs the config in a private headless Sway, started from a copy of `sway` (SwayFX's `cap_sys_nice` would make the original realtime) in `/tmp/crabshell-preview-<pid>`, a directory only the user can read and short enough for socket paths. That directory is the shell's `XDG_RUNTIME_DIR`, so its IPC socket, `cx.session_state` file and Wayland display are private too. Hyprland can't run headless, so preview needs Sway whatever compositor the user runs.
- The shell's environment is cleared but for `PATH`, `HOME`, the locale, the XDG config, data and cache variables, `CRABSHELL_LOG`, `CRABSHELL_RENDERER` and `RUST_BACKTRACE`. It gets the private Sway's `WAYLAND_DISPLAY` and `SWAYSOCK`, a private `dbus-daemon` with no service directories as its session bus, and a system bus and PulseAudio server that don't exist, so nothing reaches the desktop, logind or the user's audio.
- It speaks the control socket as the supervisor does, waits up to 30 s for `ready`, then 500 ms more for the compositor to show the frame, and saves `grim -o HEADLESS-1` to `--output` (default `crabshell-preview.png`). Each `--ipc TARGET FUNCTION [ARGS...]` is called through the private IPC socket with the words after the function as its arguments, up to the next word that starts with `--`, its reply printed, and after another 500 ms the screen is saved as `<name>-1.png`, `-2.png` and so on. The toolkit's own screencopy serves a running shell's views and has no client API the CLI could call without linking the toolkit, so grim takes the shots.
- `--size` is the output's size in pixels (default 1920x1080) and `--scale` its scale (default 1), so a screenshot has the asked size at any scale.
- The user's own config builds in the cache's target directory. Any other builds in `$XDG_CACHE_HOME/crabshell/preview-target`, so its program never replaces the one `crabshell run` runs, which may have the same name; the first such preview builds the toolkit once more.
- It checks its arguments, then that the config directory holds a `Cargo.toml`, then for `sway`, `grim` and `dbus-daemon`, all before building, and names what is wrong or missing. SIGINT and SIGTERM are caught as the supervisor catches them and unblocked around each spawn. On either, on an error or at the end, it sends SIGTERM to the shell, Sway and the bus, in that order, SIGKILL to any still running 3 s later, and removes the directory. It exits 1 when stopped or failed.

Panic handling inside the shell:

- Builds use `panic = "unwind"`. The toolkit wraps every binding, effect, event handler and service callback in `catch_unwind`.
- A panicking binding is disabled and logged with its widget path, for example `PanelWindow[DP-1]/Row/Button[2]/Text.text`. The rest of the shell keeps running.
- The reactive core releases every `RefCell` borrow before it calls user code, so a caught panic never leaves the runtime borrowed. A reactive-core test checks this.
- A panic in the toolkit's own Wayland or rendering code is not caught. The process exits and the supervisor restarts it.

Logging goes through `tracing` to stderr. The supervisor passes the shell's stderr through to its own, so `journalctl` sees both when `crabshell run` runs as a systemd user service.

During a reload's overlap a new shell's panels reserve no space and it holds nothing only one process may hold, such as the polkit agent, the IPC socket, socket servers, global shortcuts, a session lock and `cx.process` programs, until `alone`. So windows stay still and nothing is refused, except for one arrangement as the old bar goes, since two programs can't hand a layer-shell zone over at once.

## Reactive core

The `crabshell-reactive` crate is a small single-threaded signal system of about 600 to 1,000 lines. Build it in-house, because frame scheduling and widget invalidation hook straight into it. If it stalls, Leptos's `reactive_graph` crate is the fallback.

| Type            | Created with                                   | What it is                                                               |
| --------------- | ---------------------------------------------- | ------------------------------------------------------------------------ |
| `Signal<T>`     | `cx.signal(value)`                             | A value you set                                                          |
| `ReadSignal<T>` | `signal.read_only()`, or returned by a service | A read-only view of a signal                                             |
| `Memo<T>`       | `cx.memo(\|\| ...)`, needs `T: PartialEq`      | A derived value, recomputed only when read while stale                   |
| `Effect`        | `cx.effect(\|\| ...)`                          | Code that reruns when what it read changes. Every widget binding is one. |

Semantics:

- Every handle is a `Copy` key into a thread-local `slotmap` arena, plus `PhantomData<fn(T) -> T>`. The runtime lives on the main thread, and handles are `!Send`.
- `get()` or `with()` inside a memo, effect or binding records a dependency. `get_untracked()` reads without recording one. Dependencies are recorded again on every run, so a branch that stops reading a signal stops depending on it.
- `set()` and `update()` store the value, mark direct dependents stale and queue effects. They never run effects on the spot. A signal notifies on every `set`, even when the value didn't change.
- A memo recomputes only when something reads it while it's stale. If the new value equals the old one, its dependents are not notified.
- `runtime.flush()` runs once per event-loop iteration, before layout and painting. It runs queued effects in creation order. Each effect runs at most once per flush, even with diamond-shaped dependencies.
- An effect that writes a signal it depends on is queued again. After 100 rounds in one flush, the runtime logs the cycle with the effect's widget path, disables that effect and finishes the flush.
- Every node belongs to an owner. Each widget opens one, and dropping the widget disposes its owner and everything created under it. `get()` on a disposed handle panics with a clear message, which the binding's `catch_unwind` turns into a log line. `try_get()` returns `None` instead.
- User closures run with no runtime borrow held. A panic in one disables that node and leaves the runtime usable.
- The core has no async. Services deliver updates on the main thread and call `set()` like any other code.

Required tests, all passing in `crates/crabshell-reactive/src/tests.rs`:

- [x] Diamond. Signal `a` feeds memos `b` and `c`, and one effect reads both. One `set` on `a` runs the effect exactly once.
- [x] A memo that recomputes to an equal value doesn't rerun its dependents.
- [x] After a branch switch, setting the signal the old branch read doesn't rerun the effect.
- [x] Disposing an owner frees every arena slot it created. Count slots before and after.
- [x] A self-feeding effect stops after 100 rounds, and the other effects in the same flush still run.
- [x] A panicking effect is disabled, the next `set` and `flush` work, and no `RefCell` is left borrowed.
- [x] `try_get()` on a disposed handle returns `None`.

Added after the Phase 1 review on 2026-11-10:

- The `fn(T) -> T` marker stops Rust from quietly converting a `Signal<A>` into a `Signal<B>`. Every handle implements `PartialEq`, `Eq`, `Hash` and `Debug` by key, with no bounds on `T`.
- `owner.effect_scoped(|scope| ...)` gives each run a fresh child owner. The runtime disposes it before the next run and when the effect is disposed, so children rebuilt on every run don't pile up. A plain `effect` frees nothing between runs.
- `untrack(|| ...)` runs code without recording dependencies, so a widget built inside a binding doesn't make that binding depend on what the widget reads.
- `try_set()` and `try_update()` return `false` and do nothing on a disposed handle, for callbacks that may outlive their window.
- A memo must not write signals. A write or a flush from inside a memo panics, and the memo is disabled and logged.
- A panic in the `Drop` of a user value or closure is caught and logged like any other panic in user code.
- `flush()` repeats rounds until nothing is queued. An effect created during a flush first runs later in that same flush; otherwise a new effect first runs at the next flush.
- At thread exit, once the runtime is torn down, every handle acts as disposed: `set()`, `update()` and `dispose()` do nothing, and `try_get()` returns `None`.
- `owner.is_disposed()` says whether an owner was disposed, itself or with its parent, so a handle can refuse quietly without making a node to find out (Phase 12).
- Capture frame signals opt in to notifying surviving readers on disposal. Those readers use `try_get()` so they clear the frame when its owner goes away.

More required tests:

- [x] An effect whose captured value panics when dropped is disabled, and later flushes still run every other effect.
- [x] Exiting with an owner still alive, by returning from `main` or calling `process::exit(0)`, gives exit status 0.
- [x] Rebuilding children 10 times with `effect_scoped` leaves the arena's slot count where it was after the first run.
- [x] Disposing 50 child owners that read one long-lived signal returns that signal's subscriber count to where it started.

## Widgets, layout and styles

v0.1 shipped ten widgets, Phase 7 added five, Phase 10 one, Phase 15 three, Phase 16 one, Phase 17 one, and the phases after it add the rest a full shell needs (see "Beyond v0.1"). All but one are in `crabshell-ui`. `Tray` is in `crabshell-services`, because it needs the tray service and `crabshell-ui` can't depend on services; the prelude re-exports it. Users build everything else by combining them.

| Widget           | What it does                                                                                                                                                                                                                   |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `PanelWindow`    | A layer-shell surface on one output with anchors, size, exclusive zone, layer, margins, keyboard focus and an input mask.                                                                                                      |
| `FloatingWindow` | An ordinary `xdg_toplevel` window with a title, app id, size limits or a size fitted to its content, maximized, fullscreen, `visible`, an input mask, key handlers and optionally its own title bar, shown with `cx.floating`. |
| `PopupWindow`    | An `xdg_popup` anchored to a widget's rectangle, with an input mask. Tray menus use it.                                                                                                                                        |
| `Row`, `Column`  | Flex layout with `gap`, `padding`, `align`, `justify`, `wrap` and `reverse`.                                                                                                                                                   |
| `Stack`          | Children drawn on top of each other in one cell, or placed absolutely by their style's insets.                                                                                                                                 |
| `Grid`           | Children row by row in equal columns, spanning cells by their style.                                                                                                                                                           |
| `Spacer`         | Takes the leftover space in a `Row` or `Column`.                                                                                                                                                                               |
| `Text`           | One line by default, with `elide` at the start, middle or end, `max_lines` and `selectable`, or styled spans with `rich` and links through `on_link`.                                                                          |
| `Icon`           | A freedesktop icon name, an SVG or PNG path, or raw ARGB pixels from a tray item, tinted or as it is.                                                                                                                          |
| `Button`         | A clickable box with hover, pressed and focus styles, a cursor and `enabled`, plus click, drag, long-press, wheel, key and drop handlers.                                                                                      |
| `Image`          | A PNG, JPEG, GIF, WebP or SVG file, or an `IconSource`, in its box, filled, contained or covered, with filters, `decode_size`, an animated GIF playing and transitions between sources.                                        |
| `Canvas`         | A box a paint closure draws paths, arcs, curves and dashed strokes in, cut to its corners.                                                                                                                                     |
| `ScrollView`     | Shows part of a taller or wider child, or both, cut to its box, scrolled by the wheel, the touchpad, a drag, its scroll bars or its offset signals, with flings and overshoot.                                                 |
| `ListView`       | A scrolling list, down or across, that builds only the rows in view, with rows of any height, a `current` row kept in view and a highlight.                                                                                    |
| `GridView`       | A scrolling grid of cells of one size, down or across, that builds only the rows in view, with a `current` cell and a highlight, for pickers.                                                                                  |
| `TextInput`      | A one-line text field with a caret, drag-select, placeholder, password dots, the clipboard and input methods.                                                                                                                  |
| `TextArea`       | A multi-line editor that wraps or runs sideways, with the field's caret, selection, keys, clipboard and input methods.                                                                                                         |
| `Slider`         | A handle on a track that writes back a value in a range, dragged, scrolled or moved by keys.                                                                                                                                   |
| `Menu`           | A vertical list of buttons built from a DBusMenu layout, with separators, checkmarks and submenus as nested popups.                                                                                                            |
| `Tray`           | One icon button per tray item, each opening its `Menu`. Built only from the widgets above.                                                                                                                                     |
| `ScreencopyView` | An output or a window, captured once or live, sized by its style.                                                                                                                                                              |
| `SessionLock`    | A lock screen with a surface on every output while `locked`, shown with `cx.session_lock`.                                                                                                                                     |
| `WallPicker`     | A full-output overlay of slanted picture cards for choosing a wallpaper, with keys, clicks and an open and close bloom.                                                                                                        |

### Layout

- `taffy` computes flexbox and grid layout. `Row` and `Column` map to a flex direction, `Stack` maps to a one-cell grid, and `Grid` to a grid of equal columns. A style's insets place a widget absolutely in its parent.
- `Text` and `Icon` report their size through taffy's measure function. Text measuring uses the same `cosmic-text` buffer the renderer draws from, so measured and drawn sizes can't disagree.
- Every unit is a logical pixel. The renderer multiplies by the output's scale.
- A `PanelWindow` anchored left and right gets its width from the compositor's `configure` event. Layout runs again after every configure.

### Invalidation

- Each property is either a layout property or a paint property. Text content, font, padding, gap, size and children are layout. Colors, background, gradient, border and its dash, opacity, radius and a mask are paint. A shadow reaches past its widget, so changing one lays the window out again to find the area it paints.
- A binding that changes a paint property marks only its own widget for repaint. A layout change marks the whole window for layout, then every widget whose rectangle moved is repainted at both its old and new position.
- When nothing is dirty there is no layout, no paint and no commit.
- Translate, scale, rotate and origin are paint properties that move the area painted. A change repaints the old area and places the window again without taffy, which repaints the new one.
- A scroll offset is a placement property: a change places the window again without taffy and finds the hovered button again, as a layout does. A list lays out only when the rows it builds change.

### Styles

- `Style` has `background`, `gradient`, `shadow` (outside the box, or inside it with `inset`), `color`, `font` (family, size, weight, italic, letter spacing and OpenType features), `text_align`, `line_height`, `underline`, `strikethrough`, `padding`, `radius` (each corner's, through `radii`), `border` (width, color), `border_dash`, `opacity`, `mask`, `clip`, `width`, `height`, `min_width`, `min_height`, `max_width`, `max_height`, `grow`, `shrink`, `basis`, `align_self`, `justify_self`, `left`, `top`, `right`, `bottom`, `span`, `z`, `translate`, `scale`, `rotate`, `origin`, `transition` and `transitions`, set by `transition_for`. Every field is optional, and an unset field falls back to the widget's default. `clip`, the sizes, the flex and grid fields, the insets, `text_align` and `line_height` are layout properties; `z`, `underline` and `strikethrough` are paint properties.
- `Text` inherits `color`, `font`, `text_align`, `line_height`, `underline` and `strikethrough` from the nearest ancestor that sets each. Nothing else inherits, and there are no selectors or classes.
- Colors are sRGB with alpha. `Color::rgb`, `Color::rgba` and `Color::hex` are all `const fn`.

### Input

- Pointer events come from `wl_pointer`, and a touchscreen's first finger from `wl_touch` as a left button. Hit testing walks the tree from the top, in z order, and picks the deepest enabled `Button` under the pointer.
- The cursor shape is set through `wp_cursor_shape_v1`: the button's `cursor`, the pointing hand by default, and an I-beam over text fields and selectable text.
- `on_scroll` receives whole steps. Mouse wheels use `axis_value120`. Touchpad scrolling is summed and becomes one step per 15 logical pixels. `on_wheel` receives every event on both axes, with its pixels, notches, source and the gesture's end.
- Keyboard input comes from `wl_keyboard`, with sctk reading the keymap through libxkbcommon. A window gets keys only with a keyboard focus other than `None`.

Rules settled while building `crabshell-ui` (Phase 2, step 1):

- `Color::hex` takes `"#rrggbb"` or `"#rrggbbaa"`. A bad string in a `const` is a compile error.
- Widget paths look like `PanelWindow[DP-1]/Row/Button[2]/Text.text`. Each container numbers its children in creation order, single and keyed alike, and never reuses a number.
- `Row` and `Column` default to align stretch and justify start. Text sits vertically centered in its box.
- Text defaults to black `sans-serif` at 13 px, with a line height of `round(1.2 × size)`. `max_lines` defaults to 1 with no ellipsis. More lines wrap at words, and a word too long for a line breaks.
- A row's or column's own `padding` wins over its style's padding.
- The hover style goes over the base style, and the pressed style over both. Pressed shows only while the button is held and the pointer is still over it.
- Scroll steps are positive for up and don't pass to ancestor buttons. A partial touchpad scroll resets when the hovered button changes or the gesture ends (`axis_stop`).
- Event handlers are `Fn`. A handler that panics is logged with its path and disabled, like a binding.
- The exclusive zone defaults to the height for a top or bottom bar, the width for a left or right one, and 0 otherwise. Width and height default to 0, which lets the compositor decide. `surface()` is valid only after the first flush.
- The window's child is exactly the window's size. Content that doesn't fit overflows and is not clipped, as in CSS, unless a style sets `clip` or the widget is a scroll view or text field. Damage covers everything a widget paints, including text lines taller than their box, so the renderer clips only where those say.
- `into_element` describes the whole subtree as plain data, untracked, before the window's tree is borrowed.
- Child contexts come from the parent `Cx` through `Cx::child`, so the services map reaches every widget. `cx.per_output` reaches the platform the same way.
- Font fallback asks fontconfig per character, family and weight. fontconfig's face index carries a variable font's named instance in its upper 16 bits, so mask it with `0xFFFF` before passing it to fontdb.
- `Icon::new` accepts a theme name as `&str` or `String`, a file path, or raw ARGB pixels. The default size is 16.
- Every crate may use `tracing` for logging.

Rules settled while building `crabshell-ui` (Phase 4, step 3):

- A widget opens a popup from its own context, such as a handler's, with `cx.open_popup(|cx| PopupWindow::new()...)`. The popup belongs to that widget and closes when the widget goes.
- A popup is the size of its content, in whole logical pixels and at least 1×1.
- `cx.close_popup()` closes the popup it is called in, every popup it opened, and every popup that opened it.
- The popup's builder runs untracked. A panic in it is logged with a path ending in `/PopupWindow`, and nothing opens.
- `Menu` keys its entries by `(id, separator)`. A separator is 2 px tall. Checkmarks and radio marks reserve the width of the widest mark, so labels line up.
- `MenuEntry` and `MenuToggle` live in `crabshell-ui`, and `crabshell-services` re-exports them.

Rules settled while building `crabshell-ui` (Phase 7):

- A `Region` joins rectangles, rounded rectangles, ellipses and quads with union, subtract, intersect and xor, in call order, and is cut into rectangles at each row's center for `wl_region`.
- The focus moves only by Tab, a click on a field, or a field's or, since Phase 15, a button's `focus` turning true; a click on a button doesn't take it. The focus shows only while the window has the keyboard. Removing the focused widget drops the focus.
- A focus style that moves buttons checks the hover again after the layout.
- A clip cuts its children to the inside of its border, following the corners, and cuts their bounds to its rectangle. A clip that comes, goes or changes shape repaints its old and new bounds, and the pointer can't reach children under its border or, since Phase 16, past its corners.
- A scroll view lays its child out at full height, never shrunk, and shows it moved up by the offset clamped to the content. The wheel scrolls 48 logical pixels a notch, the touchpad by its pixels, starting from the signal so scrolls before the next layout add up. A button with `on_scroll` under the pointer takes the scroll instead.
- A list builds the rows in view plus one each side, reached through a one-item keyed list for its context. A keyed item whose builder panics is logged and shows empty, keeping its place.
- A text field edits by grapheme and word through unicode-segmentation, places its caret and selection with cosmic-text so right-to-left text works, scrolls sideways to keep the caret in view, and is cut to its content box. Text set from outside puts the caret at the end, and line breaks become spaces. Ctrl+C and Ctrl+X copy the selection, Ctrl+V pastes, and a password field pastes but never copies. Enter runs `on_accept`, or without one goes on to the window.
- An input method sees the focused field only while the window has the keyboard and never a password. Its preedit shows underlined at the caret, replacing the selection, and moving the focus drops it.
- A floating window's settings are read after the first flush, like a panel's. Move and resize requests are honored only while a pointer button is held.

Rules settled while building `crabshell-ui` (Phase 10):

- A screencopy view draws nothing until its first frame. A new source drops the frame it showed, and a frame the same as the one shown repaints nothing, so a live view of its own output settles. `Window::captures` lists the views shown with a box, for the platform. A live view whose painted area lies wholly outside the window or a clipping ancestor, such as a scroll view, at the last layout is left out until it shows again; an ancestor's painted area stands for its clip. A one-shot view stays listed. A small view sharing a session with a large one gets the frame cut for the largest; the renderer keeps one scaled copy per view, scaled again only when its frame or box changes.

- A button's `hovered` signal is `true` while the pointer is over a node on the path from the window down to the hovered button, so leaving an inner button for its outer one's text keeps the outer one hovered. It is written only on a change, once per signal for buttons sharing it, and goes `false` when the pointer leaves the window, the button is removed, its window is dropped, or a floating window is hidden. The signal belongs to the config: the button only writes it.

Rules settled while building `crabshell-ui` (Phase 8):

- One clock on the UI thread drives every animation, and the platform advances it only while one runs. An animation's first tick is its time 0. One that replaces a running one counts from the clock's last tick, so it moves at the next tick, and the first animation after a rest counts from its own first tick. A transition of 0 ms sets the value in the same flush.
- A new target while a value moves starts a new animation from where the value is. An animation whose value's owner is gone stops. One that panics is logged as `animation cx.animate at <file:line>` or `<widget path>.transition` and stops, and finished ones are dropped inside `catch_unwind` too.
- A style fades only on a paint change, on a widget already laid out, when the new style's transition is longer than 0. It blends from what showed, so leaving a hover mid-fade fades back from there. A color only one side sets fades from or to its transparent self, a border from or to 0 wide, a radius from 0 and an opacity from 1. A text color only one side sets, and gradients of different shapes or numbers of colors, or where only one sets a radius, change at once. A fading widget counts as drawing, so a layout that moves it repaints both places.
- A shadow's painted area is its shape grown by 1.5 blurs, past which the blur fades below a 255th. A fading shadow's area covers its start and its end, and a spread that swallows the box still reaches between the edges it would have. A shadow with a number that isn't finite is never drawn.
- `Gradient::stop` panics past eight colors, which is a compile error in a `const`.

Rules settled while building `crabshell-ui` (Phase 13):

- Padding is set per side. A row's or column's own padding wins on both sides of its axis, and a list fits its rows between its top and bottom padding.
- A popup is the size of its content, in whole logical pixels and at least 1×1, and no larger than a smaller size the compositor configured it at; it still asks for its content's size.
- A `compositor_opacity` outside 0 to 1 is clamped, and NaN reads as 1, logged once per window with its path. Popups carry the same window hints as panels but use only the mask, compositor opacity and visible mask. `f32` takes a plain value.

Rules settled while building `crabshell-ui` (Phase 14):

- `fire_timers(now)` runs the timers due at the call, earliest first, each with the table released, so a callback may stop, restart or make timers, itself included; one made during the call fires at a later one. An interval's late fire keeps the schedule, and after a stall longer than a period the next fire is one period from then. A period under 1 ms becomes 1 ms. A callback that panics is logged as `timer cx.interval at <file:line> in <path>` and stops, and `restart` runs it again. A timer whose context went is freed at the next `next_timer` or `fire_timers`, its callback dropped inside `catch_unwind`, and never arms the loop. `Owner::name` gives the nearest debug name for that line.
- A spline that is empty, goes back in x, doesn't end at (1, 1) or holds a number that isn't finite moves linearly. A delay counts from the animation's time 0, and while it waits nothing is written or repainted; a 0 ms transition with a delay jumps when it ends. `running()` changes only on an edge. A panic in a target, a `running` closure or a config's own `lerp` is logged as `animation cx.<fn> at <file:line>`, stops that animation and leaves `running()` false.
- A cycle's legs each take `ms`, and its delay comes once. Stopped, it finishes its round and rests at 0; started again before then, it never stops. A 0 ms cycle never moves. A spring steps by implicit Euler, at most 1 ms a step and 0.25 s a tick, rests within 0.001 of its target below 0.01 a second and snaps onto it, and jumps to a target or spring that isn't finite. Stopping `frames`, or a retarget, leaves one tick before the clock stops.
- A widget is scaled and turned clockwise around its origin, the middle by default, then translated, and a child's transform composes with its parent's. A number that isn't finite counts as unset, a scale of 0 draws nothing and is never hit, and a negative scale also turns it upside down. The painted area is the bounding box of the transformed one, grown by a logical pixel at each transformed level. `NodeView::bounds` is in the parent's coordinates and `inner_bounds` in the node's own.
- The pointer is mapped back through each transform. Children are searched within the subtree's area, so a child moved or overflowing outside its parent's box is hit where it is drawn, and a widget itself only inside its own box; a clip still cuts both. In 0.3 an overflowing child couldn't be clicked. Hover is checked again when the pointer moves and after a layout, never after a transform alone places the window, so a hover transform that moves its button off a still pointer stays hovered until the pointer moves. A text field tells input methods where its caret is drawn.
- A leaving child stays right after the child before it in the last order, and a first one stays first. A key that comes back while leaving keeps its child and state, takes its new place and frees its exit's timer. Each leave gets a one-shot `cx.after` under a child owner of the item, so disposing the list frees every item and timer at once. An exit binding that panics is logged with the list's path, and the child goes at once. Every root `Cx` holds one `false` leaving signal that its contexts share.
- Each item of a list with an exit counts what runs on the animation clock inside it, and inside the items within it, from when a step starts until it is dropped. A leaving item's watch keeps the clock ticking until that count is 0, judged at the start of each tick before anything moves, or until its exit's owner goes. `animating()` is true while a watch waits. A key that comes back drops its watch with its exit's owner.
- A style fade counts as fading back when the style in effect differed from the button's own before the change and equals it after.
- Inside another exiting item, an item's leaving signal is kept by an effect, so it turns true in the same flush as the outer one.

Rules settled while building `crabshell-ui` (Phase 15):

- `Justify::Start` and `End` map to taffy's flex start and end, so `reverse` swaps them. Wrapped lines pack at the start, as Qt's `Flow` does, rather than stretch as CSS's do, and a grid's rows pack at the top. A grid's columns are `minmax(0, 1fr)`, so a child too wide for its cell overflows it. Column counts and spans are clamped to 1 through 65535. A scroll view's child keeps a shrink of 0 over its own `shrink`.
- `NodeView::children` gives the shown children in z order, so render draws them in that order with no change of its own, and hit testing tries them in reverse.
- A hidden widget is taffy's `Display::None`. Its subtree's placed rectangles are forgotten, so nothing in it is drawn, hit, captured or anchored to; a popup it opened loses its anchor, as before a first layout. Its old bounds repaint once, and shown again each node in it is placed and painted as a new one is. `Tree::focus` refuses a node that is hidden or inside a hidden widget, whoever asks. A field remembers its `focus` binding's last value, and the layout after a widget is shown gives the focus to the first such field in it, after the flush, so a `focus` that turned false in the same flush keeps the focus away.
- `Window::layout` writes each `geometry` signal only when the rectangle differs from the one it last wrote, and only after the tree is released. Then it flushes and lays out again until nothing moves, at most 8 times. Past that it logs `<window path> still moved after 8 layouts that wrote geometry`, and the feedback goes on at the next layout. A layout that writes nothing runs no effects, and a box sized from its own geometry settles within one call.
- The window's pointer state is shared by the mouse and touch. A press records its button, where it went down in the window and in the button, and whether it dragged or long-pressed. Double clicks compare release times, wrapping, and press places. With no time given, a process clock stands in.
- Each button with `on_long_press` keeps one `cx.after` timer under its own context, restarted on each left press and stopped by the release, a leave, a move past the threshold or the button being turned off, and freed with the button.
- Hit testing skips disabled buttons, and the `hovered` and `pointer_position` signals leave them out. A drag holds the hover and the inside signals on its button and the buttons around it; after the release, hover follows the pointer again.
- A displaced slide starts at the layout after the list changed. Its offset is where the child was drawn against its parent's old corner, less where it now sits, so a parent that moved too carries it at once, and a child that didn't move keeps the slide it had. Each start counts up the node's slide number, so the slide it replaced stops at its next tick, as does one whose node or window went. The slide comes after the style's transform, in the parent's coordinates, so it adds to `translate`. Every child of the container slides, static ones included. A `displaced` binding that panics is logged with the list's path, and the children jump.
- A drag's value lives in a signal under the source's owner, never in the tree. The target is the deepest enabled button under the pointer whose `on_drop` takes the value's type and hasn't panicked, skipping the dragged button and everything inside it. It is found again on every motion, after every layout and every pass that only places the window while a drag is held, and when the drag starts, ends, or its source or target is removed, hidden or turned off. At the release, the source's `on_release` runs, then the target's `on_drop`, then the source's `End`. A source turned off, removed or taken out of the window drops nothing, and a target whose `on_drop` panicked takes no more drops.
- The slider is made of a `Button` with `on_drag`, `on_wheel` and `on_key` around boxes whose `grow` splits the free space by the value, so it needs no node kind or drawing of its own; a `vertical` closure switches between a row and a column body with `visible`. It keeps a value under its own context whose drop writes `dragging` false if it was true.
- A scroll goes to a button with `on_scroll` or `on_wheel` under the pointer first, then to the innermost scroll view under the pointer that can still move that way, then, for a touchpad, to the innermost view it can push past an end or the one it already pushed. When the fingers lift, the view the gesture moved goes back from past an end or on at its speed, even when a button that scrolled under the pointer takes that last event.
- A left press stops every scroll view under it whose content the pressed button, if any, lies in, and a tap that stops a fling still clicks. A move past 10 px along a view's axis drags that view's child: the innermost along that axis that can move, else one that can overshoot; the pressed button then lets go without `on_release` or a click. A button that drags, with `on_drag` or a `drag_data` holding a value, keeps its drag. A press on a button drawn over a view from outside goes to that button alone, never to the view's bar or a drag, and a press on the bar stops the view as any press does.
- A fling's speed is the moves of the last 100 ms before the release or the touchpad's stop; under 50 px/s it doesn't fling. Each axis's fling or spring stops when it slows to 0, on a write to that axis's offset from outside, on content that shrinks under it along that axis, on a press or wheel, or when its view or window goes. The other axis goes on. Overshoot is shown as `limit × (1 − e^(−0.5 × raw / limit))`, with a limit of a quarter of the box, springs back at a stiffness of 150 and a damping of 1, and rests within 0.5 px and below 10 px/s. It moves the child in the place pass only, as the offset does, never through a layer. The pointer leaving mid-gesture or mid-drag springs back without a fling.
- The scroll bar's handle is as long as the shown part, at least 16 px, placed by the offset shown, and drawn inside the view's clip after its children. It repaints where it was and is when it moves, comes or goes.
- A list row is measured after each layout that resizes it. A newly shown row costs one layout, or a second in the same call when its length differs from what it was counted as. A row that starts above the view grows upward and the offset moves with it, so the rows shown stay put, and a running fling carries on from the moved offset. A row measured in the flush that changes the items keeps its length, moved to its new index. The list calls `key` on every item when the items change and keeps each key's index.
- `current` on a row not built yet scrolls by the estimate, then shows the row whole once it is measured. Items that keep it in range don't pull the view back, and neither do rows measured later. While the view moves in a fling, a drag of its content, a touchpad gesture or a spring-back, as Qt's ListView with its tracked item, a change of `current` scrolls nothing, and the motion's end scrolls nothing either; a drag of the scroll bar's handle counts as moving until the button comes up.
- A highlight slides its place and size only when its target changes, a new current index or new items. A move from a measurement or a new column count jumps when nothing slides, and while a slide runs it restarts the slide from where the box is.
- A grid's first show costs two layouts, since its width is known only after one. A new column count finds the top-left cell where the old columns showed it and keeps it in view, then the current one; a grid keeps `current` in view when it, the height, the cells' height or the column count changes, never for a width that keeps the columns.
- A grid counts its cells across from its scroll view's own laid-out box, less padding and border, and that box has no automatic minimum across, so a grid narrows or shortens past its cells and recounts when turned.
- A view that scrolls both ways lays its child out as a row that doesn't stretch it, at its own width and height.
- A drag picks its view by the way it mostly goes, then moves every axis that view scrolls along. A mouse press doesn't drag a view whose `mouse_drag` is off; a finger does.
- Each axis keeps its own offset, overshoot, fling and spring. The repeat timers of a held track are made at the view's first track press, under its owner, and run only while the track is held.
- `mapped_geometry` is the laid-out rectangle mapped through each transform on the way to the window, without the pixel of bleed or the shadows that damage adds.

Rules settled while building `crabshell-ui` (Phase 16):

- A canvas's closure waits for the first layout, then gets each new size through the layout's measure hook, after the tree is released. A run keeps at most 16,384 path commands and dash lengths, and its strokes may make 100,000 dashes in all. A drawing holding a number that isn't finite or is beyond 1e6 logical pixels, a negative radius or width, or a dash pattern of negative or non-finite lengths is skipped, and so is one past either budget; the first one skipped is logged once per canvas. A path's length for the dash count starts at its first point when it doesn't start with a move, as it is drawn.
- `hsl` follows CSS Color 4's conversion; the hue wraps, the rest clamp, and a number that isn't finite gives opaque black. A NaN passed to `with_alpha`, `mix`, `lighter` or `darker` leaves the color unchanged, and their amounts clamp to 0 through 1. Every 8-bit color survives the trip through HSL and back.
- A clip hides its children from the pointer past its corners as well as under its border; the inside curve is the corner less the border. In 0.4 the pointer still reached children in a clip's cut-off corners. A fade moves each corner on its own, and an unset side counts as square corners.
- Each image has an id from a process-wide counter. `Window::repaint_image(id)` repaints that image's box and returns false for an image that is removed, hidden or not laid out.
- A content shadow is a step on the way from a node out to the window, inside its transform, so it turns with the widget: every descendant's painted area and damage grow by its reach, and the node's bounds include it, a fading one between its start and its end. A node that casts or cast a content shadow repaints its old and new bounds when it changes, as a clip does, so the shadow of children that overflow or are scaled follows an instant change. A mask leaves bounds alone; one that comes, goes or changes repaints the subtree's bounds without a layout.
- An image's transition runs on the animation clock while it moves and repaints the image's box each tick, nothing during its delay. Its end lets go of the old picture with one last repaint, and a replaced transition or a window that goes stops it. It is logged as `<image path>.transition`. An image node's drop records its id, and `dropped_images()` hands each one out once, so a renderer can let go of what it kept for it; past 4,096 unread ids the list stops growing.

Rules settled while building `crabshell-ui` (Phase 17):

- Italic is asked of fontconfig as slant italic, and the family and fallback caches are keyed by slant as well as weight; cosmic-text slants an upright face that fontconfig gives for an italic request. Letter spacing is handed to cosmic-text in ems of the size used.
- A text's painted area covers the width it was laid out in. With a line height under the default, it grows above and below by half the difference.
- There is one `TextSystem` per process, a cloned handle to the same fonts, given to the root `Cx` as a service. Only layout and drawing borrow it, and neither runs user code, so a binding may measure text during any flush.
- Adding a font removes the faces loaded from files that it replaces, the same family, slant and weight. Their files stay read, so those faces never come back.
- Selecting is a drag of the pressed field or text: it holds the hover, and scroll views don't drag. Double clicks on text are timed press to press, since a drag's release doesn't click. A selectable text keeps its selection as two byte offsets, and only the focused text holds one.
- A caret at a byte where a wrapped line ends and the next starts shows at the start of the next, unless End or a click past the end put it there; any other move forgets that, and the place across that Up and Down keep. cosmic-text hangs the space a line wraps at past the line's end, so End stops before that space.
- A change to the focused field, or the focus coming to a field, marks the window to show its caret. After placing, each scroll view around it, innermost first, moves the least that shows the caret, and the window is placed again; the new offsets are written to the views' signals after the tree is released, as `geometry` is. A field removed before that layout is skipped. `Window::set_modifiers` stores the seat's modifiers for a press to read.
- Each glyph's cosmic-text metadata is its span's index plus one, and a glyph belongs to its span only when its bytes are inside the span's, so the ellipsis, which cosmic-text shapes with the first span's attributes, takes the text's own style and is never a link. Fallback fonts are looked up once per span font, not per span.
- A link is hit by its glyph boxes and line box, through transforms, even where the text overflows its box. A Button around a link loses its hover style while the pointer is over the link, as it does over an inner button, but its `hovered` signal stays true.
- Clicks on text are counted press to press, each against the one before, by the double click's time and distance. The count, the node and the byte pressed are kept with the pointer and forgotten with the node. A triple click selects the line between line breaks, where `\r`, `\n`, `\r\n` and `\n\r` each end one, as cosmic-text breaks them. A drag after a double or triple click selects from the word or line pressed to the whole one under the pointer, on whichever side it is.
- An empty line whose line break is selected shows half an em of highlight, where its alignment and direction put the start of a line. cosmic-text puts every empty line at 0, so the caret on an empty line, and over a placeholder, is placed the same way.
- A field with an alignment lays its text out across its content box less one pixel, the caret's. A one-line text longer than that is laid out at its own width, so it starts at the start and scrolls as unaligned text does, and right-to-left text never starts left of the box. A wrapping text area with an alignment is measured at that width too.
- A field's caret, and an input method's underline, cover the default line height, `round(1.2 × size)`, centered in a taller line as cosmic-text centers the glyphs. The selection covers the whole line.
- Every text buffer has a tab width of four spaces.
- Everything that reads text lines goes through `TextNode::runs`: drawing, hit testing, selection, links and the caret. On a left-to-right line that holds the ellipsis, it drops leading blanks that don't start their buffer line, and moves the glyphs left by what the blanks took: all of it for a line placed from the left, half for a centered line, none for one placed from the right. A hit there asks cosmic-text where its own layout has that glyph, and never lands before the first glyph shown. Right-to-left lines are left as cosmic-text lays them out.
- The pointer's link and the focused link are kept as span indices on the text, and a span draws lit only while it is a link. When either changes, the old and new link's boxes are repainted, each grown by an em to each side and half an em above and below. They are carried out to the window through the same transforms and content shadows the place pass uses, so a shadow cast by an underline is repainted with it.

Rules settled while building `crabshell-ui` (gaps run):

- A screencopy view asks for its content box times `Affine::layer_zoom` of the transforms around it, so a view in a scale-up gets a frame as sharp as its layer.
- Reports from `image_source_failed` about an image are dropped with it.

Rules settled while building `crabshell-ui` (Phase 18):

- A left release or a key that leaves a field or selectable text with a new selection asks the platform to offer it as the primary selection, and a finger's selection is offered at the touch's up.
- A middle press on a field takes the focus and places the caret, with nothing selected, before the paste.
- A held drag carrying a value goes out once the pointer passes the window's edge; a leave then doesn't end it, and the platform ends it with `on_release`, the drop, then `End`. A drop that arrives after a read lands only on a button still shown, enabled and taking its type.

Rules settled while building `crabshell-ui` (Phase 19):

- A panel, floating window or lock surface is a frame and a popup a window; `Button` is a push button, `Text` a label, `TextInput` and `TextArea` entries or password text, `Slider` a slider, `Icon`, `Image`, `Canvas` and `ScreencopyView` images, and the rest fillers. Without `accessible_name`, a button is named by its text, a field by its placeholder, a panel by its namespace, a floating window by its title and a tray button by its item's title.
- A hidden widget stays among its parent's children with showing off, and a hidden floating window is unknown. While a lock surface is up only lock surfaces are listed, and other windows' widgets can't be clicked.
- Extents are window logical pixels, all Wayland tells a client. A screen reader hears focus, showing, enabled, children and name changes, only for widgets that were laid out and only while one listens. `DoAction` clicks a shown, enabled button as Enter does.
- A field's text offsets count characters, and a password reads as one dot a grapheme in every answer and event. A line is one between line breaks, not a wrapped one, and a word runs to the start of the next. A screen reader's write to a slider is clamped and stepped as a drag's, and refused while the slider is off or hidden.

Rules settled while building `crabshell-ui` (0.9 gap fixes):

- A mask region is a paint property of every widget: a change marks the node's bounds for repaint, an equal one nothing. `NodeView::mask_region` hands it to the renderer, and `Region::shape` and `Region::joined`, with `RegionShape` and `RegionOp`, let a renderer walk it.
- A gradient's center and radius fade as its colors do.
- Captures sit in a per-thread list, like timers, which the platform reads each iteration. Each frame is asked for under a number that is never reused, so a frame asked for before a refresh or a new source is turned away. Views of a capture bind its frame and capture nothing themselves, and a view with a crop asks for the source's whole frame.
- A view's `shown` follows its picture. Each commit marks every view placed in sight with a picture as drawn, and the frame callback marks it shown and writes `true`. A new picture, a view hidden or out of sight at a commit, one with nothing to draw, a removed view, a dropped window or a lost surface writes `false`.
- Ink is read from unhinted outlines, so it is the same at every scale. A curve's box comes from its ends and where it turns, never its control points. A COLR glyph's ink comes from its color layers, and a glyph with no outline, such as a color bitmap, gives the box of its pixels. Each glyph's ink box is cached, at most 4096 glyphs, after which the cache starts again.
- `max_length` counts chars, a line break as one, and never cuts inside a grapheme. Only a cut is written back to the signal; line breaks turned into spaces still aren't.
- A read-only field refuses edits in `Edit::key`, `Window::paste`, `commit_text`, `delete_around` and `set_preedit`, and turning it on drops the preedit. Ctrl+X in a field that can't copy, such as a password, does nothing, as Ctrl+C does. A screen reader sees it as not editable on its next read; no state-change event is sent.
- A field's selected text color is chosen per glyph, by where the glyph starts, over span and link colors. Underlines, strikethroughs and the caret keep the text's color. Only a focused field shows its selection, so only it recolors glyphs.
- Each lock surface wraps `on_key` in its own handler, so a panic disables it on that surface only, logged as `SessionLock[DP-1].on_key`.
- Each surface also isolates `observe_keys`, which runs before the focused widget with the tree borrow released. A panic logs the surface path and leaves normal key dispatch running.
- A slider's `limit` caps every write from a drag, the wheel, the keys or a screen reader. `None`, NaN or a limit past the end is the end, and one under the start is the start. A value set from outside past the limit shows where it is, and the next move from there lands at or under it.
- The wheel and the arrow keys move a slider by `wheel_step`, or by its step without one, or a twentieth of the range without either. With a step, the wheel step is rounded to a whole number of steps, at least one, half away from zero. A drag still snaps to the step, and a screen reader's increment is the wheel step.
- A button's `pressed` signal turns `true` at a left press or touch on it and `false` at the release. It also turns `false` when the pointer leaves the window, a scroll view takes the drag, the button is turned off, hidden or removed, or its window is dropped. The button's own drag keeps it `true`, a press on a button inside it holds that one instead, and it is written only on a change.
- An image's `status` goes to `Empty` for an empty path and to `Loading` for each new source, from the source binding. The renderer says `Ready` or `Failed` once it loads the picture, whether the image is drawn or not: `image_sources_changed` tells the platform a status waits, and `WindowView::loading_images` lists the images to load, hidden ones too, at the box they were last laid out in. A report about another source is dropped, and a picture decoded again at another size keeps `Ready`.
- A sequence's steps are read untracked as each play starts. A new trigger mid-play starts over from where the value is, and the replaced play stops; an empty list plays nothing, and a play rests at its last step's target. A loop's round 0 moves from where the value is, each later round from the last target. Stopped, a loop finishes its round and rests there; started again before then, it never stops. A round of 0 ms plays once.
- A hold, and a delay inside a sequence, takes the step off the animation clock. It sleeps until the next value change, merged through back-to-back holds and the next step's delay, and `next_timer` and `fire_timers` wake it. Its timeline counts from its first tick, so a late wake lands where the timeline says. A sleeping step still counts in its item. One whose owner went, or whose play was replaced, is freed at the next `next_timer` or `fire_timers` without waking.
- A panic in a trigger stops that sequence for good, one in `running` ends the loop after its round, and one in the steps binding or a config's `lerp` stops that play. Each is logged as `animation cx.sequence at <file:line>` or `animation cx.sequence_loop at <file:line>`.
- Every node is `position: relative` to taffy, so a parent is always its absolute children's containing block; taffy's default, static, placed them from the window. An absolute child of a `Stack`, a `Grid` or the window gets no cell placement, so its insets, and its alignment along an axis with no inset, measure from the parent's padding box, not the cell's content box.
- taffy's own rounding is off: in 0.15.1 it reads the list of absolute children a container recorded at its last layout with children, so a container left empty or hidden made it read removed nodes and panic. `place` rounds each node from its parent's unrounded corner as taffy did, which holds only because a parent is always its children's containing block.
- `cx.sequence_now` reads its steps once, untracked, as it is made, and plays at once. It is logged as `animation cx.sequence_now at <file:line>`.
- `on_any_press` runs at the press that starts a hold, after `on_press` for the left button, and never for a second button while one is held or for a left press or touch on a scroll bar.
- A play's leading steps of 0 ms and no delay land in the flush that starts it, so that turn's layout and draw already show them. A play of no time ends in that flush and never starts the clock. A 0 ms transition with no delay on `cx.animate` lands the same way.
- Every node has a `revision` (`NodeView::revision`) that changes whenever anything it or its subtree draws changes, including text reshaped for an inherited style or added font, while its own opacity and transform leave it unchanged.

Rules settled while building `crabshell-ui` (0.9.7, the workspace switch):

- Every easing returns exactly 0 at 0 and exactly 1 at 1, as a formula or a Bézier's search misses its ends by a hair, so a value eased to its end lands on it.

Rules settled while building `crabshell-ui` (0.10, the wall picker):

- A quad's row spans for `wl_region` pair its edges' crossings of each row's center, with each edge half-open in y so a corner on the row counts once, and round them to whole pixels as the other shapes do.
- `WallPicker` is built from `PanelWindow`, `Button`, `Stack`, `Image`, `Canvas` and `mask_region` alone. A card's left edge is the cards before it at their narrow width less the slant plus the gap, plus what the at most two cards around the focus add, so each card places itself without a pass over the others, and the focus sits midway along the line between the two cards' middles.
- A card's picture keeps the larger of the two widths and the card's height, centered in the card, so it decodes once and covers the card at any width.
- A click goes to the card whose slanted shape holds the pointer, the one nearest the focus where they overlap, as drawing puts it on top; a card's box alone doesn't count.
- The bloom follows `open` from 0 once the stage has a size, so it starts with the first drawn frame. Every card's middle is moved toward the row's middle by `bloom` times what is left of it, and fades by it; at 1 a card has no opacity, so it takes no layer of its own beyond its mask's.

Rules settled while building `crabshell-ui` (0.11):

- `PanelWindow::fit_content(bool)` measures the root tree along any unset non-stretched axis and updates the window's logical size in place (`1..=16384`), keeping an unset `exclusive_zone` matched to the fitted thickness.
- `Transition::delay` in `cx.animate` and `cx.animation` parks the waiting animation on the timer queue instead of ticking the animation clock during its delay, freeing the timer if the target changes or its owner is disposed.
- `WallPicker` virtualizes its strip to the cards whose open rectangle overlaps the window plus one card on each side, and decodes resting side cards at `card_width` while focused or sliding cards decode at `focused_width`.
- `Color::parse` (`const fn`), `Display`, `FromStr` and `Serialize`/`Deserialize` accept `#rrggbb` / `#rrggbbaa` hex strings or `{ r, g, b, a? }` objects while preserving `Color::hex`'s compile-time panic messages. `Font::named` interns runtime strings into a `LazyLock<Mutex<FontInterner>>` capped at 128 distinct families and 256 bytes each, rejecting empty or control-character strings and falling back to `"sans-serif"`.
- A font keeps its axis settings in a static slice. At most 32 entries are considered, finite values only, with the last one winning for a repeated tag. The text system admits 128 nonempty family, weight, slant and settings combinations. New combinations past the cap use default axes.

Rules settled while building `crabshell-ui` (0.14):

- `HotEdge` is a `PanelWindow` whose own pointer presence, written to a crate-private signal on `wl_pointer` motion and leave, an effect watches; reading it off a widget let a child the config gave the window replace the detector. A dwell arms a `cx.after` in a child context made at each touch and disposed when the pointer leaves, so nothing waits and nothing wakes while the pointer is elsewhere.
- A dragged panel follows the pointer's relative motion, which the platform hands to `Window::move_by`, and not the pointer's place on the panel: that place shifts as the compositor moves the panel, and events sent before and after a move can't be told apart. The drag keeps fractions of a pixel, so slow motion adds up, and only the margins round. Motion past an edge is dropped, so the panel follows at once when the pointer turns back.
- A popover's motion is a style on its `Stack`, worked out each frame from one `cx.animate`, with a transition of 0 of its own so the style's fade doesn't lag it. The animation waits for the body's first `geometry`, as `WallPicker`'s bloom does. `cx.popover` keeps the panels for the exit transition's time and delay after `open` turns false with a `cx.after` in a scope of its own, made at each close and disposed at each open and when the panels are freed, so nothing runs or stays while it is shut. Since 0.16 the animation reads `enter` or `exit` as each move starts, from a memo of `reveal` named `<path>.reveal`.

Rules settled while building `crabshell-ui` (0.15):

- `ScreenCorners` lives in `crabshell-ui` beside `HotEdge`, since it uses nothing of `crabshell`'s. Each corner is a `PanelWindow` holding a `Canvas` that fills one path, a line from the screen's corner and a 90-degree arc. One memo for the radius and one for the color serve all four windows, so an equal value repaints nothing, and nothing in them wakes the loop: the canvas paints when it is laid out, resized or rescaled, and when a memo changes.
- A floating window fits its content through the panel's code: `fit_axes` gives its unset sides while `fit_content` is on and it is neither maximized nor fullscreen, `layout` measures them, and `floating_config` reports the fitted size as its width, height, minimum and maximum, with `fits` naming those sides. Its `width` and `height` are kept as set, 0 for unset, and the default size fills an unset side only in `floating_config`.

## Rendering

v0.1 draws on the CPU with `tiny-skia`, straight into shared-memory buffers, and repaints only what changed. For a bar that uses less memory than a GPU context. A 1920×30 bar buffer is 225 KiB.

### Buffers

- Each window gets up to three ARGB8888 `wl_shm` buffers, each in a shared-memory pool of its own, since sctk's `SlotPool` never shrinks and hides its file. A buffer is reused once the compositor releases it.
- While a window has nothing to draw and nothing animates, once the compositor has released the buffer drawn last, the memory of every other released buffer is punched out of its pool. The buffer is kept, so the compositor hears nothing and the loop isn't woken, and one drawn again is repainted whole. A compositor that reads the buffer shown until the next commit keeps the spare, so its frames still repaint only what changed.
- `tiny_skia::PixmapMut::from_bytes` wraps the buffer's memory, so drawing writes into it with no copy.
- Buffer size is the logical size multiplied by the output scale, rounded halfway away from zero, as wp_fractional_scale_v1 specifies.

### Damage tracking

- Each frame collects the dirty rectangles from invalidation. The renderer clips to their union, repaints the widgets that intersect it, and reports each rectangle with `wl_surface.damage_buffer`.
- Each buffer remembers how many frames ago it was last drawn. Before reusing one, the renderer also repaints whatever changed in the frames that buffer missed.
- When the dirty rectangles cover more than half the window, repaint the whole window. It's simpler and about as fast.

### Frame pacing

- After each commit, request a `wl_surface.frame` callback. Draw only when the callback has arrived and something is dirty.
- Nothing dirty means no commit, so an idle shell never wakes up to draw.

### Scale

- Use `wp_fractional_scale_v1` with `wp_viewporter` when the compositor offers them. Otherwise fall back to integer `wl_surface.set_buffer_scale`.

### Text

- `frus-cosmic-text` (a cosmic-text fork) shapes, lays out and rasterizes variable fonts with their axis settings. Both renderers use the coordinates it shaped with. It uses `swash` for bitmap glyphs.
- Don't scan every system font at startup. On a machine with thousands of font files, that alone could miss the 100 ms startup target. Resolve the families the config names through fontconfig and load only those files into `cosmic-text`'s font database. Missing glyphs use fontconfig's fallback list. Fonts a config bundles with `cx.add_font` are read from its bytes, and a family they provide at the weight and slant asked for skips fontconfig. In Phase 0, fontconfig's startup took about 15 of the 17.7 ms to first frame, and its cache files held about 4 MiB of memory.
- A weight of 600 or more drawn from a face at least 300 lighter, whose weight axis doesn't reach it either, gets synthetic bold. Each glyph's outline grows to the right, never up, by a 24th of the font size rounded to whole logical pixels, at least 1, and its advance grows as much, so layout, carets and ink boxes match the drawing. At native sizes a pixel font stays on its grid. Color glyphs keep their weight.
- Glyphs are drawn as grayscale alpha masks by default. `TextHinting::Normal` snaps horizontal glyph positions and advances to whole pixels (and enables Vello hinting on GPU). `SubpixelOrder::Rgb`, `Bgr` or `Auto` enables horizontal LCD subpixel rasterization through `swash` on untransformed 1x CPU surfaces over opaque pixels, falling back to grayscale on translucent pixels to avoid color fringing.

### Icons and images

- Icon names resolve through the freedesktop icon theme spec with an in-house lookup. The config picks a theme with `cx.set_icon_theme("...")`. A config that never calls it gets the theme GTK apps use, `gtk-icon-theme-name` from `$XDG_CONFIG_HOME/gtk-3.0/settings.ini`, else from `gtk-4.0/settings.ini`, else `hicolor`.
- `resvg` renders SVG icons. It already draws with tiny-skia, so it renders into the same pixmap. PNGs load with the `png` crate.
- Rasterized icons are cached by name, size and scale.
- `Image` files load by extension: PNG through `png`, JPEG through `zune-jpeg`, a GIF's frames through `gif`, WebP through `image-webp`, and SVG through `resvg`. Bytes compiled into the config load the same way, their format told by their first bytes. They are halved, then scaled, to the size drawn, and kept in the icon cache.

### Shapes

Solid fills, linear, radial and sweep gradients, boxes with a radius per corner, solid, dashed and dotted borders, box shadows outside or inset and shadows cast by the content, masks, and a canvas's paths. Blur behind a window is the compositor's, through `ext-background-effect-v1`. v0.1 had no gradients, shadows or blur; Phase 8 added them.

### Optional GPU backend

Drawing stays behind `Renderer` and plain functions inside `crabshell-render`, dispatching on `RenderBackend` (`Cpu` by default, `Gpu` opt-in) with no renderer trait.

CPU (`tiny-skia`) stays the ~20 MiB default: while the effects bar's indicator slides and a tab's hover fades in, a frame takes 0.31 ms at scale 1 and 0.54 ms at scale 2 on a 1920-pixel bar (under 4% of a 60 Hz frame). For heavy full-screen effects (animated full-screen mask regions and slanted `WallPicker` blooms), enabling the Cargo feature `gpu` (`vello 0.12.0` on `wgpu 30.0.2`) and calling `cx.set_renderer(RenderBackend::Gpu)` (or setting `CRABSHELL_RENDERER=gpu`) switches rendering to the GPU. On an AMD Radeon integrated GPU (RADV REMBRANDT), a 1080p 15-card slanted `WallPicker` drops from 28–86 ms on CPU to 4.9 ms (a 1920×42 bar takes 1.0 ms; 4K at scale 2 takes 17.9 ms; ~52.7 MiB RSS once Vulkan initializes). Without `--features gpu` or without a compatible GPU adapter, `RenderBackend::Gpu` logs a warning and falls back to `RenderBackend::Cpu`.

The GPU backend, animated shaders and `Video` are opt-in because they cost far more than a still shell. Measured on 2026-12-04 with a 1080p wallpaper on an RTX 3080 Ti and NVIDIA's driver: the GPU backend alone held 350–490 MiB RSS; a full-screen `ShaderEffect` animated at 20–30 fps took 7–18% of a CPU core; and a 24 fps `Video` loop took about 90% of a core across the shell and `ffmpeg`, which held 540 MiB. All three cost nothing while paused, but the GPU backend's memory stays. The site and README warn about this; wallpapers should be still images. The site's "What costs memory and CPU" page (`docs/site/docs/performance.html`) collects every measured cost and "Known limits" (`limits.html`) every known limit, each feature's own page and rustdoc repeat the ones that touch it, and the README lists the main ones. A change that adds or moves a cost or a limit updates all of them.

Rules settled while building `crabshell-render` (Phase 2, step 2):

- Buffers use `ARGB8888`. Damaged areas are drawn in 64-pixel tiles of a fixed grid, each into a reused RGBA scratch pixmap, then copied into the buffer with red and blue swapped. This replaces drawing straight into the buffer: it keeps glyphs, resvg and png in tiny-skia's order, at the cost of one copy of the changed pixels.
- A pixel is always drawn in the same tile, whatever the damage. tiny-skia cuts a curve where it leaves the pixmap, which changes the antialiasing beside the cut, so drawing each damaged area as one pixmap made a repaint differ from a full draw.
- Damage: logical rectangles round outward to pixels, plus a 1 px margin. Overlapping rectangles merge. Each window keeps 4 frames of history. A buffer older than that, a new buffer, a buffer last drawn by another window, or a new size or scale is repainted whole. The reported damage is this frame's change. More than half dirty reports the whole buffer.
- `draw` returns `Result<_, CanvasError>`. The caller commits after every successful draw, in order, or the reported damage is wrong.
- Shapes snap to whole pixels. Corners are fitted as in CSS: when two on a side add up to more than its length, all four shrink by one factor. A border is drawn inside the edge, its width rounded down with a 1 px minimum.
- Opacity draws a widget and its children as one layer, sized to the subtree's bounds (`NodeView::bounds()`). Opacity 0 skips the subtree.
- A widget's painted area includes an icon square larger than its box, and text's line box plus 1 em on each side and half an em above and below for ink.
- Bitmap color glyphs are premultiplied when drawn. COLR glyphs already are.
- Icon names resolve through an in-house lookup that follows the freedesktop icon theme spec. `freedesktop-icons` pulls in an MPL-2.0 dependency, so it isn't used. Extensions are tried PNG, then SVG. XPM is logged once and skipped. A fractional scale looks up the next whole scale.
- Limits on outside files: SVG up to 1 MiB, with no links to outside files and no filters. PNG up to 4 MiB and 1024 px a side. Tray pixmaps up to 512 px a side. `index.theme` up to 1 MiB. Anything else must be a regular file. Icon and theme names with `/`, `..`, `.` or NUL are refused.
- Caches: 128 rasterized icons, dropping those unused for 16 draws. 1,024 theme lookups, least recently used first. Glyph images are cleared past 2,048. Icon directory listings are kept until restart.

Rules settled while building `crabshell-render` (Phase 7):

- A clip draws the children into a layer blended in through a mask of the inside of the border, filled in the tile's own pixels on the fixed grid, so a repaint cuts every edge as a full draw does. A text field draws its selection, text and caret the same way, through its content box.
- Limits on image files: 32 MiB and 16384 pixels a side for a PNG, JPEG or WebP, told to each decoder before it allocates; SVG images up to 4 MiB. A JPEG, a WebP and an interlaced PNG are decoded whole before they are halved, within 96 MiB at their own bytes a pixel (3 for a JPEG, 3 or 4 for a WebP); other PNGs decode a row at a time. A GIF's canvas, and every picture kept after halving, stay within 8192 pixels a side and 24 million pixels. A GIF frame with no pixels is refused. Cached pictures past 32 MiB, like icons past 128, are dropped once no recent draw used them. The cache key holds the file's modification time, so a file rewritten in place, or one that appears after a failure, is read again. An 8K wallpaper (7680×4320) shows: an 8K JPEG takes 95 MiB as RGB on the decoding thread, an 8K PNG only its rows.
- An image is placed and sized apart, so one past the window's edge is cut there instead of squeezed.

Rules settled while building `crabshell-render` (Phase 10):

- A captured frame is turned upright from the transform the compositor reports, and kept scaled down, its shape kept, to the least size that covers its view's box at the largest output scale; never up. Buffers in ABGR, ARGB, XBGR or XRGB 8888 are read, the X formats as opaque. The renderer keeps one scaled copy per view, dropped as soon as the platform ends the view, or 16 draws after its last use.

- A cut-out shadow is masked by the box's own shape, filled as its background is, so its edge meets the background's antialiasing; a sharp one is clipped by the inverted mask, a blurred one multiplied by it, in each tile.
- `quantize_colors(path, depth, size)` decodes with `Image`'s loaders and caps, halves the picture until its longer side is at most `size` (0 keeps it), skips pixels under alpha 128, and splits at the median of the widest channel into at most 2^`depth` boxes, `depth` clamped to 8. Equal channel values stay on one side, so two boxes never give one color. The colors are each box's mean, sorted by pixel count, then by their bytes.

Rules settled while building `crabshell-render` (Phase 8):

- A gradient is laid out in buffer pixels and moved onto each tile, so tiles agree. A linear one takes CSS's angle, with its line long enough for the ends to meet the corners. A radial one is a circle from its center, as fractions of the box, to its radius times the scale, or to the corner farthest from the center when it has none; past it the end color holds, and a radius of 0 or less leaves only the end color, in a mask too. A sweep turns around its center. A clear stop fades each side out in its neighbor's color, as CSS blends with the alpha applied. A style's or a canvas's gradient is worked out per pixel in buffer pixels, blended before its alpha as tiny-skia blends it. It is given a 4×4 ordered dither of under one 8-bit step, keyed on the pixel's place in the buffer, in its alpha as in its colors, so tiles agree, a fade to clear doesn't band and a flat gradient stays flat.
- A style's gradient is worked out over its box and blended through a mask of its shape over the whole pixmap. A canvas's is worked out only over each path's bounds, grown by twice a stroke's width, and drawn through tiny-skia's pattern shader. Masks stay undithered.
- A shadow is drawn under its box, so a translucent background shows it. A sharp one is a filled shape. A blurred one is a Gaussian of half the blur, worked out for each pixel in buffer pixels: the product of the error function on each axis away from the corners, and eight Gaussian-weighted rows near one. A corner smaller than the spread grows by less, as in CSS, so a square box keeps square corners.
- An inset shadow is the inside of the border minus a hole of the padding box's shape, moved and shrunk by the spread with its corners shrunk too, sharp or blurred by the same per-pixel Gaussian as an outer one. The eight sampled rows near a corner are divided by their sum over the full reach, so a point the shape covers whole is covered whole. That changed outer shadows near rounded corners by up to one level.

Rules settled while building `crabshell-render` (Phase 14):

- A transformed node draws its subtree into a layer holding what lands in the tile, plus 2 pixels, in its own buffer pixels, then blends it in through the transform with bilinear filtering. Opacity shares that layer, and a clip is cut inside it, so the clip follows the turned shape. A layer past 4 Mi pixels isn't drawn.

Rules settled while building `crabshell-render` (Phase 15):

- Render draws a node's children in the order `NodeView::children` gives, which is z order, so `z` needed no change here.
- A scroll bar's handle is drawn with `draw_box` from its style, inside the view's clip mask after its children, so it is cut to the view's rounded corners. A 6 px handle at scales 1, 1.5 and 2 is pinned by `scroll_bar@*.png`.
- Each of a scroll view's handles, one an axis, is drawn the same way; `scroll_bars_both@*.png` pins two. `NodeView::scroll_bars` gives every handle a view shows, one an axis, and `scroll_bar` the first.

Rules settled while building `crabshell-render` (Phase 16):

- A canvas's drawing is scaled from its box's corner, snapped to the pixel grid, and drawn through a mask of its box with the style's corners, in each tile, so a repaint matches a full draw. Strokes go through tiny-skia's own stroker with a miter limit of 4, an arc becomes cubic curves of at most a quarter turn, and a gradient's shader undoes the path transform so it lies over the box in buffer pixels. `canvas@*.png` pins a ring, a gradient-filled graph, dashes and a canvas inside a turned, translucent clip.
- Each corner is fitted in pixels as CSS fits it, and a uniform radius draws as it did. A sweep is laid out in buffer pixels and turned about the middle by its transform, since tiny-skia 0.12 ignores a whole-turn sweep's start angle. In a blurred shadow, a row near a corner takes its reach from that side's corners, and the fast product of error functions holds past the largest corner, so a radius per corner costs about what one does.
- A dashed border is stroked along its middle line in buffer pixels with miter joins, butt caps, and round caps for dots. A box with no square corner is dashed around its whole middle line, a dash centered on the end of the top-left corner.
- Otherwise, as browsers do, each run from one square corner to the next of a dashed border gets its own whole number of dashes centered on both corners. Each square corner is filled by a short piece joined with a miter, all stroked as one path, so a translucent corner is drawn once. A corner whose middle-line radius is 0, under half the border's width, is dashed square. Each tile keeps the dashes whose box comes within twice the width plus a pixel of it. A number that isn't finite, a negative one, an `off` of 0 or a period under a pixel draws the border solid. `corners@*.png`, `sweep@*.png` and `dashes@*.png` pin the new drawing.
- Image filters run once on the picture scaled to its box in buffer pixels, and the cache keeps the result, keyed by the file, size, fit, tint and each number, with the blur in buffer pixels; each filter clamps before the next, on premultiplied pixels, and a tinted icon is cached apart from the plain one. The blur is three box blurs each way, which the Filter Effects spec allows, with pixels past the edge repeating the edge so a blurred picture keeps opaque edges, and its deviation clamped to the picture's longer side, so any larger number, infinity included, ends quickly. A blurred picture is made once per size, on the decode worker. `tinted_icons@*.png`, `image_filters@*.png` and `blurred_images@*.png` pin them.
- A GIF's frames are composed on its canvas as each frame's disposal says, then scaled and filtered as a still picture, all at its first draw. A frame not wholly on its canvas is refused, by the decoder's consistency check and again before it is composed; a bad first frame refuses the file, and a later one stops the animation on the last good one, logged. Decoding may come to 64 Mi canvas pixels, and the frames kept to 8 Mi pixels at the size drawn, within what the picture cache's 32 MiB has left after the pictures a recent draw used and any waiting animation's frames; past any of these, the first frame shows, logged once.
- The renderer keeps each GIF's place by its image's id. A drawn frame is due its delay after the last was due, or after the draw if that has passed; `next_image_frame` gives the earliest due time and `advance_images` moves the due GIFs on and returns their ids. A GIF waits again only once drawn, so one hidden, off its window, clipped out or in a window that can't draw wakes the loop at most once more, and a waiting GIF's frames stay cached.
- A mask, a content shadow, opacity and a transform share one layer: the mask is applied after the contents are drawn, any clip already cut inside it, the content shadow is worked out from what is left and put under it, and opacity and the transform then blend the result in. An ellipse mask is filled antialiased on the box's pixel edges, a gradient mask is laid out as a background is, and an image mask is read at the box's size with `Fit::Fill`, paused on a GIF's first frame. `masks@*.png` and `content_shadows@*.png` pin them.
- A content shadow is cast in cells of a grid laid from the corner of the area it can show in, each at least 256 pixels and four reaches a side, at most once a draw, when a tile first needs it, from the subtree drawn into a layer over the cell moved back by the offset and grown by the reach and 2 pixels. That layer starts at the same pixel in every draw, since content drawn into a layer that starts elsewhere antialiases a few levels differently. The offset and spread are whole pixels, the spread a square dilation or erosion, and the blur follows SVG's `feGaussianBlur` with integer box sums, so repaints match full draws.
- Images are drawn by copying opaque rows and blending the rest, and a file's modification time is looked at once a draw.
- A transition blends both pictures per pixel in the picture's own buffer pixels, premultiplied, then lays them over what is under them. A wipe's edge and a circle's rim are antialiased over a pixel, the circle growing from nothing to past the corners; pixelate grows blocks to a twentieth of the longer side halfway and shrinks them back, each block showing its middle pixel, with the pictures swapping through the middle half. A GIF being left shows its first frame. `image_transitions@*.png` pins each halfway.
- The file a transition leaves is resolved once per transition, so every tile draws the same. Its picture is held only while a draw uses it: it is dropped when the transition ends, is replaced, is switched to none or its image is dropped, and when its own window, named by its damage history, draws without drawing it. A picture another image showed within the last 16 draws, or another transition still leaves, is kept, so two outputs crossfading the same wallpaper hold it once. Both pictures are cached during a crossfade, and one after.

Rules settled while building `crabshell-render` (Phase 17):

- Underlines and strikethroughs are filled rectangles at the underline and strikeout offset and thickness of the font, as cosmic-text and Pango place them, with cosmic-text's defaults when the font gives none. The edges snap to whole buffer pixels, each line is at least a pixel thick, the offset is clamped to a quarter em below the baseline or half an em above it and the thickness to a quarter em, so a line stays inside the text's painted area. Underlines and strikethroughs are split where the font changes. Each run of glyphs from one font takes that font's offset and thickness. They don't skip descenders, as Qt's don't. `fallback_decorations@*.png` and `lit_links@*.png` pin this.
- A span's color and lines are drawn per run of its glyphs on a line, in the span's color or the text's. cosmic-text 0.19's decoration spans join two decorated spans across the plain text between them, so they aren't used.
- A selectable text's selection is drawn behind it in a third of its color, as a field's is.
- `text_styles@*.png`, `rich_text@*.png`, `selectable_text@*.png` and `text_area@*.png` pin the new drawing. The goldens also need Noto Sans Italic and Bold Italic for fontconfig's italic `sans-serif`.

Rules settled while building `crabshell-render` (gaps run):

- Once the platform calls `decode_off_thread`, image files past 64 KiB, drawn past 256 by 256 pixels, or blurred are decoded on one worker thread, with the same caps. The thread starts with the first job and ends when none is left. Until a picture comes in, its box draws the picture its transition leaves, or else the one it drew before, stretched to the box if its size changed, or else nothing. Once it comes in, the platform repaints that image in every window. An image that starts waiting on another size or filter of the same file leaves its earlier jobs, and a job no image waits for is canceled if the worker hasn't started it. A GIF decoded off the thread keeps its frames only if the cache still has room for them when they come in; otherwise it shows its first frame, which is logged. A mask decodes its picture at once, taking over a job the worker hasn't started.
- `waits_for_pictures` says whether the last draw drew an image whose picture is still being decoded. While a transition's new picture is decoded, render reports it through `image_source_decoding`, and the transition's clock waits at its start, the old picture shown, until `repaint_image` says the picture came in.
- A GIF stops waiting for its next frame when a draw of its own window repaints every tile it was last drawn in without drawing it, so a GIF hidden while it waits wakes nothing. One drawn in another window, or not repainted, goes on.
- A content shadow blurred by 8 buffer pixels or more is worked out on blocks of 2 pixels a side, and from 16 pixels on blocks of 4. The blocks are averaged on a grid laid from the painter's origin, blurred by the deviation left after the blocks' own, and read back bilinearly where the shadow is drawn.
- A transformed layer is drawn at the output's scale times `Affine::layer_zoom` of every transform around it. That is the transform's largest stretch, rounded up to a quarter and kept from 1 to 4, so text scaled up stays as sharp as text of that size. A scale-down draws as before.
- A picture a mask used within the last 16 draws is kept when a transition stops leaving it.
- When the new source of a running transition can't load, render reports it through `crabshell_ui::image_source_failed`, and the transition ends at its next tick.
- An opaque background with square corners and edges on whole pixels is filled straight into the tile's pixels, which matches tiny-skia's path fill exactly.
- An image looks its pictures up once a draw: later tiles of the same view, at the same size and scale, reuse what the first found while that picture is still cached. A GIF and a source that can't be loaded look up every tile.
- A row's opacity check and the red and blue swap into an ARGB buffer work on whole 32-bit words, which vectorize: a 1080p frame's check went from about 1.5 ms to 0.2 ms, and the swap from 1.1 ms to 0.4 ms.
- `inset_shadows@*.png`, `empty_line_selection@*.png`, `styled_field@*.png`, `fallback_decorations@*.png`, `lit_links@*.png` and `scroll_bars_both@*.png` pin the new drawing.

Rules settled while building `crabshell-render` (Phase 18):

- An icon with a fallback asks the cache again when its source fails, and each failure is logged once. `IconLookup` shares the renderer's theme cache with `cx.icon_path`.

Rules settled while building `crabshell-render` (0.9 gap fixes):

- A mask region shares the layer of a style's mask and is applied after it. Each shape is filled antialiased in the layer's pixels on the fixed grid, its corners fitted as a box's are, and joined by coverage fractions: union a + b − ab, subtract a(1 − b), intersect ab, xor a + b − 2ab. The result is cut to the box. A tile the region and box cover wholly is drawn with no layer, and one they miss is skipped, unless a content shadow may fall there. A full-screen 1080p picture with a few rounded holes takes about 6 to 8 ms a frame at scale 1 and 22 to 25 ms at scale 2, most of it in the tiles a hole's edge crosses. `mask_regions@*.png` pins it at all five scales.
- `placed_gradients@*.png` pins an off-center five-color sweep under a radial glow with a radius, a canvas fill and a mask.
- A crop maps to frame pixels through the frame's logical size, rounded to whole pixels and cut to the frame. A crop wholly outside the frame, or not finite, draws nothing. The kept copy is the cropped part scaled to the box, and it is let go once the view is dropped.
- A field's selection is drawn in `InputView::selection_color`, and the glyphs `TextView::selected_color` names in the selected text color; a selectable `Text` keeps a third of its color.
- The renderer tells an image's status `Ready` when its source's picture loads and `Failed` when the file can't be read or decoded or is refused by a cap, drawn or not, and nothing while the picture is decoded off the thread, until it comes in. `Renderer::load_images` loads a window's images whose status waits, at their laid-out size or one pixel; a job for an earlier source doesn't hold it back, and that job's report is dropped.
- An `Image` of raw pixels is scaled on the loop's thread, once per size, fit and filters, and cached by the pixels' shared allocation; the raw bytes count toward the cache's 32 MiB, and an entry whose pixels nothing else holds is dropped at the end of the frame. A source with the same bytes keeps the picture shown. An icon name is looked up in the theme at the box's larger side and the scale rounded up, then decoded as that file, so it can use the worker. An empty path or name is `Empty` and is never logged.
- A subtree a draw skips at opacity 0, or cut out by its mask region, is looked through once a draw, within its clips and the window, and only when the window holds an image; each Image a reveal would draw is loaded at the size drawing it would give, scale and transform zoom included, through the same cache and worker path as a drawn one. It never plays a GIF or holds a first frame.
- A layer, a moved layer and a picture are blended in by an integer premultiplied source-over loop at an opacity and through an optional mask. It matches tiny-skia's `draw_pixmap` within a level, and it vectorizes. A transform that tiny-skia sees as an identity or pure translation is blitted at `(tx - 0.5).ceil()`, as its nearest sampling places it. A transform that only scales and moves uses a separable bilinear blend, mixed across in floats, then mixed down, faded and rounded to bytes and blended with the word blend. It rounds twice, so it is within 1/255 of the float blend it replaced and within 2 levels of tiny-skia's bilinear pipeline; any other transform goes through `draw_pixmap` bilinearly.
- A tile that a rounded box covers whole, with no corner curve reaching into it, has its children drawn straight in with no clip layer or mask. Its background is filled without a path. The border ring is skipped where its hole covers the tile.
- A cut-out shadow is skipped in a tile its box covers whole. In an edge tile, only the runs of columns the box doesn't cover in every row are worked out. `large_boxes@*.png` and `large_cut_out_shadows@*.png` pin both at all five scales.
- A picture already the box's size is copied, not resampled.
- With a decode size smaller than the box in logical pixels (multiplied by the output scale), the picture is made at that size, keeping the box's shape. The filters run there with the blur scaled to match, and the result is stretched up to the box bilinearly, once. The stylizing filters run after the stretch, at the box's size, so blocks, dots and the dither stay crisp; they are laid from the box's corner there, even for a contained picture. A side of 0 doesn't limit that side. The cache keys the picture by the decode size and keeps it at the box's size.
- A layer drawn for opacity or a transform is kept between draws while the node's `revision` stays and its own opacity (or, with a transform, its transform) changes, and the renderer's icon theme has not changed. It is dropped when a draw of its window doesn't draw it through a layer, and never holds a playing GIF or a transitioning image. While kept, its images and scaled captures stay marked used so they aren't evicted. Kept layers and shadow patches share 32 MiB per renderer.
- A kept transformed layer is drawn whole, and it is kept only while its transform moves. A node drawn without a layer whose style sets a translate, scale or rotate that leaves it where it is counts as seen with no transform, so a move from rest is kept from its first moving frame.
- A blurred outer shadow whose box is at least twice its largest corner plus its blur's reach, plus two, on each side, is drawn from a patch of that size, within 1/255.

Rules settled while building `crabshell-render` (0.9.5, the workspace bloom):

- Where a shape's edges lie on whole pixels and no corner's curve reaches the pixmap, tiny-skia fills it as 255 inside and 0 outside, so a clip blits its children's layer within that rectangle, a cut-out shadow skips the rectangle without a mask, and a mask region's rectangle is written into its mask without a path. In a pixmap a corner reaches, the rows between the corners' rows are handled the same way and only the corners' rows go through the mask. A cut-out shadow checks against its box's own corners, not the shadow's spread ones.
- A cut-out shadow skips, row by row, the columns its box covers whole, so a layer holding a whole box works out only the shadow around it.
- `composite`, a glyph or shadow mask and a scaled layer blend over what is there on whole 32-bit words, two channels a multiply, to the bit of the per-channel blend. A layer's clear rows are skipped.
- Large layers and masks, 1 MiB or more, that a draw lets go of are kept for its next large one, up to 16 MiB a draw, each charged to the 32 MiB that kept layers and shadow patches share and let go before a kept layer or patch would be refused it. A reused one is cut to the size asked for, and every spare is dropped as the draw ends, so an idle window holds none. Fresh memory page-faults every 4 KiB as it is first written, since the shell fixes glibc's mmap threshold at 128 KiB: about 3,750 faults for one 1080p piece of the rime bloom.
- A crop already at its box's size is kept as cut, not copied a second time.

Rules settled while building `crabshell-render` (0.9.7, the workspace switch):

- A crop within a pixel of its box, as rounding leaves one at the frame's own scale, is cut at the box's size and kept in the frame, not scaled whole for that pixel.
- An image whose picture loads while it isn't drawn counts that picture as shown, so a reveal at another size, as after a new scale, draws it stretched while the new size decodes.

Rules settled while building `crabshell-render` (0.9.8, image loading):

- An image or icon file whose own path has no extension (such as a symlink like `/etc/greetd/wallpaper`) resolves its target's extension through `std::fs::canonicalize` before format dispatch, for still images, animated GIFs and file icons alike.
- While an `Image` with `ImageTransition::None` waits on the worker for its new source at a new size, `Icons::waiting` draws the largest already-cached copy of that same file, fit and filters before falling back to the image's previous source, so moving a cached picture into a larger or smaller slot never shows the slot's earlier picture.
- The decode worker pops the smallest waiting file first (by file bytes, then drawn pixel area, then arrival order) so thumbnails and icons don't stall behind large wallpapers queued ahead of them.

Rules settled while building `crabshell-render` (0.10, the wall picker):

- A quad's corners are rounded to whole buffer pixels as a box's edges are, so a quad sharing an edge with a box meets it, but never pulled in to the window's edge as a box's right and bottom are, which would bend a slanted side past the window.
- A convex quad that holds all four corners of a layer covers it whole, so a tile inside a card is drawn with no mask, as a rectangle's is; a quad whose bounds miss the layer covers none of it.

Rules settled while building `crabshell-render` (0.11):

- Under `Fit::Cover`, when a waiting cached picture has a different aspect ratio from the target box (such as a `WallPicker` card widening from `card_width` to `focused_width`), the waiting blit preserves its aspect ratio and centers the crop instead of stretching horizontally while the wider decode runs.
- The optional GPU backend (`--features gpu`, `vello 0.12.0` + `wgpu 30.0.2`, 100% `#![forbid(unsafe_code)]`) renders offscreen through `vello::Renderer::render_to_texture` (`AaSupport::area_only()`), runs a WGSL compute pass to premultiply Vello's unpremultiplied `rgba8unorm` output and pack tightly into `Argb8888` or `Abgr8888`, and copies into the existing `Canvas::pixels` (`wl_shm`) buffer. That keeps pure-Rust Wayland, SwayFX blur, fractional scaling and `grim` screenshots working without `unsafe` or `libwayland-client`.
- On partial damage, the GPU pass crops its render target to the union of the dirty rectangles (reusing target textures and readback buffers when large enough) and translates the scene by the crop origin. Images and fonts are cached in `GpuCache` with stable blob IDs (images evicted after 16 unused frames, fonts capped at 256). Clipping uses `push_layer` rather than `push_clip_layer` to avoid Vello's nested blend-layer bug (#1198).
- Without `--features gpu` or without a compatible GPU adapter, `Renderer::with_backend` and `Renderer::set_backend(RenderBackend::Gpu)` log a warning and stay on `RenderBackend::Cpu`.
- Horizontal LCD subpixel masks (`SubpixelOrder::Rgb` / `Bgr`, or `Auto` resolved per output in `crabshell-wayland`) rasterize lazily through `swash::scale::ScaleContext` (0 bytes allocated while off, capped at 2,048 cached glyphs) only on untransformed 1x CPU surfaces over opaque pixels (`dst_a == 255`); translucent pixels fall back to average grayscale coverage to prevent color fringing. On GPU, `TextHinting::Normal` passes `.hint(true)` to Vello's glyph draw.
- `ShaderEffect` compiles user WGSL (capped at 64 KiB, pipeline cache capped at 64, offscreen targets capped at 4096 px a side and 16 MiB) inside a `wgpu` validation error scope so invalid shaders log once and skip cleanly. Offscreen `Rgba8Unorm` shader targets register directly with Vello via `register_texture` / `mark_override_image_dirty` and unregister after 16 unused frames, avoiding extra CPU readbacks.
- Shader capture inputs share screencopy's frame size limits and keep one scaled frame and GPU upload per shader. A changed frame or crop repaints the widget. Clearing the frame or dropping the widget releases its capture cache.

Rules settled while building `crabshell-render` (0.13, image bytes):

- `IconSource::Bytes` is told apart by its first bytes: the PNG signature, `FF D8 FF` for JPEG, `GIF8`, `RIFF` with `WEBP` at byte 8, and SVG for text that starts with `<` after a byte order mark and whitespace. Anything else is refused. The bytes then take a file's path through the decoders: an image's 32 MiB, or 4 MiB for SVG, and its pixel caps; an icon's SVG up to 1 MiB and PNG up to 4 MiB and 1024 px a side, nothing else. Over 64 KiB, or drawn past 256 by 256 pixels, or blurred, they decode on the worker, which takes the `&'static` slice without a copy.
- The cache keys bytes by address and length, never by content, so a lookup reads none of them and a copy at another address is another picture. A failure is logged once with the byte count.

Rules settled while building `crabshell-render` (synthetic bold):

- cosmic-text 0.6 takes a family's face only at a weight it draws, exactly or on its weight axis, and otherwise falls back to the first family on its own lists, such as Noto Sans or DejaVu Sans, that has a face at that weight. So whichever bold file fontconfig had loaded drew the text. cosmic-text is therefore asked for the weight the face the family resolves to draws: its own, or the asked weight held to its axis. That keeps any weight a family lacks in that family, not only synthetic bold.
- Layout decides synthetic bold once per span and marks its glyphs with an unused `CacheKeyFlags` bit (1 << 31) that cosmic-text copies into each glyph's cache key; `crabshell_ui::synthetic_bold(glyph)` reads it for the ink box and both renderers. Every glyph of the span is bolded, fallback glyphs too, since they are asked at the face's weight. A cosmic-text upgrade must check the bit is still free.
- On the CPU, swash's `Outline::embolden` takes half the width on the x axis only, since it moves right edges by twice the strength and leaves left edges. zeno's `Mask::render` places a bottom-left mask one height too low, so the mask is sized with `inspect` first, as swash's own `Render` does. These masks share the LCD masks' lazy cache and its 2,048-glyph cap, keyed by the cache key, the format and the width in buffer pixels, since the same buffer size at another scale gets another width.
- On the GPU, a synthetic bold run is drawn twice through Vello, the second time shifted right by the width. That matches the CPU for pixel fonts and is close for curves. A glyph drawn through the swash image fallback isn't bolded.
- The synthetic bold tests also bundle Noto Sans Bold, subset to `Hil `, so the exact bold face that must lose is there whatever the host's fontconfig. `synthetic_bold@1x.png` and `@2x.png` pin a pixel font (Departure Mono, subset to `Hil `) regular and bold. swash's CFF hinting moves edges by up to a 64th of a pixel, so a pixel font is crisp within 8/255, not exactly.

Rules settled while building `crabshell-render` (0.14):

- The stylizing filters run after the blur on the same premultiplied picture, in whole buffer pixels: a block or cell is its logical size times the scale rounded half away from zero, at least 1 pixel and at most the picture's longer side, and the cache keys those pixel sizes and the level count. Blocks and cells are laid from the picture's corner; a contained picture is stylized on its own before it is centered. A block takes its middle pixel, as the pixelate transition does. A halftone dot is centered in its whole cell and cut to it, its radius the cell times the square root of the luminance over π, antialiased by its distance from each pixel's middle, and never covers a pixel more than its own area, so black leaves no speck. Dithering works on each channel over its alpha, adding the Bayer threshold before rounding down, so the average color stays. They run on the loop or the decode worker as the picture's size decides, like the color filters, and a GIF's frames each take them. `stylized_images@*.png` pins them.
- On the GPU, a content shadow was the box's shadow, so text and icons cast a rectangle. Now the node's contents, masks included, are rendered offscreen through Vello over the node's `inner_bounds`, and WGSL passes cast the shadow from their alpha as the CPU does: the offset and spread rounded to buffer pixels, the spread as the most or least alpha across then down, then a Gaussian of half the blur across then down, cut to 3 deviations, tinted, and cut out by the contents' alpha when asked. The shadow is drawn under the contents in the layer that carries the node's opacity.
- It is a true Gaussian where the CPU uses three boxes from a deviation of 2 pixels and works on 2- or 4-pixel blocks from a blur of 8, so the two differ by a few levels inside a soft shadow. `content_shadows@*.png` holds both renderers: on the GPU, under 1% of pixels may differ by more than 48/255, from Vello's glyph antialiasing.
- Each casting node keeps four `Rgba8Unorm` textures of its area, grown in 64-pixel steps and dropped after 64 draws that don't use them, like a 3D layer's. An area past 4096 pixels a side or 4 Mi pixels casts no shadow on the GPU.

Rules settled while building `crabshell-render` (0.15):

- An icon file found but refused is drawn as a missing one is: an SVG with a filter, an SVG over 1 MiB, a PNG over 4 MiB or 1024 pixels a side, or a file that doesn't decode. `Icon::fallback` draws in its place, and the failure is cached by source and size, so it is decoded and logged once.
- `IconLookup::find`, behind `cx.icon_path`, decodes the file it finds once, at one pixel, and gives `None` when that fails. The verdict is kept by path, at most 1024, as long as the theme's lookups are, and a refusal is logged once.
- A box's right and bottom edges are pulled in to the buffer's edge only outside a transform. Inside a transformed or 3D layer, coordinates are the node's own, and a transform can bring in what is laid out past the window, so nothing snaps there; snapping it flattened such a box to nothing and dropped its background, border and clip. `translated_cards@*.png` pins cards laid out past the edge and translated into view.
- A rounded corner goes to tiny-skia as lines along its curve, at most a 64th of a pixel off it up to a radius of 200 pixels and at most 64 a corner, each point placed from the corner's start by offsets worked out from the radius alone. tiny-skia flattens the part of a curve inside its pixmap on its own, more coarsely, so a tile or layer edge across a corner used to change the corner's shape, and a layer at rest, cut to each tile, differed from one drawn whole by up to 31/255. A line is only cut, so a tiled layer now matches a whole one within a level at every scale, and a plain tile differs from a whole draw only where tiny-skia rounds a cut line's new end, by one of its 16 coverage samples a shape, up to 23/255 where a border meets its background. Repaints still match full draws. On the GPU, Vello draws a repaint's rectangle from the same curves as a full draw, and a repaint across a moved card's corner matches one exactly at every scale. The lines follow a true circle at least as closely as tiny-skia's flattening did, but its 16 samples land differently, so corner pixels in 20 of render's golden sets and 15 of crabshell's moved by up to 57/255 and were blessed. A dashed border's middle line stays curves, since its stroke gives curves back and lines would move the dashes.
- A canvas's paths are built, dashed and stroked once a draw for each scale it is drawn at, when its first tile needs them, and each tile fills the stroke outlines as tiny-skia's `stroke_path` fills its own, so pixels don't change. A stroke at most a pixel wide in buffer pixels still goes through `stroke_path`, which draws it as a hairline. Every damaged tile still fills all of a canvas's paths, so a draw costs the paths' segments times the tiles repainted, plus their pixels. `time_a_full_screen_canvas`, a 1080p frame of nine round-joined strokes with a drawer opening, repaints whole in a median of 19 ms at scale 1 and 64 ms at scale 2, down from 46 and 189, where one untiled draw takes about 8 and 25. The GPU path builds one Vello scene a draw and never had the per-tile cost.

## Wayland platform

`crabshell-wayland` uses `smithay-client-toolkit` (sctk) on a single-threaded `calloop` event loop. Everything that touches widgets or signals runs on that one thread.

| Protocol                                                                                                                                                                  | Used for                                                                                             |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| `wl_compositor`, `wl_shm`                                                                                                                                                 | Surfaces and CPU buffers                                                                             |
| `wl_output` version 4                                                                                                                                                     | Output names such as `DP-1`, plus description, make, model, mode, scale, physical size and transform |
| `zwlr_layer_shell_v1`                                                                                                                                                     | `PanelWindow`                                                                                        |
| `xdg_wm_base`, through `zwlr_layer_surface_v1.get_popup`                                                                                                                  | `PopupWindow`                                                                                        |
| `xdg_toplevel`, `zxdg_decoration_manager_v1`                                                                                                                              | `FloatingWindow`, with server-side decorations                                                       |
| `wp_fractional_scale_v1`, `wp_viewporter`                                                                                                                                 | Fractional scaling                                                                                   |
| `wp_cursor_shape_v1`                                                                                                                                                      | Cursor shapes                                                                                        |
| `wl_seat`, pointer and keyboard                                                                                                                                           | Clicks, hover, scroll and keys                                                                       |
| `zwp_text_input_v3`                                                                                                                                                       | Input methods in text fields                                                                         |
| `wl_data_device_manager`                                                                                                                                                  | The clipboard                                                                                        |
| `ext_idle_notifier_v1`, `zwp_idle_inhibit_manager_v1`                                                                                                                     | Idle watches and inhibitors (Phase 9)                                                                |
| `zwlr_foreign_toplevel_manager_v1`                                                                                                                                        | Every program's windows (Phase 10)                                                                   |
| `hyprland_toplevel_mapping_manager_v1`                                                                                                                                    | Each toplevel's Hyprland address (0.16)                                                              |
| `ext_image_copy_capture_manager_v1`, `ext_output_image_capture_source_manager_v1`, `ext_foreign_toplevel_list_v1`, `ext_foreign_toplevel_image_capture_source_manager_v1` | `ScreencopyView` (Phase 10)                                                                          |
| `ext_session_lock_manager_v1`                                                                                                                                             | `cx.session_lock` (Phase 11)                                                                         |
| `ext_workspace_manager_v1`                                                                                                                                                | `cx.window_manager` (Phase 12)                                                                       |
| `zwp_keyboard_shortcuts_inhibit_manager_v1`                                                                                                                               | `inhibit_shortcuts` (Phase 12)                                                                       |
| `hyprland_global_shortcuts_manager_v1`                                                                                                                                    | `cx.global_shortcut` on Hyprland (Phase 12)                                                          |
| `hyprland_focus_grab_manager_v1`                                                                                                                                          | `focus_grab` on Hyprland (Phase 12)                                                                  |
| `hyprland_surface_manager_v1`                                                                                                                                             | `compositor_opacity` and `visible_mask` on Hyprland (Phase 13)                                       |
| `zxdg_output_manager_v1`, bound by sctk                                                                                                                                   | Each output's logical place and size (Phase 13)                                                      |
| `xdg_activation_v1`                                                                                                                                                       | Activation tokens for launched programs (gaps run)                                                   |
| `zwlr_gamma_control_manager_v1`                                                                                                                                           | `cx.night_light` (0.16)                                                                              |

### Event loop

Each iteration of the loop:

1. Dispatch every ready source: Wayland, timers, D-Bus, the Sway IPC socket and the audio channel.
2. If a frame callback arrived, move the animation clock to now, then run `runtime.flush()` so queued effects run.
3. Lay out every window marked for layout.
4. Draw each window that is dirty and has received its frame callback.
5. Flush the Wayland connection and sleep until a source is ready.

How each source plugs into calloop:

- **Wayland.** sctk's `WaylandSource`.
- **Timers.** calloop's `Timer`.
- **D-Bus.** zbus futures run on `calloop::futures::executor`. zbus 6 drives its socket on a helper thread from its own zruntime crate, which wakes the future when a reply arrives. Phase 0 proved it: a ListNames call took about 2.2 ms with no tokio.
- **Sway IPC.** A non-blocking `UnixStream` registered as a calloop `Generic` source.
- **Audio.** libpulse's threaded mainloop runs on its own thread and sends updates over a `calloop::channel`.

### Outputs

- `cx.per_output` builds the windows for an output when the compositor announces it. When the output is removed, its windows and their owners are dropped.
- A scale or mode change sends the output's windows a new configure, and they lay out again.
- An output that is unplugged and plugged back in gets fresh windows. `cx.session_state` values live in a process-wide map keyed by name, so they survive this as well as reloads.

### Layer surfaces

- `PanelWindow` defaults to layer `top`, keyboard interactivity `none`, no margins, namespace `crabshell`, and an exclusive zone equal to its height on its anchored edge. Sway adds the margin on the anchored edge to the zone itself, so the default zone leaves it out.
- When the compositor sends `closed`, drop the window.

### Popups

- A `PopupWindow` positions itself with `xdg_positioner`, anchored to the rectangle of the widget that opened it. It flips to the other side when it would leave the output. Its `edges`, `gravity` and `adjustment` replace those defaults.
- It grabs the pointer using the serial of the last button press or release on the shell's windows, usually the click that opened it. The compositor sends `popup_done` on a click outside, and the popup closes and drops its owner.

### Testing without a screen

Integration tests run Sway headless with `WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1`, add outputs with `swaymsg create_output` and take screenshots with `grim`. They are `#[ignore]` and run one at a time. [AGENTS.md](../AGENTS.md) has the commands and the rules that keep them off the desktop session.

- Each test runs its own Sway from a copy of the `sway` on PATH, in a short private `XDG_RUNTIME_DIR` with `swaybg_command -`, since socket paths are capped at 108 bytes. SwayFX carries the `cap_sys_nice` file capability and switches itself to realtime, which a parent with a realtime CPU limit of 0, as T3 Code has, answers with SIGKILL. The copy has no file capabilities. A failing test prints Sway's exit status and log.
- The private Sway, `grim` and the shells under test start with a cleared environment, and every `swaymsg` names the private `SWAYSOCK`. Every shell a test starts gets that `SWAYSOCK` and a `PULSE_SERVER` that is private or doesn't exist, and no in-process test shell calls `cx.sway()` or `cx.audio()`. Headless shells get an `XDG_CONFIG_HOME` holding only a link to the user's fontconfig, so the user's GTK theme stays out of the goldens.
- SwayFX renders on the GPU whatever `WLR_RENDERER` says.
- A headless seat has no pointer device. A virtual pointer from a second client gives it one, and clicks then work both through `swaymsg seat - cursor` and through the virtual pointer.
- Sway deletes an empty workspace once it isn't shown, so a test that needs two workspaces uses two outputs.
- Goldens are PNGs compared per pixel with a tolerance of 2 out of 255, and `CRABSHELL_BLESS` rewrites them. They need Noto Sans as fontconfig's `sans-serif`, Noto Sans Italic and Bold Italic for its italic `sans-serif`, and DejaVu Sans and DejaVu Sans Bold; the `crabshell` suite checks the first. DejaVu Sans must be release 2.37, as render's settled rules for 0.16 say.
- With several windows the logged first frame may be another window's, so a golden waits for a pixel of the window it checks, then for two equal screenshots.
- The control example's tests pin its date with `CONTROL_TODAY` and run on a 3360×2100 output, whole in logical pixels at every quarter scale. The dashboard's golden takes its icons from `tests/fixtures` through `XDG_DATA_DIRS` and a theme name no installed theme takes. A check that memory was freed runs with the `GLIBC_TUNABLES` the supervisor gives every shell, since without it glibc keeps the RSS high-water mark.
- One wayland test runs on a headless labwc instead of Sway, to check popups and the pointer grab on another wlroots compositor, so the suite needs `labwc` installed too. The helper starts it like Sway: in a private runtime directory, with an empty config and a cleared environment.
- Services are tested against fakes: workspaces against a fake Sway socket, the tray with a fake item on a private `dbus-daemon` that starts no services, the other D-Bus services against fake daemons on private buses, and audio against a fake server and, in `#[ignore]` tests, a private pipewire-pulse.

`crates/crabshell-wayland/tests/fake` is a fake compositor built on `wayland-server`. It runs in a thread of the test over a socket pair, offers `wl_compositor` 4, `wl_shm`, `xdg_wm_base`, layer-shell and one output `FAKE-1`, plus a touch seat, the background effect manager, workspaces or a second output announced late when a test asks, and logs the requests a test checks. The tests in `tests/protocols.rs` run by default and need no Sway, GPU or session; `crabshell`'s startup tests use it too.

Rules settled while building `crabshell-wayland` (Phase 2, step 3):

- A side of 0 needs anchors on both edges across it, as layer-shell requires. Otherwise the window is refused and logged once with its path, and the other windows keep running. A settings change that breaks the rule keeps the last valid settings.
- `wl_compositor` must be version 4 or later, for `damage_buffer`.
- Buffer size is logical × scale rounded halfway away from zero, computed in 120ths and capped at 16384 px.
- The first frame is drawn at the output's whole scale until the compositor sends a preferred fractional scale. A pure scale change repaints whole without a new layout, since layout is in logical pixels. A mode change arrives as a configure and lays out again.
- A configure side of 0 takes the requested size for that side. If both are 0, the configure is ignored and logged.
- Each window has its own `SlotPool` with up to three buffers, and reuses the free buffer drawn most recently.
- A failed draw or attach resets the window's damage history and asks for a redraw, so the next frame repaints whole.
- Windows are dropped by the output object they were shown on, then `Event::OutputRemoved` is sent. A window whose output isn't announced yet waits, and logs that once.
- `Event::WindowClosed` is sent after the compositor's `closed`. A panic in the `on_event` listener is logged, and the listener is kept.
- After a layout, the cursor shape is sent again for any pointer over that window if it changed. Without `wp_cursor_shape_v1`, the cursor is never set.
- Buttons other than left, right and middle were ignored until Phase 15, and so was horizontal scroll. A whole scroll notch counts as 120. Since Phase 15 one scroll frame becomes one `Wheel`, and its `stop` drops a partial scroll step.
- `crabshell-wayland` depends on `crabshell-reactive` directly, for `Runtime::flush`. `wayland-protocols` is pinned at 0.32.13 with the client and staging features, the same copy sctk uses.
- Invalidation: a node that draws nothing itself (no background, border, text or icon) adds no damage when it moves or resizes. The window always counts as drawing. A paint change counts a node as drawing until its next layout.

Rules settled while building `crabshell-wayland` (Phase 4, step 4):

- `xdg_wm_base` is required, bound at up to version 6.
- Popups are taken after the flush and shown in the same loop iteration, laid out first so their size is known. A popup is created once its opener has committed a frame: through `get_popup` on a panel's layer surface, or as the child of another popup.
- A popup goes below its widget in a bar along the top or bottom, and beside it in a vertical bar or another popup. It flips and slides on both axes to stay on the output.
- The anchor rectangle is the widget's rectangle in whole pixels, at least 1×1, clamped inside the parent.
- A popup grabs the pointer only if its opener is a panel or grabbed too, since xdg-shell forbids a grab under a popup that didn't grab.
- Only one popup chain is open at a time: opening a popup closes every popup that isn't its opener or one of its openers. Popups are destroyed topmost first.
- `popup_done`, `close_popup`, or the opening widget going away drops a popup and the popups it opened.
- A popup whose content changes size sends the new size with `reposition` once it is mapped.
- `Platform::windows()` and `remove_window` cover popups. `WindowInfo::position` is a popup's place relative to its opener.

Rules settled while building `crabshell-wayland` (Phase 7):

- On-demand keyboard focus needs layer-shell version 4; before it, a window asking for it takes no keys instead of all of them. A namespace holding a NUL byte is replaced with the default.
- A mask is cut to the surface's size and sent before the commit that applies it, again whenever the size changes.
- sctk repeats a held key with a calloop timer that exists only while the key is down. Text typed is printable only. Shortcuts in another script go by the US letter at that key, so Ctrl+C copies with a Hebrew layout.
- Sway gives an exclusive layer surface the keyboard only if a keyboard exists when it maps, so the tests' virtual keyboard comes first. A virtual keyboard sends its own modifiers.
- sctk tells `new_seat` only about seats that come later, so the seats at startup get their text input and data device in `Platform::new`.
- A text input is enabled again for each field the focus moves to, told at most 4000 bytes around the caret, and sends only what changed. Sway ignores an input method's commit whose serial isn't its latest `done`.
- The clipboard offers five text types and moves text through pipes the loop watches only while text is moving, 4 KiB at a time, so a slow program never blocks the shell. A paste reads at most 1 MiB, and an empty one pastes nothing.
- `XdgShell` is bound with the decoration manager. A floating window asks for server-side decorations, or client-side ones when it has a `title_bar`, starts at scale 1 until the compositor says otherwise, and is told the size it asks for when a configure leaves the size to it. Size limits are capped at 16384 and a maximum below the minimum is raised to it, since either would end the connection. A hidden floating window drops its toplevel and its popups.
- A virtual pointer's clicks never reached a toplevel on headless Sway, so the floating window tests click with `swaymsg seat - cursor`.
- Sway's `seat - cursor move` and `set` warp the cursor without running a drag, so the title bar test presses with `seat - cursor press` and drags with the virtual pointer's motion, which lands within a pixel of where it was sent.

Rules settled while building `crabshell-wayland` (Phase 8):

- The animation clock ticks from a calloop `Timer` that is in the loop only while something animates, once a frame of the fastest output, or at 60 Hz without one. Since 0.9.7 frame callbacks drive it and the timer only stands in (see the 0.9.7 rules below).
- Blur binds `ext_background_effect_manager_v1` version 1. A surface gets its effect object the first time it asks, and the region is cut to the surface's size and sent before the commit that applies it, and again when the size changes, as the mask is. Without the protocol, or with the compositor's blur off, a window that asks is logged once per shell and shows unblurred. Blur that turns on later shows from each window's next frame. The region goes out in surface pixels, only once while unchanged even when other settings are sent, and as none when the style drops it. Hyprland 0.57.2 has the protocol; the fake compositor tests it.
- `Stats::drawing` adds up the time spent drawing frames.

Rules settled while building `crabshell-wayland` (Phase 9):

- Idle binds `ext_idle_notifier_v1` and `zwp_idle_inhibit_manager_v1`, both version 1. A watch is a notification on the first seat, so a watch made before any seat exists never fires, and one whose seat goes stays as it was. A panicking callback is logged and the shell goes on.
- A window's idle inhibitor is made once its surface is configured, while its `inhibit_idle` is true, and goes with the surface. Headless Sway honors one on a layer surface.

Rules settled while building `crabshell-wayland` (Phase 10):

- Toplevels bind `zwlr_foreign_toplevel_manager_v1`, versions 1 to 3, at the first `watch_toplevels`, so a shell that never asks hears nothing. Without it, that is logged once and the list stays empty.
- A handle counts at its first `done`, and changes at each later one. The watch hears the whole list once per dispatch that changed something. `closed` drops and destroys a handle and clears it as any other's parent, as the protocol doesn't promise to say; `finished` empties the list for good. Outputs are named from the outputs the platform knows, one not announced yet left out until it is.
- Titles and app ids are cut to 4 KiB at a character; past 1024 toplevels the rest are destroyed and logged once. Activate uses the first seat; fullscreen names no output and needs version 2.
- Headless Sway honors activate, fullscreen and close, ignores maximize and minimize, and never says a window's parent; labwc does all of them, so its tests cover those.
- Screencopy binds its protocols when a shown window first holds a view or a capture first waits for a frame, and the ext toplevel list when a view of a window first does. The views of one source and cursor mode in the shown windows share one session, waiting while the source isn't there, with a buffer of the size and format announced; a format `wl_shm` doesn't take too is never used.
- A screencopy frame is cut once, to the least size covering the largest of its views' boxes at the largest output scale, and the same pixels go to every view. A view that joins a session with a frame shows that frame at once if it covers its box, and otherwise the session starts again. A session ends when no view takes it. Sources past 8192 pixels a side or 24 million pixels are logged and show nothing.
- A session with no live view ends after its frame. While one is live, the next frame is asked for once a window that showed the last one drew it, so frames come no faster than they show and nothing comes while those windows can't draw. A frame the same as before asks again at once, which the compositor answers only when the source changes. A live view that joins a session waiting for its windows to draw asks for the next frame at once, since those windows may be hidden and never draw; the compositor answers once the source changes. A session stops waiting for a window with no view of it. A view whose box outgrows its frame, or a higher scale, starts the session again.
- `buffer_constraints` starts a new session; any other failure is tried again once. A stopped source ends the session and keeps the last frame; an output announced again gets a new session.
- Window views pair an `ext_foreign_toplevel_handle_v1` with the wlr toplevel of the same app id and title, oldest unpaired first, freeing a pair whose wlr toplevel went. Two windows with the same app id and title may swap; the two protocols share no identifier, so that is the protocols' limit.
- `CaptureSource::ToplevelIdentifier` instead names an ext toplevel directly and waits for its first `done`. It needs no wlr toplevel list. Hyprland 0.57's IPC `stableId` gives the same identifier.

Rules settled while building `crabshell-wayland` (Phase 11):

- The lock binds `ext_session_lock_manager_v1` version 1 at startup. Without it, the first lock logs that once and nothing locks.
- A lock surface is an ordinary window with the path `SessionLock[DP-1]`, made for every output as the session locks and for each output added while locked. Its configure is acked at once, and nothing is committed before it. A widget on a lock surface can't open popups; that is logged once per popup.
- The platform checks `locked` after each flush, and flushes again if it locked, unlocked or built surfaces. If `locked` turns false before the compositor answers, the answer decides: `unlock_and_destroy` after `locked`, `destroy` after `finished`. `finished` drops the surfaces and is logged, and the lock asks again only once `locked` turns false and true.
- After `unlock_and_destroy` the signal turns false only when a `wl_display.sync` comes back, so a config that exits on it never leaves the unlock unsent.
- A lock whose context goes while it holds the session keeps its protocol object, so the session stays locked, and after the shell exits too. A surface builder that panics leaves that output showing only the lock's style, and a `locked` binding that panics is disabled, never read as an unlock.
- On headless Sway, `locked` arrives 3 to 135 ms after the request, a second client is refused with `finished`, and a locker that dies leaves red on every output until another client locks.

Rules settled while building `crabshell-wayland` (Phase 12):

- Workspaces bind `ext_workspace_manager_v1` version 1 at the first `watch_windowsets`, so a shell that never asks hears nothing; without it, that is logged once and the lists stay empty. Changes count at the manager's `done`, and the watch hears both lists once per dispatch that changed one. `removed` destroys a handle at once, and `finished` empties the lists for good. Names and stable ids are cut to 4 KiB at a character; past 1024 windowsets, 256 projections or 16 coordinates the rest is destroyed or left out, each kind logged once. Requests in one loop turn go out with one `commit`; a `create_windowset` name over 4000 bytes or holding a NUL is refused and logged, since Sway ends a connection past 4096 bytes.
- Headless Sway gives each output its own projection, takes activate, assign and create but not deactivate or remove, and sends no ids or coordinates. Headless labwc has one group and activate only.
- A request goes out only when the windowset's or projection's capability says the compositor takes it, since the protocol has the compositor ignore the rest; one left out is logged at debug with its id. A test against the fake compositor checks that deactivate and remove go out with one commit, and only where offered.
- Shortcut inhibitors bind `zwp_keyboard_shortcuts_inhibit_manager_v1` version 1. A window gets one for the first seat once configured while `inhibit_shortcuts` is true, and loses it with its surface. `shortcuts_inhibited` follows `active` and `inactive`, and turns false when the inhibitor goes after an `active`. Without the protocol, the first window that asks logs it once.
- The Hyprland protocols' XML sits in `crates/crabshell-wayland/protocols/hyprland` (hyprland-protocols v0.8.0, BSD-3-Clause), and `wayland-scanner` generates their bindings in `hyprland.rs`. Like the code `wayland-protocols` generates, they hold `unsafe` that `forbid(unsafe_code)` doesn't see, which the maintainer accepted; the only published bindings crate is LGPL-3.0.
- Global shortcuts bind `hyprland_global_shortcuts_manager_v1` version 1 at startup. Watches of one app id and name share a registration, destroyed with the last watch, since Hyprland ends the connection on a duplicate. A release in the same loop turn as its press is told after that turn's flush, so the press shows. Strings with a NUL, or over 4000 bytes together, are refused and logged.
- Focus grabs bind `hyprland_focus_grab_manager_v1` version 1. After the windows draw, each `true` signal's grab holds the mapped surfaces of its windows and their popups, sent as changes and committed. A grab ends when its signal turns false or goes, or `cleared` comes, which writes `false`; one whose surfaces all went ends and writes `false` too. Without the protocol, the first window that asks logs it once and the signal is left alone.
- No compositor here offers the Hyprland protocols, so their tests cover the missing-protocol path and their logic against fakes. Global shortcuts and the focus grab passed a hand check on Hyprland 0.57.2 on 2026-11-15.

Rules settled while building `crabshell-wayland` (Phase 13):

- Each output's description, make, model, physical size and transform come from `wl_output`, and its logical place and size from xdg-output, which sctk binds; without xdg-output the logical size is the turned mode over the whole scale. Headless wlroots outputs report make and model as `Unknown` and 0 mm, and Sway's `transform 90` reaches clients as 270.
- `fractional_scale` is the 120th that gives back both logical sides from the turned mode, cut or rounded, nearest the mode's width over the logical width; that estimate when none fits; and the whole scale outside 1/120 to 8, or without `wp_fractional_scale_v1` and `wp_viewporter`. Where two 120ths give the same logical size, as some small modes past scale 2 do, either may be read.
- `Event::OutputChanged` is sent only after a `done` that changed something, as Sway sends `done`s that change nothing.
- A popup configure of another size than asked limits its layout. Each `reposition` carries a new token, and a configure answering an older one leaves the limit alone. Without `xdg_wm_base` version 3 there is no reposition, so a resized popup keeps its first limit.
- A mask is cut to the size after the layout. A floating window's new mask goes before its settings' commit, a popup's asks for a frame. Headless Sway passes a click outside a toplevel's or popup's input region to the surface below it.
- `hyprland_surface_manager_v1` (hyprland-protocols v0.8.0, beside the other two) is bound at versions 1 to 2 the first time a window asks for anything but the defaults, and a surface gets its object then; without it, that is logged once, and version 1 has no visible regions, also logged once. The visible region is in buffer pixels, as the protocol says: grown by a logical pixel each way so curves' soft edges stay inside, cut to whole buffer pixels and to the buffer, and sent again on a new size or scale. An empty region is sent as none, which Hyprland reads as no hint. Hand-checked on Hyprland 0.57.2 at version 2.
- A panel reconfigures layer-shell only when a layer-shell setting changes. A change to its mask, blur, compositor opacity or visible mask alone is sent before the next frame, which commits it, and a floating window commits its toplevel only when its own settings change; a hint that sends nothing commits nothing.

Rules settled while building `crabshell-wayland` (Phase 14):

- One calloop `Timer` serves every config timer. After each flush it is armed at the earliest deadline, moved when that changes and removed when none runs. Deadlines are monotonic, so they pause while the machine sleeps. A hand-driven `EventLoop::dispatch` arms a timer made outside the loop only after its first wait.

Rules settled while building `crabshell-wayland` (Phase 15):

- After the flush, taking popups, closing, creating surfaces, updating toplevels, and the windows' layout and draw run in passes, at most 4 an iteration. A layout that writes `geometry` flushes, and another pass runs while that left a lock change, new popups, a window that wants to close, changed surface settings, or a configured window that needs a layout or can draw its damage now. A window waiting for its frame callback doesn't count, so an animation stays at one pass, and a feedback that never settles stops after the fourth pass and goes on at the next event, never by itself.
- `BTN_SIDE` and `BTN_BACK` are Back, and `BTN_EXTRA` and `BTN_FORWARD` are Forward. One scroll frame becomes one `Wheel` with both axes. Notches come from `axis_value120`, or `discrete` times 120 on older compositors. A frame with no source is `Wheel` when it has notches and `Continuous` otherwise. A frame with nothing in it, or a number that isn't finite, sends nothing.
- Pointer buttons, motion and scrolling and touch carry `wl_pointer`'s and `wl_touch`'s event times to the window; an enter carries none.
- `wp_cursor_shape_v1` sends every shape. On a version 1 device, `DndAsk` falls back to `ContextMenu` and `AllResize` to `Move`. The cursor is checked after every loop turn, and only a change is sent.
- `wl_touch` is bound through sctk when a seat has it. The first finger down is a motion and a left press on its surface, its motions move, its lift releases and leaves, and a cancel leaves without a click. Other fingers are ignored until it lifts. A down or lift sets the serial popups grab with and the held state `start_move` checks. Headless Sway has no virtual touch device, so the fake compositor tests touch.
- A touchscreen's finger goes to `Window::touch_at`, so a view whose `mouse_drag` is off still drags under it.
- Sway keeps sending a held button's motion to its surface outside it, with negative or too-large coordinates. A virtual pointer's finger swipe arrives with source `Finger` and `axis_stop` on both axes.

Rules settled while building `crabshell-wayland` (Phase 16):

- One calloop timer serves the GIFs. After each loop turn it is armed at `Renderer::next_image_frame` and removed when that is `None`; when it fires, it advances the GIFs and repaints each one's box through `Window::repaint_image`.

Rules settled while building `crabshell-wayland` (Phase 17):

- Before a pointer button, the window is told the seat keyboard's modifiers, and they reset when the keyboard leaves the shell. A touch doesn't tell them.
- A text area's text input is enabled with the `Multiline` content hint.

Rules settled while building `crabshell-wayland` (gaps run):

- An activation token is asked for with the seat and serial of the last button press, touch or key press on one of the shell's windows, that window's surface while it is still there, and the app id when there is one. An input more than 10 s old goes with no serial, since it more likely didn't cause the launch and its serial may have left the ring of recent serials the compositor checks. The token object is destroyed once `done` comes. Without the global, nothing is asked and programs start at once.
- `Platform::sync` sends `wl_display.sync` and returns a ticket. `Platform::synced(ticket)` turns true when its `done` arrives, after every event the compositor sent before. It never blocks, and the answer wakes the loop.
- A window that has never committed holds its first frame while its draw waits for pictures being decoded. It commits once they come in, or after 250 ms on a one-shot timer that is in the loop only while the window is held. A lock surface's first commit then locks with its picture, and a wallpaper never shows its background color alone. Later frames and other windows aren't held.

Rules settled while building `crabshell-wayland` (Phase 18):

- `ext_data_control_manager_v1` is bound at the first clipboard watch, with a device on one seat that moves to another when its seat goes. Without it, the clipboard is read only while a shell window has the keyboard, and a set takes the latest input's serial.
- A selection is read once per change: text first, else a PNG or JPEG while images are asked for. Text over 4 MiB and images over 8 MiB are dropped, a new selection drops a read still going, and an offer keeps 64 types but is a secret if any of its types is `x-kde-passwordManagerHint`. A secret is never read.
- `zwp_primary_selection_device_manager_v1` is bound at startup, with a device per seat, and a selection is offered with the serial of the release or key that made it. A new paste from either selection drops one still waiting for its program.
- A drag leaving its window calls `start_drag` with the held button's serial, on a version 3 manager only, and offers `application/x-crabshell-drag` after the text or URI types. Its source goes if its button goes first, which cancels it and lets go of the press.
- A drop reads `text/uri-list` first, at most 1 MiB, skipping blank and `#` lines, else text up to 4 MiB, one drop at a time. The accept follows the targets each loop turn, and an offer is finished only once accepted.

Rules settled while building `crabshell-wayland` (Phase 19):

- Until the shell runs alone, a panel with a positive exclusive zone asks for -1, so it sits over the old shell's bar without moving windows, and no session lock is asked for.

Rules settled while building `crabshell-wayland` (0.9 gap fixes):

- Captures share a session only with the captures that waited when it started, so a capture never gets a frame asked for before its own request, nor waits on a live session's next frame. A capture refreshed while its frame is on the way gets a session of its own. Captures take the source's whole frame and end their session with it. A frame's logical size is its output's logical size; for a window, its pixels divided by the largest output scale, which is wrong for a window on a smaller-scale output when scales are mixed.
- Each commit tells the window's screencopy views it drew them, its frame callback that they were presented, and a lost surface that they are off screen.
- Before a panel's layer surface is made, the panel is laid out at the size its settings ask for, with a side left to the compositor taken from the output's logical size, so a size read from the content's geometry is right in the first configure. A height of 0 that the content's geometry fills in is shown once it does.
- After a layout that changes a panel's own width or height, the panel takes that size at once and is laid out again, taking at most 4 new sizes, so 5 layouts. The frame drawn at the new size commits the new settings with it. A configure is a hint: each side the panel last sent as non-zero keeps that size, so a configure answering an older resize can't pull it back, and only a side sent as 0 takes the compositor's size. A size still changing after 5 layouts is logged once with the window's path, "a window's size still changed after 5 layouts", until it settles, and goes on at the next pass.
- A new size, from a configure, a popup's layout or a panel's resize, cuts the masks and the blur region again, and the frame drawn at that size commits them.
- Whenever `image_sources_changed` says an image's status waits, the platform has the renderer load each configured window's waiting images, drawn or not, at the window's scale; unconfigured windows (such as a new popup before its first configure) defer until they configure so no large file decodes at one pixel. After the draws and loads, a status that changed runs the reactive flush and one more layout/draw pass before the loop sleeps, so effects that read it both run and repaint in the iteration that loaded the picture.
- A lock's `refused` signal turns `true` when the compositor sends `finished` (refused, or ended while `locked` is true) or lacks ext-session-lock-v1, only while the config still wants it locked. It turns `false` once `locked` turns false. A lock that takes never writes it.
- `Platform::session_locked()` is `true` while any lock is `Asked` or `Locked` or has an `unlock_and_destroy` `wl_display.sync` still in flight, so the shell never claims unlocked before the compositor processes the unlock.

Rules settled while building `crabshell-wayland` (0.9.7, the workspace switch):

- Animations advance at frame callbacks: a dispatch that brought one moves the animation clock to that moment before the flush, so each frame draws the time the compositor asked for it. The animation timer is put off to a frame and a half after each such step and fires only when no callback comes, as for an animation that draws nothing; it leaves the loop when the animations end. This replaces Phase 8's timer that fired once a frame, which drifted against vblank and repeated a frame at each wrap.

Rules settled while building `crabshell-wayland` (0.11):

- `Platform::set_renderer(backend)` switches the renderer backend and returns the active backend (`RenderBackend::Cpu` when GPU rendering isn't compiled in or no adapter is available). Every shown surface is repainted whole only when the active backend actually changes. `Platform::snapshot` keeps its own CPU `Renderer::new()` as a reference renderer without initializing a second GPU device.

Rules settled while building `crabshell-wayland` (0.14):

- While a panel the pointer is over is being dragged, the seat's pointer gets a `zwp_relative_pointer_v1`, destroyed when the drag ends, so the protocol costs nothing otherwise. Without the manager, a drag logs once and the panel stays. Each pass tells every window its output's logical size, which keeps a dragged panel inside it.

Rules settled while building `crabshell-wayland` (0.15):

- A floating window fitted to its content is laid out at its asked size before its toplevel is created, so the first commit carries the fitted size and pinned limits that make Sway and Hyprland float it. After a layout that changes its content's size, its surface takes the new size at once, as a popup's does, so the frame drawn then is already that size, and its limits follow on the next pass. A configure's size on a fitted side is read as 0, leaving that side to the window.
- The app id is sent before the first commit and again when it changes.

Rules settled while building `crabshell-wayland` (0.15.1):

- A toplevel activation goes at the end of the turn, after the windows' commits, and waits while any of the shell's layer surfaces was last sent `KeyboardFocus::Exclusive`, so it follows the commit or destroy that lets go, on the same connection. Hyprland refuses a window the focus while an exclusive layer surface holds the keyboard (`rawWindowFocus`, 0.57.2) and, when that surface lets go, focuses the window that had it before. So on Sway too, an activation asked while such a window stays open waits for it to let go. Only the last activation asked waits, one for a window gone by then is dropped, and the wait needs no wakeup: the loop sends it in the turn the window lets go. Proven on the wire with the fake compositor.
- Hyprland's `zwlr_foreign_toplevel_handle_v1.activate` calls `activate(true)`, which ignores `misc:focus_on_activate` (checked in 0.41, 0.48 and 0.57.2), so `cx.toplevels().activate(id)` focuses a switcher's pick on Hyprland as on Sway and niri, with no Hyprland address.

Rules settled while building `crabshell-wayland` (0.16):

- The first `watch_toplevels` binds Hyprland's `hyprland_toplevel_mapping_manager_v1` version 1 where it is offered, before the toplevel manager, and asks it for each toplevel's window address as the toplevel is announced. The answer is kept as `0x` and lowercase hex, as Hyprland's IPC writes `address`, and a `failed` leaves it `None`. Each mapping handle is destroyed at its answer. Proven with the fake compositor, which offers the protocol's server side.
- The watch also hears the ids of the toplevels activated since the first watch, the last one first: a `done` that says `activated` moves its toplevel to the front, and a `closed` or `finished` takes it out. A window focused before the shell started is in it only once the compositor says it is activated, which every compositor does for the focused window when the manager is bound.
- Night light binds `zwlr_gamma_control_manager_v1` version 1 at startup and asks for an output's control only while a temperature is set, the shell is alone and the output is listed, an output announced later included. Each `gamma_size` from 1 to 65536 gets one memfd of red, green and blue ramps, each rising from 0 to that channel's share of white: Tanner Helland's black-body fit over its value at 6500 K. Another temperature sends the ramps again on the same controls, and `None` destroys them, which the protocol says restores the output's own. A `failed`, as while wlsunset holds the output, or a size past the cap is logged, and that control is destroyed and not asked for again until night light turns off and on.

## Services

v0.1 had four services in `crabshell-services`, and Phase 9 added six; the phases after it add Quickshell's others (see "Beyond v0.1"). Each one owns its connection, runs on the main thread, and hands out `ReadSignal`s plus a few methods. Every service is created on first use and shared by all bars, so two outputs never mean two connections.

| Service           | Signals and methods                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            | Source                                                                      | Crate                         |
| ----------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- | ----------------------------- |
| Workspaces        | `workspaces()` gives `Vec<Workspace>` with id, name, output, focused, visible, urgent. `focus_workspace(name)`, since Phase 12 `outputs()`, `dispatch(command)` and `on_event(kinds, handler)`, since 0.14 `occupied_workspaces()`, and since 0.16 `windows()`.                                                                                                                                                                                                                                                                                                                                                | Sway IPC at `$SWAYSOCK`                                                     | Own framing with `serde_json` |
| Hyprland          | `workspaces()`, `monitors()`, `toplevels()` with focus, each monitor's workspace and urgency. `focus_workspace(target)`, `dispatch(command)`, `on_event(handler)`, and since 0.14 `exec`, `exit`, `close_window`, `move_to_workspace`, `toggle_special_workspace`, `toggle_fullscreen` and `toggle_floating`, since 0.15 `focus_window`, and since 0.16 each window's `focus_history_id`, `workspaces_on`, `focus_relative_workspace`, `keyboard_layouts`, `next_keyboard_layout` and `set_keyboard_layout`.                                                                                                   | Hyprland's sockets in `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE/` | Own framing with `serde_json` |
| niri              | `workspaces()`, `windows()`, `keyboard_layouts()`, `overview_open()`. `focus_workspace(id)`, `focus_window(id)`, `action(json)`, `on_event(handler)`.                                                                                                                                                                                                                                                                                                                                                                                                                                                          | niri's socket at `$NIRI_SOCKET`                                             | Own framing with `serde_json` |
| Tray              | `items()` gives `Vec<TrayItem>` with id (bus name and path), app_id, title, status, category, icon_name, icon_pixmaps, attention_icon_name, icon_theme_path, tooltip, item_is_menu and menu. `activate`, `secondary_activate`, `scroll`, `menu()`, `open_menu`, `open_submenu`, `close_menu`, `menu_event`.                                                                                                                                                                                                                                                                                                    | StatusNotifierItem and `com.canonical.dbusmenu` on the session bus          | `zbus`                        |
| Audio             | `default_sink()` gives `Option<Sink>` with name, volume_percent, muted. `change_volume(percent)`, `toggle_mute()`. Since Phase 13 each node's and stream's `volumes` and `channels`, `set_sink_volumes`, `set_source_volumes`, `set_stream_volumes` and `peaks(target)`. Since Phase 18 `play_sound(path)`, and since 0.14 `spectrum(target, bands)`.                                                                                                                                                                                                                                                          | PulseAudio protocol, served by pipewire-pulse on PipeWire systems           | `libpulse-binding`            |
| Clock             | `clock(precision)` gives a `jiff::Zoned`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       | System time and time zone                                                   | `jiff`                        |
| UPower            | `devices()`, `display_device()` give `PowerDevice`s with kind, state, percent, present, times to empty and full, energy rate. `on_battery()`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                  | UPower on the system bus                                                    | `zbus`                        |
| Power profiles    | `active()`, `available()` give `PowerProfile`s, and `degradation()` why performance is held back. `set(profile)`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | power-profiles-daemon on the system bus                                     | `zbus`                        |
| Bluetooth         | `adapters()`, `devices()` with name, address, powered, discovering, state, connected, paired, trusted, battery. `set_powered`, `start_discovery`, `stop_discovery`, `connect`, `disconnect`, `pair`, `set_trusted`, `forget`. `cx.bluetooth_agent()` gives a `BluetoothAgent` whose `request()` is an `Option<PairingRequest>` with the device's path and what BlueZ wants; `answer_pin_code(code)`, `answer_passkey(n)`, `accept()`, `reject()`, `make_default()`.                                                                                                                                            | BlueZ on the system bus                                                     | `zbus`                        |
| Network           | `wifi_enabled()`, `connectivity()`, `devices()` with kind, state, connection, last failure, Wi-Fi mode and cable link, `wifi_networks()` with SSID, strength, secured, security, connected, `saved_connections()` with uuid, id, kind and settings. `set_wifi_enabled`, `scan`, `connect`, `disconnect`, `forget`, `clear_secrets`, and since Phase 19 `add_connection`, `update_connection` and `scanner()`, and each device's connection uuid, hardware and IPv4 address. Since 0.16 `active_connections()`, `vpn_active()`, `primary_interface()`, each saved connection's `ssid` and `set_radios_enabled`. | NetworkManager on the system bus                                            | `zbus`                        |
| PipeWire          | `nodes()`, `links()`, `link_groups()`, `screencasts()`, `node_links(node)`, and since 0.16 `sources_in_use()`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | PipeWire's native protocol on `pipewire-0`                                  | none                          |
| Media players     | `players()` gives `Player`s with status, track, artists, art, length, position and what each can do. `play_pause`, `next`, `previous`, `seek`, `set_position`, `set_volume`, `set_shuffle`, `set_loop`, `raise`, and since 0.16 `position(id)`.                                                                                                                                                                                                                                                                                                                                                                | MPRIS on the session bus                                                    | `zbus`                        |
| Notifications     | `list()`, the history, and `popups()`, the ones still showing. `dismiss`, `invoke`, `clear`, `on_closed(handler)`, and since 0.9 `on_notification(handler)`, `set_default_timeout`, `hold_popup`, `restart_popup`, `hide_popup` and `popup_time_left`.                                                                                                                                                                                                                                                                                                                                                         | The shell serves `org.freedesktop.Notifications` on the session bus         | `zbus`                        |
| Desktop entries   | `applications()` gives `DesktopEntry`s with name, comment, icon, exec, categories, keywords, actions, `no_display` and `dbus_activatable`. `lookup(app_id)`, `launch(id)`, `launch_action(id, action)`, `loaded()`, `search(query)`.                                                                                                                                                                                                                                                                                                                                                                           | `.desktop` files in the XDG data directories                                | `inotify`, `rustix`           |
| Programs          | `cx.process(command)` gives a `Process`: `running`, `exit_status`, `stdout`, `stderr`, `on_line`, `on_split`, `stopped`, `write`, `close_stdin`, `kill`, `restart`. `cx.exec_detached(command)`.                                                                                                                                                                                                                                                                                                                                                                                                               | Programs the shell starts                                                   | `rustix`                      |
| PAM               | `cx.pam(service)` gives a `Pam`: `state()` and `messages()`. `start(user)`, `respond(text)`, `abort()`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | libpam, a thread per attempt                                                | `nonstick`                    |
| greetd            | `state()` and `messages()`. `create_session(user)`, `respond(answer)`, `start_session(command, env)`, `cancel()`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              | greetd's socket at `$GREETD_SOCK`                                           | Own framing with `serde_json` |
| polkit agent      | `request()` gives an `Option<AuthRequest>` with the action, message, icon, identities, state, info and errors. `respond(text)`, `cancel()`, `pick_identity(name)`.                                                                                                                                                                                                                                                                                                                                                                                                                                             | polkit on the system bus, and its `polkit-agent-helper-1`                   | `zbus`                        |
| Files and sockets | `cx.file_view(path)` with `error()`, `cx.json_file(path, default)`, `cx.socket(path)` with `on_split`, `cx.socket_server(path)`, and since Phase 18 `cx.folder_view(path)` with `entries()` and `error()`.                                                                                                                                                                                                                                                                                                                                                                                                     | Files and Unix sockets                                                      | `inotify`, `serde_json`       |
| HTTP              | `cx.http_get(url)` gives an `Http`: `body`, `error`, `loading`, `refresh`, `stopped`, `max_size`, `timeout`. `cx.cover_art(url)` gives a picture's file.                                                                                                                                                                                                                                                                                                                                                                                                                                                       | The system's `curl`                                                         | none                          |
| logind            | `preparing_for_sleep()`. `delay_sleep_until(ready)`, `power_off`, `reboot`, `suspend`, `hibernate`, and since 0.16 `terminate_session`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | logind on the system bus                                                    | `zbus`                        |
| Brightness        | `devices()` gives `Backlight`s with name, brightness and max_brightness. `set(name, value)`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   | `/sys/class/backlight`, set through logind                                  | `inotify`, `zbus`             |
| System stats      | `cx.system_stats(period)` gives CPU use, memory, temperatures and disks, and since 0.16 `cx.gpu_stats(period)` each GPU's model, load, VRAM and temperature.                                                                                                                                                                                                                                                                                                                                                                                                                                                   | `/proc/stat`, `/proc/meminfo`, `/sys/class/hwmon`                           | none                          |
| Locale            | `cx.locale()` gives month and day names and `strftime`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        | glibc, through `locale -k LC_TIME`                                          | none                          |
| Weather           | `cx.weather(location, units)` gives the conditions now and hourly and daily forecasts.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         | Open-Meteo through the system's `curl`                                      | `serde_json`                  |
| System info       | `cx.system_info()` gives the OS, kernel, host, user, CPU, memory, boot time and package count, read once, and since 0.16 the user's face and the desktop.                                                                                                                                                                                                                                                                                                                                                                                                                                                      | os-release, `uname`, `/proc` and the package databases                      | `rustix`                      |

### Workspaces

- Write the IPC framing in-house. Each message is a 14-byte header (`i3-ipc`, a length, a type) plus JSON, about 150 lines of code, and owning it avoids pulling in another async runtime.
- On start, send `SUBSCRIBE` to `workspace` events, then `GET_WORKSPACES`, so no change between the two goes unseen. On every event, send `GET_WORKSPACES` again and replace the whole list. That is simpler than applying each event's changes and costs one small JSON reply.
- If the socket closes, set the list to empty and reconnect every 2 s. A first connect that fails, as with a stale `SWAYSOCK` under another compositor, logs once and never retries, so it never wakes the bar.
- Other wlroots compositors don't speak Sway IPC. Phase 12 added `ext-workspace-v1` through `cx.window_manager()`, and Hyprland's own IPC.

### Tray

- If nobody owns `org.kde.StatusNotifierWatcher` on the session bus, Crabshell takes the name and runs the watcher itself. Otherwise it uses the existing watcher.
- Crabshell registers itself as `org.kde.StatusNotifierHost-<pid>`.
- Items register with either a bus name or only an object path. Electron and Ayatana apps send only a path. Accept both, using the sender's unique name when only a path arrives and `/StatusNotifierItem` when only a name arrives.
- Read `Id`, `Title`, `Status`, `IconName`, `IconPixmap`, `IconThemePath`, `AttentionIconName`, `ToolTip`, `Menu` and `ItemIsMenu`. Re-read on `NewIcon`, `NewTitle`, `NewStatus` and `NewToolTip`.
- A left click calls `Activate(x, y)`, or opens the menu when `ItemIsMenu` is true. A right click opens the menu, and a middle click calls `SecondaryActivate`.
- To open a menu, call `AboutToShow`, then `GetLayout(0, -1, names)`, where `names` lists the seven properties a menu shows: `type`, `label`, `enabled`, `visible`, `toggle-type`, `toggle-state` and `children-display`. An empty list would also bring every entry's `icon-data`. Read it again on `LayoutUpdated` and `ItemsPropertiesUpdated`. A click sends `Event(id, "clicked", ...)`.
- `IconPixmap` is ARGB32 in network byte order. Convert it to premultiplied RGBA and pick the size closest to the icon size.
- When Crabshell owns the watcher, a reload restarts it, and items must register again. Most apps re-register when the watcher's name owner changes. Phase 4 checks this with real apps.

### Audio

- Run libpulse's threaded mainloop and subscribe to sink and server events.
- On a server event, read the default sink name, then that sink's info. `volume_percent` is the average across channels, with 100% equal to `PA_VOLUME_NORM`.
- `change_volume` clamps to 0-100%.
- If the server goes away, the signal becomes `None` and the service retries every 2 s for up to a minute after startup or after a working connection drops. Then it logs once and stops until the shell restarts.

### Clock

- `Precision::Second`, `Precision::Minute` or `Precision::Day`. Each tick computes the next boundary from wall-clock time, so drift never builds up; a day's is local midnight. Bars on every output share one clock per precision.
- Timers pause during suspend, so after resume the clock could show the wrong time for up to a minute. Listen for logind's `PrepareForSleep(false)` on the system bus and re-sync right away.
- Re-read the time zone when `org.freedesktop.timedate1` reports a `Timezone` change. Also re-read it on every tick: without timedated, as under OpenRC, nothing announces a changed `/etc/localtime`.

Rules settled while building `crabshell-services` (Phase 3, steps 1 to 3):

- `provide(cx, &handle)` runs once in `Shell::new`. It keeps the root `Owner` and a weak loop handle, never a `Cx` or a strong handle, so the loop and the compositor connection still go when the shell drops.
- Each service is its own services-map entry, starts on first use, and creates its signals under the root owner. Without `provide`, it warns once and hands out a still value under the caller's owner.
- One calloop futures executor runs every service's D-Bus futures. Nothing a service does at startup delays the first frame.
- Clock: the Unix timestamp is truncated to the precision, and a timer up to 50 ms early counts as on the boundary. A re-sync sets the signal and replaces the timer. logind and timedated are reached through match rules only, so nothing is bus-activated. With no system bus the clock logs once and keeps ticking. The system bus is reached 1 s after the first clock starts, so its connection stays off the first frame; a suspend before then leaves nothing to resync. A watcher that has just reached the system bus resyncs once, for a suspend whose resume came before its match rules.
- Clock: a day clock's boundaries are midnights in the zone read at each tick, through jiff's `start_of_day`, so on a day the clocks change it ticks after 23 or 25 hours. It resyncs with the others after `PrepareForSleep(false)` and a timedated zone change.
- Sway: `focus_workspace(name)` sends `workspace "<name>"`, with `"` written as `"'"'"` and `$` as `$$`. It refuses Sway's keywords, newlines, NUL, and a backslash before `"`, `'`, `;` or `,`. A call while disconnected is dropped.
- Sway: a frame over 4 MiB, a bad magic, or more than 4 MiB of unsent bytes drops the connection. Bad JSON is logged and skipped. An unchanged list isn't set again. `changed_at()` is when the event behind the current list was read.
- Audio: every libpulse call runs on the main thread under the mainloop lock. Callbacks only send plain data, tagged with a connection generation, over one calloop channel. libpulse connects with `NOAUTOSPAWN` on the loop's next turn.
- Audio: `volume_percent` is the channel average, rounded as pactl prints it. A volume or mute step builds on the last one sent until a read echoes it, another sink is read, or 250 ms pass, because pipewire-pulse answers a read right after a set with the old value.
- Tests give every `Config` field explicitly, so none reaches the real `SWAYSOCK` or audio server. Audio's connected path is tested against a fake server, and `#[ignore]` tests run it against a private pipewire-pulse.

Rules settled while building `crabshell-services` (Phase 4, steps 1 and 2):

- Tray: the shell queues for `org.kde.StatusNotifierWatcher` and takes over as the watcher when the bus hands it the name.
- Tray: zbus has no object server here, so the watcher's methods and properties, `Introspect` included, are answered by hand on the main thread. A call that expects no reply is still acted on.
- Tray: watcher signals count only as broadcasts while another program owns the watcher name. An item's signals count only from its current owner and object path.
- Tray: pixmaps are at most 512 px a side and 1 MiB per item in total, and the smallest are kept first.
- Tray: calls to apps and to another watcher time out after 25 s, on a timer of the loop's own that goes as soon as the call ends. zbus's `method_timeout` left its timer behind, which woke zbus's thread once, 25 s after every call. Calls the bus answers itself have no timeout. `Activate` is sent at (0, 0). `Event` sends data 0 and timestamp 0. A `Menu` of `/NO_DBUSMENU` means no menu.
- Tray: only one menu is open at a time. Its match rule exists only while it is open, and a failed read closes it. A menu keeps at most 1024 entries, and submenus are read as they open.

Rules settled while building `crabshell-services` (Phase 9):

- System daemons are followed by one driver: read whole when the daemon has an owner, kept up to date from its broadcasts, emptied when it leaves and read again when it returns. Only broadcasts from the daemon's current unique name count, since any program can aim a signal at the shell. A signal that arrives during a read marks it stale, and it reads again when done, so a change is never lost or overwritten. A signal that names an object without its properties, as UPower's `DeviceAdded`, reads everything again.
- A daemon that broadcasts much the shell doesn't read gets narrower match rules, so it never wakes the shell for it: BlueZ and NetworkManager take only ObjectManager signals and `PropertiesChanged` for the interfaces read. A change to a property nothing reads is applied without rebuilding the lists.
- zbus stops reading a connection while one message stream holds 64 unread messages, so nothing awaits inside a message loop, and a service's start awaits nothing per object.
- Caps apply when a list is shown, not when an object arrives, so one left out shows once there is room. Bluetooth shows connected and paired devices first. At most 4096 objects are kept, and a flood past that is logged and left out.
- UPower: the display device and every device from `EnumerateDevices`, at most 64. Times of 0 are unknown; a percent that isn't finite reads as 0.
- Power profiles: read from `net.hadess.PowerProfiles`, which every version of power-profiles-daemon still owns. A refused `set`, as polkit may refuse, is logged.
- Bluetooth: read with `GetManagedObjects` at `/`, keeping `Adapter1`, `Device1` and `Battery1`. A device's name is its `Alias`, else its `Name`, else its address. `Pair` and `Connect` may take 90 s, since BlueZ answers a pairing once the user confirmed it; other calls 25 s.
- Bluetooth: the first `cx.bluetooth_agent()` registers an `org.bluez.Agent1` at `/org/crabshell/BluetoothAgent` as `KeyboardDisplay`, on a connection of its own, and registers again whenever BlueZ gets a new owner. It asks to be the default agent only after `make_default`. Only the unique name that took the registration may call; others get `AccessDenied`.
- Bluetooth agent requests: one shows, and a new one answers the unanswered one `Canceled`. Codes to show are answered at once and show until BlueZ cancels them, and a passkey's typed count updates the same request. A PIN code is 1 to 16 letters and digits and a passkey at most 999999; any other answer is dropped and logged. BlueZ's `Cancel` answers the waiting call `Canceled`, and the root going answers it `Rejected` and unregisters. `Bluetooth::pair` goes out on the agent's connection, since BlueZ asks the agent of whoever called `Pair`; pairings others start reach the shell only after `make_default`.
- Network: read with `GetManagedObjects` at `/org/freedesktop`, leaving out loopback and unmanaged devices. One network per SSID and device, from its strongest access point, strongest first; hidden SSIDs are left out, and SSIDs are cut to 32 bytes and shown as lossy UTF-8 while `connect` sends the access point's own bytes. A password connection sends only the key and lets NetworkManager pick WPA2 or WPA3; without one, NetworkManager picks a saved connection, and an open network with none gets a new one. Enhanced Open counts as open. A password is never logged or kept.
- Media players: every `org.mpris.MediaPlayer2.*` name but playerctld, which mirrors another player, at most 32, in the order they appeared. The position is read when a player appears and when its status, rate or track changes, and taken from `Seeked`; until such a read answers, a new status or rate takes effect from where playback got to. A `PropertiesChanged` during a whole read marks it stale and reads again once it finishes, a failed initial read retries once the player emits a signal, and `Seeked` supersedes older position reads without cancelling a whole read. Nothing polls.
- A track without a title, or with only spaces, is named by the last part of its `xesam:url` when that is a `file://`, `http://` or `https://` URL, cut at `?` or `#` and percent-decoded as file managers show a file's name. The title stays `""` for another URL, or one with no file name.
- Notifications: the shell queues for `org.freedesktop.Notifications` and lets another daemon replace it, serving while it holds the name and keeping the history through a loss. It offers actions, body, icon-static and persistence. Tags in a body are taken out and entities decoded. A popup shows for its timeout, 5 s by default, and a critical one or one that never expires until dismissed; one loop timer exists only while a popup waits to expire. Summaries are cut to 1 KiB, bodies to 4 KiB and other strings to 256 bytes; at most 16 actions, 256 notifications and 8 MiB of pictures are kept.
- Notifications: on a reload the history, the popups with their time left, and the next id are saved under the `cx.session_state` key `crabshell::services`, and the next shell shows them again once a config asks for notifications, so apps' ids go on. A transient one whose time ran out goes, and pictures sent as pixels show the app's icon instead. Restored notifications keep to the same caps, and their expiries wait until the bus answers the name request, so a popup that expired during the swap is still told to its app. During a reload the new shell takes the name and asks the old one for what it got after its save, so no call is lost.
- Audio: sinks, sources and streams are read whole on each of their events. A failed read keeps the last list. A sink's monitor isn't listed as a source, but can be the default source. Setting a volume keeps the channels' balance. Peak meters came in Phase 13.

Rules settled while building `crabshell-services` (Phase 10):

- Programs run in a process group of their own, with their outputs through non-blocking pipes, so a script can open `/dev/stdout`. A program starts on the loop's next turn, so `on_line` and `with_stdin` set at once apply. Each output keeps up to 1 MiB in its signal, and nothing after a character that didn't fit; lines reach `on_line` past that, and a line over 1 MiB is dropped and logged. Input written before the start waits for it; `close_stdin` closes once everything written is sent; 4 MiB unread closes it at once.
- A program's end comes from a pidfd. What is left in its pipes is read then, up to 1 MiB each, as a program it started may hold them open and keep printing. A run reaped behind the shell's back ends with no status rather than spinning. A restart, `kill` or the context going sends `SIGTERM` to the group; a stopped run, and every `exec_detached` program, is reaped through a pidfd that leaves the loop once the child is gone. A panicking command stops the run before and is logged with where `cx.process` was called; the next change tries again.
- Programs the shell starts don't inherit the supervisor's socket variable or the shell's own glibc tunable.
- Sockets connect at once and never retry on their own. A refused write stops writing, but reading goes on to the end, which, like a reset, still passes on the last line. 4 MiB unwritten closes the socket. Lines read before the config closes or reconnects aren't passed on after. A socket closes with its context and never connects after.
- Files are read on the main thread, up to 16 MiB, as UTF-8. They are followed through inotify on their directory, or while it is missing the nearest directory above it, watched again when a directory on the way comes, goes or moves. A file is read again on a close after writing, a rename or a removal, and 50 ms after the first write to a file still open, not on a create, when nothing is written yet.
- That first write is heard through an `IN_MODIFY` watch on the file's own inode, added while a regular file is at the path and again whenever its name is made, renamed onto, written or removed. Directory watches leave writes to open files out, so a log beside a followed file wakes nothing. A file made and already written when its watch comes is read 50 ms on. The timer exists only while it waits, and a close or any other change reads the file first and ends it.
- A write goes through a new file renamed over the old, making the directory if it is missing, following a link and keeping the permissions.
- A JSON file writes only a value the config set, not the one it started from, and never writes back what it just read. The config's `Serialize`, `Deserialize` and `PartialEq` are caught: a panic is logged with the path, and the value and the file go on.
- One inotify instance per shell, in the loop only while a watch is alive.
- The kernel keeps one inotify mask per inode. Every directory takes one shared mask without `IN_MODIFY`, a followed file takes `IN_MODIFY` alone, and a link takes `IN_DONT_FOLLOW` with `IN_ATTRIB`, `IN_DELETE_SELF` and `IN_MOVE_SELF`. Only a regular file gets the file mask, so a directory's is never replaced. Removing a watch makes the kernel say so once, a wakeup when the last view of a file goes.
- Desktop entries come from `applications/` under `$XDG_DATA_HOME` and each of `$XDG_DATA_DIRS`, recursively, links followed and each directory read once. The first file with an ID decides it, even one left out for `Hidden`, its type or a missing `TryExec`. `NoDisplay` and `OnlyShowIn`/`NotShowIn` against `XDG_CURRENT_DESKTOP` set `no_display`. Localized keys follow `LC_ALL`, `LC_MESSAGES` and `LANG` in the spec's order. Exec is parsed by the spec's quoting rules with no shell: `%f %F %u %U` and the deprecated codes are dropped, `%i`, `%c` and `%k` expand, and an unknown code runs nothing. A line the rules refuse is split as GLib's `g_shell_parse_argv` splits it: by sh's quotes and backslashes, with nothing expanded and `#` starting a comment at the start of a word. This is logged once per entry. A line both refuse, such as one with an open quote or a trailing backslash, runs nothing. A `Terminal` entry runs in `xdg-terminal-exec`.
- An entry with `DBusActivatable=true` is started with `org.freedesktop.Application.Activate`, or `ActivateAction` with no parameter for an action, with the activation token in the platform data when there is one. The call goes to the path the spec derives from the ID, over a session-bus connection made for the call, and has 25 s to answer. A refusal runs `Exec` instead: `ServiceUnknown` or `NameHasNoOwner` from the bus, `UnknownObject` or `UnknownMethod` from the app, an ID that isn't a well-known bus name, or no session bus. Any other error, a timeout included, is logged and runs nothing, since the app may have started and a second would open two windows. With no `Exec`, nothing starts, and that is logged. `Open` waits for a launch that passes files.
- A launch waits for its activation token at most 100 ms, on a timer that is in the loop only while it waits, and a token that comes later is dropped. `Exec` gets the token in `XDG_ACTIVATION_TOKEN` and `DESKTOP_STARTUP_ID`, and `Activate` and `ActivateAction` get it as `activation-token` and `desktop-startup-id` in the platform data. A program the shell starts never inherits the token the shell itself was started with, unless the command sets one. A launch still waiting when the shell exits, through `cx.exit`, a signal or a reload, starts without a token, except a D-Bus activation, whose call doesn't finish before the exit. If the wait's timer can't be added, the program starts at once without a token.
- The list is read on the loop's next turn after the first call, and again once the files have been still for 100 ms after a change to an entry, a directory or a link; the timer exists only after a change. Files over 64 KiB, lines over 4 KiB, more than 10,000 entries and anything but regular files are left out. `lookup` tries the ID, then the ID ignoring case, then `StartupWMClass`, then the ID's last dotted part.
- Each link on the way to an `applications` directory, and on the way to what each link names, at most 40, is watched itself with `IN_DONT_FOLLOW`, `IN_ATTRIB`, `IN_DELETE_SELF` and `IN_MOVE_SELF`, never the directory that holds it, which may be `$HOME`. A link renamed over it, as NixOS swaps profiles, takes its last name. That reads the list again, and the new read watches the new link.

Rules settled while building `crabshell-services` (Phase 11):

- greetd: one connection, made at the first request and again after one is lost, with one request in flight, as greetd-ipc(7) has it. A message is its length as a native-endian `u32`, then JSON, at most 64 KiB; texts are cut to 4 KiB and the last 64 informative messages kept. Informative and error messages are acknowledged at once, and an error on a create or an answer cancels the attempt. A new session cancels the one greetd holds first, and replies to an attempt a queued cancel ends show nothing.
- `respond` goes only while greetd asks and `start_session` only once authenticated; otherwise they are dropped and logged. greetd joins a session's command with spaces and runs it with sh(1), so `start_session` documents that an entry with spaces needs its own quotes rather than quoting it. An answer is written into one buffer, zeroed once sent, and never logged.
- PAM: each attempt runs `pam_authenticate` on a thread of its own through `nonstick`, and its channel is in the loop only while it runs. A success also runs the account step, where `pam_faillock` forgets past failures; its refusal is only logged. An abort, a second start or the asking context going refuses the waiting question, which ends the thread; under `pam_faillock` that counts as a failed login.
- PAM has no cancel, so an aborted attempt turns idle at once and its result is dropped, but its thread stays inside PAM until the module returns. A start meanwhile shows `Busy` and begins once that thread has returned, so two transactions never run side by side. `start(None)` finds the user by uid through NSS.
- PAM's auth error is `Failure`, and the rest is an `Error` with a kind: `StartFailed` when the transaction can't start, a name holds a NUL, or NSS doesn't know the shell's user, `InternalError` when the shell's own conversation refuses an answer or an attempt ends without a result, and `TryAuthFailed` otherwise. Texts are cut to 4 KiB and the last 64 messages kept, and an answer with a NUL is refused before libpam. Answers are zeroed once handed on, except the copy nonstick makes for libpam.
- polkit: the first `cx.polkit_agent()` registers as `unix-session` from `XDG_SESSION_ID`, else `unix-process`, at `/org/crabshell/PolkitAgent`, and again whenever polkit's name gets a new owner; a refusal is logged. Only the unique name that took the registration may call; others get `AccessDenied`. One request shows and 8 wait; past that, or with a bad cookie or no known user, polkit gets `Failed`.
- polkit: each try runs `polkit-agent-helper-1` as the first identity, the session's user first, with the cookie on its input and a line per prompt or message. Identities are the `unix-user`s polkit names, found by uid through NSS on a thread of their own, so users from LDAP or systemd-homed count and a slow lookup never holds up the shell. A request waits at most 3 s for their names and goes on with those found, or answers `Failed` with none. Requests being looked up count toward the 8 that may wait, and with 4 lookups NSS never answered still alive, a new request answers `Failed` at once.
- The agent connects to `/run/polkit/agent-helper.socket` first, where polkit 127 and later start the helper as root, and sends the user's name before the cookie. Only when nothing listens there does it spawn the first helper that exists of `/usr/lib/polkit-1/polkit-agent-helper-1`, `/usr/libexec/polkit-agent-helper-1`, `/usr/libexec/polkit-1/polkit-agent-helper-1` and NixOS's `/run/wrappers/bin/polkit-agent-helper-1`, logging why if the socket is there but refuses.
- `SUCCESS` answers polkit with an empty return; after 3 failures it gets `Failed`, and a helper that can't start answers `Failed` at once. Answers with a line break or NUL are refused, and a cancel kills the helper. Texts are cut to 4 KiB, with at most 64 identities.
- No test reaches a real account: PAM's tests run a scripted backend, and the one libpam test uses `other` and skips unless it is `pam_deny` only. polkit's run on a private bus with a fake helper, and greetd's against a fake socket. Two ignored tests reach a real polkit and a real greetd, and do nothing unless their test passwords are set; they are for a throwaway container with a test user.

Rules settled while building `crabshell-services` (Phase 12):

- Sway: the connection subscribes to `workspace`, to `output` from the first `outputs()`, and to each kind a handler asks for, never to the rest. Sway has no unsubscribe, so an event of a kind only a gone handler wanted makes the service connect again with what is still wanted, once Sway answered every request sent, since it drops a client that hangs up with requests unread. The lists stay until the new ones arrive; an event never subscribed to changes nothing.
- Sway: `GET_OUTPUTS` is sent again once per read that held an output or workspace event. An output without `active` or `rect`, as a VR headset, shows as inactive, and one without a scale reads 1. A bad list is logged and the last one kept.
- Sway: handlers run after the read, with nothing borrowed, in the order given, and an event must be UTF-8 JSON within the 4 MiB cap. A handler that panics is logged with where `on_event` was called and taken away. `dispatch` sends the text as written; over 4 MiB or while disconnected it is logged and dropped. The services' Sway tests also run against a private headless Sway, ignored by default.
- Hyprland: the event socket opens first, then `j/workspaces`, `j/monitors`, `j/clients` and `j/activewindow` are read. Each request has a connection of its own, goes in one write with its writing then shut down, and ends when Hyprland closes it. At most 8 requests are out at once, under Hyprland's listen backlog of 10, and the rest queue in order, at most 64 dispatches of them. Connects never wait: while the backlog is full, a request waits at the head of the queue for one of the shell's requests to end, for a new one to be made, or, with none of the shell's out, for a one-shot timer that exists only while it waits: 100 ms, twice as long after each try that fails, up to 2 s, and 100 ms again once a send gets out. A Unix socket whose connect found the backlog full is unconnected, and Linux reports it writable and hung up at once, so its readiness can't be waited on. On the event socket a full backlog counts as unreachable.
- Hyprland: an event reads again the lists it can change, a burst read at once reads each list once, and an event during a read reads once more after it. `activewindow` reads the windows too, since a class change comes only that way. Both versions of an event count, for a Hyprland without the v2. The lists show once every read a burst of events started is answered, so a frame doesn't mix one event's new lists with old ones; a list read again for a later event holds nothing back.
- Hyprland: without the signature or `XDG_RUNTIME_DIR`, or with the event socket missing, the lists stay empty, that is logged once, and nothing retries. When the event socket closes while its file is still there, the shell connects once again and reads every list, keeping the old ones meanwhile, and urgency ends for the window the first focused-window read names and for each window the first window list lacks; one that closes before any event came, or whose file is gone, empties the lists for good.
- Hyprland: `j/status` is read once, at the first `focus_workspace`. A `configProvider` of `lua` means a switch is `hl.dsp.focus({ workspace = "…" })`, with backslash and quote escaped and control characters written as `\ddd`; `hyprlang`, or `unknown request` from Hyprland before 0.55, means `workspace …`. Any other reply is logged and read as the old syntax. Switches wait for the answer, at most 64, and go if it can't be asked.
- Hyprland: workspace references match by id when both have one, otherwise by the `address` 0.57 added, and named workspaces sort first. A shown special workspace is active, and focused on the focused monitor. `fullscreen` is a flag in older Hyprland and a mode later, where 2 is fullscreen and 1 maximized. Hyprland 0.42 and later are supported; on 0.41 and older, from 2024, a maximized window counts as fullscreen. Urgency comes only from `urgent` events and ends on that window's `activewindowv2` or `closewindow`.
- Hyprland: a reply over 8 MiB, or one that isn't JSON, is logged and the last list kept, and an entry that doesn't parse is left out. Texts are cut to 4 KiB at a character, at most 4096 entries per list and 4096 urgent windows are kept, and event lines past 1 MiB are dropped. A dispatch over 8 KiB isn't sent, and any reply but `ok` is logged. Handlers run after the event's reads are sent, with nothing borrowed, inside `catch_unwind`, and one that panics is logged and not called again.
- Hyprland asks for the current submap on first use and after reconnect. A `submap` event takes precedence over an earlier reply. Older versions may only report changes.
- Hyprland is tested against a fake Hyprland built from its docs and its BSD-3 source; on 2026-11-15 its IPC also passed a hand check on Hyprland 0.57.2 with a Lua config.

Rules settled while building `crabshell-services` (Phase 13):

- A service reads a signal's old value untracked before it sets it, and runs `on_closed` handlers untracked, so an effect that calls a service never runs again for what the service shows. A D-Bus daemon's watch ends as soon as the root owner goes, not at its next message, and clears what it held.
- Tray: `Category` is read with the rest. A missing one is `ApplicationStatus`; an unknown one is logged at debug and read as `ApplicationStatus`.
- Power profiles: `PerformanceDegraded` that is `""` or missing is `None`; a value the daemon's docs don't name is `Other`, logged at debug.
- Bluetooth: `PowerState` is read beside `Powered`; without it, or with a value BlueZ's docs don't list, the state comes from `Powered`. A `connect` or `disconnect` shows Connecting or Disconnecting until BlueZ answers that call or `Connected` changes to where it was headed. A newer call replaces the state, an older call's answer then changes nothing, and BlueZ leaving ends them all.
- Notifications: `on_closed` handlers run after the lists change, in the order given, with nothing borrowed, inside `catch_unwind`; one that panics is logged with where `on_closed` was called and removed. A dismiss, a clear or an action of a non-resident notification is `Dismissed`, `CloseNotification` is `CloseRequested`, and a transient popup timing out or the oldest leaving a full history is `Expired`. A popup that isn't transient and times out closes nothing.
- Network: NM's states map as 100 `Connected`, 40 to 90 `Connecting`, 110 `Disconnecting`, 30 and 120 `Disconnected`, anything else `Unavailable`. A failure's reason comes from `StateReason` in state 120 (7 `NoSecrets`, 8 `WifiClientDisconnected`, 9 and 10 `WifiClientFailed`, 11 `WifiAuthTimeout`, 53 `WifiNetworkLost`, else `Unknown`) and is kept until the device enters states 40 to 100; a whole re-read forgets it. Security is the strongest key management an access point offers: Suite-B 192, SAE, PSK, 802.1X on RSN, then PSK and 802.1X on WPA, then OWE; the privacy bit alone is `Wep`, and nothing is `Open`. A cable's link is the carrier bit of `InterfaceFlags`, else `Carrier`.
- Network: saved connections are read only from the first `saved_connections()`, over a bus connection of their own with two match rules, and read again whole on each Settings signal or `Updated`. The first 256 by number are read, a reply over 64 KiB is left out, and at most 1 MiB of memory is kept, counted as what the JSON holds, names included; past that a connection is listed with `settings: null`. A byte array is an array of numbers, a dictionary an object with non-string keys written as their JSON, a structure an array, and a file descriptor or NaN `null`. Secrets are never asked for. Settings written back are typed as nm-settings-dbus(5) documents them, and a value of another shape is refused by its property's name, with nothing sent.
- I/O: a marker may be several bytes and is found across reads; `""` hands over each read, keeping a character a read cut. Lines go to the handler one at a time, with nothing borrowed; one that sets another marker has everything after its own line split at it, and a marker set outside a handler splits what waits on the loop's next turn. A program's lines split at a newline until a handler says otherwise. A line over 1 MiB is dropped, counting only bytes known to belong to it.
- I/O: a file is checked with stat, opened without waiting and checked again, so a pipe, a directory or a device reads as `NotAFile` and never blocks the shell.
- I/O: a socket server listens at once, without making directories. It replaces a socket file nothing listens on and leaves alone, logged, a live socket, a file that isn't a socket or a link. At most 64 connections are open; one past that is closed at once and logged. Each connection's context goes on the loop's turn after it ends.
- A client that only stops sending has its last line passed on, and its connection stays open for the reply until the config closes it, a write fails, or 5 s pass. One that hangs up ends it at once. An accept error that leaves a client waiting rests the listener for 1 s.
- Stopping closes the listener and every connection, and removes the socket file only if its device and inode are the ones the server made. The file gets the umask's permissions, so keep it under `$XDG_RUNTIME_DIR`.
- Audio: per-channel volumes are rounded as `volume_percent` is, at most `PA_CHANNELS_MAX` channels, and a short channel map is padded with `Unknown`. A per-channel setter needs one percent per channel, each at most 100, or sends nothing.
- Audio: a peak meter is a record stream with `PEAK_DETECT`, 32-bit floats at 25 a second, one frame per fragment, in the target's channel map: a sink through its monitor, a source itself, a stream through its sink's monitor kept to that stream. The target is a memo, so a sink's volume or mute changing doesn't reopen it.
- A meter opens once its target is listed and closes when its context goes, its target changes or leaves, or the connection drops. A sink's or stream's meter is corked, showing zeros, while its sink isn't running or its stream is paused; a source's meter keeps recording. Peaks are each channel's loudest sample since the last read, at most 1, NaN as 0, and set only when they change.

Rules settled while building `crabshell-services` (Phase 17):

- `cx.notifications().set_body_markup(true)` makes the server list `body-markup` and `body-hyperlinks` in `GetCapabilities`, so programs send the spec's markup, and keeps each body as sent, for `Text::rich(parse_markup(&body))`. It is off by default, and then tags are taken out and entities decoded. `body-images` is never listed, since an `img` shows its alt text. A change applies to notifications that arrive after it.
- With markup on, a body is cut at 4 KiB as before, and a tag or entity the cut splits is dropped, so a half tag doesn't show as text.

Rules settled while building `crabshell-services` (Phase 18):

- HTTP: curl runs with `-q` first, `--globoff`, `--proto =http,https` for the URL and each redirect, at most 5 redirects, `--fail`, `--max-time` and `--max-filesize`, with the URL as one argument. The shell counts the bytes too, stops curl past the cap, and stops every running curl before it exits.
- Cover art: a file is named by the URL's FNV-1a hash and the format its first bytes show, downloaded to a part file and renamed once whole. The cache is trimmed after each download, oldest first, to 64 MiB and 200 files. It must be the user's own directory, not a link; a wider one is tightened to `0700`, and anything else shows no remote art.
- logind: one match rule, for `PrepareForSleep` only. A delay's inhibitor belongs to its effect, so the context going or a panic in `ready` lets it go, and one that arrives from a logind that restarted is closed and the new one asked. A refused inhibitor waits for the next resume.
- Brightness: at most 32 backlights, listed once, each value read at most 64 bytes. Each one's `actual_brightness` is watched for `IN_MODIFY`, which the kernel sends for program writes and the firmware's changes alike.
- niri: one connection sends `"EventStream"` and keeps the lists as niri-ipc's `EventStreamState` does. Unknown events are skipped. A stream that closes is opened once more, and lost for good if it closes again before an event past niri's opening state, or on a line over 1 MiB. Texts are cut to 4 KiB and lists to 4096. Each action is one JSON line on a connection of its own, at most 8 KiB and 64 waiting. niri is GPL, so its IPC was read as a spec only and the tests use a fake niri.
- Folders are watched with the shared directory mask, so a write shows once its file is closed. A folder reached through a link isn't followed when its target is removed and made again, as with a file.
- Stats are read on one thread, started with the first sampler and ended with the last, since an NVMe sensor can take 100 ms to answer. A tick while a read runs is skipped, and a panic there is logged and gives an empty sample. They read regular files only, 64 KiB each, and count guest time in user time. Sensors are synced against `/sys/class/hwmon` on each sample (keeping cached labels on unchanged sensors and discovering hot-added chips or sensors on awake chips), and a chip whose `runtime_status` is `suspended` isn't read, so a sleeping GPU stays asleep.
- The same worker samples up to 256 interfaces from `/proc/net/dev` and up to 32 DRM cards from sysfs. It skips GPU reads unless the card is active. Before Linux 6.13, AMD GPU load is only read when runtime suspend is disabled. The default sampler runs no GPU tools.
- Disks: the same worker reads `/proc/self/mountinfo`, at most 64 KiB, dropping a line the cap cuts, and keeps mounts whose source is a `/dev` node, except `squashfs` and `erofs` images. That leaves out pseudo filesystems (proc, sysfs, tmpfs, overlay), snaps, network mounts and ZFS datasets. Mounts that share a device number, as bind mounts and one btrfs volume's subvolumes do, are one entry at the shortest mount point. At most 64 are listed, in mount point order, each through `statvfs`. One that fails is skipped and logged once, and one with no blocks is skipped. A hung device blocks the stats thread, not the loop.
- Locale: one `locale -k LC_TIME` run with `LC_ALL` set, on a thread, its output capped at 64 KiB.
- Sound: WAV is parsed in-house, PCM U8, S16, S24, S32 and F32, 1 to 8 channels, up to 16 MiB, unknown chunks skipped. A stream plays with `media.role` `event` and goes once drained.

Rules settled while building `crabshell-services` (Phase 19):

- PipeWire: one connection says hello as core version 3, asks for the registry and binds each link for its state and each node (version 3) for `Node::Info` property updates (such as `node.description` changes after discovery). The graph shows once a sync after the last bind is answered. A proxy id is one PipeWire gave back with `RemoveId`, else the next. A message over 1 MiB, or 1 MiB unsent, drops the connection for good; at most 4096 nodes and links and 4 KiB texts; a closed connection is opened once more, as niri's is. In-process it costs about 1.5 MiB, against libpulse's 2.3.
- Network: settings are typed as nm-settings-dbus(5) says, numbers widened where NetworkManager converts and exact inside arrays of objects, and never logged. Scanners share one timer that exists only while one lives; a scan refused as too soon is logged at debug. A device's IPv4 address is the first in its `Ip4Config`'s `AddressData`.
- Screen reader: `org.a11y.Status` is followed once the first frame shows, and read only while `org.a11y.Bus` has an owner, so the launcher is never started. `AT_SPI_BUS_ADDRESS` names the bus when set. `Accessible`, `Application`, `Component`, `Action`, `Text` (including character/range bounds, point hit-testing, caret and selection updates), `EditableText` (on writable fields, refusing clipboard actions that need a Wayland input serial), `Value`, an empty `Cache.GetItems` and `Peer.Ping` are answered by hand, reading the live tree; the registry pings each application when a client leaves and drops one that errs. A failed join is logged and tried again at the next status change.
- Reload: the polkit agent, socket servers and global shortcuts start once the shell runs alone, and a polkit refusal right then is tried once more after 500 ms. The new shell takes `org.freedesktop.Notifications` with replacement, holds up to 256 calls, and asks the old one by `dev.crabshell.Handoff.Take`, answered once, only to the name's new owner, within 16 MiB and 2 s. After answering, the old shell still saves itself as the owner until the name moves again.

Rules settled while building `crabshell-services` (0.9 gap fixes):

- Notifications: `Timeout::Default` is 5 s until `set_default_timeout`, which applies to popups that arrive or are replaced after it; those showing keep their countdown. A timeout too long for the clock to hold shows until dismissed.
- Notifications: `hold_popup` stops a popup's countdown, and no timer runs for a held popup. A popup replaced while held stays held with its whole timeout. A reload resumes held popups with the time they had left, and saves each popup's whole timeout beside it. A handoff without the whole timeouts keeps its history and counts each popup's time left as whole, so one missing list never drops the rest.
- Notifications: `hide_popup` ends a popup as expiry does: it stays in the history unless transient, and only a transient one's app and `on_closed` hear `Expired`.
- Notifications: `on_notification` handlers run on the main thread, untracked and with nothing borrowed, before the popups change; one that panics is logged with where it was given and removed.
- Notifications: `popup_time_left` isn't a signal; a countdown bar reads it in a binding that `cx.frames` ticks while the popup counts and isn't held. It is `None` for a popup that never expires, has a zero timeout or isn't showing.
- Desktop entries: `DesktopEntry::command` is what `launch` runs, split and expanded once when the list is read, by the same function `launch` uses. An `Exec` the spec's quoting refuses is split as a POSIX shell would, with no `$` or glob expansion, as GLib does; one that still makes no sense gives `[]`. The launch logs a refused `Exec`, not the read.
- `restart_popup` gives a popup its whole timeout from now, as a replacement does. A held one stays held with its whole timeout left. A reload keeps the restarted time left.

Rules settled while building `crabshell-services` (0.12 fixes):

- Clock: each context that asks for a precision counts as one user until it goes. The clock's signal lives under its own child of the root, and when the last user goes its timer leaves the loop and the signal is disposed, so a seconds clock a closed panel asked for wakes nothing. A clock asked for again starts afresh. The system bus watcher starts once per shell.
- Audio: a sink's or stream's meter has a record stream only while its sink runs and its stream plays, and shows zeros with none otherwise; this replaces Phase 13's corking. pipewire-pulse never finishes making a stream on a suspended sink, and `pa_stream_disconnect` needs the channel the server's reply gives, so such a stream could only wait for the server to fail it about 30 s later. A stream the server ended is opened again the next time its target plays after a pause, not on every event.

Rules settled while building `crabshell-services` (0.14):

- System info: one thread reads everything once, at the first `cx.system_info()`, since NSS may ask the network for the user and a package database can be megabytes; the answer wakes the loop once. os-release is `/etc/os-release`, else `/usr/lib/os-release`, unquoted as os-release(5) says, with `Linux`, `Linux` and `linux` for a missing `NAME`, `PRETTY_NAME` and `ID`. os-release, cpuinfo and meminfo are read to 64 KiB, `/proc/stat` to 1 MiB, each text is cut to 256 bytes, and only regular files are opened.
- Packages are counted from the first database found: pacman's `var/lib/pacman/local` directories, dpkg's `Status: install ok installed` lines, portage's `var/db/pkg/*/*` directories (a `-MERGING-` one skipped), apk's `P:` lines and xbps's `<string>installed</string>` lines. A database file is read to 64 MiB and a directory to 100000 entries, logged when cut.
- Weather: a forecast is fetched on the loop's next turn after its first caller, then every 30 minutes while a caller's context lives; the last context going removes its timer, stops its curl and disposes its signal. A failed fetch keeps the forecast, sets `error` and tries again after 1 minute, doubling to 30. A place name is looked up once, its first result kept. Coordinates out of range, or a name under 2 or over 256 bytes, are refused without a fetch.
- Weather: the forecast asks for `timezone=auto`, so times are the place's own, civil and without a zone, and `forecast_days=7` and `forecast_hours=24`, with `temperature_unit=fahrenheit` and `wind_speed_unit=mph` for `Imperial`, and `wind_speed_unit=ms` for `MetricMs` (0.16). A reply over 1 MiB, or a geocoding reply over 64 KiB, is dropped; at most 384 hours and 16 days are kept, an entry missing a value it needs is left out, and a place name is cut to 256 bytes. The last good reply is kept in `$XDG_CACHE_HOME/crabshell/weather-<FNV-1a of location and units>.json`, made `0600` first and written whole through a rename, read as a regular file only; a cache under 30 minutes old makes a restart wait out its age before fetching, so a reload doesn't fetch.
- Hyprland: the typed commands wait for `j/status` as `focus_workspace` does, sharing its queue of 64. Under Lua they are `hl.dsp.exec_cmd(c)`, `hl.dsp.exit()`, `hl.dsp.window.close()`, `hl.dsp.window.move({ workspace = t })`, `hl.dsp.workspace.toggle_special(n)` (no argument for `special:special`), `hl.dsp.window.fullscreen({ mode = "fullscreen", action = "toggle" })` and `hl.dsp.window.float({ action = "toggle" })`, checked against Hyprland's `LuaBindingsDispatchers.cpp` and its wiki, with each argument a Lua string. In hyprlang they are `exec`, `exit`, `killactive`, `movetoworkspace`, `togglespecialworkspace`, `fullscreen 0` and `togglefloating`; an argument there goes unquoted, so a control character, or whitespace in anything but `exec`'s command, is logged and not sent.
- Audio: a spectrum meter is a meter whose record stream is mono 32-bit floats at 24000 Hz in fragments of 600 frames, 40 readings a second, without `PEAK_DETECT`. It opens and closes as a peak meter does: only while its sink runs and its stream plays.
- Audio: each spectrum reading windows the last 2048 samples with Hann and runs a radix-2 real FFT on the main thread, under 0.1 ms for 64 bands. A band is its loudest bin, or the bin nearest its middle when narrower than a bin. A level rises half the way to a louder reading and falls by 1/24 a reading.
- Audio: a quiet spectrum keeps its levels and falls on one service timer at 40 a second, which goes once every quiet spectrum is at 0. A spectrum whose target goes, or whose stream the server ended, shows 0 at once.
- Audio: a spectrum sample that isn't a finite number counts as silence, logged once per shell. Only the last 2048 samples are kept, however many arrive.

Rules settled while building `crabshell-services` (0.16):

- Sway: `windows()` reads `GET_TREE` at its first call and again after each window event whose change is `new`, `close`, `move`, `title`, `fullscreen_mode` or `floating` and each workspace `rename` or `move`, one read for the events read together. Focus, urgency and marks move nothing, so they read nothing. A resize or a layout change sends no event, so a rectangle can be stale until the next event that reads the tree. A window is a node with `shell`; its rectangle is `rect` moved by `window_rect`, without borders and title bar. An X11 window's app id is its `class`. Titles and app ids are cut to 4 KiB, and past 4096 windows the rest are left out. A dropped connection empties the list, as it does the workspaces.
- Hyprland: `focus_history_id` is `focusHistoryID` from `j/clients`, read again after each event that reads the clients, `activewindow` among them, and `None` for its -1 or where it is missing. `hidden` is the window's `hidden`, `false` where it is missing, and `togglegroup`, `moveintogroup` and `moveoutofgroup` read the clients again; switching a group's tab focuses it, which reads them as `activewindow`.
- Hyprland: `j/devices` is read at the first `keyboard_layouts()`, after a reconnect, and on each `activelayout` and `configreloaded` event; a read still queued is dropped for the new one, and only the latest read's reply shows. The main keyboard is the one marked `main`, else the first. A bare `none` index, which Hyprland writes for a keyboard without a keymap, reads as no index; a reply that isn't JSON is logged and the last layouts kept. At most 32 layouts are kept. A layout switch is the request `switchxkblayout current next` or `… current <index>`, not a dispatch, so it reads the same under Lua; it shares the dispatches' queue of 64, and any reply but `ok` is logged.
- GPU stats: a `cx.gpu_stats` sampler shares the stats' worker and reads `/sys/class/drm`. A card's model is looked up once per sampler: NVIDIA's `/proc/driver/nvidia/gpus/<PCI address>/information` `Model:` line, else amdgpu's `device/product_name`, else the PCI id database at `/usr/share/hwdata/pci.ids` or `/usr/share/misc/pci.ids`, read as a regular file up to 8 MiB. Its temperature is `temp1_input` of the first chip under `device/hwmon`, read only while the card is active.
- GPU stats: with NVIDIA's driver loaded, so `/proc/driver/nvidia/gpus` exists, the first `cx.gpu_stats` starts `nvidia-smi --query-gpu=pci.bus_id,name,utilization.gpu,memory.used,memory.total,temperature.gpu --format=csv,noheader,nounits -lms <its period>` in its own process group. Later ones share it at that period, and the last one going sends the group SIGTERM and reaps it through a pidfd. Its output is a non-blocking pipe only the stats' worker reads, at each GPU sample, so its lines wake nothing; a line goes to the card with its PCI address, and a sysfs reading wins over it. `[N/A]` is `None`, a line that doesn't parse is logged once, an unfinished line over 64 KiB is dropped, and 32 GPUs are kept. A failed start is logged once and the cards show only their model; once it exits, its readings are `None` and it isn't restarted. If the shell dies, its next write ends it with SIGPIPE.
- Stats: `cpu_temp` is the first of k10temp's or zenpower's `Tdie`, then their `Tctl`, coretemp's `Package id 0` and `cpu_thermal temp1`, by the name `temperatures` gives, so it shares their 64-sensor cap and leaves a sleeping chip unread. Tdie comes first because Tctl may carry an offset of up to 27 °C on early Ryzen and Threadripper parts.
- Hyprland: `focus_relative_workspace(delta)` is `focus_workspace("e+<delta>")` or `"e-<delta>"`, so it waits for `j/status` as the other typed commands do.

Rules settled while building the `Tray` widget (Phase 4, step 5):

- `Tray::new()` takes `icon_size` (16 by default) and `menu_style`, the menu popup's style (light text on dark gray by default). Both take a value or a closure.
- It is built from `crabshell-ui`'s widgets. `cx.tray()` needs a context, which a keyed child's view gets, so the tray is one such child holding a row of the items. `Prop::shared` lets one property feed many widgets.
- A click opens the menu popup at once, so it grabs the pointer with the click's serial. The popup is clear and empty until the app's layout arrives. It closes once the tray stops following its opening: the app's menu went, a read failed (the first one too), or the app left. `menu_style` is the `Menu`'s style, so submenus get it too.
- When the popup goes, the tray stops following the app's menu, unless the menu was opened again since. `open_menu` numbers each opening for that.
- A widget doesn't know its output's scale, so pixmaps are picked for twice the icon size. An item with no icon shows `image-missing`.

## Crates

One Cargo workspace with seven crates. Each crate owns one area, so an agent can work inside one without touching the others.

| Crate                | Owns                                                                                                                                                                                                                                                                                                                                                                                                                                                                    | Depends on           | Main external crates                                                                                                                              |
| -------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crabshell-reactive` | Signals, memos, effects, owners, flush                                                                                                                                                                                                                                                                                                                                                                                                                                  | none                 | `slotmap`                                                                                                                                         |
| `crabshell-ui`       | `Cx`, widgets, styles, layout, text layout, hit testing, focus, invalidation                                                                                                                                                                                                                                                                                                                                                                                            | reactive             | `taffy`, `frus-cosmic-text`, `fontconfig`, `unicode-segmentation`, `serde`                                                                        |
| `crabshell-render`   | Drawing into pixmaps (CPU default, optional GPU), damage tracking, glyphs, icons, images                                                                                                                                                                                                                                                                                                                                                                                | ui                   | `tiny-skia`, `resvg`, `png`, `swash`, `zune-jpeg`, `gif`, `image-webp`; optional (`gpu` feature): `vello`, `wgpu`                                 |
| `crabshell-wayland`  | Event loop, windows, popups, outputs, pointer, keyboard, text input, clipboard, primary selection, data control, shm buffers, idle, toplevels, session lock, workspaces, shortcut inhibitors, global shortcuts, focus grabs                                                                                                                                                                                                                                             | reactive, ui, render | `smithay-client-toolkit` (with `xkbcommon`), `calloop`, `wayland-protocols`, `wayland-protocols-wlr`, `wayland-scanner`, `wayland-server` (tests) |
| `crabshell-services` | Workspaces, tray, audio, clock, power, Bluetooth, network, media players, notifications, desktop entries, programs, files, folders, sockets, PAM, greetd, polkit, Hyprland, niri, logind, brightness, HTTP, system stats, system info, weather, locale, PipeWire's graph, the screen reader                                                                                                                                                                             | reactive, ui         | `zbus`, `serde_json`, `libpulse-binding`, `jiff`, `calloop`, `serde`, `inotify`, `rustix`, `nonstick`, `nix`                                      |
| `crabshell`          | Public API, `run()`, `prelude`, `cx.session_state`, `cx.saved_state`, `cx.ipc`, `cx.ipc_toggle`, `cx.popover`, `cx.desktop_visible`, `Wallpaper`, `cx.quantize_colors`, `cx.share_wallpaper`, `cx.shared_wallpaper`, `cx.toplevels`, `cx.session_lock`, `cx.exit`, `cx.window_manager`, `cx.global_shortcut`, `cx.clipboard`, `cx.icon_path`, `cx.app_icon`, `cx.notification_toplevel`, `cx.set_renderer`, `cx.set_text_hinting`, `cx.set_subpixel_order`, `cx.reload` | all of the above     | `serde`, `serde_json`, tracing-subscriber, `signal-hook`, `wayland-server` (tests)                                                                |
| `crabshell-cli`      | The `crabshell` binary with `init`, `run`, `check`, `ipc`, `use`, `preview` and the supervisor                                                                                                                                                                                                                                                                                                                                                                          | none                 | `calloop`, `rustix`, `serde_json`, `inotify`, `zbus`                                                                                              |

`Cx` lives in `crabshell-ui` and carries a map of services keyed by type. `crabshell-services` adds `cx.sway()`, `cx.audio()`, `cx.tray()`, `cx.clock()` and the services of Phases 9 to 12 through an extension trait, so `crabshell-ui` never depends on services.

### Dependency policy

- Pin every external version once, in the workspace `Cargo.toml` under `[workspace.dependencies]`.
- `frus-cosmic-text` 0.6.0 (MIT or Apache-2.0) adds variable axes across shaping and glyph caches while keeping the `cosmic_text` library name. The frozen Phase 0 spike still uses upstream cosmic-text 0.19.
- Add a crate only when it saves more than about 200 lines or implements a protocol or file format. Add it to the table above first.
- `nix` 0.31.3 (MIT), with only its `user` feature, looks users up by uid through NSS with a safe `getpwuid_r`, and is the version calloop already uses. `wayland-server` (MIT) builds the fake compositor the wayland and `crabshell` tests run against, and is a dev-dependency only.
- Rust crates must be MIT, Apache-2.0, BSD, ISC, Zlib or Unicode licensed. `cargo deny check licenses advisories` enforces this with `deny.toml`, in CI on every push, and fails on a security advisory against any dependency unless `deny.toml` ignores it with a reason.
- HTTP goes through the system's `curl`, not a TLS crate: rustls with ring and native certificates would add 9 crates and 1.4 MiB to the counter example, and curl reads the system's certificates and proxy settings. Locale names come from glibc's `locale`, since `pure-rust-locales` kept about 0.15 MiB resident.
- System C libraries (libpulse, fontconfig, libxkbcommon, libpam) are linked dynamically. sctk speaks the Wayland protocol in pure Rust, so libwayland-client isn't linked.
- Use edition 2024 on the latest stable toolchain. No nightly features.

## Performance targets

The baseline is Quickshell running the same bar, with workspaces, tray, volume and clock, on the same machine and output. Use Quickshell's `Quickshell.I3` module for workspaces, and check that it connects to Sway's socket. Don't compare against numbers found online.

| Metric                                          | Target                                                     | Measured                                                              | How to measure                                                      |
| ----------------------------------------------- | ---------------------------------------------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------- |
| Idle memory (RSS), v0.1 bar on one 1080p output | 30 MB or less, and at most a quarter of Quickshell's       | 22.8 MiB, 18% of Quickshell's 125.2 MiB; the counter example 20.0 MiB | `ps -o rss= -p <pid>` after 60 s idle                               |
| Idle wakeups                                    | 1 per minute with a minute clock and nothing else changing | The bar wakes at the minute boundary only. Counter: 0                 | `perf stat -e 'syscalls:sys_exit_epoll_wait' -p <pid> -- sleep 300` |
| Startup to first frame                          | 100 ms or less                                             | 12.6 ms for the counter, counted from the first start                 | The shell logs the time from `main` to its first committed buffer   |
| Workspace switch to screen                      | Within one frame, 16 ms at 60 Hz                           | Median 0.5 ms, slowest 0.8 ms                                         | The shell logs the time from the IPC event to the commit            |
| Rebuild after a one-line edit                   | 10 s or less                                               | 1.0 s                                                                 | The supervisor logs each build's duration                           |
| Time a reload leaves the screen without a bar   | 200 ms or less                                             | None: 112 screenshots through a reload all show it                    | The CLI's exit check screenshots the private Sway through a reload  |
| Back after `kill -9`                            | 2 s or less                                                | 1.026 s                                                               | `crates/crabshell-cli/tests/exit_check.rs`                          |
| Supervisor RSS with the shell up                | No target                                                  | 4.2 MiB                                                               | `ps -o rss= -p <pid>`                                               |

Memory, wakeup, first-frame and workspace-switch rows measured on 2026-12-05 in release builds on headless Sway (0.15, CPU default). The last four rows are from the 2026-12-03 supervisor exit check. With `--features gpu` and `RenderBackend::Gpu` active on an AMD Radeon integrated GPU (RADV REMBRANDT), RSS is ~52.7 MiB and a 1080p 15-card slanted `WallPicker` renders in 4.9 ms (0 bytes / 0 ms added to default CPU builds). The counter uses 20.0 MiB (19.7 MiB at 0.12, 19.8 MiB at 0.11.1, 19.7 MiB at 0.9.5, 19.5 MiB at 0.8.2, 18.0 MiB at 0.7 before reading whether a screen reader is on). The memory, wakeup, first-frame and workspace-switch rows come from `measure_the_counter_bar` on one 1920×1080 output at scale 1. The exit check uses the template bar under `crabshell run`. Phase 0 was the go/no-go gate: the spike used 13.2 MiB against Quickshell 0.3.2's 125.2 MiB for the same bar, with the full data in `spike/RESULTS.md`.

This table holds the latest numbers. A change that moves one updates its row; older runs are in git history.

## Phases

Seven phases to v0.1, then the phases in "Beyond v0.1". A phase is done only when its exit check passes. Phase 0 is a go/no-go gate for the whole project.

1. **Phase 0, spike.** A static text bar on Sway built from one layer-shell surface, one shm buffer, tiny-skia, and cosmic-text with fontconfig loading. Also prove one zbus call runs on calloop's executor.
   - Exit: the bar shows in a headless Sway screenshot and on your real session. RSS and first-frame time are recorded in Performance targets, next to a measured Quickshell baseline.
   - Gate: if RSS isn't clearly below Quickshell's, stop and rethink before Phase 1.
2. **Phase 1, reactive core.** `crabshell-reactive` as specified above.
   - Exit: every required reactive-core test passes.
3. **Phase 2, widgets, layout and rendering.** Every widget except `PopupWindow`, `Menu` and `Tray`, plus styles, damage tracking, fractional scale, pointer input, and `per_output` with hotplug.
   - Exit: an example bar with a counter button matches golden screenshots on headless Sway at scales 1, 1.5 and 2. With no clock, idle wakeups are zero. `swaymsg output HEADLESS-2 unplug` drops that output's window, and the arena's slot count returns to where it started.
4. **Phase 3, clock, workspaces and audio.**
   - Exit: a workspace switch repaints within one frame, per the log. Scrolling changes the volume, and `pactl get-sink-volume @DEFAULT_SINK@` agrees. After a suspend and resume, the clock is right within 1 s. You check that last one by hand.
5. **Phase 4, tray and popups.** Watcher, host, DBusMenu, `PopupWindow`, `Menu` and `Tray`.
   - Exit: tests with a fake tray item pass on a private `dbus-daemon`. By hand, `nm-applet --indicator`, `blueman-applet`, KeePassXC and one Electron app such as Discord all show icons, their menus open, clicks reach the app, and all of them survive a reload.
6. **Phase 5, CLI and reload.** `init`, `run`, `check`, the watcher, `cx.session_state`, crash restarts and `last-good`.
   - Exit: a scripted test checks four cases. A syntax error leaves the old shell running and sends a notification. Fixing it brings up the new shell within build time plus 200 ms. After `kill -9` the shell is back within 2 s. A config that panics at startup three times falls back to `last-good`.
7. **Phase 6, the v0.1 release.** Template, README, API docs on docs.rs, published crates, and measured numbers in the performance table.
   - Exit: on a clean user account, you go from `cargo install crabshell-cli` to a running bar in under 15 minutes by following the README.

### Beyond v0.1

After v0.1, the phases bring every feature Quickshell has, so any Quickshell setup can be rebuilt in Crabshell. Phases 7 to 13 follow Quickshell 0.3.2's modules, from its public docs; its source stays unread. Phases 14 to 19 bring what configs take from Qt itself. Every phase keeps the four rules: lighter than Quickshell, idle means asleep, a config is plain Rust, and one bad binding never takes the shell down.

| Phase | Area                             | What it brings                                                                                                                  |
| ----- | -------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| 7     | Windows and input                | Floating windows, layer-shell options, input masks, keyboard and text input, scrolling lists, images and clipping               |
| 8     | Animation and effects            | Animations that run only while something moves, gradients, shadows and the compositor's blur                                    |
| 9     | Desktop services                 | Notifications, media players, audio nodes, battery and power profiles, Bluetooth, networking, idle monitor and inhibitor        |
| 10    | Launchers and system integration | Desktop entries, processes, files and sockets, IPC handlers, color quantizing, screencopy views and toplevel management         |
| 11    | Lock screen, greeter and polkit  | Session lock surfaces, PAM, a greetd greeter and a polkit agent                                                                 |
| 12    | More compositors                 | Hyprland's IPC and protocols, i3 outputs and events, `ext-workspace-v1`, global shortcuts and the shortcut inhibitor            |
| 13    | Parity check                     | Every Quickshell 0.3.2 type compared, each gap closed or written down with a reason                                             |
| 14    | Time and motion                  | Timers, delays and loops, more easing curves, springs, a per-frame signal, exit transitions, and translate, scale and rotate    |
| 15    | Layout, pointer and views        | Flex and grid layout, `visible` and `enabled`, drag, long press, cursors, a slider, kinetic scrolling, scroll bars, grid views  |
| 16    | Drawing and effects              | A canvas, sweep gradients, per-corner radii, image filters, masks, content shadows, GIFs and wallpaper transitions              |
| 17    | Text                             | Text styles, spans with notification markup and links, measuring, bundled fonts, selection and a multi-line editor              |
| 18    | System and outside data          | HTTP and cover art, folder views, the clipboard, logind, brightness, system stats, niri's IPC, icon fallbacks, locale and sound |
| 19    | Parity remainder                 | Native PipeWire's link graph, `NMSettings` write and the Wi-Fi scanner, a screen reader, reload without the blink and on demand |

### Phases 14 to 19: what configs take from Qt

Phase 13 matched Quickshell's own types, but most of what a Quickshell config draws and animates comes from Qt. On 2026-11-15 a survey counted what five public configs use: caelestia's shell, end-4's illogical-impulse, noctalia-shell 4.7.7, DankMaterialShell and the maintainer's rime, read from their QML and Qt's and Quickshell's public docs. Phases 14 to 19 bring what they use, most used first. A timer, a loop or a kinetic scroll is in the event loop only while it runs and gets an idle test, and every new callback runs inside `catch_unwind`.

Phases 14 to 19 are built; see Writing a config. With Phase 19's PipeWire link types, every Quickshell 0.3.2 type has a Crabshell counterpart.

Left out, with the reason:

- In-process video libraries (`MediaPlayer`, `VideoOutput`). Linking ffmpeg or GStreamer pulls LGPL C libraries disallowed by the permissive license policy. Out-of-process `Video` (via an external `ffmpeg` subprocess, like `curl` for HTTP) covers video playback inside cards, lock screens and previews, while `mpvpaper` covers full-screen desktop video wallpapers. `Wallpaper` shows still pictures and GIFs.
- A separate render or animation thread. It would break the single-threaded `Rc`/`RefCell` model, and `--features gpu` already renders heavy 1080p scenes in ~4.9 ms.
- What a Rust config already has. `States` and `PropertyChanges` are an enum and a `match`. `Qt.callLater` is the coalescing each flush does. `ListModel`, `DelegateModel` and `ObjectModel` are a signal holding a `Vec`. `layer.enabled` is what opacity and clipping already do. `Qt.labs.settings` is `cx.saved_state`. `WebSocket`, `qsTr`, `Qt.md5` and `StandardPaths` are crates and std. `Qt.openUrlExternally` is `xdg-open` through `exec_detached`. Controls' `Switch`, `CheckBox`, `ComboBox`, `TabBar` and `StackView` are a `Button`, `PopupWindow`, `Menu` or `children_keyed` with styles.

### Still open

Upstream reports, with their drafts, are tracked in [issue #3](https://github.com/w0x7y/crabshell/issues/3). All desktop hand checks (greetd on a real VT, peak meters on real PulseAudio, niri, PipeWire camera in `screencasts()`, and Phase 6's clean-account install) passed on 2026-12-02.

- Phase 18 limit: Russian and Polish `%B` names are the in-date form (hot-added hwmon sensors and startup cleanup of orphaned clipboard images are now handled).
- nonstick 0.1.2 frees its own copy of a PAM answer without zeroing it, and no `pam_setcred` runs, so Kerberos tickets aren't refreshed on unlock. Crabshell's crates forbid the `unsafe` a fix of their own would need, so both wait on nonstick.
- A config-local PAM directory, as Quickshell's `PamContext.configDirectory`, waits on nonstick too: it has no `pam_start_confdir`, and the crates forbid the `unsafe` a call of their own would need. A lock screen's own PAM stack goes in `/etc/pam.d`.
- On the default CPU backend, an animated full-screen mask region costs about 22 to 25 ms a frame at scale 2, and a 1080p `WallPicker` slide or bloom repaints the whole window in about 28 ms. Opting into `--features gpu` (`cx.set_renderer(RenderBackend::Gpu)`) cuts the 1080p `WallPicker` to ~4.9 ms (~17.9 ms at 4K 2×).
- The text shaper still needs Crabshell's leading-space fix on elided lines and still uses `fontdb 0.23` with unmaintained `ttf-parser 0.25.1` (`RUSTSEC-2026-0192`). Upstream cosmic-text fixed these on `main` through PR #535 and `fontdb 0.24`.
- Settled limits: wlr window views pair by app id and title. Hyprland 0.57 gives exact capture IDs and window geometry through IPC. Wayland doesn't give clients output-relative positions for their own windows. Hyprland 0.42 and later are supported. The dashboard uses 38.6 MiB with a 1080p wallpaper, which takes about 16 MiB with its window buffer. The 30 MB cap is for the counter bar.
- Output captures include the shell itself. The compositor can blur what is behind a panel, but it cannot give `ShaderEffect` a live texture of the layers under it. The GPU backend still presents through `wl_shm`. A direct buffer path needs safe GPU ownership transfer to the compositor as well as export and synchronization.
- Crabshell has no wrapper widgets, since a `Stack` or `Button` with a padded style covers `WrapperItem`, `WrapperRectangle` and `WrapperMouseArea`, and `Style::clip` covers `ClippingRectangle`.

### Breaking changes in 0.9

The gaps found porting a Quickshell config shipped as 0.9. Against 0.8:

- New public fields break struct literals and exhaustive patterns: `TextMetrics::ink`, `DesktopEntry::command`, `CaptureFrame::logical_width` and `logical_height`, `CaptureView::crop`, and `InputView::selection_color` for a renderer of one's own.
- A panel is laid out once before its first configure, and keeps each side it sent as non-zero through any configure; only a side sent as 0 takes the compositor's size.
- `max_length` writes a cut value back to its signal.
- `CaptureRequest::size` is infinite for a view with a crop, which asks for the source's whole frame.

  0.9.1 fixes a layout bug: an absolute child with `right` or `bottom`, or two opposite insets, inside a parent smaller than the window now sits in that parent's padding box, where 0.9 and earlier measured from the window.

  0.9.4 adds a public `decode_size` field to `ImageFilters`, which breaks struct literals that don't use `..ImageFilters::default()`.

  0.9.5 fixes a layout crash in taffy 0.15.1's rounding pass when a container becomes empty or hidden after holding absolute children by rounding layouts in place in `place`, and speeds up layered and masked animations (kept layers from the first moving frame, large buffer reuse within a draw, straight-edge mask skipping, and word and byte blending).

  0.9.6 defers `crabshell run` hot reloads while the shell holds an `ext-session-lock` session lock, resuming the pending rebuild and handoff once the compositor confirms unlock.

  0.9.7 advances animations at frame callbacks instead of a free-running timer, makes every easing exact at 0 and 1, and keeps cropped screencopy views and images revealed at a new scale from stalling at fractional scales.

  0.9.8 follows symlinks when reading an image's file extension, draws a cached copy of an image's new source while its new size decodes instead of showing the slot's previous picture, and decodes smaller files ahead of large ones on the image worker.

### Breaking changes in 0.10

`RegionShape` has a new `Quad` variant, which breaks an exhaustive `match` over it in a renderer of one's own. Everything else in 0.10 is new: `Region::quad` and the `WallPicker`.

### Breaking changes in 0.11

New public fields break struct literals that don't use `..Style::new()`, `..Font::new(...)` or exhaustive patterns: `Style` adds `perspective`, `rotate_x`, `rotate_y`, `translate_z` and `transform_3d`; `Font` adds `hinting`; and `OutputInfo` adds `subpixel`. Everything else in 0.11 is new: the optional GPU renderer (`--features gpu`, `cx.set_renderer`), custom WGSL `ShaderEffect` widgets and presets, `TextHinting` and 1x LCD `SubpixelOrder`, `PanelWindow::fit_content`, `Tray::mask_region`, live JSON themes (`Color::parse` / serde and `Font::named`), `AnimationController`, `PathAnimation`, `Easing::{Elastic, Bounce}`, `Button::on_pinch`, `SwipeView`, `PathView`, `TableView`, `Matrix4`, `Video` (via external `ffmpeg`) and `crabshell init --template` (`sway`, `hyprland`, `niri`, `minimal`).

### Breaking changes in 0.12

Struct literals need new fields in `SystemStats` (`network`, `gpus`), `HyprlandToplevel` (`stable_id`, `at`, `size`), `Font` (`axes`), `Style` (`depth_sort`) and the render-facing `ShaderView` (`capture`). Existing constructors and builders keep their defaults.

`CaptureSource` adds `ToplevelIdentifier`. Exhaustive matches need to handle it.

Custom renderers that name `cosmic_text` types from `TextSystem`, `TextView` or `TextRun` need the `frus-cosmic-text` package, which adds variable font axis support. The Rust library name stays `cosmic_text`.

### Breaking changes in 0.13

Struct literals of `SystemStats` need the new `disks` field. `..Default::default()` keeps working.

An exhaustive `match` over `IconSource` needs an arm for the new `Bytes` variant.

A clock's signal now goes with the last context that asked for it. A config that asks for a clock in a short-lived context and reads it from a longer-lived one gets `None` from `try_get` after that context goes; ask for it in the context that reads it.

### Breaking changes in 0.14

`cx.persist` is renamed `cx.session_state`, with no alias left, so every call needs the new name. The new `cx.saved_state` keeps a value on disk across restarts as well.

Struct literals of `ImageFilters` need the new `pixelate`, `halftone` and `dither` fields.

The prelude adds `Location`, `Units`, `Condition`, `Weather`, `Wallpaper`, `HotEdge`, `Reveal` and the other names "API rules settled in 0.14" lists. A config that also glob-imports a module with one of those names, such as `std::panic::*` with its `Location`, must import the one it means by name.

The control socket's `save` command is gone, so the shell reloads only through `handoff`, which a shell built on 0.7 or older doesn't know: `crabshell run` ends such a shell without saving its `cx.session_state` values, and a shell built on 0.14 ignores `save` from a `crabshell` older than 0.8. Update the `crabshell-cli` you run along with the library.

On the GPU backend, a `Shadow::follow_content()` shadow is now cast from what the widget draws, as on the CPU, where it used to be the box's shadow, so text and icons with one look different there.

### Fixes in 0.14.1

- An `Image` or `Wallpaper` whose source turns to nothing, such as `from_source`'s `None`, fades the old picture out over its transition instead of keeping it.
- The docs say `Image::pixelate` fills each block with its middle pixel, as it always has, not its average color.
- The docs no longer tell configs to give a popover's bar `.focus_grab(open)`, which closed the popover as it opened on Hyprland 0.57; the popover's own grab is enough.
- `crabshell use` prints every line it says, the last one too, on stderr with the `crabshell:` prefix.
- `crabshell preview` checks the config directory before looking for `sway`, so a wrong directory is named even where Sway isn't installed.
- `crabshell preview --ipc` passes the words after the function, up to the next `--` option, as the call's arguments, as `crabshell ipc` does.
- `crabshell use` copies only what a config builds from, not a showcase's videos and screenshots, and names what it left out. A backup, by `--restore` or by its path under the backups directory, is put back whole.

Rules settled while building `crabshell-render` (0.16, images):

- A PNG, JPEG or WebP is halved as it decodes as many times as scaling it to its box would halve it, so the picture kept is the one scaling halved whole would give, bit for bit; each halving holds one row waiting for the next. A PNG's rows come from the decoder one at a time; a JPEG decodes whole as RGB and a WebP whole as RGB or RGBA, then go through the same halving a row at a time. zune-jpeg 0.5.15 has no scaled DCT decode, so a JPEG can't shrink before its pixels are made. `cx.quantize_colors` halves the same way, while the longer side is past its size. A `Fit::Fill` that squashes one side alone isn't halved, as scaling doesn't halve it, so a very wide picture drawn that way may still be past the kept caps.
- A kept filtered picture is a file named by a 64-bit hash of its key, holding a magic line, the whole key and the premultiplied pixels. One whose key differs, or that is cut short or longer, is made again and written over. It is written to a `.<pid>.part` file in a `0700` directory with mode `0600` and renamed into place, so another shell never reads half of one. Reading one sets its modification time, and after each write the files are removed oldest first, the new one never, until they take at most 256 MiB. Writing runs where the picture is made, on the decode worker for a large one; a failure is logged at debug and the picture still shows.
- A thumbnail is named by the MD5 of its file's absolute path as a `file://` URI, escaped as GLib's `g_filename_to_uri` escapes it (everything but letters, digits and `!$&'()*+,-./:=@_~`), so it is the file file managers name; the path isn't resolved through symlinks, as theirs isn't. MD5 is RFC 1321 in-house, since no crate in the table has it. A thumbnail made is the file halved as it decodes, then shrunk to the size's longer side, never grown; it is written unpremultiplied as an RGBA PNG with `Thumb::URI`, `Thumb::MTime` (whole seconds), `Thumb::Size` and `Software`, to a `.<pid>.part` file with mode `0600` in a `0700` directory, then renamed. A thumbnail read is capped at 5 MiB and at its size's pixels a side, and only `tEXt` chunks before the image data count. No failure is written to `thumbnails/fail`: a file that won't decode fails again at each start, as without a thumbnail.

Rules settled while building `crabshell-render` (0.16, goldens):

- `fallback_decorations` needs DejaVu Sans 2.37 as released, whose underline sits 130 units below the baseline: the snowman's run is underlined where its own font says. Arch's `ttf-dejavu` 2.37+18 git build moved it to 40 units, which moves that line by up to 198/255 in 44 pixels, so the test checks the metric first and names the cause. On such a machine the goldens run with `FONTCONFIG_FILE` pointing at a config whose font directories hold a release copy, such as a Flatpak GNOME runtime's or matplotlib's.

### Breaking changes in 0.15

- The prelude adds `ScreenCorners`, so a config that also glob-imports a module with a `ScreenCorners` of its own must import the one it means by name.
- Struct literals of `FloatingConfig` need the new `title_bar`, `app_id` and `fits` fields.
- A floating window's app id is `"crabshell"` unless `FloatingWindow::app_id` sets another; it used to be unset, so a compositor rule matching an empty class or app id no longer matches.
- `Key` has the new variants `Shift`, `Ctrl`, `Alt` and `Logo`, so an exhaustive `match` over it needs arms for them, and a modifier key that used to come as `Key::Other(keysym)`, such as `Key::Other(0xffe1)` for the left Shift, now comes as its own variant.

### Fixes in 0.15

- `cx.icon_path` gives `None` for an icon file that `Icon` refuses, such as the SVGs with filters that Btrfs Assistant, Protontricks and Winetricks ship, so a config choosing between an icon and something else no longer gets a blank icon. `Icon::fallback` already drew for those; its docs now list the refusals.
- A widget laid out past the window's right or bottom edge and moved into view by `translate`, `scale`, `rotate` or a 3D transform draws its background, border and clipped children, on both renderers. They used to vanish, while its text and unclipped images drew.
- A widget moved by `translate`, `scale` or `rotate` and left at rest no longer shows a seam where a tile's edge crosses one of its rounded corners or clips, which could differ by up to 31/255 from the same widget while it moved. Tiles and the whole draw now agree within a level.
- A `Canvas` no longer strokes its whole drawing again for every 64-pixel tile a frame repaints. A full-screen canvas of wide stroked shadows animated on every frame took a full stroke of every path per tile, over 500 times at 1080p; its paths are now stroked once a draw, which makes such a frame 2.4 to 3 times faster with the same pixels.
- `crabshell use` no longer reports a config that didn't build as one whose shell didn't start. It counted a child the supervisor had forked for cargo, still named `crabshell`, as the new shell.
- `crabshell use <backup>`, which `use`'s own error message suggests, now puts a backup back whole, as `--restore` does. It used to keep only what the config builds from and drop files such as a `pam/` folder.
- A `HotEdge` whose window the config gives a child, such as a handle or a drawer, still runs `on_enter`. The child used to replace the hidden button that watched the pointer, so the edge silently stopped firing.
- A floating window whose title holds a NUL byte no longer takes the shell down; the NUL bytes are dropped. An app id holding one is logged and replaced by `"crabshell"`.

### Fixes in 0.15.1

- A window switcher that holds the keyboard exclusively and calls `cx.toplevels().activate(id)` as it closes now focuses its pick on Hyprland. The activation used to reach the compositor before the commit that let go of the keyboard, so Hyprland refused it and gave the focus back to the old window. It now goes after that commit, or after the switcher's window is destroyed, and the 60 to 80 ms timer configs used is no longer needed.

### Breaking changes in 0.16

- `HyprlandToplevel` has the new fields `focus_history_id` and `hidden`, so a struct literal or an exhaustive pattern of it needs them.
- `Toplevel` has the new fields `hyprland_address`, `workspace`, `rect` and `hidden`, so a struct literal or an exhaustive pattern of it needs them.
- The prelude adds `SwayWindow`, so a config that also glob-imports a module with a `SwayWindow` of its own must import the one it means by name.
- On Hyprland, Sway and niri the first `cx.toplevels()` now connects to the compositor's IPC as well, and on Sway reads its tree after each window event that can move a window or change its title.
- `Platform::watch_toplevels` calls its closure with a second argument, the ids of the toplevels activated since the first watch, the last one first.
- `Reveal` is a struct: `Reveal::Slide(edge)` is now `Reveal::slide(edge)` and `Reveal::Pop` is `Reveal::pop()`, and a `match` over it no longer compiles.
- `cx.popover` returns a `Popover` instead of `()`, so a closure that ended with `cx.popover(...)` as its value needs a `;`.
- A panic in a popover's `reveal` closure is logged as `PanelWindow[<output>].reveal` instead of `PanelWindow[<output>]/Stack.style`.
- The prelude adds `Popover`, so a config that also glob-imports a module with a `Popover` of its own must import the one it means by name.
- `Style` has a new public field, `transitions`, so a struct literal without `..Style::new()` no longer builds, and the crate and its prelude export a new `Property` enum, which a glob import can collide with.
- `Transition` has a new public field, `max_fps`, so a struct literal without `..Transition::new(ms)` no longer builds, and `Easing` has a new variant, `Steps(u32)`, so an exhaustive `match` on it needs an arm.
- The prelude adds `WindowSwitcher`, so a config that also glob-imports a module with a `WindowSwitcher` of its own must import the one it means by name.
- A second `.style()` call on a widget used to replace the first; it now lays its fields over it. A field an earlier call sets can no longer be cleared by a later one, so build that widget's style in one call or one closure.
- `Units` has the new variant `MetricMs`, so an exhaustive `match` over it needs an arm for it.
- Struct literals of `SystemStats` need the new `sampled` and `cpu_temp` fields, or `..SystemStats::default()`.
- `SystemStats::gpus` is gone: `cx.gpu_stats(period)` gives the cards, so a config that shows no GPU reads none. Struct literals of `GpuStats` need the new `model` and `temperature` fields.
- The prelude adds `HyprlandKeyboardLayouts` and `ActiveConnection`, so a config that also glob-imports a module with one of its own must import the one it means by name.
- Struct literals of `SavedConnection` need the new `ssid` field.
- Struct literals of `ImageFilters` need the new `wash`, `thumbnail` and `min_dot` fields, and those of `ImageView` the new `preload` field.
- Delete in a `TextInput` or `TextArea` with nothing selected and the caret at the end now goes on to the window's `on_key`, which used to never see it while a field had the focus.
- Struct literals of `SystemInfo` need the new `face` and `desktop` fields, or `..SystemInfo::default()`.
- The lock example and the docs check passwords with the `crabshell` PAM service, which `sudo crabshell setup lock` installs, instead of `login`. A config that copied them needs that file or names its own service.
- `cx.saved_state("crabshell::launches", …)` is the shell's own, so a config that kept something under that key gets the launch counts' type or a refusal.

### Fixes in 0.16

- A slider bound to a sink's volume or a backlight without a `dragging` flag used to jump back while held, as the server's or the kernel's late reads of earlier values arrived, and a dragged brightness slider sent logind a call per motion. A set now shows at once and its late echoes are passed over, and brightness calls go one at a time per backlight with the latest waiting.
- Disposing an owner used to take all its nodes out of the runtime before dropping any value, parents first, so a value's `Drop`, such as one that stops a Bluetooth discovery, found every signal of its context already gone. Children now go before their owner and siblings newest first, so a `Drop` reads what was made before it.
- A style fade, a `.displaced` slide, an image transition and a `cx.cycle` used to tick every frame through their delay; they now sleep until it ends, as `cx.animate` did.
- A PNG, JPEG or WebP over 8192 pixels a side or 24 million pixels, such as an 8K wallpaper (7680×4320), is halved to about the size it is drawn at as it decodes instead of being refused. Files up to 16384 pixels a side load; a JPEG or WebP must still fit 96 MiB decoded whole, and a GIF keeps the old caps.

## Rules for AI agents

They live in [AGENTS.md](../AGENTS.md), with the commands that test a change.

## Risks and open questions

The biggest risk is the reload loop. A rebuild per edit, 1.0 s for a one-line change, is the price of compiled configs, still slower than Quickshell's QML reload. The second is the size of the goal: Quickshell exposes about 240 QML types, so full parity is many phases past v0.1.

| Risk                                      | Why it matters                                                              | Mitigation                                                                                                                                                                                     |
| ----------------------------------------- | --------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Reload misses the goal                    | A rebuild per edit, against Quickshell's QML reload                         | Fast dev profile, a small config crate (1.0 s rebuild), Phase 19's overlap removes the blink, and JSON themes via `cx.json_file` + `Color` serde + `Font::named` reload live with zero rebuild |
| You review Rust you can't fully judge yet | Bugs in the reactive core or event loop hide well                           | Small changes, required tests, headless Sway screenshots, and plain-language explanations from agents                                                                                          |
| Tray apps bend the spec                   | Electron, Qt and Ayatana apps each implement StatusNotifierItem differently | Tested in Phase 4 against fake and real Electron, Qt and Ayatana apps                                                                                                                          |
| Text looks worse than Qt's                | Grayscale antialiasing only                                                 | Compared side by side in Phase 0                                                                                                                                                               |
| Font loading slows startup                | Scanning every system font can blow the 100 ms target                       | Load only the files fontconfig matches                                                                                                                                                         |
| Sway-first shrinks the audience           | Most Quickshell users run Hyprland or niri                                  | Hyprland came in Phase 12, niri's IPC in Phase 18                                                                                                                                              |
| Configs need a Rust toolchain             | A higher entry bar and a slow first build                                   | Template and README, with the full first run timed in Phase 6                                                                                                                                  |
| Accessibility                             | Screen readers need to read the shell                                       | AccessKit (AT-SPI) added in Phase 19                                                                                                                                                           |

Settled architectural choices (originally open questions):

- [x] Project name: Crabshell.
- [x] Which other wlroots compositors to test: Sway (SwayFX included) and labwc; river and Wayfire go untested and are reached through the same protocols.
- [x] Should a reload start the new shell before stopping the old one, to remove the blink? Yes; built in Phase 19.
- [x] Stay on libpulse or switch to native PipeWire? libpulse stays for volume, sinks and meters; native PipeWire added in Phase 19 for the link graph and video nodes.
- [x] When to add Hyprland and niri: Hyprland came in Phase 12, and niri's IPC in Phase 18.
- [x] Should the shell exit with 1 when `f` panics for every output at startup? Yes, so the supervisor falls back to `last-good`.
- [x] Install cargo-deny and add a deny.toml: done, and CI runs it.

## Sources

- [Quickshell source](https://github.com/quickshell-mirror/quickshell) at commit `9b0f339` from 2026-10-21, counted locally. About 62k lines of C++ exposing 241 QML types, licensed LGPL-3.0.
- [Quickshell 0.3.2's type list](https://quickshell.org/docs/v0.3.2/types), from its public docs, read on 2026-11-13 for "Beyond v0.1".
- Everything else comes from memory and wasn't checked against current docs: crate names and APIs, protocol versions, Sway commands and toolchain behavior. Pinned versions are in the repo's Cargo.toml.
