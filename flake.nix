{
  description = "Crabshell: a Rust Wayland desktop shell toolkit and supervisor CLI";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  };

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forEachSystem = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
      version = cargoToml.workspace.package.version;
    in
    {
      packages = forEachSystem (
        pkgs:
        let
          crabshell-cli = pkgs.rustPlatform.buildRustPackage {
            pname = "crabshell-cli";
            inherit version;

            src = pkgs.lib.cleanSource ./.;

            cargoLock = {
              lockFile = ./Cargo.lock;
            };

            cargoBuildFlags = [
              "-p"
              "crabshell-cli"
            ];

            # Run only the CLI's pure unit tests inside the Nix sandbox;
            # integration tests spawn dbus-daemon or headless Sway.
            cargoTestFlags = [
              "-p"
              "crabshell-cli"
              "--bin"
              "crabshell"
            ];

            meta = with pkgs.lib; {
              description = "The crabshell command: creates, checks, runs and calls into a Crabshell config";
              homepage = "https://github.com/w0x7y/crabshell";
              license = [
                licenses.mit
                licenses.asl20
              ];
              platforms = platforms.linux;
              mainProgram = "crabshell";
            };
          };
        in
        {
          inherit crabshell-cli;
          default = crabshell-cli;
        }
      );

      apps = forEachSystem (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.crabshell-cli}/bin/crabshell";
        };
      });

      overlays.default = final: _prev: {
        crabshell-cli = self.packages.${final.stdenv.hostPlatform.system}.crabshell-cli;
      };

      devShells = forEachSystem (pkgs: {
        default = pkgs.mkShell {
          nativeBuildInputs = with pkgs; [
            cargo
            clippy
            pkg-config
            rustc
            rustfmt
          ];

          buildInputs = with pkgs; [
            dbus
            fontconfig
            libpulseaudio
            libxkbcommon
            pam
          ];

          # Runtime and test dependencies for compiling configs and running headless Sway suites.
          packages = with pkgs; [
            dejavu_fonts
            grim
            labwc
            noto-fonts
            sway
            wl-clipboard
          ];
        };
      });
    };
}
