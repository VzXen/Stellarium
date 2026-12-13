#
# Stellarium - full AZenith performance engine with the Stellarium app.
#
# Copyright (C) 2026-2027 Zexshia
# Licensed under the Apache License, Version 2.0.
#
# The daemons are the original AZenith binaries. They hardcode the module id
# (AZenith), the config paths and the zx.azenith broadcast package, so those
# identities must not be renamed. The visible module name and the installed
# manager are Stellarium.
#

# Used by Magisk/KSU module installer
# shellcheck disable=SC2034
SKIPUNZIP=1

# Paths
MODULE_CONFIG="/data/adb/.config/AZenith"
HM_DIR="/data/adb/hybrid-mount"
HM_CONFIG="$HM_DIR/config.toml"
API_LEVEL=$(getprop ro.build.version.sdk)
# shellcheck disable=SC2154
readonly APK_COMP="$MODPATH/Stellarium.apk"
readonly TMP_DIR="/data/local/tmp"
readonly TMP_APK="$TMP_DIR/Stellarium_install.apk"
readonly APP_PKG="dev.vzxen.stellarium"
readonly OLD_MODULE="/data/adb/modules/stellarium_app"
readonly OLD_MODULE_UPDATE="/data/adb/modules_update/stellarium_app"

# Create File
make_node() {
	[ ! -f "$2" ] && echo "$1" >"$2"
}

# Prepare app files
_prepare_apk() {
    if [ ! -f "$APK_COMP" ]; then
        echo "[!] APK not found at $APK_COMP" >&2
        return 1
    fi
    echo "- Preparing APK for installation..."
    cp "$APK_COMP" "$TMP_APK" || return 1
    chmod 644 "$TMP_APK" || return 1
    return 0
}

# Cleanup temporary APK
_cleanup_apk() {
    [ -f "$TMP_APK" ] && rm -f "$TMP_APK"
}

# Install APK
install_manager() {
    local apk_path="$1"
    local app_name="$2"
    local tmp_log="$TMP_DIR/install_log.txt"

    local MAX_TIMEOUT=300

    (
        install_output=$(pm install -r -d --user 0 "$apk_path" 2>&1)
        if ! echo "$install_output" | grep -iq "Success"; then
            install_output=$(cmd package install -r -d --user 0 "$apk_path" 2>&1)
        fi

        if echo "$install_output" | grep -iqE "UPDATE_INCOMPATIBLE|INCONSISTENT_CERTIFICATES|signatures do not match"; then
            pm uninstall --user 0 "$APP_PKG" >/dev/null 2>&1 \
                || cmd package uninstall --user 0 "$APP_PKG" >/dev/null 2>&1
            install_output=$(pm install -r -d --user 0 "$apk_path" 2>&1)
            if ! echo "$install_output" | grep -iq "Success"; then
                install_output=$(cmd package install -r -d --user 0 "$apk_path" 2>&1)
            fi
            if echo "$install_output" | grep -iq "Success"; then
                install_output="Success (reinstalled, signature changed)"
            fi
        fi
        echo "$install_output" > "$tmp_log"
    ) &
    local pid=$!

    local i=0
    while kill -0 "$pid" 2>/dev/null; do
        clear
        case $((i % 4)) in
            0) echo "[-] Installing $app_name..." ;;
            1) echo "[/] Installing $app_name..." ;;
            2) echo "[|] Installing $app_name..." ;;
            3) echo "[\] Installing $app_name..." ;;
            *) echo "[-] Installing $app_name..." ;;
        esac
        sleep 0.1
        i=$((i + 1))

        if [ "$i" -ge "$MAX_TIMEOUT" ]; then
            echo "[!] Installation took too long. Stopping..."
            kill -9 "$pid" 2>/dev/null
            echo "Timeout: Installation exceeded 30 seconds" > "$tmp_log"
            break
        fi
    done

    wait "$pid" 2>/dev/null
    clear

    local result
    [ -f "$tmp_log" ] && result=$(cat "$tmp_log")
    rm -f "$tmp_log"

    if echo "$result" | grep -iq "Success"; then
        echo "[-] $app_name installed successfully"
        echo ""
        return 0
    else
        echo "[!] Failed to install $app_name"
        if echo "$result" | grep -iq "Timeout"; then
            echo "  Error: Installation failed due to Timeout"
            echo "  Possible reason: Your ROM is blocking background install."
        else
            echo "  Error log: $(echo "$result" | head -n 2)"
        fi
        echo "! Run module Action"
        echo "! Or unzip the module file, and"
        echo "! install Stellarium.apk manually"
        echo "- Continuing module installation..."
        sleep 3
        return 1
    fi
}


