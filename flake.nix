{
  description = "Sonarium desktop";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f (import nixpkgs { inherit system; }));
    in
    {
      devShells = forAllSystems (pkgs:
        let
          nativeDeps = with pkgs; [
            webkitgtk_4_1
            gtk3
            libayatana-appindicator
            librsvg
            libsoup_3
            glib
            glib-networking
            cacert
            dbus
            alsa-lib
            openssl
            sqlite
            xz
            gst_all_1.gstreamer
            gst_all_1.gst-plugins-base
            gst_all_1.gst-plugins-good
            gst_all_1.gst-plugins-bad
            gst_all_1.gst-plugins-ugly
            gst_all_1.gst-libav
          ];
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              nodejs_24
              corepack
              pnpm
              rustc
              cargo
              rustfmt
              clippy
              rust-analyzer
              pkg-config
              patchelf
              perl
              python3
            ] ++ nativeDeps;

            shellHook = ''
              export PKG_CONFIG_PATH="${pkgs.lib.makeSearchPathOutput "dev" "lib/pkgconfig" nativeDeps}:$PKG_CONFIG_PATH"
              export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath nativeDeps}:$LD_LIBRARY_PATH"
              # WebKitGTK uses GIO for https. The dev shell must expose the
              # glib-networking TLS module or every external fetch fails with
              # "Load failed" while curl keeps working.
              export GIO_EXTRA_MODULES="${pkgs.glib-networking}/lib/gio/modules''${GIO_EXTRA_MODULES:+:$GIO_EXTRA_MODULES}"
              export SSL_CERT_FILE="${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt"
              echo "sonarium desktop dev shell"
              echo "  corepack pnpm install"
              echo "  corepack pnpm tauri dev"
            '';
          };
        });

      packages = forAllSystems (pkgs:
        let
          sonarium-desktop = pkgs.callPackage ./packaging/nix/package.nix { };
        in
        {
          default = sonarium-desktop;
          inherit sonarium-desktop;
        });

      formatter = forAllSystems (pkgs: pkgs.nixpkgs-fmt);
    };
}
