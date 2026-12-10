#!/system/bin/sh

#
# Deferred cleanup for the Stellarium / AZenith module.
#
# Copyright (C) 2026-2027 Zexshia
# Licensed under the Apache License, Version 2.0.
#

cleanup_modules() {

    # Auto Cut-Off Charging may still hold the power path at 0.
    [ -e /proc/mtk_battery_cmd/en_power_path ] && echo 1 > /proc/mtk_battery_cmd/en_power_path 2>/dev/null

    resetprop | awk -F'[][]' '/persist\.sys\.azenith/ {print $2}' | while read -r prop; do
        resetprop -p --delete "$prop"
    done

    for prop in sys.azenith.state sys.azenith.service sys.azenith.litemode; do
        resetprop --delete "$prop" 2>/dev/null
    done

    for prop in persist.sys.rianixia.learning_enabled persist.sys.rianixia.thermalcore-bigdata.path; do
        resetprop -p --delete "$prop"
    done

    # Wait for PackageManager before uninstalling
    until [ "$(getprop sys.boot_completed)" = "1" ]; do sleep 2; done
    pm uninstall dev.vzxen.stellarium >/dev/null 2>&1

    rm -rf \
        "/data/adb/.config/AZenith" \
        "/data/AZenith" \
        "/data/data/zx.azenith"

    for dir in "/data/adb/ap/bin" "/data/adb/ksu/bin"; do
        rm -rf "$dir/zx"
        [ -d "$dir" ] && find "$dir" -name "sys.azenith-*" -exec rm -f {} +
    done
}

if [ -f /data/adb/modules/AZenith/disable ]; then
    cat /data/adb/modules/AZenith/module.prop.orig > /data/adb/modules/AZenith/module.prop
    rm /data/adb/service.d/.azenith_cleanup.sh
elif [ ! -d /data/adb/modules/AZenith ]; then
    cleanup_modules
    rm /data/adb/service.d/.azenith_cleanup.sh
fi
