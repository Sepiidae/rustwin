#!/usr/bin/env bash
# Build a Windows Installer package (.msi) for Rustwin with WiX Toolset 5.
#
#   scripts/windows-msi.sh VERSION OUT_DIR TARGET
#
# TARGET is x86_64-pc-windows-msvc or aarch64-pc-windows-msvc and must already
# be built with `cargo build --release --target TARGET`. Runs on Windows (Git
# Bash); installs the WiX .NET tool if it is missing.
set -euo pipefail

version=${1:?version}
out=${2:?output directory}
target=${3:?target}
wix_version=5.0.2

case "$target" in
  x86_64-pc-windows-msvc) arch=x64; name=windows-x64 ;;
  aarch64-pc-windows-msvc) arch=arm64; name=windows-arm64 ;;
  *) echo "unsupported target: $target" >&2; exit 2 ;;
esac

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

export PATH="$PATH:$HOME/.dotnet/tools"
if ! command -v wix >/dev/null; then
  dotnet tool install --global wix --version "$wix_version" >/dev/null
fi
wix extension add -g "WixToolset.UI.wixext/$wix_version" >/dev/null

# The installer's licence page wants RTF: wrap the plain MIT text.
{
  printf '{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 Segoe UI;}}\\fs18\n'
  sed -e 's/\\/\\\\/g' -e 's/{/\\{/g' -e 's/}/\\}/g' -e 's/$/\\par/' LICENSE
  printf '}\n'
} >"$work/License.rtf"

# wix.exe is a Windows program: give it a Windows path to the temp file.
rtf="$work/License.rtf"
command -v cygpath >/dev/null && rtf=$(cygpath -w "$rtf")

msi="$out/rustwin-v$version-$name.msi"
wix build packaging/windows/rustwin.wxs \
  -arch "$arch" \
  -ext WixToolset.UI.wixext \
  -d Version="$version" \
  -d BinDir="target/$target/release" \
  -d LicenseRtf="$rtf" \
  -o "$msi"
rm -f "${msi%.msi}.wixpdb"
echo "$msi"
