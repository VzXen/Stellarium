package dev.vzxen.stellarium;

import android.content.Context;
import android.content.pm.PackageManager;
import android.os.Build;
import android.util.Base64;
import android.webkit.JavascriptInterface;

import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.HashSet;
import java.util.Locale;
import java.util.Set;
import java.util.concurrent.TimeUnit;

/**
 * Small root bridge between the bundled WebView UI and the AZenith daemons.
 *
 * <p>The daemons are the real performance engine. They hardcode the module id
 * {@code AZenith}, the config paths below and the {@code zx.azenith} broadcast
 * package, so this bridge leaves every one of those identities untouched. All
 * methods are called from WebView's JavaScript-interface thread, not the UI
 * thread, so a short blocking {@code su} run is safe here.
 */
public final class RootBridge {
    private static final String MODULE_BIN =
            "/data/adb/modules/AZenith/system/bin";
    private static final String SERVICE_BIN = MODULE_BIN + "/sys.azenith-service";
    private static final String PROFILE_BIN = MODULE_BIN + "/sys.azenith-profilesettings";
    private static final String CONFIG_PATH = "/data/adb/.config/AZenith/config.json";
    private static final String APPLIST_PATH =
            "/data/adb/.config/AZenith/gamelist/azenithApplist.json";
    private static final String API_DIR = "/data/data/zx.azenith/API";
    private static final String APPLIST_MIRROR = API_DIR + "/azenithApplist.json";

    /** Only commands this UI can produce are forwarded to profilesettings. */
    private static final Set<String> PROFILE_COMMANDS = new HashSet<>(Arrays.asList(
            "setsgov", "setsIO", "setsMaliGov", "SetGpuCap", "SetFpsgo",
            "applysfimage", "applytouchrate", "SetSustainedGaming",
            "SetDynamicGpuCap", "SetGedAniso", "SetKsm", "SetGamingMemory",
            "SetGamingIo", "setthermalcore", "setrender", "applyprefs"));

    private final Context context;
    private final Object lock = new Object();
    private volatile Boolean rootOk;
    private volatile long rootCheckedAt;
    private String suBinary;

    RootBridge(Context context) {
        this.context = context.getApplicationContext();
    }

    /* ------------------------------------------------------------------ */
    /* JavaScript API                                                     */
    /* ------------------------------------------------------------------ */

    @JavascriptInterface
    public boolean available() {
        return root();
    }

    @JavascriptInterface
    public String snapshot() {
        JSONObject root = new JSONObject();
        try {
            boolean hasRoot = root();
            root.put("root", hasRoot);
            root.put("config", parseObject(hasRoot ? readFile(CONFIG_PATH) : ""));
            root.put("applist", parseObject(hasRoot ? readFile(APPLIST_PATH) : ""));
            root.put("status", hasRoot ? status() : new JSONObject());
            root.put("device", device());
            root.put("available", hasRoot ? availableModes() : new JSONObject());
            JSONObject applist = root.optJSONObject("applist");
            root.put("labels", appLabels(applist));
            root.put("versions", appVersions(applist));
        } catch (Exception ignored) {
            // A malformed snapshot must never take the UI down. The Rust side
            // treats missing fields as "keep the current value".
        }
        return root.toString();
    }

    /** Lightweight poll: no config, app list or sysfs governor reads. */
    @JavascriptInterface
    public String telemetry() {
        JSONObject root = new JSONObject();
        try {
            boolean hasRoot = root();
            root.put("root", hasRoot);
            root.put("status", hasRoot ? status() : new JSONObject());
            root.put("device", device());
        } catch (Exception ignored) {
        }
        return root.toString();
    }

    @JavascriptInterface
    public boolean setConfig(String key, String value) {
        if (!root() || !validKey(key) || !validValue(value)) {
            return false;
        }
        return exec(SERVICE_BIN + " --config-set " + q(key) + " " + q(value), 20).code == 0;
    }

    @JavascriptInterface
    public boolean applyProfile(int profile) {
        if (!root() || profile < 1 || profile > 3) {
            return false;
        }
        return exec(SERVICE_BIN + " --profile " + profile, 30).code == 0;
    }

