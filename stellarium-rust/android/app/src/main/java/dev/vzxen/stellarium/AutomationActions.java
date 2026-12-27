package dev.vzxen.stellarium;

import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;

import org.json.JSONObject;

import java.util.List;
import java.util.Locale;

/**
 * Shared implementation for the external automation surface: deep links,
 * broadcasts, shortcuts and widgets all funnel through these validated
 * profile/recorder actions.
 */
final class AutomationActions {
    static final String ACTION_SET_PROFILE = "dev.vzxen.stellarium.action.SET_PROFILE";
    static final String ACTION_RECORDER = "dev.vzxen.stellarium.action.RECORDER";
    static final String ACTION_QUERY_STATUS = "dev.vzxen.stellarium.action.QUERY_STATUS";
    static final String ACTION_STATUS = "dev.vzxen.stellarium.action.STATUS";

    static final String EXTRA_PROFILE = "profile";
    static final String EXTRA_COMMAND = "command";
    static final String EXTRA_STATUS = "status";

    private static final String RECORD_CMD =
            "/data/adb/.config/AZenith/API/record_cmd";
    private static final String RECORD_STATE =
            "/data/adb/.config/AZenith/API/record_state";

    private AutomationActions() {
    }

    /* ------------------------------------------------------------ */
    /* Profile & recorder primitives                                */
    /* ------------------------------------------------------------ */

    static int profileFromValue(String value) {
        if (value == null) {
            return 0;
        }
        String v = value.trim().toLowerCase(Locale.US);
        if ("performance".equals(v) || "perf".equals(v) || "1".equals(v)) {
            return 1;
        }
        if ("balanced".equals(v) || "balance".equals(v) || "2".equals(v)) {
            return 2;
        }
        if ("eco".equals(v) || "powersave".equals(v) || "3".equals(v)) {
            return 3;
        }
        return 0;
    }

    static String profileName(int profile) {
        if (profile == 1) {
            return "Performance";
        }
        if (profile == 3) {
            return "Eco";
        }
        return "Balanced";
    }

    static int profileFromExtra(Intent intent) {
        if (intent == null) {
            return 0;
        }
        String text = intent.getStringExtra(EXTRA_PROFILE);
        if (text != null) {
            return profileFromValue(text);
        }
        int number = intent.getIntExtra(EXTRA_PROFILE, 0);
        return number >= 1 && number <= 3 ? number : 0;
    }

    static String recorderCommandFromExtra(Intent intent) {
        if (intent == null) {
            return null;
        }
        String command = intent.getStringExtra(EXTRA_COMMAND);
        if (command == null) {
            return null;
        }
        command = command.trim().toLowerCase(Locale.US);
        return ("start".equals(command) || "stop".equals(command)) ? command : null;
    }

    /**
     * Switches to a manual profile, clearing Auto Mode first exactly like the
     * in-app picker and the Quick Settings tile.
     */
    static boolean applyProfile(Context context, int profile) {
        if (context == null || profile < 1 || profile > 3) {
            return false;
        }
        Context app = context.getApplicationContext() != null
                ? context.getApplicationContext() : context;
        JSONObject config = TileSupport.config(app);
        if (config.optBoolean("auto_mode", true)) {
            TileSupport.setConfig(app, "auto_mode", "false");
        }
        boolean ok = TileSupport.applyProfile(app, profile);
        if (ok) {
            DaemonNotifications.update(app, profile, true);
            ProfileWidgetProvider.requestUpdate(app);
        }
        return ok;
    }

    /** Writes start/stop into the daemon's watched recorder command file. */
    static boolean recorderCommand(Context context, String command) {
        if (context == null || command == null) {
            return false;
        }
        String cmd = command.trim().toLowerCase(Locale.US);
        if (!"start".equals(cmd) && !"stop".equals(cmd)) {
            return false;
        }
        Context app = context.getApplicationContext() != null
                ? context.getApplicationContext() : context;
        String shell = "mkdir -p '/data/adb/.config/AZenith/API' && printf '" + cmd
                + "' > '" + RECORD_CMD + "'";
        boolean ok = TileSupport.exec(shell, 12).code == 0;
        if (ok) {
            if (ProfileToasts.enabled(app)) {
                ProfileToasts.showText(app,
                        "start".equals(cmd) ? "Recorder started" : "Recorder stopped");
            }
            ProfileWidgetProvider.requestUpdate(app);
        }
        return ok;
    }

    /** Handles stellarium://profile/<name> and stellarium://recorder/<cmd>. */
    static String handleUri(Context context, Uri uri) {
        if (context == null || uri == null || !"stellarium".equalsIgnoreCase(uri.getScheme())) {
            return null;
        }
        String host = uri.getHost();
        if (host == null) {
            return null;
        }
        host = host.toLowerCase(Locale.US);
        List<String> segments = uri.getPathSegments();
        if ("profile".equals(host) && segments.size() == 1) {
            int profile = profileFromValue(segments.get(0));
            if (profile == 0) {
                return "Unknown Stellarium profile";
            }
            return applyProfile(context, profile)
                    ? profileName(profile) + " mode"
                    : "Could not switch profile";
        }
        if ("recorder".equals(host) && segments.size() == 1) {
            String command = segments.get(0).toLowerCase(Locale.US);
            if (!"start".equals(command) && !"stop".equals(command)) {
                return "Unknown recorder command";
            }
            return recorderCommand(context, command) ? null : "Recorder command failed";
        }
        return null;
    }

