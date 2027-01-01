#!/usr/bin/env bash
# Regenerate the screenshots in docs/screenshots/ (used by README.md and
# docs/manual.md). macOS only for now.
#
# Everything runs against a throwaway demo home with made-up files, user
# "Alex", Apple's built-in apps only, the default accent colour and no extra
# disks (RUSTWIN_DEMO=1), so no personal details end up in the images. Each
# app captures only its own window.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/docs/screenshots"
mkdir -p "$out"

cargo build -q -p startmenu -p explorer -p taskmgr -p diskusage -p taskbar --manifest-path "$root/Cargo.toml"
bin="$root/target/debug"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
home="$work/Alex"
mkdir -p "$home"/{Desktop,Documents,Downloads,Pictures,Music,Movies}
cfg="$home/Library/Application Support/rustwin"
mkdir -p "$cfg"

# --- Demo files ---------------------------------------------------------------
docs="$home/Documents"
mkdir -p "$docs/Invoices" "$docs/Recipes" "$docs/Trip to Lisbon"
cat >"$docs/Project plan.txt" <<'EOF'
Garden shed project
===================

1. Clear the corner by the fence
2. Level the ground and lay paving slabs
3. Assemble the frame (two people, one weekend)
4. Roof felt and guttering
5. Paint: sage green, two coats

Budget: 640 for materials, 80 for paint and fixings.
EOF
printf 'Milk\nEggs\nTomatoes\nBasil\nOlive oil\nCoffee beans\n' >"$docs/Shopping list.txt"
printf 'Pasta with tomato and basil\n\nServes 4.\n' >"$docs/Recipes/Pasta.txt"
printf 'Lemon cake\n\n200 g butter, 200 g sugar, 4 eggs.\n' >"$docs/Recipes/Lemon cake.txt"
for m in 01 02 03; do printf 'Invoice 2026-%s\n' "$m" >"$docs/Invoices/Invoice 2026-$m.txt"; done
head -c 180000 /dev/zero >"$docs/Archive 2025.zip"
printf 'Flight: 14 May, 09:40\nHotel: Rua Augusta\n' >"$docs/Trip to Lisbon/Itinerary.txt"
printf 'Meeting notes\n\n- Ship the start menu\n- Add properties\n' >"$home/Desktop/Notes.txt"

# Simple generated landscapes for the Pictures folder (pure Python, no deps).
python3 -I - "$home/Pictures" <<'EOF'
import math, struct, sys, zlib, os
def png(path, w, h, px):
    raw = b''.join(b'\0' + bytes(c for x in range(w) for c in px(x, y)) for y in range(h))
    chunk = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
    with open(path, 'wb') as f:
        f.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0))
                + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b''))
def mix(a, b, t):
    t = max(0.0, min(1.0, t)); return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))
def scene(top, bottom, sun, hills, waves=0.0):
    W, H = 480, 320
    def px(x, y):
        c = mix(top, bottom, y / H)
        sx, sy, r, sc = sun
        if (x - sx) ** 2 + (y - sy) ** 2 < r * r: c = sc
        for i, (base, amp, freq, col) in enumerate(hills):
            if y > base + amp * math.sin(x * freq + i * 1.7) + waves * math.sin(x * 0.2) : c = col
        return c
    return W, H, px
d = sys.argv[1]
for name, s in {
    'Sunset.png': scene((40, 24, 84), (250, 140, 70), (330, 210, 46, (255, 214, 120)),
                        [(230, 14, 0.02, (90, 40, 70)), (262, 10, 0.035, (50, 24, 48))]),
    'Mountain lake.png': scene((120, 180, 240), (220, 236, 250), (90, 70, 30, (255, 250, 220)),
                        [(170, 40, 0.012, (110, 120, 140)), (220, 6, 0.05, (60, 120, 180), ), (250, 4, 0.04, (40, 90, 150))]),
    'Forest.png': scene((170, 215, 190), (235, 245, 225), (380, 60, 26, (255, 255, 235)),
                        [(190, 22, 0.05, (60, 130, 80)), (235, 16, 0.08, (30, 90, 55))]),
    'Desert.png': scene((250, 200, 140), (255, 236, 200), (240, 90, 40, (255, 250, 230)),
                        [(210, 18, 0.015, (220, 160, 90)), (250, 12, 0.025, (190, 120, 60))]),
    'Night sky.png': scene((8, 12, 40), (40, 50, 110), (360, 80, 22, (235, 235, 210)),
                        [(250, 10, 0.03, (20, 22, 40))]),
}.items():
    png(os.path.join(d, name), *s)
