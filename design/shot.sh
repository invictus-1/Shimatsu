#!/bin/bash
# shot.sh <screen> <theme> [size] [page]: a picture of look.html, saved in pictures/. Uses its own empty Edge profile.
cd "$(dirname "$0")"; mkdir -p pictures/old; d=$(cygpath -m "$PWD"); f=pictures/$1-$2.png
[ -f "$f" ] && mv "$f" "pictures/old/$1-$2-$(date +%s).png"
"/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe" --headless=new --disable-gpu --hide-scrollbars --no-first-run --disable-extensions --user-data-dir="$(cygpath -m "$TEMP")/shimatsu-edge" --allow-file-access-from-files --force-device-scale-factor=1.5 --window-size="${3:-1320,812}" --screenshot="$d/$f" "file:///$d/${4:-look}.html?s=$1&t=$2" >/dev/null 2>&1
for i in $(seq 40); do [ -s "$f" ] && break; sleep .25; done; sleep .5; [ -s "$f" ] || echo "no picture: $f"
