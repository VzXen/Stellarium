#!/system/bin/sh
# KernelSU/Magisk module action: open Stellarium, installing it if needed.

MODDIR=${0%/*}
PKG=dev.vzxen.stellarium
APK="$MODDIR/Stellarium.apk"
TMP_APK=/data/local/tmp/stellarium_install.apk

if ! pm list packages 2>/dev/null | grep -q "^package:$PKG$"; then
	if [ -f "$APK" ] && cp -f "$APK" "$TMP_APK" && chmod 644 "$TMP_APK"; then
		installed=0
		output=$(pm install -r -d --user 0 "$TMP_APK" 2>&1)
		echo "$output" | grep -qi "Success" && installed=1
		if [ "$installed" -eq 0 ]; then
			output=$(cmd package install -r -d --user 0 "$TMP_APK" 2>&1)
			echo "$output" | grep -qi "Success" && installed=1
		fi
		if [ "$installed" -eq 0 ] &&
			echo "$output" | grep -qiE "INCONSISTENT_CERTIFICATES|UPDATE_INCOMPATIBLE|signatures do not match"; then
			# A previous build was signed with another key.
			pm uninstall --user 0 "$PKG" >/dev/null 2>&1 ||
				cmd package uninstall --user 0 "$PKG" >/dev/null 2>&1
			pm install -r -d --user 0 "$TMP_APK" >/dev/null 2>&1 ||
				cmd package install -r -d --user 0 "$TMP_APK" >/dev/null 2>&1
		fi
		rm -f "$TMP_APK"
	fi
fi

am start --user 0 -n "$PKG/.MainActivity" >/dev/null 2>&1
