package dev.vzxen.stellarium;

import android.content.Context;
import android.hardware.display.DisplayManager;
import android.os.Build;
import android.view.Display;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.concurrent.TimeUnit;

/**
 * Small shared helper for the Quick Settings tiles.
 *
 * <p>Tiles run outside the WebView, so they talk to the daemon directly with
 * the same root commands the manager uses. Nothing here touches the module
 * identity: the daemon still lives at {@code /data/adb/modules/AZenith}.
 */
final class TileSupport {
    static final String SERVICE_BIN =
            "/data/adb/modules/AZenith/system/bin/sys.azenith-service";
    static final String CONFIG_PATH = "/data/adb/.config/AZenith/config.json";
    static final String PROFILE_PATH = "/data/data/zx.azenith/API/current_profile";

    private TileSupport() {
    }

    static JSONObject config(Context context) {
        String raw = read(context, CONFIG_PATH);
        if (raw.trim().isEmpty()) {
            return new JSONObject();
        }
        try {
            return new JSONObject(raw);
        } catch (Exception ignored) {
            return new JSONObject();
        }
    }

    static String read(Context context, String path) {
        Result result = exec("cat '" + path + "' 2>/dev/null", 12);
        return result.code == 0 ? result.out : "";
    }

    static boolean setConfig(Context context, String key, String value) {
        return exec(SERVICE_BIN + " --config-set '" + key + "' '" + value + "'", 20).code == 0;
    }

    static boolean applyProfile(Context context, int profile) {
        return exec(SERVICE_BIN + " --profile " + profile, 30).code == 0;
    }

    /** Panic restore: stop daemons, release charging nodes, save safe defaults. */
    static Result restoreStock() {
        return exec(SERVICE_BIN + " --restore-stock", 45);
    }

    static int currentProfile(Context context) {
        int value = (int) number(read(context, PROFILE_PATH).trim(), 0);
        if (value < 1 || value > 3) {
            value = (int) number(config(context).optString("profile", "2"), 2);
        }
        return value < 1 || value > 3 ? 2 : value;
    }

    static String profileLabel(int profile) {
        switch (profile) {
            case 1:
                return "Performance";
            case 3:
                return "Eco";
            default:
                return "Balanced";
        }
    }

    /** Rounded refresh rates this panel reports, sorted ascending. */
    static List<Integer> refreshRates(Context context) {
        Set<Integer> rates = new LinkedHashSet<>();
        try {
            DisplayManager manager = (DisplayManager) context.getSystemService(Context.DISPLAY_SERVICE);
            Display display = manager == null ? null : manager.getDisplay(Display.DEFAULT_DISPLAY);
            if (display != null) {
                for (Display.Mode mode : display.getSupportedModes()) {
                    rates.add(Math.round(mode.getRefreshRate()));
                }
            }
        } catch (Exception ignored) {
        }
        if (rates.isEmpty()) {
            rates.add(60);
            rates.add(90);
            rates.add(120);
        }
        List<Integer> sorted = new ArrayList<>(rates);
        sorted.removeIf(rate -> rate < 30 || rate > 240);
        java.util.Collections.sort(sorted);
        return sorted;
    }

    static int currentRefresh(Context context) {
        int peak = (int) number(
                exec("settings get system peak_refresh_rate 2>/dev/null", 12).out.trim(),
                0);
        if (peak > 0) {
            return peak;
        }
        try {
            DisplayManager manager = (DisplayManager) context.getSystemService(Context.DISPLAY_SERVICE);
            Display display = manager == null ? null : manager.getDisplay(Display.DEFAULT_DISPLAY);
            if (display != null) {
                return Math.round(display.getRefreshRate());
            }
        } catch (Exception ignored) {
        }
        return 60;
    }

    static boolean setRefresh(Context context, int hz) {
        String command = "settings put system min_refresh_rate " + hz
                + "; settings put system peak_refresh_rate " + hz;
        return exec(command, 15).code == 0;
    }

    static double number(String raw, double fallback) {
        try {
            return Double.parseDouble(raw.trim());
        } catch (Exception ignored) {
            return fallback;
        }
    }

    static Result exec(String command, int timeoutSeconds) {
        try {
            Process process = new ProcessBuilder("su", "-c", command)
                    .redirectErrorStream(true)
                    .start();
            ByteArrayOutputStream buffer = new ByteArrayOutputStream();
            Thread reader = new Thread(() -> {
                byte[] chunk = new byte[8192];
                int count;
                try (InputStream input = process.getInputStream()) {
                    while ((count = input.read(chunk)) != -1) {
                        buffer.write(chunk, 0, count);
                    }
                } catch (Exception ignored) {
                }
            }, "stellarium-tile-reader");
            reader.setDaemon(true);
            reader.start();
            boolean finished = process.waitFor(timeoutSeconds, TimeUnit.SECONDS);
            if (!finished) {
                process.destroyForcibly();
            }
            reader.join(600);
            return new Result(
                    finished ? process.exitValue() : -1,
                    new String(buffer.toByteArray(), StandardCharsets.UTF_8));
        } catch (Exception ignored) {
            return new Result(-1, "");
        }
    }

    static final class Result {
        final int code;
        final String out;

        Result(int code, String out) {
            this.code = code;
            this.out = out == null ? "" : out;
        }
    }
}
