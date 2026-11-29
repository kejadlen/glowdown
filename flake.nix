{
  description = "glowdown: notes and tools from LED fiddling";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      systems = [
        "aarch64-darwin"
        "x86_64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      devShells = forAllSystems (
        pkgs:
        let
          python = pkgs.python313;
        in
        {
          default = pkgs.mkShell {
            packages = [
              python
              pkgs.uv
              pkgs.cargo
              pkgs.rustc
              pkgs.clippy
              pkgs.rustfmt
              pkgs.just
              pkgs.grcov
              pkgs.cargo-mutants
              pkgs.jq
              # A broker and clients for trying firmament-server serve without Home Assistant.
              pkgs.mosquitto
            ]
            # The viewer for firmament-server's --preview; nixpkgs doesn't build it for Intel Macs.
            ++ pkgs.lib.optional (pkgs.lib.meta.availableOn pkgs.stdenv.hostPlatform pkgs.rerun) pkgs.rerun;

            env = {
              UV_PYTHON = python.interpreter;
              UV_PYTHON_DOWNLOADS = "never";
              # For firmament/server's bin/coverage: grcov needs the LLVM tools rustc was built with.
              LLVM_PATH = "${pkgs.rustc.llvmPackages.llvm}/bin";
            }
            // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
              # Nix's Python doesn't search system library paths, which PyPI's manylinux wheels rely on.
              LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [
                pkgs.stdenv.cc.cc.lib
                pkgs.zlib
              ];
            };
          };
        }
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
