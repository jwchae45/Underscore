#!/usr/bin/env bash
# Unpacks the ONNX Runtime build with its part for GPUs and the OCR model that Underscore ships into core/native/ocr/<platform>/.
set -euo pipefail
# The sha256sum of macOS knows none of these options.
[ "$(uname)" != Darwin ] || sha256sum() { shasum --algorithm 256 "$@"; }

platform=${1:-}
runtime=1.32.0
gpu=onnxruntime_ep_webgpu-0.6.0-py3-none
wheels=https://files.pythonhosted.org/packages
case $platform in
  linux-x64)
    archive=onnxruntime-linux-x64-$runtime.tgz
    sha256=bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503
    wheel=98/57/656e7b4071d754674fc9f749bcd9dc0229efc685b084ca71932a34d7cad4/$gpu-manylinux_2_28_x86_64.whl
    wheel_sha256=791d991f2779ae23cdd273d4689413e798080cfa4b736012ec53da8cd14a7c79
    ;;
  mac-arm64)
    archive=onnxruntime-osx-arm64-$runtime.tgz
    sha256=8ddca23f532b9d4fbb279ba9b08dab6c0ac94fdc9aec2eb44a1db7049216c043
    wheel=b7/36/87398c782af00f7f49efbff0b2e17f650b22788939e9b440a3e576ff73db/$gpu-macosx_14_0_universal2.whl
    wheel_sha256=a4cb7f57f74dcebf6b420413dbc6c7624fa8153ff546dbff2a21109935274cc5
    ;;
  win-x64)
    archive=onnxruntime-win-x64-$runtime.zip
    sha256=aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127
    wheel=0e/12/25312b2220bdf969a6cdc937e0faad9d6456cadbd602e88bced36f1011af/$gpu-win_amd64.whl
    wheel_sha256=00853e242f74f4b9072e1620bce9222547c2f988265eb674b5749680c8d62fb9
    ;;
  *)
    echo "usage: $0 linux-x64|mac-arm64|win-x64" >&2
    exit 1
    ;;
esac

cd "$(dirname "$0")/.."
target=core/native/ocr/$platform
mkdir -p "$target"

# url, file, sha256
fetch() {
  curl --fail --silent --show-error --location --retry 3 --output "$target/$2" "$1"
  echo "$3  $target/$2" | sha256sum --check --quiet
}

# archive, folder
unpack_zip() {
  # The Windows of GitHub has no unzip, but the tar of Windows itself reads zip files.
  if command -v unzip > /dev/null; then unzip -q -o "$1" -d "$2"; else "$SYSTEMROOT/System32/tar.exe" -xf "$1" -C "$2"; fi
}

fetch "https://github.com/microsoft/onnxruntime/releases/download/v$runtime/$archive" "$archive" "$sha256"
case $archive in
  *.zip) unpack_zip "$target/$archive" "$target" ;;
  *) tar --extract --gzip --file "$target/$archive" --directory "$target" ;;
esac
unpacked=$target/${archive%.*}
for name in onnxruntime.dll libonnxruntime.dylib libonnxruntime.so; do
  if [ -f "$unpacked/lib/$name" ]; then cp -L "$unpacked/lib/$name" "$target/"; fi
done
cp "$unpacked/LICENSE" "$unpacked/ThirdPartyNotices.txt" "$target/"

fetch "$wheels/$wheel" gpu.zip "$wheel_sha256"
mkdir -p "$target/gpu"
unpack_zip "$target/gpu.zip" "$target/gpu"
find "$target/gpu/onnxruntime_ep_webgpu" -maxdepth 1 \( -name '*.dll' -o -name '*.dylib' -o -name '*.so' \) -exec cp {} "$target/" \;

# The runtime needs the C++ libraries of Visual Studio, which a computer may not have.
vswhere="${PROGRAMFILES:-} (x86)/Microsoft Visual Studio/Installer/vswhere.exe"
if [ "$platform" = win-x64 ] && [ -f "$vswhere" ]; then
  redist=$("$vswhere" -latest -products '*' -find 'VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT/msvcp140.dll' | tr -d '\r' | sort -V | tail -n 1)
  folder=$(dirname "$(cygpath "$redist")")
  for name in msvcp140 msvcp140_1 msvcp140_atomic_wait vcruntime140 vcruntime140_1; do cp "$folder/$name.dll" "$target/"; done
fi

models=https://huggingface.co/PaddlePaddle
fetch "$models/PP-OCRv6_tiny_det_onnx/resolve/2ba1506c0380b8f0b03dd142459aac66d4421f6c/inference.onnx" \
  tiny-lines.onnx 193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8
fetch "$models/PP-OCRv6_tiny_rec_onnx/resolve/2612ab37152ae0a677521bae4e1e3d4fb4cf7c30/inference.onnx" \
  tiny-letters.onnx 9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6
