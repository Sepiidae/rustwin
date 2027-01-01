#!/usr/bin/env bash
# Regenerate assets/icons/ from scripts/icons/draw.swift (macOS only):
#   NAME.png   256×256, the window icon set at run time (both platforms)
#   NAME.icns  for the macOS .app bundles
#   NAME.ico   embedded in the Windows .exe files
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/assets/icons"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

swift "$root/scripts/icons/draw.swift" "$work"

for name in startmenu explorer taskmgr diskusage taskbar; do
  src="$work/$name.png"
  set_dir="$work/$name.iconset"
  mkdir "$set_dir"
  for s in 16 32 128 256 512; do
    sips -z $s $s "$src" --out "$set_dir/icon_${s}x${s}.png" >/dev/null
    sips -z $((s * 2)) $((s * 2)) "$src" --out "$set_dir/icon_${s}x${s}@2x.png" >/dev/null
  done
  iconutil -c icns "$set_dir" -o "$out/$name.icns"
  sips -z 256 256 "$src" --out "$out/$name.png" >/dev/null

  # .ico: PNG-compressed entries (supported since Windows Vista).
  for s in 16 24 32 48 64 256; do
    sips -z $s $s "$src" --out "$work/$name-$s.png" >/dev/null
  done
  python3 -I - "$out/$name.ico" "$work/$name"-{16,24,32,48,64,256}.png <<'EOF'
import struct, sys
out, pngs = sys.argv[1], sys.argv[2:]
data = [open(p, 'rb').read() for p in pngs]
sizes = [struct.unpack('>II', d[16:24]) for d in data]
offset = 6 + 16 * len(data)
header = struct.pack('<HHH', 0, 1, len(data))
entries = b''
for (w, h), d in zip(sizes, data):
    entries += struct.pack('<BBBBHHII', w % 256, h % 256, 0, 0, 1, 32, len(d), offset)
    offset += len(d)
open(out, 'wb').write(header + entries + b''.join(data))
EOF
  echo "assets/icons/$name.{icns,ico,png}"
done
