#!/system/bin/sh
# Stellarium App - install the bundled MoonShot manager APK.
# Magisk/KernelSU extract the module to $MODPATH, then source this file.

APK="$MODPATH/Stellarium.apk"

ui_print "- Installing Stellarium $(grep '^version=' "$MODPATH/module.prop" | cut -d= -f2)"

if [ ! -f "$APK" ]; then
	ui_print "! Stellarium.apk is missing from the module"
	return 1 2>/dev/null || exit 1
fi

ui_print "- Installing the app..."
if pm install -r -d --user 0 "$APK" >/dev/null 2>&1 ||
	cmd package install -r -d --user 0 "$APK" >/dev/null 2>&1; then
	ui_print "- Stellarium is installed. Open it from the launcher."
else
	ui_print "! The system blocked the background install."
	ui_print "! Reboot, then tap Action on the Stellarium module card."
fi
