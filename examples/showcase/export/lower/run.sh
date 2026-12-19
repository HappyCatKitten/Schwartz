#!/bin/bash
set -eu
ulimit -c 0
cd "$(dirname "$0")"
export W="$PWD"
export TMPDIR="$W/temp" TMP="$W/temp" TEMP="$W/temp" HOME="$W/home" XDG_CACHE_HOME="$W/cache" XDG_CONFIG_HOME="$W/home/.config" XDG_DATA_HOME="$W/home/.local/share"
mkdir -p "$HOME" "$XDG_CACHE_HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$TMPDIR"
UEBIN="${UE_EDITOR:?Set UE_EDITOR to the absolute UnrealEditor-Cmd path}"
mkdir -p "$W/qa" "$W/lab"
exec "$UEBIN" "$W/ue/Sector.uproject" -run=pythonscript -script="$W/ue/Scripts/$1.py" -nullrhi -NoSound -nosplash -nop4 -NoLogTimes -NoLiveCoding -Unattended -NoShaderCompile -NoLoadingScreen -NoAssetRegistryCache -NoZenAutoLaunch -DDC=SectorCache -DDC-ForceMemoryCache -NoCrashReports -NoCrashReportClient -unattended -NoCrashDialog -stdout -FullStdOutLogOutput -NoAnalytics -NoWatchdog -NoVerifyGC -NoAudio -NoPythonPipInstall -NoDataValidation -NoTrace -Trace=none -NoTraceServer -NoAutoConnect -NoTraceThread -CoreLimit=4 -CoreLimitPhysical=4 >"qa/$1.log" 2>&1
