#!/bin/bash
# Images of the README: gif.sh <program>   (needs ffmpeg)
set -e
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
"$1" --capture "$tmp" tour
cd "$tmp"
for i in start jog edit offset tool mdi vps check motors diagnostic; do cp $i.png "$here/"; done
cp run-25.png "$here/run.png"
{
    show() { echo "file '$1.png'"; echo "duration $2"; }
    show start 1.8; show jog 1.8; show edit 1.8; show vps 2.2
    for i in run-*.png; do show "${i%.png}" 0.15; done
    show run-39 0.8; show check 2.2; show tool 1.8; show motors 2.4; show diagnostic 2.4
    echo "file 'diagnostic.png'"
} > list.txt
ffmpeg -v error -y -f concat -i list.txt -vsync vfr \
    -vf "scale=1100:-1:flags=lanczos,split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
    "$here/tour.gif"
