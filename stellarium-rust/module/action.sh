#!/system/bin/sh
# KernelSU/Magisk module action: open Stellarium, installing it if needed.

MODDIR=${0%/*}
PKG=dev.vzxen.stellarium

if ! pm list packages 2>/dev/null | grep -q "^package:$PKG$"; then
	pm install -r -d --user 0 "$MODDIR/Stellarium.apk" >/dev/null 2>&1 ||
		cmd package install -r -d --user 0 "$MODDIR/Stellarium.apk" >/dev/null 2>&1
fi

am start --user 0 -n "$PKG/.MainActivity" >/dev/null 2>&1
