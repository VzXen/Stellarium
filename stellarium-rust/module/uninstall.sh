#!/system/bin/sh
# Removing the module also removes the app it delivered.

am force-stop dev.vzxen.stellarium >/dev/null 2>&1
pm uninstall --user 0 dev.vzxen.stellarium >/dev/null 2>&1 &