EOF

# --- Settings -----------------------------------------------------------------
cat >"$cfg/explorer.json" <<'EOF'
{"view":"Details","sort_by":"Name","ascending":true,"show_hidden":false,"show_preview":true}
EOF
cat >"$cfg/startmenu.json" <<'EOF'
{"app_cache":[],
 "pinned":["/System/Applications/Mail.app","/System/Applications/Calendar.app",
           "/System/Applications/Notes.app","/System/Applications/Music.app"],
 "recent":["/System/Applications/Calculator.app","/System/Applications/Maps.app",
           "/System/Applications/Photos.app","/System/Applications/Reminders.app"],
 "hotkey":"Alt+Space","button_pos":null,"show_button":true}
EOF

# A capture can stall if macOS stops drawing the window (e.g. display asleep);
# give up after two minutes when coreutils' timeout is available.
limit=()
if command -v timeout >/dev/null; then limit=(timeout 120); fi

run() {
  "${limit[@]}" env -i PATH="$PATH" HOME="$home" USER=Alex USERNAME=Alex LANG=en_US.UTF-8 \
    RUSTWIN_DEMO=1 RUSTWIN_INSTANCE_PORT=47999 RUSTWIN_SCREENSHOT_FRAMES=300 \
    RUSTWIN_APP_DIRS="/System/Applications:/System/Applications/Utilities" \
    "$@" >/dev/null 2>&1 || { echo "failed: $*" >&2; return 1; }
}
shot() { # name, then the command with its env
  local name=$1; shift
  run "$@"
  echo "docs/screenshots/$name"
}

shot start-menu.png        RUSTWIN_SCREENSHOT="$out/start-menu.png" "$bin/startmenu"
shot start-menu-search.png RUSTWIN_SCREENSHOT="$out/start-menu-search.png" RUSTWIN_QUERY=cal "$bin/startmenu"
shot start-menu-folders.png RUSTWIN_SCREENSHOT="$out/start-menu-folders.png" RUSTWIN_ALL_PROGRAMS=Utilities \
                           RUSTWIN_APP_DIRS=/System/Applications "$bin/startmenu"
shot start-menu-shutdown.png RUSTWIN_SCREENSHOT="$out/start-menu-shutdown.png" RUSTWIN_CONFIRM_SHUTDOWN=1 "$bin/startmenu"
shot start-button.png      RUSTWIN_SCREENSHOT_BUTTON="$out/start-button.png" "$bin/startmenu"
shot explorer-details.png  RUSTWIN_SCREENSHOT="$out/explorer-details.png" RUSTWIN_SELECT="Project plan.txt" \
                           "$bin/explorer" "$docs"
sed -i '' 's/"view":"Details"/"view":"LargeIcons"/' "$cfg/explorer.json"
shot explorer-pictures.png RUSTWIN_SCREENSHOT="$out/explorer-pictures.png" RUSTWIN_SELECT="Sunset.png" \
                           "$bin/explorer" "$home/Pictures"
shot properties.png        RUSTWIN_SCREENSHOT_PROPS="$out/properties.png" RUSTWIN_PROPERTIES="$docs" \
                           "$bin/explorer" "$docs"
shot taskmgr-processes.png RUSTWIN_SCREENSHOT="$out/taskmgr-processes.png" RUSTWIN_TAB=processes "$bin/taskmgr"
shot taskmgr-performance.png RUSTWIN_SCREENSHOT="$out/taskmgr-performance.png" RUSTWIN_TAB=performance "$bin/taskmgr"
shot diskusage-treemap.png RUSTWIN_SCREENSHOT="$out/diskusage-treemap.png" RUSTWIN_VIEW=treemap "$bin/diskusage"
shot diskusage-sunburst.png RUSTWIN_SCREENSHOT="$out/diskusage-sunburst.png" RUSTWIN_VIEW=sunburst RUSTWIN_METRIC=items "$bin/diskusage"
shot taskbar-windows.png   RUSTWIN_SCREENSHOT="$out/taskbar-windows.png" RUSTWIN_TASKBAR=bar "$bin/taskbar"
shot taskbar-dock.png      RUSTWIN_SCREENSHOT="$out/taskbar-dock.png" RUSTWIN_TASKBAR=dock "$bin/taskbar"
