#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
g++ -O3 -std=c++17 -fPIC -shared qa/preview.cpp -o qa/preview.so
python3 qa/preview.py "$@"
ffmpeg -v error -y -i 'qa/view%02d.ppm' -vf 'tile=3x4:margin=3:padding=3:color=#141b24' -frames:v 1 qa/shots.jpg
