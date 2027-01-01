#!/usr/bin/env bash
# Build a macOS installer package (.pkg) containing Rustwin's apps.
#
#   scripts/macos-pkg.sh VERSION OUT_DIR TARGET...
#
# Each TARGET (e.g. aarch64-apple-darwin x86_64-apple-darwin) must already be
# built with `cargo build --release --target TARGET`. With several targets the
# binaries are merged into universal ones.
#
# Files written by Installer never get the com.apple.quarantine attribute, so
# the apps open without Gatekeeper prompts once the package itself is allowed.
# The postinstall script clears the attribute anyway, in case the apps were
# copied over an older, quarantined copy.
set -euo pipefail

version=${1:?version}
out=${2:?output directory}
shift 2
[[ $# -gt 0 ]] || { echo "usage: $0 VERSION OUT_DIR TARGET..." >&2; exit 2; }
targets=("$@")

root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

# bin | app name | bundle id suffix | background-only (no Dock icon)
# The start menu shows in the Dock so people can see it's running and click
# the icon to open the menu. The taskbar is a dock itself, so it has none.
apps=(
  "startmenu|Rustwin Start Menu|startmenu|false"
  "explorer|Rustwin Explorer|explorer|false"
  "taskmgr|Rustwin Task Manager|taskmgr|false"
  "diskusage|Rustwin Disk Usage|diskusage|false"
  "taskbar|Rustwin Taskbar|taskbar|true"
)

payload="$work/root/Applications"
mkdir -p "$payload"
installed=()

for spec in "${apps[@]}"; do
  IFS='|' read -r bin name id agent <<<"$spec"
  app="$payload/$name.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$root/assets/icons/$bin.icns" "$app/Contents/Resources/$bin.icns"
  # Offline copy of the manual, opened by Help and Support when there is no browser.
  if [[ "$bin" == startmenu ]]; then
    cp "$root/docs/manual.md" "$app/Contents/Resources/manual.md"
  fi

  inputs=()
  for t in "${targets[@]}"; do inputs+=("$root/target/$t/release/$bin"); done
  if [[ ${#inputs[@]} -gt 1 ]]; then
    lipo -create "${inputs[@]}" -output "$app/Contents/MacOS/$bin"
  else
    cp "${inputs[0]}" "$app/Contents/MacOS/$bin"
  fi

  cat >"$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$name</string>
  <key>CFBundleDisplayName</key><string>$name</string>
  <key>CFBundleIdentifier</key><string>io.github.sepiidae.rustwin.$id</string>
  <key>CFBundleExecutable</key><string>$bin</string>
  <key>CFBundleIconFile</key><string>$bin</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><$agent/>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF
  # Ad-hoc sign the bundle so Apple Silicon runs it and its Info.plist is sealed.
  codesign --force --sign - "$app" >/dev/null 2>&1
  installed+=("/Applications/$name.app")
done

mkdir -p "$work/scripts"
{
  echo '#!/bin/bash'
  echo '# Clear quarantine and start the start menu for the logged-in user.'
  for a in "${installed[@]}"; do
    echo "/usr/bin/xattr -dr com.apple.quarantine \"$a\" 2>/dev/null || true"
  done
  cat <<'EOF'
user=$(/usr/bin/stat -f %Su /dev/console)
if [[ -n "$user" && "$user" != root && "$user" != loginwindow ]]; then
  uid=$(/usr/bin/id -u "$user")
  /bin/launchctl asuser "$uid" /usr/bin/sudo -u "$user" \
    /usr/bin/open "/Applications/Rustwin Start Menu.app" || true
fi
exit 0
EOF
} >"$work/scripts/postinstall"
chmod 755 "$work/scripts/postinstall"

# Install exactly where we say: never "upgrade" a stray copy found elsewhere.
pkgbuild --analyze --root "$work/root" "$work/components.plist" >/dev/null
i=0
while plutil -extract "$i" raw -o - "$work/components.plist" >/dev/null 2>&1; do
  plutil -replace "$i.BundleIsRelocatable" -bool NO "$work/components.plist"
  i=$((i + 1))
done

pkg="$out/rustwin-v$version-macos.pkg"
pkgbuild \
  --root "$work/root" \
  --component-plist "$work/components.plist" \
  --scripts "$work/scripts" \
  --identifier io.github.sepiidae.rustwin \
  --version "$version" \
  --install-location / \
  "$pkg" >/dev/null
echo "$pkg"
