# Submit a community desktop

Keep your Crabshell desktop in your own public HTTPS Git repository and add one entry to [presets.json](presets.json) plus one screenshot. Your code, fonts and wallpapers stay in your repository, and users can browse it in the [gallery](https://w0x7y.dev/crabshell/desktops.html) and install it with `crabshell install <name>`.

> [!IMPORTANT]
> Installing a preset compiles and runs its Rust code on the user's machine. Every community entry must pin a full 40-character commit SHA from `git rev-parse HEAD` rather than a branch or tag. `crabshell install` verifies the checked-out commit matches that SHA and shows your repository URL and commit before asking to switch.

**Before you open a pull request**, make sure your repository has:

- A public HTTPS Git URL without a trailing slash, such as `https://github.com/you/your-desktop`.
- A Crabshell config crate at the repository root or inside one subfolder named in `subdir`, with `Cargo.toml`, `Cargo.lock` and `src/main.rs`.
- A published crates.io `crabshell` dependency in `Cargo.toml`, with no relative `path` dependencies outside the config directory.
- Any bundled wallpapers, fonts or icons placed under `assets/`, or embedded with `include_bytes!` or `include_str!`, since `crabshell use` only copies what the crate builds from.
- A clean `cargo check --locked` run in your config directory.
- A `README.md` listing required fonts, packages, compositor rules, keybinds, the project license and credits or license notes for bundled third-party assets. If the desktop locks the screen on suspend, note PAM and virtual-terminal recovery steps.

**How to submit**

1. Fork `w0x7y/crabshell` and create a branch.
2. Add a 960x540 JPEG screenshot in 16:9 aspect ratio at `docs/site/img/desktop-<name>.jpg`, keeping it around 50 to 150 KiB. Use only lowercase letters, digits and hyphens for `<name>`, starting with a letter or digit.
3. Add an object to the `presets` array in [presets.json](presets.json):

   ```json
   {
     "name": "your-desktop",
     "min_cli": "1.5",
     "summary": "Short one-line summary for crabshell install",
     "about": "One or two sentences describing the layout and panels.",
     "alt": "Plain description of what the screenshot shows.",
     "author": "your-handle",
     "repo": "https://github.com/you/your-desktop",
     "commit": "0123456789abcdef0123456789abcdef01234567",
     "subdir": "optional/path/in/repo",
     "compositors": ["hyprland"],
     "renderer": "CPU",
     "tags": ["dark", "bar"],
     "needs": "Required fonts, packages or compositor rules",
     "rss_mib": null,
     "first_frame_ms": null,
     "wakeups_per_minute": null
   }
   ```

   Omit `subdir` if `Cargo.toml` is at the repository root. Set `min_cli` to `"1.5"` or a newer Crabshell version if your `Cargo.toml` requires it. Valid `compositors` values are `hyprland`, `sway` and `niri`. Leave `rss_mib`, `first_frame_ms` and `wakeups_per_minute` as `null` so gallery memory numbers stay measured on one baseline machine. You can still paste your local `crabshell measure` output in the pull request.

4. Run the site generator from the repository root and check that it exits 0:

   ```sh
   node docs/build-search.mjs
   ```

   This validates `presets.json`, updates `docs/site/desktops.html`, creates `docs/site/desktops/<name>.html` and updates `docs/site/sitemap.xml` and `docs/site/search.js`.

5. Format `desktops/presets.json` with `prettier --tab-width 2 --write desktops/presets.json` and commit your screenshot, `desktops/presets.json` and the generated files under `docs/site/`.
6. Open a pull request against `main` using [the desktop submission template](https://github.com/w0x7y/crabshell/compare?expand=1&template=desktop_submission.md), or append `&template=desktop_submission.md` to your fork's compare URL.

**Updating your preset later**

Push your changes to your repository, then open a pull request in `w0x7y/crabshell` updating `commit`, along with the screenshot or metadata if anything changed, and re-run `node docs/build-search.mjs`.
