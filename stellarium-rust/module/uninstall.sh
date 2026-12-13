#!/system/bin/sh

#
# Removing the module stops the AZenith daemons, clears their state and
# removes the Stellarium app it delivered.
#
# Copyright (C) 2026-2027 Zexshia
# Licensed under the Apache License, Version 2.0.
#

q() {
    pkill -9 -f "$1"
}

# Auto Cut-Off Charging may still hold the power path at 0.
[ -e /proc/mtk_battery_cmd/en_power_path ] && echo 1 > /proc/mtk_battery_cmd/en_power_path 2>/dev/null

resetprop | awk -F'[][]' '/persist\.sys\.azenith/ {print $2}' | while read -r prop; do
    resetprop -p --delete "$prop"
done

for prop in sys.azenith.state sys.azenith.service sys.azenith.litemode; do
    resetprop --delete "$prop" 2>/dev/null
done

for prop in persist.sys.rynx.learning_enabled persist.sys.rynx.thermalcore-bigdata.path; do
    resetprop -p --delete "$prop" 2>/dev/null
done

rm -rf \
    "/data/adb/.config/AZenith" \
    "/data/AZenith" \
    "/data/data/zx.azenith"
: > "/data/adb/modules/AZenith/remove"

q sys.azenith-rianixiathermalcore
q sys.azenith-service
q sys.azenith-appmonitoring
q sys.azenith-fpsclient

for dir in "/data/adb/ap/bin" "/data/adb/ksu/bin"; do
    [ -d "$dir/zx" ] && rm -rf "$dir/zx"
done

for dir in "/data/adb/ap/bin" "/data/adb/ksu/bin"; do
    [ -d "$dir" ] && find "$dir" -name "sys.azenith-*" -exec rm -f {} +
done

# Remove the app last: pm uninstall stops the package and can tear down this
# shell with it, so every cleanup step above must already be finished.
pm uninstall --user 0 dev.vzxen.stellarium >/dev/null 2>&1
cmd package uninstall --user 0 dev.vzxen.stellarium >/dev/null 2>&1
