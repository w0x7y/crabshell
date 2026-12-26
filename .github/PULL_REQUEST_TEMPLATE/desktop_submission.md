<!-- See desktops/SUBMITTING.md for full requirements before opening this PR. -->

**Desktop details**

- Preset name:
- Author:
- HTTPS repository URL:
- Pinned commit SHA, full 40-char hex from `git rev-parse HEAD`:
- Subdirectory, leave blank if `Cargo.toml` is at repo root:
- Tested compositors, choose from `hyprland`, `sway` and `niri`:
- License and third-party asset credits for wallpapers, fonts and icons:

**Optional local `crabshell measure` output**

```text
Paste `crabshell measure` output here if available. Leave `rss_mib`,
`first_frame_ms` and `wakeups_per_minute` as `null` in `desktops/presets.json`.
```

**Checklist**

- [ ] Config builds cleanly with `cargo check --locked` against a published `crabshell` release on crates.io
- [ ] `Cargo.lock` is committed and `Cargo.toml` has no relative `path` dependencies outside the config directory
- [ ] Bundled assets live under `assets/` or are embedded with `include_bytes!` or `include_str!`
- [ ] Repository `README.md` documents required fonts, packages, compositor rules, keybinds, license and any lock-screen recovery steps
- [ ] Added a 960x540 JPEG screenshot at `docs/site/img/desktop-<name>.jpg`
- [ ] Added the entry to `desktops/presets.json` with a full pinned `commit` SHA
- [ ] Ran `node docs/build-search.mjs` and committed all generated changes under `docs/site/`