abort_api() {
  echo ""
  echo "! Installation Aborted"
  echo "! Unsupported Android Version Detected"
  echo "! Stellarium requires Android 10 (API 29) or newer."
  abort "! Your device is currently running API $API_LEVEL."
}

abort_corrupted() {
  clear
  echo ""
  echo "! Installation Aborted"
  echo "! The Stellarium package appears to be corrupted or incomplete."
  echo "! Required installation files were not found."
  echo ""
  abort "! Please re-download the module and try again."
}

abort_arch() {
  clear
  echo ""
  echo "! Installation Aborted"
  echo "! Unsupported CPU Architecture Detected"
  echo "! Your device architecture is not compatible with this build of Stellarium."
  echo "! Supported architectures:"
  echo "  - arm64-v8a"
  echo "  - armeabi-v7a"
  abort "! Download the package that matches your device."
}

abort_package_arch() {
  clear
  echo ""
  echo "! Installation Aborted"
  echo "! This Stellarium download contains $PACKAGE_ARCH binaries."
  echo "! Your device needs $ARCH_TMP."
  echo ""
  abort "! Download the $ARCH_TMP package and flash that instead."
}

installation_complete() {
  echo "- Stellarium has been successfully installed"
  echo "- AZenith daemons are active on the next boot"
  echo "- Please reboot your device."
  echo "- Open Stellarium from the launcher or module Action"
  echo "- Grant root access when the app asks"
}

# Display banner
echo ""
echo "              Stellarium             "
echo "         powered by AZenith         "
echo ""
echo "- Installing Stellarium..."

# API Level Check (Requires API 29+; API 29-30 deprecated)
[ "$API_LEVEL" -lt 29 ] && abort_api
if [ "$API_LEVEL" -lt 31 ]; then
  echo "! Warning: Android 10-11 (API $API_LEVEL) support is deprecated."
  echo "! Android 12+ (API 31+) is recommended for full features."
fi

# Remove the old Stellarium-only module so its uninstall hook can never
# remove the app delivered by this module. Its files are not mounted yet on a
# fresh boot, so deleting the directory is safe.
if [ -d "$OLD_MODULE" ] || [ -d "$OLD_MODULE_UPDATE" ]; then
    echo "- Removing the old Stellarium app-only module"
    rm -rf "$OLD_MODULE" "$OLD_MODULE_UPDATE"
fi

# Extract module directories
mkdir -p "$MODULE_CONFIG"
mkdir -p "$MODULE_CONFIG/debug"
mkdir -p "$MODULE_CONFIG/API"
mkdir -p "$MODULE_CONFIG/preload"
mkdir -p "$MODULE_CONFIG/gamelist"
mkdir -p "$MODPATH/system/bin"
[ -f "$MODULE_CONFIG/debug/fps_counter_alwayson" ] || echo false > "$MODULE_CONFIG/debug/fps_counter_alwayson"
[ -f "$MODULE_CONFIG/debug/explicit_fps_mthd" ] || echo use_default > "$MODULE_CONFIG/debug/explicit_fps_mthd"
echo "- Create module config"

# Flashable integrity checkup
echo "- Extracting verify.sh"
# shellcheck disable=SC2154
unzip -o "$ZIPFILE" 'verify.sh' -d "$TMPDIR" >&2
[ ! -f "$TMPDIR/verify.sh" ] && abort_corrupted
# shellcheck source=verify.sh
. "$TMPDIR/verify.sh"

# Target architecture detection
# shellcheck disable=SC2154
case $ARCH in
"arm64") ARCH_TMP="arm64-v8a" ;;
"arm") ARCH_TMP="armeabi-v7a" ;;
*) abort_arch ;;
esac

# The zip ships one architecture only. Older universal packages have no
# module.arch and keep working through the detection above.
unzip -o "$ZIPFILE" 'module.arch' -d "$TMPDIR" >&2 || true
if [ -f "$TMPDIR/module.arch" ]; then
    PACKAGE_ARCH=$(cat "$TMPDIR/module.arch")
    rm -f "$TMPDIR/module.arch"
    if [ "$PACKAGE_ARCH" != "$ARCH_TMP" ]; then
        abort_package_arch
    fi
fi