    @JavascriptInterface
    public boolean profilesettings(String command, String argument) {
        if (!root() || command == null || !PROFILE_COMMANDS.contains(command)) {
            return false;
        }
        String arg = argument == null ? "" : argument.trim();
        if (!arg.matches("[A-Za-z0-9_. -]{0,64}")) {
            return false;
        }
        return exec(PROFILE_BIN + " " + command + (arg.isEmpty() ? "" : " " + q(arg)), 30).code == 0;
    }

    @JavascriptInterface
    public boolean setAppConfig(String pkg, String key, String value) {
        if (!root() || !validPackage(pkg) || !validKey(key) || !validValue(value)) {
            return false;
        }
        synchronized (lock) {
            JSONObject map = parseObject(readFile(APPLIST_PATH));
            JSONObject app = map.optJSONObject(pkg);
            if (app == null) {
                app = newAppConfig();
            }
            try {
                app.put(key, value);
                map.put(pkg, app);
            } catch (Exception ignored) {
                return false;
            }
            return writeAppList(map);
        }
    }

    @JavascriptInterface
    public boolean setAppEnabled(String pkg, boolean enabled) {
        if (!root() || !validPackage(pkg)) {
            return false;
        }
        synchronized (lock) {
            JSONObject map = parseObject(readFile(APPLIST_PATH));
            try {
                if (enabled) {
                    if (map.optJSONObject(pkg) == null) {
                        map.put(pkg, newAppConfig());
                    }
                } else {
                    map.remove(pkg);
                }
            } catch (Exception ignored) {
                return false;
            }
            return writeAppList(map);
        }
    }

    @JavascriptInterface
    public boolean setRefreshRate(int hz) {
        if (!root() || hz < 30 || hz > 240) {
            return false;
        }
        String command = "settings put system min_refresh_rate " + hz
                + "; settings put system peak_refresh_rate " + hz;
        return exec(command, 15).code == 0;
    }

    @JavascriptInterface
    public boolean applyColor(int red, int green, int blue, int saturation) {
        if (!root()) {
            return false;
        }
        String rgb = "service call SurfaceFlinger 1015 i32 1"
                + " f " + (red / 1000f) + " f 0 f 0 f 0 f 0"
                + " f " + (green / 1000f) + " f 0 f 0 f 0 f 0"
                + " f " + (blue / 1000f) + " f 0 f 0 f 0 f 0 f 1";
        boolean ok = exec(rgb, 15).code == 0;
        exec("service call SurfaceFlinger 1022 f " + (saturation / 1000f), 15);
        return ok;
    }

    @JavascriptInterface
    public String deviceName() {
        return Build.MANUFACTURER + " " + Build.MODEL;
    }

    /* ------------------------------------------------------------------ */
    /* Status                                                             */
    /* ------------------------------------------------------------------ */

