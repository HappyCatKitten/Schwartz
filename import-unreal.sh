#!/usr/bin/env bash
# Linux shortcut for trusted source projects. Keep generated files outside the source tree.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ $# -lt 1 || $1 == --help || $1 == -h ]]; then
    printf '%s\n' 'Usage: ./import-unreal.sh PROJECT.uproject [--open] [--map /Game/Maps/Level] [--out NEW_FOLDER]' \
        'Imports all maps by default. Set UE_EDITOR or put UnrealEditor-Cmd on PATH.' \
        'Only open trusted projects. Unreal may run project code and plugins.' \
        'Open dist/index.html to play or conversion/index.html for the report.'
    exit 0
fi
project="$(realpath -e -- "$1")"
shift
if [[ "${project,,}" != *.uproject || ! -f "$project" ]]; then
    echo 'Select an Unreal .uproject file.' >&2
    exit 2
fi
levels=(--all-maps)
preview=(--preview)
out=()
for option in "$@"; do
    case "$option" in
        --map|--map=*|--camera|--camera=*|--ocean-research|--all-maps) levels=() ;;
        --no-build|--preview) preview=() ;;
        --out|--out=*) out=(explicit) ;;
    esac
done
if [[ ${#out[@]} == 0 ]]; then
    name="$(basename "$project")"
    dest="$(dirname "$(dirname "$project")")/${name%.*}-Web"
    candidate="$dest"
    index=1
    while [[ -e "$candidate" || -L "$candidate" ]]; do
        ((index+=1))
        candidate="$dest-$index"
    done
    out=(--out "$candidate")
else
    out=()
fi
exec "$here/schwartz" unreal convert "$project" --physics-bridges --landscapes \
    "${levels[@]}" "${out[@]}" "${preview[@]}" "$@"
