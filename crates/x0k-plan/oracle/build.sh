#!/bin/sh
# Build the differential harness's two independent oracles from the upstream
# bundles held under third-party/vendor-snapshots/, by the recipe x0k's
# flake.nix uses (`reaverOracle`, `specOracle`):
#
#   reaver-oracle  reaver's Types/Print/Plan modules, unmodified, under
#                  reaver/ReaverOracle.hs
#   spec-oracle    the PLAN specification's own spec/Plan.hs, unmodified,
#                  under spec/SpecOracle.hs
#
#   oracle/build.sh [out-dir]          (default: <checkout>/target/oracles)
#
# Nothing in `cargo build` or `cargo test` needs them: the differ's live
# checks print "NOT RUN" without them. They need git and a GHC whose package
# set holds reaver's build-depends (base vector bytestring base58-bytestring
# containers deepseq directory filepath time cryptohash-sha256 network).
# With nix, for example:
#
#   nix shell --impure --expr 'let p = builtins.getAttr builtins.currentSystem
#     (builtins.getFlake "nixpkgs").legacyPackages; in p.buildEnv {
#     name = "oracles"; paths = [ p.git (p.haskellPackages.ghcWithPackages
#     (h: with h; [ vector base58-bytestring cryptohash-sha256 network ])) ]; }' \
#     -c oracle/build.sh
#
# then run the harness against them:
#
#   X0K_REAVER_ORACLE=target/oracles/reaver-oracle \
#   X0K_SPEC_ORACLE=target/oracles/spec-oracle cargo run --release --bin differ
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$here
while [ ! -d "$root/third-party/vendor-snapshots" ]; do
  if [ "$root" = / ]; then
    echo "oracle/build.sh: no third-party/vendor-snapshots above $here" >&2
    exit 1
  fi
  root=$(dirname "$root")
done
out=${1:-$root/target/oracles}
mkdir -p "$out"
out=$(cd "$out" && pwd)

# The pins the bundle filenames carry, and the flake names beside them.
REAVER_REV=f72fe24da8716200dc89d81f32b65b340e6a9924
PLAN_REV=429816f4b9ac4565829064ced94bbc2cfffee25d

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM

checkout() { # <bundle stem> <rev> <dir>
  git clone --quiet "$root/third-party/vendor-snapshots/$1-$(printf %.8s "$2").bundle" "$3"
  git -C "$3" checkout --quiet "$2"
}

# reaver-oracle: reaver-oracle.cabal's extensions and options, as ghc flags.
checkout reaver "$REAVER_REV" "$work/reaver"
mkdir -p "$work/r"
cp "$work/reaver/src/hs/Types.hs" "$work/reaver/src/hs/Print.hs" "$work/reaver/src/hs/Plan.hs" "$work/r/"
cp "$here/OracleJson.hs" "$work/r/"
sed "s/@REAVER_REV@/$REAVER_REV/" "$here/reaver/ReaverOracle.hs" > "$work/r/ReaverOracle.hs"
ghc -O2 -fno-omit-yields -rtsopts "-with-rtsopts=-K1g -M8g" \
  -XBangPatterns -XBlockArguments -XDeriveAnyClass -XDeriveFoldable \
  -XDeriveFunctor -XDeriveGeneric -XDeriveTraversable -XLambdaCase \
  -XMagicHash -XOverloadedStrings -XViewPatterns -XScopedTypeVariables \
  -XTypeApplications -XConstraintKinds -XImplicitParams -XRankNTypes \
  -i"$work/r" -outputdir "$work/r-build" -o "$out/reaver-oracle" "$work/r/ReaverOracle.hs"

# spec-oracle: spec-oracle.cabal's.
checkout plan "$PLAN_REV" "$work/plan"
mkdir -p "$work/s"
cp "$work/plan/spec/Plan.hs" "$here/OracleJson.hs" "$work/s/"
sed "s/@PLAN_REV@/$PLAN_REV/" "$here/spec/SpecOracle.hs" > "$work/s/SpecOracle.hs"
ghc -O1 -fno-omit-yields -rtsopts "-with-rtsopts=-K1g -M8g" -XScopedTypeVariables \
  -i"$work/s" -outputdir "$work/s-build" -o "$out/spec-oracle" "$work/s/SpecOracle.hs"

echo "oracles: $out/reaver-oracle $out/spec-oracle"