    private JSONObject status() {
        String command =
                "echo @profile; cat /data/adb/.config/AZenith/API/current_profile 2>/dev/null; " +
                "echo @fps; cat /data/adb/.config/AZenith/API/current_fps 2>/dev/null; " +
                "echo @frametime; cat /data/adb/.config/AZenith/API/current_frametime 2>/dev/null; " +
                "echo @battery; cat /sys/class/power_supply/battery/capacity 2>/dev/null; " +
                "echo @temp; cat /sys/class/power_supply/battery/temp 2>/dev/null; " +
                "cat /sys/class/thermal/thermal_zone*/temp 2>/dev/null | sort -n | tail -n 1; " +
                "echo @uptime; cut -d. -f1 /proc/uptime 2>/dev/null; " +
                "echo @load; cat /proc/loadavg 2>/dev/null; " +
                "echo @refresh; settings get system peak_refresh_rate 2>/dev/null; " +
                "echo @running; /system/bin/toybox pidof sys.azenith-service 2>/dev/null; " +
                "echo @state; getprop sys.azenith.state 2>/dev/null; " +
                "echo @service; getprop sys.azenith.service 2>/dev/null; " +
                "echo @meminfo; cat /proc/meminfo 2>/dev/null";
        String raw = exec(command, 20).out;

        JSONObject status = new JSONObject();
        String profileRaw = field(raw, "@profile");
        int profile = profileNumber(profileRaw);
        try {
            status.put("profile", profile);
            status.put("profileName", profileName(profile));
            double fps = number(field(raw, "@fps"), 0);
            if (fps <= 0) {
                double frameTime = number(field(raw, "@frametime"), 0);
                if (frameTime > 0 && frameTime < 1000) {
                    fps = 1000.0 / frameTime;
                }
            }
            status.put("fps", Math.round(fps * 10.0) / 10.0);
            status.put("battery", (int) number(field(raw, "@battery"), -1));
            double temp = 0;
            for (String line : field(raw, "@temp").split("\n")) {
                double t = number(line, 0);
                // Thermal zones report millidegrees on most kernels, battery
                // temp reports tenths. Normalise both to Celsius.
                if (t > 1000) {
                    t /= 1000.0;
                } else if (t > 200) {
                    t /= 10.0;
                }
                temp = Math.max(temp, t);
            }
            status.put("temperature", Math.round(temp * 10.0) / 10.0);
            status.put("uptime", (long) number(field(raw, "@uptime"), 0));
            status.put("refresh", (int) number(field(raw, "@refresh"), 0));

            String loadRaw = field(raw, "@load");
            double load = 0;
            if (loadRaw != null && !loadRaw.isEmpty()) {
                load = number(loadRaw.split("\\s+")[0], 0);
            }
            int cores = Math.max(1, Runtime.getRuntime().availableProcessors());
            int cpu = (int) Math.max(0, Math.min(100, Math.round(load / cores * 100)));
            status.put("cpu", cpu);

            String running = field(raw, "@running");
            String state = field(raw, "@state");
            String service = field(raw, "@service");
            status.put("service", notBlank(running) || notBlank(service)
                    || (state != null && state.trim().equalsIgnoreCase("running")));
            status.put("state", state == null ? "" : state.trim());

            long totalKb = 0;
            long availableKb = 0;
            String mem = field(raw, "@meminfo");
            if (mem != null) {
                for (String line : mem.split("\n")) {
                    if (line.startsWith("MemTotal:")) {
                        totalKb = (long) number(line.replaceAll("[^0-9]", ""), 0);
                    } else if (line.startsWith("MemAvailable:")) {
                        availableKb = (long) number(line.replaceAll("[^0-9]", ""), 0);
                    }
                }
            }
            if (totalKb > 0) {
                long usedKb = Math.max(0, totalKb - availableKb);
                status.put("ramUsedGb", Math.round(usedKb / 1048576.0 * 10.0) / 10.0);
                status.put("ramPercent", Math.round(usedKb * 100.0 / totalKb));
            }
        } catch (Exception ignored) {
        }
        return status;
    }

    private JSONObject device() {
        JSONObject device = new JSONObject();
        try {
            device.put("model", Build.MANUFACTURER + " " + Build.MODEL);
            device.put("android", Build.VERSION.RELEASE);
            device.put("sdk", Build.VERSION.SDK_INT);
            device.put("cores", Runtime.getRuntime().availableProcessors());
        } catch (Exception ignored) {
        }
        return device;
    }

    private JSONObject availableModes() {
        JSONObject available = new JSONObject();
        String command =
                "echo @cpu; cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors 2>/dev/null; " +
                "echo @io; for b in mmcblk0 mmcblk1 sda sdb sdc; do " +
                "if [ -r /sys/block/$b/queue/scheduler ]; then cat /sys/block/$b/queue/scheduler; break; fi; done; " +
                "echo @mali; for f in /sys/class/devfreq/*.mali; do " +
                "[ -r \"$f/available_governors\" ] && cat \"$f/available_governors\" && break; done";
        String raw = exec(command, 15).out;
        try {
            available.put("cpu", tokens(field(raw, "@cpu"), false));
            available.put("io", tokens(field(raw, "@io"), true));
            available.put("mali", tokens(field(raw, "@mali"), false));
        } catch (Exception ignored) {
        }
        return available;
    }

