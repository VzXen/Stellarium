#!/system/bin/sh
# Stellarium App - install the bundled MoonShot manager APK.
# Magisk/KernelSU extract the module to $MODPATH, then source this file.

APK="$MODPATH/Stellarium.apk"
PKG="dev.vzxen.stellarium"
TMP_APK="/data/local/tmp/stellarium_install.apk"

ui_print "- Installing Stellarium $(grep '^version=' "$MODPATH/module.prop" | cut -d= -f2)"

if [ ! -f "$APK" ]; then
	ui_print "! Stellarium.apk is missing from the module"
	return 1 2>/dev/null || exit 1
fi

# The package installer cannot read module storage directly, so stage a
# world-readable copy in /data/local/tmp first.
if ! cp -f "$APK" "$TMP_APK" || ! chmod 644 "$TMP_APK"; then
	ui_print "! Could not stage the APK for installation"
	rm -f "$TMP_APK"
	return 1 2>/dev/null || exit 1
fi

installed=0
output=$(pm install -r -d --user 0 "$TMP_APK" 2>&1)
echo "$output" | grep -qi "Success" && installed=1
if [ "$installed" -eq 0 ]; then
	output=$(cmd package install -r -d --user 0 "$TMP_APK" 2>&1)
	echo "$output" | grep -qi "Success" && installed=1
fi

if [ "$installed" -eq 1 ]; then
	ui_print "- Stellarium is installed. Open it from the launcher."
elif echo "$output" | grep -qiE "INCONSISTENT_CERTIFICATES|UPDATE_INCOMPATIBLE|signatures do not match"; then
	ui_print "- Replacing the previous Stellarium build..."
	pm uninstall --user 0 "$PKG" >/dev/null 2>&1 ||
		cmd package uninstall --user 0 "$PKG" >/dev/null 2>&1
	if pm install -r -d --user 0 "$TMP_APK" >/dev/null 2>&1 ||
		cmd package install -r -d --user 0 "$TMP_APK" >/dev/null 2>&1; then
		ui_print "- Stellarium is installed. Open it from the launcher."
	else
		ui_print "! The system blocked the background install."
		ui_print "! Reboot, then tap Action on the Stellarium module card."
	fi
else
	ui_print "! The system blocked the background install."
	ui_print "! Reboot, then tap Action on the Stellarium module card."
fi

rm -f "$TMP_APK"
