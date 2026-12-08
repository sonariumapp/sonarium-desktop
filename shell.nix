# nix-shell compatibility wrapper for the flake dev shell.
{ system ? builtins.currentSystem }:
let
  flake = builtins.getFlake (toString ./.);
in
flake.devShells.${system}.default
