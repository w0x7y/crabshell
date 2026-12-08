# Packaging & release checklist

This directory holds downstream package definitions for `crabshell-cli`.

## Prebuilt GitHub Releases

`.github/workflows/release.yml` builds `crabshell` for `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`, writes `SHA256SUMS`, and attaches the tarballs to the GitHub Release whenever a `v*` tag is pushed (or when triggered manually via **Actions -> release -> Run workflow** with an existing tag such as `v<version>`).

> [!NOTE]
> `crabshell-cli` itself has no native C dependencies, so the prebuilt binary runs on any modern glibc Linux. Users still need `cargo`, `pkg-config`, `fontconfig`, `libpulse`, `libxkbcommon`, and `libpam` development files to compile their shell config on first `crabshell run`.

## Arch Linux (AUR)

Files live in `packaging/aur/crabshell-cli/`. To publish or update the AUR package from an Arch machine with your AUR SSH key configured:

```sh
git clone ssh://aur@aur.archlinux.org/crabshell-cli.git /tmp/aur-crabshell-cli
cp packaging/aur/crabshell-cli/PKGBUILD /tmp/aur-crabshell-cli/
cd /tmp/aur-crabshell-cli
updpkgsums
makepkg --printsrcinfo > .SRCINFO
# Test a clean build locally before pushing
makepkg -s
git add PKGBUILD .SRCINFO
git commit -m "crabshell-cli <version>-1"
git push
```

Keep `packaging/aur/crabshell-cli/PKGBUILD` and `.SRCINFO` in sync with each tagged release.

## Base desktops

On each release, bump the `crabshell` version in every `desktops/*/Cargo.toml` and refresh their `Cargo.lock` files (`cargo update --manifest-path desktops/<name>/Cargo.toml`) once the new `crabshell` version is published on crates.io.

## Nix flake

The repository root contains `flake.nix` providing `packages.<sys>.crabshell-cli` (default), `apps.<sys>.default`, `overlays.default`, and `devShells.<sys>.default`.

On a machine with Nix flakes enabled, verify and lock it:

```sh
nix flake update
nix flake check
nix build
```

> [!NOTE]
> Crabshell's workspace pins `rust-version = "1.99"`. If `nixpkgs-unstable`'s `rustc` is older than that on a given machine, override `rustPlatform` with `rust-overlay` or use a newer `nixpkgs` revision.