echo "- Extracting binaries for $ARCH_TMP..."
extract "$ZIPFILE" "libs/$ARCH_TMP/sys.azenith-service" "$TMPDIR"
extract "$ZIPFILE" "libs/$ARCH_TMP/sys.azenith-profilesettings" "$TMPDIR"
extract "$ZIPFILE" "libs/$ARCH_TMP/sys.azenith-rianixiathermalcore" "$TMPDIR"
extract "$ZIPFILE" "libs/$ARCH_TMP/sys.azenith-appmonitoring" "$TMPDIR"
cp "$TMPDIR/libs/$ARCH_TMP/"* "$MODPATH/system/bin/"
rm -rf "$TMPDIR/libs"
echo "- All binaries installed successfully"

# Extract module standard files
echo "- Extracting service.sh..."
extract "$ZIPFILE" service.sh "$MODPATH"
echo "- Extracting post-fs-data.sh..."
extract "$ZIPFILE" post-fs-data.sh "$MODPATH"
echo "- Extracting action.sh..."
extract "$ZIPFILE" action.sh "$MODPATH"
echo "- Extracting cleanup.sh..."
extract "$ZIPFILE" cleanup.sh "$MODPATH"
echo "- Extracting module.prop..."
extract "$ZIPFILE" module.prop "$MODPATH"
cp "$MODPATH/module.prop" "$MODPATH/module.prop.orig"
echo "- Extracting uninstall.sh..."
extract "$ZIPFILE" uninstall.sh "$MODPATH"
if [ ! -f "$MODULE_CONFIG/gamelist/azenithApplist.json" ]; then
    echo "- Extracting Applist.json..."
    extract "$ZIPFILE" azenithApplist.json "$MODULE_CONFIG/gamelist"
fi
echo "- Extracting module banner..."
extract "$ZIPFILE" module.banner.jpg "$MODPATH"

# The service and the app read the daemon API mirror. The original manager
# package is not installed, so create the directory the daemons expect. Root
# owns it; the Stellarium app reads the daemon copy through its root bridge.
mkdir -p /data/data/zx.azenith/API
chmod 755 /data/data/zx.azenith/API 2>/dev/null

# Skip mountify
touch "$MODPATH/skip_mountify"

# Skip hybrid mount
if [ -f "$HM_CONFIG" ]; then
    echo "- Hybrid Mount detected, configuring rules..."

    HM_BIN=""
    if [ -x "/data/adb/modules/hybrid_mount/hybrid-mount" ]; then
        HM_BIN="/data/adb/modules/hybrid_mount/hybrid-mount"
    elif command -v hybrid-mount >/dev/null 2>&1; then
        HM_BIN="hybrid-mount"
    fi

    if [ -n "$HM_BIN" ]; then
        echo "- Found Hybrid Mount CLI at: $HM_BIN"
        $HM_BIN api config-patch --patch '{"rules":{"AZenith":{"default_mode":"ignore"}}}' --apply-runtime >/dev/null 2>&1
        echo "- Runtime policy for AZenith updated to 'ignore'."
    else
        echo "- Warning: CLI binary not found in standard paths. Skipping live patch."
    fi

    if ! grep -q "\[rules\.AZenith\]" "$HM_CONFIG"; then
        {
            echo ""
            echo "[rules.AZenith]"
            echo 'default_mode = "ignore"'
        } >> "$HM_CONFIG"
        echo "- Permanent rule added to config.toml."
    fi
else
    echo "- Hybrid Mount is not installed. Skipping configuration."
fi

# Use symlinks for APatch / KernelSU
# shellcheck disable=SC2154
if [ "$KSU" = "true" ] || [ "$APATCH" = "true" ]; then
    # skip mount on APatch / KernelSU
    touch "$MODPATH/skip_mount"
    echo "- KSU/AP detected, skipping module mount (skip_mount)"
    # symlink ourselves on $PATH
    manager_paths="/data/adb/ap/bin /data/adb/ksu/bin"
    BIN_PATH="/data/adb/modules/AZenith/system/bin"
    for dir in $manager_paths; do
        [ -d "$dir" ] && {
            echo "- Creating symlink in $dir"
            ln -sf "$BIN_PATH/sys.azenith-service" "$dir/sys.azenith-service"
            ln -sf "$BIN_PATH/sys.azenith-service" "$dir/zx" # Binary calls for CLI
            ln -sf "$BIN_PATH/sys.azenith-profilesettings" "$dir/sys.azenith-profilesettings"
            ln -sf "$BIN_PATH/sys.azenith-appmonitoring" "$dir/sys.azenith-appmonitoring"
            ln -sf "$BIN_PATH/sys.azenith-rianixiathermalcore" "$dir/sys.azenith-rianixiathermalcore"
        }
    done