    private static org.json.JSONArray tokens(String raw, boolean stripBrackets) {
        org.json.JSONArray out = new org.json.JSONArray();
        if (raw == null) {
            return out;
        }
        for (String token : raw.trim().split("\\s+")) {
            String value = stripBrackets
                    ? token.replace("[", "").replace("]", "")
                    : token;
            if (!value.isEmpty() && !value.toLowerCase(Locale.US).startsWith("apu")) {
                out.put(value);
            }
        }
        return out;
    }

    private JSONObject appLabels(JSONObject applist) {
        JSONObject labels = new JSONObject();
        if (applist == null) {
            return labels;
        }
        PackageManager manager = context.getPackageManager();
        java.util.Iterator<String> keys = applist.keys();
        while (keys.hasNext()) {
            String pkg = keys.next();
            try {
                labels.put(pkg, manager
                        .getApplicationLabel(manager.getApplicationInfo(pkg, 0))
                        .toString());
            } catch (Exception ignored) {
            }
        }
        return labels;
    }

    private JSONObject appVersions(JSONObject applist) {
        JSONObject versions = new JSONObject();
        if (applist == null) {
            return versions;
        }
        PackageManager manager = context.getPackageManager();
        java.util.Iterator<String> keys = applist.keys();
        while (keys.hasNext()) {
            String pkg = keys.next();
            try {
                String version = manager.getPackageInfo(pkg, 0).versionName;
                if (version != null) {
                    versions.put(pkg, version);
                }
            } catch (Exception ignored) {
            }
        }
        return versions;
    }

    private static int profileNumber(String raw) {
        if (raw == null) {
            return 0;
        }
        String value = raw.trim().toLowerCase(Locale.US);
        if (value.equals("1") || value.equals("performance")) {
            return 1;
        }
        if (value.equals("2") || value.equals("balanced")) {
            return 2;
        }
        if (value.equals("3") || value.equals("eco") || value.equals("battery")) {
            return 3;
        }
        return 0;
    }

    private static String profileName(int profile) {
        switch (profile) {
            case 1:
                return "performance";
            case 2:
                return "balanced";
            case 3:
                return "battery";
            default:
                return "";
        }
    }

    /* ------------------------------------------------------------------ */
    /* App list                                                           */
    /* ------------------------------------------------------------------ */

    private boolean writeAppList(JSONObject map) {
        String json = map.toString();
        // The manager reads the world-readable mirror first, so refresh it
        // before the daemon copy. Both files must hold the same JSON.
        writeFile(APPLIST_MIRROR, json);
        return writeFile(APPLIST_PATH, json);
    }

    /** Same defaults the upstream Kotlin AppConfig serialises for a new app. */
    private static JSONObject newAppConfig() {
        JSONObject app = new JSONObject();
        try {
            app.put("perf_lite_mode", "default");
            app.put("dnd_on_gaming", "default");
            app.put("app_priority", "default");
            app.put("game_preload", "default");
            app.put("refresh_rate", "default");
            app.put("renderer", "default");
            app.put("resolution_downscale", "default");
            app.put("resolution_fps", "60");
            app.put("bypass_charging", "default");
            app.put("gpu_cap", "default");
            app.put("fpsgo", "default");
            app.put("launch_boost", "default");
            app.put("launch_boost_duration", "default");
            app.put("launch_mem_io", "default");
        } catch (Exception ignored) {
        }
        return app;
    }

    private boolean writeFile(String path, String content) {
        int slash = path.lastIndexOf('/');
        String dir = slash > 0 ? path.substring(0, slash) : "/";
        String encoded = Base64.encodeToString(
                content.getBytes(StandardCharsets.UTF_8), Base64.NO_WRAP);
        String command = "mkdir -p " + q(dir)
                + " && printf %s " + q(encoded)
                + " | base64 -d > " + q(path + ".tmp")
                + " && chmod 644 " + q(path + ".tmp")
                + " && mv -f " + q(path + ".tmp") + " " + q(path);
        return exec(command, 20).code == 0;
    }

