{
  description = "torori";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/7a0f122f5090cf4c2ade2a13a0e229d4e19ba71f";
  };

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      devShell = pkgs.mkShell {
        nativeBuildInputs = with pkgs; [ pkg-config cargo rustc rustfmt clippy ];
      };
    in
    {
      checks.${system}.devShell = devShell;

      devShells.${system}.default = devShell;

      metadata = {
        copyrightHolder = "Nice Thoughts Ranch";
        description = "torori";
        format = "link-target/1";
        license = "Apache-2.0";
        name = "torori";
        path = ".";
        revision = "70ea0f21638f008eaeaf106086ab440a383a521c";
        source = "https://github.com/NTRanch/torori";
        status = "enrolled";
        target = "https://github.com/NTRanch/torori";
      };
    };
}
