{
  lib,
  stdenv,
  rustPlatform,
  pkg-config,
  alsa-lib,
  libxcb,
  libxkbcommon,
  wayland,
  vulkan-loader,
}:

rustPlatform.buildRustPackage {
  pname = "sonarium-desktop";
  version = "1.0.0-beta.1";

  src = lib.cleanSourceWith {
    src = ../..;
    filter = path: _type: !(builtins.elem (baseNameOf path) [
      "target"
      "node_modules"
      "dist"
      "dist-local"
      "build-flatpak"
      "build-flatpak-repo"
      ".flatpak-builder"
    ]);
  };

  cargoLock = {
    lockFile = ../../Cargo.lock;
  };

  cargoBuildFlags = [ "--locked" "-p" "sonarium-gpui" ];

  nativeBuildInputs = [ pkg-config ];

  buildInputs = lib.optionals stdenv.isLinux [
    alsa-lib
    libxcb
    libxkbcommon
    wayland
    vulkan-loader
  ];

  installPhase = ''
    runHook preInstall

    install -Dm755 target/release/sonarium "$out/bin/sonarium"

    ${lib.optionalString stdenv.isLinux ''
      install -Dm644 packaging/com.sonarium.desktop.desktop \
        "$out/share/applications/com.sonarium.desktop.desktop"
      install -Dm644 packaging/com.sonarium.desktop.metainfo.xml \
        "$out/share/metainfo/com.sonarium.desktop.metainfo.xml"
      install -Dm644 LICENSE "$out/share/licenses/sonarium-desktop/LICENSE"
      install -Dm644 flatpak/icons/com.sonarium.desktop.svg \
        "$out/share/icons/hicolor/scalable/apps/com.sonarium.desktop.svg"
      for size in 32 64 128 256 512; do
        install -Dm644 "flatpak/icons/''${size}x''${size}.png" \
          "$out/share/icons/hicolor/''${size}x''${size}/apps/com.sonarium.desktop.png"
      done
    ''}

    runHook postInstall
  '';

  meta = {
    description = "Native GPUI desktop music player";
    homepage = "https://github.com/sonariumapp/sonarium-desktop";
    license = lib.licenses.agpl3Only;
    mainProgram = "sonarium";
    platforms = lib.platforms.linux ++ lib.platforms.darwin;
  };
}
