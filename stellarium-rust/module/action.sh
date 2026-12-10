#!/system/bin/sh

#
# Stellarium module action: install (if needed) and open the app.
#
# Copyright (C) 2026-2027 Zexshia
# Licensed under the Apache License, Version 2.0.
#

readonly MODDIR="${0%/*}"
readonly BIN_SVC="$MODDIR/system/bin/sys.azenith-service"
readonly APK_COMP="$MODDIR/Stellarium.apk"
readonly TMP_DIR="/data/local/tmp"
readonly TMP_APK="$TMP_DIR/Stellarium_install.apk"
readonly APP_PKG="dev.vzxen.stellarium"
readonly APP_ACTIVITY="$APP_PKG/.MainActivity"

# Check if app is installed
_app_installed() {
	pm path "$APP_PKG" >/dev/null 2>&1
}

# Check if service binary exists
_service_exists() {
	[ -f "$BIN_SVC" ]
}

# Prepare app files safely
_prepare_apk() {
	if [ ! -f "$APK_COMP" ]; then
		echo "[!] APK not found at $APK_COMP" >&2
		return 1
	fi
	cp "$APK_COMP" "$TMP_APK" || return 1
	chmod 644 "$TMP_APK" || return 1
	return 0
}

# Cleanup temporary APK
_cleanup_apk() {
	[ -f "$TMP_APK" ] && rm -f "$TMP_APK"
}

_launch_app() {
	if command -v am >/dev/null 2>&1; then
		am start --user 0 -n "$APP_ACTIVITY" >/dev/null 2>&1 && return 0
	fi
	monkey -p "$APP_PKG" -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
}

# Install APK with timeout protection
install_manager() {
	local tmp_log="$TMP_DIR/action_install_log.txt"
	local MAX_TIMEOUT=300

	(
		local install_output
		install_output=$(pm install -r -d --user 0 "$TMP_APK" 2>&1)
		if ! echo "$install_output" | grep -iq "Success"; then
			install_output=$(cmd package install -r -d --user 0 "$TMP_APK" 2>&1)
		fi
		if echo "$install_output" | grep -iqE "UPDATE_INCOMPATIBLE|INCONSISTENT_CERTIFICATES|signatures do not match"; then
			pm uninstall --user 0 "$APP_PKG" >/dev/null 2>&1 \
				|| cmd package uninstall --user 0 "$APP_PKG" >/dev/null 2>&1
			install_output=$(pm install -r -d --user 0 "$TMP_APK" 2>&1)
			if ! echo "$install_output" | grep -iq "Success"; then
				install_output=$(cmd package install -r -d --user 0 "$TMP_APK" 2>&1)
			fi
		fi
		echo "$install_output" >"$tmp_log"
	) &
	local pid=$!

	local i=0
	while kill -0 "$pid" 2>/dev/null; do
		clear
		case $((i % 4)) in
		0) echo "[-] Installing Stellarium..." ;;
		1) echo "[/] Installing Stellarium..." ;;
		2) echo "[|] Installing Stellarium..." ;;
		3) echo "[\] Installing Stellarium..." ;;
		*) echo "[-] Installing Stellarium..." ;;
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
		printf "[-] Stellarium installed successfully\n"
		echo "- Launching app..."
		sleep 1
		return 0
	else
		echo "[!] Failed to install Stellarium"
		if echo "$result" | grep -iq "Timeout"; then
			echo "  Error: Installation failed due to Timeout"
			echo "  Possible reason: Your ROM is blocking background install."
		else
			echo "  Log: $result"
		fi
		echo "  Please install Stellarium.apk manually."
		sleep 3
		return 1
	fi
}

clear

if ! _app_installed; then
	echo "[*] App not detected. Preparing installation..."
	sleep 1

	if _prepare_apk; then
		if install_manager; then
			_cleanup_apk
			if _service_exists; then
				"$BIN_SVC" --setup-access >/dev/null 2>&1
			fi
			_launch_app
			exit 0
		else
			_cleanup_apk
			exit 1
		fi
	else
		exit 1
	fi
else
	echo "[*] Launching Stellarium..."
	_launch_app
	exit 0
fi