fi

# Apply tweaks based on chipset
echo "- Checking device SoC"
chipset=$(grep -i 'hardware' /proc/cpuinfo | uniq | cut -d ':' -f2 | sed 's/^[ \t]*//')
[ -z "$chipset" ] && chipset="$(getprop ro.board.platform) $(getprop ro.hardware)"
case "$(echo "$chipset" | tr '[:upper:]' '[:lower:]')" in
*mt*)
    soc="MediaTek"
    echo "- Applying tweaks for $soc"
    soctype=1
    ;;
*sm* | *qcom* | *qualcomm* | *sdm* | *snapdragon*)
    soc="Snapdragon"
    echo "- Applying tweaks for $soc"
    soctype=2
    ;;
*exynos* | *universal* | *samsung* | *erd* | *s5e*)
    soc="Exynos"
    echo "- Applying tweaks for $soc"
    soctype=3
    ;;
*unisoc* | *ums*)
    soc="Unisoc"
    echo "- Applying tweaks for $soc"
    soctype=4
    ;;
*gs* | *tensor*)
    soc="Tensor"
    echo "- Applying tweaks for $soc"
    soctype=5
    ;;
*)
    soc="Unknown"
    echo "- Applying tweaks for $chipset"
    soctype=0
    ;;
esac

# SoC type
# 1) MediaTek
# 2) Snapdragon
# 3) Exynos
# 4) Unisoc
# 5) Tensor
# 0) Unknown

if [ ! -f "$MODULE_CONFIG/API/current_modes" ]; then
    echo "- Enabling Auto Mode"
    echo 1 > "$MODULE_CONFIG/API/current_modes"
fi

echo "- Setting up config.json..."
BIN_STAGE="$TMP_DIR/sys.azenith-service"
if [ -f "$MODPATH/system/bin/sys.azenith-service" ]; then
    cp "$MODPATH/system/bin/sys.azenith-service" "$BIN_STAGE" && {
        chmod 0755 "$BIN_STAGE"
        "$BIN_STAGE" --config-set soc_type "$soctype"
        "$BIN_STAGE" --config-set debug_mode false
        rm -f "$BIN_STAGE"
    }
fi

extract "$ZIPFILE" Stellarium.apk "$MODPATH"

# Install the app
APP_INSTALLED=false

if ! _prepare_apk; then
    echo "[!] Failed to prepare APK. Continuing without installing the app..." >&2
else
    if install_manager "$TMP_APK" "Stellarium"; then
        APP_INSTALLED=true
    fi
    _cleanup_apk
fi

# The original AZenith manager uses package zx.azenith and is also labelled
# "Stellarium". If it is left installed, the launcher shows two identical
# icons and the old one opens the retired Compose UI. Remove it only after the
# new manager is in place so a failed install never leaves the device without
# an app.
if [ "$APP_INSTALLED" = true ] && pm list packages 2>/dev/null | grep -q "package:zx.azenith"; then
    echo "- Removing the old AZenith manager app"
    pm uninstall --user 0 zx.azenith >/dev/null 2>&1 || true
    # Uninstalling the old package takes its data directory with it; the
    # daemons still expect their API mirror at this path.
    mkdir -p /data/data/zx.azenith/API
    chmod 755 /data/data/zx.azenith/API 2>/dev/null
fi

# The module is not mounted yet, so the binary is staged to /data/local/tmp
# instead of being run from $MODPATH. --setup-access exposes telemetry sysfs
# nodes and creates the API mirror; the zx.azenith grants fail harmlessly
# because this fork ships its own manager package.
echo "- Setting telemetry access..."
BIN_STAGE="$TMP_DIR/sys.azenith-service"
if [ -f "$MODPATH/system/bin/sys.azenith-service" ]; then
    cp "$MODPATH/system/bin/sys.azenith-service" "$BIN_STAGE" && {
        chmod 0755 "$BIN_STAGE"
        "$BIN_STAGE" --setup-access
        rm -f "$BIN_STAGE"
    }
else
    echo "[!] Telemetry setup skipped: service binary missing"
fi

# Remove old components and leftovers
echo "- Cleaning old files..."
[ -f "/data/local/tmp/module.avatar.webp" ] && rm -f "/data/local/tmp/module.avatar.webp"
if pm list packages 2>/dev/null | grep -q "azenith.toast"; then
    echo "- Uninstalling old components"
    pm uninstall --user 0 azenith.toast > /dev/null 2>&1
fi

set_perm_recursive "$MODPATH/system/bin" 0 0 0755 0755

installation_complete
