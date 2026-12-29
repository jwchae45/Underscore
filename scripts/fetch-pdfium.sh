#!/usr/bin/env bash
# Unpacks the PDFium build that Underscore ships and is tested with into core/native/pdfium/<platform>/.
set -euo pipefail
# The sha256sum of macOS knows none of these options.
[ "$(uname)" != Darwin ] || sha256sum() { shasum --algorithm 256 "$@"; }

platform=${1:-}
release=chromium/7961
case $platform in
  linux-x64) sha256=019665c8877d46fe65f625f80fd714ab07aac68554b0636acf2a2adf9288adb2 ;;
  mac-arm64) sha256=1193a771e0bd934530afa3df73a0d44551d8f4078442e290054e6dd38ded960f ;;
  win-x64) sha256=88276459349b291c41f10422dad0210f007c04d919c8fa56472b6b7c6406adf4 ;;
  *)
    echo "usage: $0 linux-x64|mac-arm64|win-x64" >&2
    exit 1
    ;;
esac

cd "$(dirname "$0")/.."
target=core/native/pdfium/$platform
mkdir -p "$target"
curl --fail --silent --show-error --location --retry 3 --output "$target.tgz" \
  "https://github.com/bblanchon/pdfium-binaries/releases/download/$release/pdfium-$platform.tgz"
echo "$sha256  $target.tgz" | sha256sum --check --quiet
tar --extract --gzip --file "$target.tgz" --directory "$target"