    /* ------------------------------------------------------------------ */
    /* Shell helpers                                                      */
    /* ------------------------------------------------------------------ */

    private boolean root() {
        Boolean cached = rootOk;
        if (cached != null) {
            // A successful probe is permanent for this process. A failure is
            // retried later so granting root after the first prompt recovers
            // without forcing the user to reinstall or restart the app.
            if (cached || System.currentTimeMillis() - rootCheckedAt < 20_000) {
                return cached;
            }
        }
        synchronized (lock) {
            if (rootOk != null
                    && (rootOk || System.currentTimeMillis() - rootCheckedAt < 20_000)) {
                return rootOk;
            }
            Result result = exec("id -u", 30);
            rootOk = result.code == 0 && result.out.trim().equals("0");
            rootCheckedAt = System.currentTimeMillis();
            return rootOk;
        }
    }

    private String readFile(String path) {
        Result result = exec("cat " + q(path) + " 2>/dev/null", 15);
        return result.code == 0 ? result.out : "";
    }

    private Result exec(String command, int timeoutSeconds) {
        synchronized (lock) {
            String[] candidates = suBinary != null
                    ? new String[]{suBinary}
                    : new String[]{"su", "/system/bin/su", "/sbin/su"};
            Result last = new Result(-1, "");
            for (String su : candidates) {
                try {
                    Process process = new ProcessBuilder(su, "-c", command)
                            .redirectErrorStream(true)
                            .start();
                    suBinary = su;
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
                    }, "stellarium-su-reader");
                    reader.setDaemon(true);
                    reader.start();

                    boolean finished = process.waitFor(timeoutSeconds, TimeUnit.SECONDS);
                    if (!finished) {
                        process.destroyForcibly();
                        reader.join(800);
                        return new Result(-1, text(buffer));
                    }
                    reader.join(800);
                    return new Result(process.exitValue(), text(buffer));
                } catch (Exception error) {
                    last = new Result(-1, "");
                }
            }
            return last;
        }
    }

    private static String text(ByteArrayOutputStream buffer) {
        return new String(buffer.toByteArray(), StandardCharsets.UTF_8);
    }

    private static String field(String raw, String marker) {
        if (raw == null) {
            return "";
        }
        String[] lines = raw.split("\n", -1);
        for (int i = 0; i < lines.length; i++) {
            if (lines[i].trim().equals(marker)) {
                StringBuilder value = new StringBuilder();
                for (int j = i + 1; j < lines.length; j++) {
                    String line = lines[j].trim();
                    if (line.startsWith("@")) {
                        break;
                    }
                    if (!line.isEmpty()) {
                        if (value.length() > 0) {
                            value.append('\n');
                        }
                        value.append(line);
                    }
                }
                return value.toString();
            }
        }
        return "";
    }

    private static JSONObject parseObject(String raw) {
        if (raw == null || raw.trim().isEmpty()) {
            return new JSONObject();
        }
        try {
            return new JSONObject(raw);
        } catch (Exception ignored) {
            return new JSONObject();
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

    private static boolean notBlank(String value) {
        return value != null && !value.trim().isEmpty();
    }

    private static boolean validKey(String key) {
        return key != null && key.matches("[a-z0-9_]{1,48}");
    }

    private static boolean validValue(String value) {
        return value != null
                && value.length() <= 256
                && value.indexOf('\n') < 0
                && value.indexOf('\r') < 0
                && value.indexOf('\0') < 0;
    }

    private static boolean validPackage(String pkg) {
        return pkg != null && pkg.matches("[A-Za-z0-9_]+(\\.[A-Za-z0-9_]+)+");
    }

    private static String q(String value) {
        return "'" + value.replace("'", "'\\''") + "'";
    }

    private static final class Result {
        final int code;
        final String out;

        Result(int code, String out) {
            this.code = code;
            this.out = out;
        }
    }
}