    /* ------------------------------------------------------------ */
    /* Status probe (one root call for broadcast + widget)          */
    /* ------------------------------------------------------------ */

    static JSONObject status(Context context) {
        JSONObject status = new JSONObject();
        try {
            if (context == null) {
                return status;
            }
            String command =
                    "echo @profile; cat /data/adb/.config/AZenith/API/current_profile 2>/dev/null; " +
                    "echo @record; cat '" + RECORD_STATE + "' 2>/dev/null; " +
                    "echo @fps; cat /data/adb/.config/AZenith/API/current_fps 2>/dev/null; " +
                    "echo @frametime; cat /data/adb/.config/AZenith/API/current_frametime 2>/dev/null; " +
                    "echo @battery; cat /sys/class/power_supply/battery/capacity 2>/dev/null; " +
                    "echo @temp; cat /sys/class/power_supply/battery/temp 2>/dev/null; " +
                    "cat /sys/class/thermal/thermal_zone*/temp 2>/dev/null | sort -n | tail -n 1; " +
                    "echo @state; getprop sys.azenith.state 2>/dev/null; " +
                    "echo @service; pidof sys.azenith-service 2>/dev/null;";
            String raw = TileSupport.exec(command, 20).out;

            int profile = profileNumber(field(raw, "@profile"));
            if (profile == 0) {
                profile = TileSupport.currentProfile(context);
            }
            String recorderState = field(raw, "@record").trim();
            boolean recording = recorderState.startsWith("recording");
            double fps = number(field(raw, "@fps"), 0);
            if (fps <= 0) {
                double frameTime = number(field(raw, "@frametime"), 0);
                if (frameTime > 0 && frameTime < 1000) {
                    fps = 1000.0 / frameTime;
                }
            }
            double temperature = 0;
            for (String line : field(raw, "@temp").split("\\n")) {
                double t = number(line, 0);
                if (t > 1000) {
                    t /= 1000.0;
                } else if (t > 200) {
                    t /= 10.0;
                }
                temperature = Math.max(temperature, t);
            }
            int battery = (int) number(field(raw, "@battery"), -1);
            String state = field(raw, "@state").trim();
            String service = field(raw, "@service").trim();
            boolean running = "running".equalsIgnoreCase(state) || !service.isEmpty();

            status.put("profile", profile);
            status.put("profileName", profileName(profile));
            status.put("recorderState", recorderState.isEmpty() ? "idle" : recorderState);
            status.put("recording", recording);
            status.put("fps", Math.round(fps * 10.0) / 10.0);
            status.put("temperature", Math.round(temperature * 10.0) / 10.0);
            status.put("battery", battery);
            status.put("daemonRunning", running);
        } catch (Exception ignored) {
        }
        return status;
    }

    static void putStatusExtras(Intent intent, JSONObject status) {
        if (intent == null || status == null) {
            return;
        }
        intent.putExtra("profile", status.optInt("profile", 2));
        intent.putExtra("profileName", status.optString("profileName", "Balanced"));
        intent.putExtra("recorderState", status.optString("recorderState", "idle"));
        intent.putExtra("recording", status.optBoolean("recording", false));
        intent.putExtra("fps", status.optDouble("fps", 0.0));
        intent.putExtra("temperature", status.optDouble("temperature", 0.0));
        intent.putExtra("battery", status.optInt("battery", -1));
        intent.putExtra("daemonRunning", status.optBoolean("daemonRunning", false));
        intent.putExtra(EXTRA_STATUS, status.toString());
    }

    static PendingIntent pendingProfile(Context context, int profile) {
        Intent intent = new Intent(context, AutomationReceiver.class)
                .setAction(ACTION_SET_PROFILE)
                .putExtra(EXTRA_PROFILE, profile);
        return PendingIntent.getBroadcast(context, 100 + profile, intent,
                pendingFlags());
    }

    static PendingIntent pendingRecorder(Context context, String command) {
        Intent intent = new Intent(context, AutomationReceiver.class)
                .setAction(ACTION_RECORDER)
                .putExtra(EXTRA_COMMAND, command);
        return PendingIntent.getBroadcast(context, "start".equals(command) ? 120 : 121,
                intent, pendingFlags());
    }

    private static int pendingFlags() {
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        return flags;
    }

    static String field(String raw, String marker) {
        if (raw == null) {
            return "";
        }
        int start = raw.indexOf(marker);
        if (start < 0) {
            return "";
        }
        int from = start + marker.length();
        int end = raw.indexOf("\n@", from);
        String value = end < 0 ? raw.substring(from) : raw.substring(from, end);
        return value.trim();
    }

    static int profileNumber(String raw) {
        if (raw == null) {
            return 0;
        }
        String text = raw.trim();
        int profile = profileFromValue(text);
        if (profile > 0) {
            return profile;
        }
        try {
            int value = Integer.parseInt(text.split("\\s+")[0]);
            return value >= 1 && value <= 3 ? value : 0;
        } catch (Exception ignored) {
            return 0;
        }
    }

    private static double number(String raw, double fallback) {
        if (raw == null) {
            return fallback;
        }
        try {
            return Double.parseDouble(raw.trim());
        } catch (Exception ignored) {
            return fallback;
        }
    }
}
