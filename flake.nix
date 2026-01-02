{
  description = "search engine monorepo with postgres based search, rust extension, python scraper, react frontend";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-25.11";

    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      supportedSystems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems = nixpkgs.lib.genAttrs supportedSystems;

      mkShellFor =
        system:
        let
          pkgs = import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
          };

          rust-toolchain = pkgs.rust-bin.stable.latest.default.override {
            extensions = [
              "rust-src"
              "rust-analyzer"
            ];
          };

          postgresql = pkgs.postgresql_18;
        in
        {
          default = pkgs.mkShell {
            packages = [
              # rust for postgres extension
              rust-toolchain
              pkgs.cargo-pgrx
              pkgs.pkg-config
              pkgs.openssl
              pkgs.clang
              pkgs.llvmPackages.libclang

              # pgrx compiles postgres from source, needs these
              pkgs.icu
              pkgs.readline
              pkgs.zlib
              pkgs.libxml2
              pkgs.flex
              pkgs.bison

              # python for scraper
              pkgs.python312
              pkgs.uv

              # node/bun for frontend
              pkgs.bun

              # postgres for local dev
              postgresql

              # useful tools
              pkgs.just
            ];

            shellHook = ''
              export PATH="$PWD/scripts:$PATH"

              if [ -n "$PS1" ]; then
                echo "search-engine dev shell"
                echo "  rust:     $(rustc --version)"
                echo "  cargo:    $(cargo --version)"
                echo "  python:   $(python3 --version)"
                echo "  uv:       $(uv --version)"
                echo "  bun:      $(bun --version)"
                echo "  postgres: $(postgres --version)"
              fi
            '';

            # prevent uv from downloading python, use nix-provided instead
            UV_PYTHON_DOWNLOADS = "never";

            # pgrx/bindgen needs these to find c headers
            LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
            BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${pkgs.glibc.dev}/include";

            PGDATA = "./data/postgres";
          };

          # component-specific shells
          rust = pkgs.mkShell {
            packages = [
              rust-toolchain
              pkgs.cargo-pgrx
              pkgs.pkg-config
              pkgs.openssl
              pkgs.clang
              pkgs.llvmPackages.libclang
              pkgs.icu
              pkgs.readline
              pkgs.zlib
              pkgs.libxml2
              pkgs.flex
              pkgs.bison
              postgresql
            ];
            LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
            BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${pkgs.glibc.dev}/include";
          };

          python = pkgs.mkShell {
            packages = [
              pkgs.python312
              pkgs.uv
            ];
            UV_PYTHON_DOWNLOADS = "never";
          };

          web = pkgs.mkShell {
            packages = [
              pkgs.bun
              pkgs.nodejs_22
            ];
          };
        };
    in
    {
      devShells = forAllSystems mkShellFor;
    };
}
