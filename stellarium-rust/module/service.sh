#!/system/bin/sh

#
# Copyright (C) 2026-2027 Zexshia
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#      http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
#

readonly MODDIR="${0%/*}"
readonly BIN_MON="$MODDIR/system/bin/sys.azenith-appmonitoring"
readonly BIN_SVC="$MODDIR/system/bin/sys.azenith-service"

# Wait boot to complete
until [ "$(getprop sys.boot_completed)" = "1" ]; do 
    sleep 1
done

# Auto Cut-Off Charging: a previous run may have left the charger disabled.
# Start from a normal power path; the daemon re-applies the cutoff if needed.
[ -e /proc/mtk_battery_cmd/en_power_path ] && echo 1 > /proc/mtk_battery_cmd/en_power_path 2>/dev/null

# Reset anti bootloop
echo "BOOTCOUNT=0" > "$MODDIR/count.sh"

# Clear Old Logs
"$BIN_SVC" --clearlogs

# Remove reboot flag
if [ -f "$MODDIR/reboot" ]; then
    rm -f "$MODDIR/reboot"
fi

# Create Cleanup Files
if [ ! -f /data/adb/service.d/.azenith_cleanup.sh ]; then
  mkdir -p /data/adb/service.d
  cat "$MODDIR/cleanup.sh" > /data/adb/service.d/.azenith_cleanup.sh
  chmod +x /data/adb/service.d/.azenith_cleanup.sh
fi

# Refresh AZenith daemon state
STATE=$(getprop sys.azenith.state)
{ [ -z "$STATE" ] || { [ "$STATE" = "running" ] && [ -z "$(/system/bin/toybox pidof sys.azenith-service)" ]; }; } && {
    setprop sys.azenith.state stopped
    setprop sys.azenith.service ""
}

# Expose public read access on CPU/GPU telemetry sysfs nodes and API mirror so the app reads via File IO without shell polling
"$BIN_SVC" --setup-access

# Exec Binder Companion Daemon
"$BIN_MON"

# Daemon watchdog: supervises sys.azenith-service with bounded restart
# backoff. After repeated failed starts, --rollback-recovery restores the
# last-known-good config (or safe defaults) before the next launch.
CONFIG_DIR="/data/adb/.config/AZenith"
WATCHDOG_PID="$CONFIG_DIR/.watchdog.pid"
WATCHDOG_STOP="$CONFIG_DIR/.watchdog_stop"
ATTEMPTS_FILE="$CONFIG_DIR/.startup_attempts"
WATCHDOG_LOG="$CONFIG_DIR/watchdog.log"
WATCHDOG_MAX_ATTEMPTS=3

mkdir -p "$CONFIG_DIR"
rm -f "$WATCHDOG_STOP"

# Only one supervisor may run for this module. A persisted PID can be reused
# by an unrelated service after a crash, so confirm the cmdline first.
is_azenith_watchdog() {
    # shellcheck disable=SC2249
    case "$1" in
        ''|*[!0-9]*) return 1 ;;
    esac
    [ "$1" -gt 1 ] || return 1
    [ -r "/proc/$1/cmdline" ] || return 1
    wd_cmd=$(tr '\0' ' ' < "/proc/$1/cmdline" 2>/dev/null)
    case "$wd_cmd" in
        *AZenith*service.sh*) return 0 ;;
        *) return 1 ;;
    esac
}

if [ -f "$WATCHDOG_PID" ]; then
    old_pid=$(cat "$WATCHDOG_PID" 2>/dev/null)
    if [ -n "$old_pid" ] && [ "$old_pid" != "$$" ] && is_azenith_watchdog "$old_pid"; then
        exit 0
    fi
fi
echo "$$" > "$WATCHDOG_PID"
trap 'rm -f "$WATCHDOG_PID"' EXIT

notify_watchdog() {
    am broadcast -a zx.azenith.ACTION_MANAGE \
        -n dev.vzxen.stellarium/dev.vzxen.stellarium.DaemonStatusReceiver \
        --es notifytitle "$1" --es notifytext "$2" >/dev/null 2>&1 || true
}

ensure_companion() {
    if /system/bin/toybox pidof sys.azenith-appmonitoring >/dev/null 2>&1 \
        || pidof sys.azenith-appmonitoring >/dev/null 2>&1; then
        return 0
    fi
    echo "$(date '+%Y-%m-%d %H:%M:%S') companion missing; starting appmonitoring" >> "$WATCHDOG_LOG"
    "$BIN_MON"
    sleep 1
}

start_daemon() {
    [ -f "$WATCHDOG_STOP" ] && return 1
    ensure_companion
    attempts=$(cat "$ATTEMPTS_FILE" 2>/dev/null)
    case "$attempts" in
        ''|*[!0-9]*) attempts=0 ;;
        *) ;;
    esac
    if [ "$attempts" -ge "$WATCHDOG_MAX_ATTEMPTS" ]; then
        "$BIN_SVC" --rollback-recovery >> "$WATCHDOG_LOG" 2>&1
        notify_watchdog "AZenith recovery" "Daemon failed $attempts starts; restored the last-known-good config."
        attempts=0
    fi
    attempts=$((attempts + 1))
    echo "$attempts" > "$ATTEMPTS_FILE"
    echo "$(date '+%Y-%m-%d %H:%M:%S') starting daemon attempt=$attempts" >> "$WATCHDOG_LOG"
    "$BIN_SVC" --run
}

: > "$WATCHDOG_LOG"
echo "=== $(date '+%Y-%m-%d %H:%M:%S') watchdog boot ===" >> "$WATCHDOG_LOG"

sleep 1
if [ -f "$WATCHDOG_STOP" ]; then
    rm -f "$WATCHDOG_PID"
    exit 0
fi
start_daemon

fail_count=0
alive_ticks=0
while true; do
    sleep 10
    if [ -f "$WATCHDOG_STOP" ]; then
        echo "$(date '+%H:%M:%S') watchdog stopping" >> "$WATCHDOG_LOG"
        break
    fi
    if /system/bin/toybox pidof sys.azenith-service >/dev/null 2>&1 \
        || pidof sys.azenith-service >/dev/null 2>&1; then
        alive_ticks=$((alive_ticks + 1))
        if [ "$alive_ticks" -ge 2 ]; then
            fail_count=0
        fi
        continue
    fi
    alive_ticks=0
    fail_count=$((fail_count + 1))
    if [ "$fail_count" -le 1 ]; then
        delay=5
    elif [ "$fail_count" -eq 2 ]; then
        delay=10
    elif [ "$fail_count" -eq 3 ]; then
        delay=20
    elif [ "$fail_count" -eq 4 ]; then
        delay=40
    else
        delay=60
    fi
    echo "$(date '+%H:%M:%S') daemon missing restart=$fail_count backoff=${delay}s" >> "$WATCHDOG_LOG"
    notify_watchdog "AZenith watchdog" "Daemon stopped; restarting in ${delay}s (attempt ${fail_count})."
    sleep "$delay"
    if [ -f "$WATCHDOG_STOP" ]; then
        break
    fi
    start_daemon
done
rm -f "$WATCHDOG_PID"
