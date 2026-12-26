# Base desktops

All seven desktop shells target Hyprland. Minimal and Rime also detect Sway. For niri, preview a preset and port its components into the niri template. They share the same IPC commands so you can switch presets without changing your Hyprland keybinds.

Browse them in the [gallery](https://w0x7y.dev/crabshell/desktops.html), which has a screenshot of each one. Click a screenshot for the description, idle memory and install commands.

The gallery is made from [presets.json](presets.json). When you add or change a built-in preset, update its entry there and `docs/site/img/desktop-<name>.jpg`, then run `node docs/build-search.mjs` from the repository root and commit the pages it writes. Community desktops stay in their own Git repositories pinned to a commit SHA. Follow [SUBMITTING.md](SUBMITTING.md) to add one to the gallery and `crabshell install`.

## Preview or switch presets

All seven presets try to lock the screen on suspend. Follow the [desktop guide](https://w0x7y.dev/crabshell/desktops.html#use-one) to preview a preset and check unlocking and recovery before switching. With Crabshell 1.5 or later, `crabshell install <name>` downloads a preset and asks before it switches. `crabshell use` backs up your existing config before replacing its active files. `crabshell use --restore` restores the newest CLI backup. Check each preset's README for its Hyprland rules, greeter and screenshot setup.

## Shared keybinds

All seven desktops answer the same `crabshell ipc` commands. See the [compositor keybinds](https://w0x7y.dev/crabshell/desktops.html#keybinds) for Sway, niri ports and both Hyprland config formats.

Check each preset's README for optional Hyprland rules, such as blur for [Rime](rime/README.md#recommended-hyprland-rules) and instant menus and dialogs for [Retroism 95](retroism-95/README.md#recommended-hyprland-rules).
