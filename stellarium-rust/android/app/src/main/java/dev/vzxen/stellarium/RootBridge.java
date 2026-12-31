package dev.vzxen.stellarium;

import android.app.Activity;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.AdaptiveIconDrawable;
import android.graphics.drawable.Drawable;
import android.hardware.display.DisplayManager;
import android.media.MediaScannerConnection;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.util.Base64;
import android.view.Display;
import android.webkit.JavascriptInterface;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.Date;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.lang.ref.WeakReference;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.TimeUnit;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

import javax.crypto.Cipher;
import javax.crypto.spec.SecretKeySpec;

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
    private static final String AUTOMATION_PATH = "/data/adb/.config/AZenith/automation.json";
    private static final String AUTOMATION_STATUS_PATH =
            "/data/adb/.config/AZenith/automation_status.json";
    private static final String APPLIST_PATH =
            "/data/adb/.config/AZenith/gamelist/azenithApplist.json";
    private static final String API_DIR = "/data/data/zx.azenith/API";
    private static final String APPLIST_MIRROR = API_DIR + "/azenithApplist.json";
    private static final String PROFILE_FILE = API_DIR + "/current_profile";
    private static final String SESSION_HISTORY_PATH =
            "/data/adb/.config/AZenith/API/session_history.json";
    private static final String SESSION_HISTORY_MIRROR = API_DIR + "/session_history.json";
    private static final String DOWNLOAD_DIR = "/storage/emulated/0/Download";
    private static final String BACKUP_KEY = "ZexshiaAZenithSecuredKey";
    private static final String AZENITH_CONFIG_DIR = "/data/adb/.config/AZenith";
    private static final String AZENITH_API_ROOT = AZENITH_CONFIG_DIR + "/API";
    private static final String RECORD_CMD_PATH = AZENITH_API_ROOT + "/record_cmd";
    private static final String RECORD_STATE_PATH = AZENITH_API_ROOT + "/record_state";
    private static final String FRAMERATE_DIR = AZENITH_CONFIG_DIR + "/frameratedata";

    /** Only commands this UI can produce are forwarded to profilesettings. */
    private static final Set<String> PROFILE_COMMANDS = new HashSet<>(Arrays.asList(
            "setsgov", "setsIO", "setsMaliGov", "SetGpuCap", "SetFpsgo",
            "SetCpuCap", "applysfimage", "applytouchrate", "SetSustainedGaming",
            "SetDynamicGpuCap", "SetGedAniso", "SetKsm", "SetGamingMemory",
            "SetGamingIo", "setthermalcore", "setrender", "applyprefs",
            "applysfl", "applymalisched", "applyschedtunes", "applywalt",
            "applyfpsged", "applyfreqbalance", "FSTrimNow", "ClearBg",
            "ApplyLogTuning"));

    /** Keys the upstream manager writes into an AZenith backup file. */
    private static final String[] BACKUP_KEYS = {
            "cpu_limit", "freq_offset", "app_preload", "clear_bg", "app_priority",
            "dnd", "fstrim", "thermalcore", "schedtunes", "sfl", "sf_image",
            "touch_rate", "justintime", "fpsged", "mali_sched", "gpu_cap",
            "ged_aniso", "thermal_guard", "thermal_guard_temp",
            "thermal_guard_battery", "launch_boost", "launch_boost_duration",
            "launch_mem_io", "session_summary", "auto_record", "ksm", "walttunes",
            "disable_trace", "kill_logd", "scheme_config", "disable_thermal",
            "use_fpsgo", "bypass_chg_threshold", "bypass_chg_threshold_enabled",
            "auto_cutoff_charging", "auto_cutoff_threshold", "preload_budget",
            "custom_default_cpu_gov", "custom_powersave_cpu_gov",
            "custom_performance_cpu_gov", "custom_default_io",
            "custom_performance_io", "custom_powersave_io",
            "custom_default_mali_gov", "custom_performance_mali_gov",
            "custom_powersave_mali_gov", "sustained_gaming", "dynamic_gpu_cap",
            "cpu_big_cap", "cpu_little_cap", "logcat_buffer", "logcat_verbosity",
            "disable_auditd", "disable_printk"
    };

    private final Context context;
    private final WeakReference<Activity> activity;
    private final Object lock = new Object();
    private final Object diagLock = new Object();
    private final Handler main = new Handler(Looper.getMainLooper());
    private volatile Boolean rootOk;
    private volatile long rootCheckedAt;
    private String suBinary;
    private volatile String rootManagerCache;
    private JSONObject gpuCache;
    private final Map<String, String> iconCache = new LinkedHashMap<>();
    private static final String[] FPSGO_PATHS = {
            "/sys/kernel/fpsgo/common/force_onoff",
            "/sys/kernel/debug/fpsgo/common/force_onoff",
            "/sys/module/mtk_fpsgo/parameters/force_onoff",
            "/proc/fpsgo/force_onoff",
            "/sys/kernel/fpsgo/fstb/force_onoff",
            "/sys/kernel/fpsgo/common/fpsgo_enable",
            "/sys/pnpmgr/fpsgo_boost/boost_enable"
    };

    /* Diagnostics run from a worker thread so a multi-minute compatibility
       check never blocks the WebView's JavaScript thread. The UI polls it. */
    private volatile boolean diagRunning;
    private volatile boolean diagDone;
    private volatile String diagOutput = "";
    private volatile String diagNode = "";
    private volatile String diagMode = "";
    private volatile String diagNodes = "[]";
    private final Object restartLock = new Object();
    private volatile boolean restartRunning;
    private volatile boolean restartDone;
    private volatile boolean restartOk;
    private volatile String restartMessage = "";

    /* Home snapshot and telemetry are built on a daemon worker thread so the
       WebView never blocks on root probes or sysfs reads while painting.
       JavaScript calls snapshotCached()/telemetryCached(), which return the
       latest built JSON immediately and wake this worker when it is missing
       or older than the TTL. Builds and publishes are serialised. */
    private static final long SNAPSHOT_CACHE_TTL_MS = 20_000L;
    private static final long TELEMETRY_CACHE_TTL_MS = 5_000L;
    private final Object cacheStateLock = new Object();
    private final Object cacheBuildLock = new Object();
    private volatile String snapshotJson = "";
    private volatile long snapshotBuiltAt;
    private volatile String telemetryJson = "";
    private volatile long telemetryBuiltAt;
    private boolean workerRunning;
    private boolean snapshotPending;
    private boolean telemetryPending;
    private boolean snapshotBuilding;
    private boolean telemetryBuilding;

    public RootBridge(Activity activity) {
        this.activity = new WeakReference<>(activity);
        this.context = activity.getApplicationContext();
        // Warm the caches before the WebView opens Home. The worker only
        // touches cache fields; the UI keeps its first frame non-blocking.
        synchronized (cacheStateLock) {
            snapshotPending = true;
            ensureWorkerLocked();
        }
    }

    /* ------------------------------------------------------------------ */
    /* JavaScript API                                                     */
    /* ------------------------------------------------------------------ */

    @JavascriptInterface
    public boolean available() {
        return root();
    }

    /** Clears the cached denial so the user can grant root and retry immediately. */
    @JavascriptInterface
    public boolean retryRoot() {
        synchronized (lock) {
            rootOk = null;
            rootCheckedAt = 0;
        }
        return root();
    }

    /** Opens the installed root manager so the user can grant this app access. */
    @JavascriptInterface
    public boolean openRootManager() {
        String[] managers = {
                "me.weishu.kernelsu",
                "com.rifsxd.ksunext",
                "me.bmax.apatch",
                "com.topjohnwu.magisk"
        };
        PackageManager manager = context.getPackageManager();
        for (String pkg : managers) {
            Intent intent = manager.getLaunchIntentForPackage(pkg);
            if (intent == null) {
                continue;
            }
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            try {
                context.startActivity(intent);
                return true;
            } catch (Exception ignored) {
            }
        }
        return false;
    }

    @JavascriptInterface
    public String snapshot() {
        String json;
        synchronized (cacheBuildLock) {
            json = buildSnapshot();
            publishSnapshot(json);
        }
        return json;
    }

    /** Lightweight poll: no config, app list or sysfs governor reads. */
    @JavascriptInterface
    public String telemetry() {
        String json;
        synchronized (cacheBuildLock) {
            json = buildTelemetry();
            publishTelemetry(json);
        }
        return json;
    }

    /** Returns the cached snapshot JSON immediately, waking a rebuild when needed. */
    @JavascriptInterface
    public String snapshotCached() {
        String cached = snapshotJson;
        boolean missing = cached == null || cached.isEmpty();
        if (missing) {
            requestSnapshot(false);
            return "";
        }
        if (System.currentTimeMillis() - snapshotBuiltAt >= SNAPSHOT_CACHE_TTL_MS) {
            requestSnapshot(false);
        }
        return cached;
    }

    /** Returns the cached telemetry JSON immediately, waking a rebuild when needed. */
    @JavascriptInterface
    public String telemetryCached() {
        String cached = telemetryJson;
        boolean missing = cached == null || cached.isEmpty();
        if (missing) {
            requestTelemetry(false);
            return "";
        }
        if (System.currentTimeMillis() - telemetryBuiltAt >= TELEMETRY_CACHE_TTL_MS) {
            requestTelemetry(false);
        }
        return cached;
    }

    /** Build time (epoch ms) of the cached snapshot, or 0 when never built. */
    @JavascriptInterface
    public long snapshotStamp() {
        String cached = snapshotJson;
        return cached == null || cached.isEmpty() ? 0L : snapshotBuiltAt;
    }

    /** Build time (epoch ms) of the cached telemetry, or 0 when never built. */
    @JavascriptInterface
    public long telemetryStamp() {
        String cached = telemetryJson;
        return cached == null || cached.isEmpty() ? 0L : telemetryBuiltAt;
    }

    /** Forces a fresh snapshot rebuild on the worker; never blocks the caller. */
    @JavascriptInterface
    public void refreshSnapshot() {
        requestSnapshot(true);
    }

    /** Forces a fresh telemetry rebuild on the worker; never blocks the caller. */
    @JavascriptInterface
    public void refreshTelemetry() {
        requestTelemetry(true);
    }

    private void requestSnapshot(boolean force) {
        synchronized (cacheStateLock) {
            if (force) {
                snapshotPending = true;
            } else if (snapshotBuilding || snapshotPending) {
                return;
            } else {
                snapshotPending = true;
            }
            ensureWorkerLocked();
        }
    }

    private void requestTelemetry(boolean force) {
        synchronized (cacheStateLock) {
            if (snapshotBuilding || snapshotPending) {
                // A snapshot rebuild republishes telemetry as well.
                if (force) {
                    snapshotPending = true;
                }
                ensureWorkerLocked();
                return;
            }
            if (force) {
                telemetryPending = true;
            } else if (telemetryBuilding || telemetryPending) {
                return;
            } else {
                telemetryPending = true;
            }
            ensureWorkerLocked();
        }
    }

    private void ensureWorkerLocked() {
        if (workerRunning) {
            return;
        }
        workerRunning = true;
        Thread worker = new Thread(this::runCacheWorker, "stellarium-host-cache");
        worker.setDaemon(true);
        worker.start();
    }

    private void runCacheWorker() {
        while (true) {
            boolean buildSnapshot;
            synchronized (cacheStateLock) {
                if (snapshotPending) {
                    snapshotPending = false;
                    telemetryPending = false;
                    snapshotBuilding = true;
                    buildSnapshot = true;
                } else if (telemetryPending) {
                    telemetryPending = false;
                    telemetryBuilding = true;
                    buildSnapshot = false;
                } else {
                    workerRunning = false;
                    return;
                }
            }
            if (buildSnapshot) {
                try {
                    synchronized (cacheBuildLock) {
                        publishSnapshot(buildSnapshot());
                    }
                } catch (Exception ignored) {
                } finally {
                    synchronized (cacheStateLock) {
                        snapshotBuilding = false;
                    }
                }
            } else {
                try {
                    synchronized (cacheBuildLock) {
                        publishTelemetry(buildTelemetry());
                    }
                } catch (Exception ignored) {
                } finally {
                    synchronized (cacheStateLock) {
                        telemetryBuilding = false;
                    }
                }
            }
        }
    }

    private String buildSnapshot() {
        JSONObject root = new JSONObject();
        try {
            boolean hasRoot = root();
            JSONObject config = parseObject(hasRoot ? readFile(CONFIG_PATH) : "");
            root.put("root", hasRoot);
            root.put("config", config);
            root.put("applist", parseObject(hasRoot ? readFile(APPLIST_PATH) : ""));
            root.put("installed", installedApps());
            root.put("status", hasRoot ? status() : new JSONObject());
            root.put("device", device());
            root.put("engine", engine(hasRoot));
            root.put("available", hasRoot ? availableModes() : new JSONObject());
            root.put("features", featuresFrom(config, hasRoot));
            root.put("hardware", hardware(hasRoot));
            root.put("prefs", prefsJson());
            JSONObject applist = root.optJSONObject("applist");
            root.put("labels", appLabels(applist));
            root.put("versions", appVersions(applist));
            root.put("sessions", sessionHistory(hasRoot));
            root.put("extras", parseObject(extrasState()));
            root.put("recorder", parseObject(recorderState()));
            root.put("automation", parseObject(automationState()));
        } catch (Exception ignored) {
            // A malformed snapshot must never take the UI down. The Rust side
            // treats missing fields as "keep the current value".
        }
        return root.toString();
    }

    private String buildTelemetry() {
        JSONObject root = new JSONObject();
        try {
            boolean hasRoot = root();
            root.put("root", hasRoot);
            root.put("status", hasRoot ? status() : new JSONObject());
            root.put("device", device());
            root.put("sessions", sessionHistory(hasRoot));
        } catch (Exception ignored) {
        }
        return root.toString();
    }

    private void publishSnapshot(String json) {
        JSONObject snapshot;
        try {
            snapshot = new JSONObject(json);
        } catch (Exception ignored) {
            return;
        }
        JSONObject telemetry = new JSONObject();
        boolean hasRoot = snapshot.optBoolean("root", false);
        try {
            telemetry.put("root", hasRoot);
            JSONObject status = snapshot.optJSONObject("status");
            telemetry.put("status", hasRoot && status != null ? status : new JSONObject());
            JSONObject device = snapshot.optJSONObject("device");
            telemetry.put("device", device != null ? device : new JSONObject());
            JSONArray sessions = snapshot.optJSONArray("sessions");
            telemetry.put("sessions", sessions != null ? sessions : new JSONArray());
        } catch (Exception ignored) {
        }
        long now = System.currentTimeMillis();
        snapshotJson = json;
        snapshotBuiltAt = now;
        telemetryJson = telemetry.toString();
        telemetryBuiltAt = now;
        synchronized (cacheStateLock) {
            telemetryPending = false;
        }
    }

    private void publishTelemetry(String json) {
        long now = System.currentTimeMillis();
        telemetryJson = json;
        telemetryBuiltAt = now;
    }

    @JavascriptInterface
    public boolean setConfig(String key, String value) {
        if (!root() || !validKey(key) || !validValue(value)) {
            return false;
        }
        boolean ok = exec(SERVICE_BIN + " --config-set " + q(key) + " " + q(value), 20).code == 0;
        if (ok) {
            // config.json changed: wake a snapshot rebuild right away so the
            // next poll sees the new values instead of the 20 s cache.
            snapshotBuiltAt = 0;
            requestSnapshot(true);
        }
        return ok;
    }

    @JavascriptInterface
    public boolean applyProfile(int profile) {
        if (!root() || profile < 1 || profile > 3) {
            return false;
        }
        boolean ok = exec(SERVICE_BIN + " --profile " + profile, 30).code == 0;
        if (ok) {
            // App-side per-profile panel rate. The daemon keeps owning the
            // profile itself; switches made by the daemon are not changed.
            applyStoredProfileRefresh(profile);
        }
        return ok;
    }

    /**
     * Applies the panel refresh rate saved for a profile through Stellarium's
     * own profile switch or the Quick Settings tile. Honest no-op for unknown
     * values; the OS setting itself persists across reboots.
     */
    @JavascriptInterface
    public boolean applyProfileRefresh(int profile) {
        if (!root() || profile < 1 || profile > 3) {
            return false;
        }
        String raw = prefs().getString("ui.profileRefresh." + profile, "");
        if (raw == null || raw.trim().isEmpty()) {
            return false;
        }
        String value = raw.trim();
        if ("auto".equalsIgnoreCase(value)) {
            return exec("settings delete system min_refresh_rate; settings delete system peak_refresh_rate", 15).code == 0;
        }
        int hz = (int) number(value, 0);
        if (hz < 30 || hz > 240) {
            return false;
        }
        return exec("settings put system min_refresh_rate " + hz
                + "; settings put system peak_refresh_rate " + hz, 15).code == 0;
    }

    private void applyStoredProfileRefresh(int profile) {
        try {
            String raw = prefs().getString("ui.profileRefresh." + profile, "");
            if (raw == null || raw.trim().isEmpty()) {
                return;
            }
            String value = raw.trim();
            if ("auto".equalsIgnoreCase(value)) {
                exec("settings delete system min_refresh_rate; settings delete system peak_refresh_rate", 15);
                return;
            }
            int hz = (int) number(value, 0);
            if (hz >= 30 && hz <= 240) {
                exec("settings put system min_refresh_rate " + hz
                        + "; settings put system peak_refresh_rate " + hz, 15);
            }
        } catch (Exception ignored) {
        }
    }

    /* ------------------------------------------------------------------ */
    /* System tweaks: animation scale, charge limit, DNS, kernel controls  */
    /* ------------------------------------------------------------------ */

    private static String cleanSetting(String value) {
        if (value == null) {
            return "";
        }
        String trimmed = value.trim();
        if (trimmed.isEmpty() || trimmed.equalsIgnoreCase("null")) {
            return "";
        }
        return trimmed;
    }

    /* ------------------------------------------------------------------ */
    /* System tweak probes: Android settings + charge limit nodes           */
    /* ------------------------------------------------------------------ */

    /** Known percentage charge-limit nodes, including Pixel and LG paths. */
    private static final String[] CHARGE_LIMIT_NODES = {
            "/sys/class/power_supply/battery/charge_control_end_threshold",
            "/sys/class/power_supply/battery/charge_stop_level",
            "/sys/class/power_supply/battery/charge_limit",
            "/sys/class/power_supply/battery/charging_limit",
            "/sys/class/power_supply/battery/batt_charge_limit",
            "/sys/class/power_supply/battery/limit_charge",
            "/sys/class/power_supply/battery/stop_charge_level",
            "/sys/devices/platform/google,charger/charge_stop_level",
            "/sys/module/lge_battery/parameters/charge_stop_level",
    };

    /** Glob patterns for vendor charge-limit nodes exposed under another supply. */
    private static final String CHARGE_LIMIT_GLOBS =
            " /sys/class/power_supply/*/charge_control_end_threshold"
                    + " /sys/class/power_supply/*/charge_stop_level"
                    + " /sys/class/power_supply/*/charge_limit"
                    + " /sys/class/power_supply/*/charging_limit"
                    + " /sys/class/power_supply/*/batt_charge_limit"
                    + " /sys/class/power_supply/*/*charge*limit*"
                    + " /sys/class/power_supply/*/*charge*stop*"
                    + " /sys/class/power_supply/*/*stop*charge*"
                    + " /sys/class/power_supply/*/*charging*limit*";

    private static String chargeLimitCandidates() {
        StringBuilder out = new StringBuilder();
        for (String path : CHARGE_LIMIT_NODES) {
            out.append(' ').append(path);
        }
        return out.append(CHARGE_LIMIT_GLOBS).toString();
    }

    /**
     * Effective animation scale. Android treats an unset scale as the
     * platform default 1.0, which {@code settings get} prints as "null";
     * reading through the resolver keeps the real default visible.
     */
    private double readAnimationScale(String key) {
        try {
            return Settings.Global.getFloat(context.getContentResolver(), key, 1.0f);
        } catch (Exception ignored) {
            return -1;
        }
    }

    /** Stored integer global setting, or {@code fallback} when unset/unreadable. */
    private int readGlobalInt(String key, int fallback) {
        try {
            return Settings.Global.getInt(context.getContentResolver(), key, fallback);
        } catch (Exception ignored) {
            return fallback;
        }
    }

    /**
     * Wi-Fi scan throttling defaults to enabled on Android 10+ even when the
     * global key was never written explicitly.
     */
    private int readWifiScanThrottle() {
        return readGlobalInt("wifi_scan_throttle_enabled", Build.VERSION.SDK_INT >= 29 ? 1 : -1);
    }

    /** Strict resolver read for write verification: -1 when unreadable. */
    private double readAnimationScaleStrict(String key) {
        try {
            return Settings.Global.getFloat(context.getContentResolver(), key, -1.0f);
        } catch (Exception ignored) {
            return -1;
        }
    }

    /** Shell read-back when it reported a value, resolver with -1 otherwise. */
    private double verifiedAnimationScale(String key, String shellLine) {
        double parsed = number(cleanSetting(shellLine), -1);
        if (parsed >= 0) {
            return parsed;
        }
        return readAnimationScaleStrict(key);
    }

    /** First numeric PID token from a {@code pidof} output, or an empty string. */
    private static String pidToken(String raw) {
        if (raw == null) {
            return "";
        }
        for (String token : raw.trim().split("\\s+")) {
            if (token.matches("[0-9]{1,7}")) {
                return token;
            }
        }
        return "";
    }

    private static String firstToken(String raw) {
        if (raw == null) {
            return "";
        }
        for (String line : raw.split("\n")) {
            String trimmed = line.trim();
            if (!trimmed.isEmpty()) {
                return trimmed.split("\\s+")[0];
            }
        }
        return "";
    }

    private static JSONArray tokenArray(String raw) {
        JSONArray out = new JSONArray();
        if (raw == null) {
            return out;
        }
        Set<String> seen = new HashSet<>();
        for (String token : raw.trim().split("\\s+")) {
            if (token.isEmpty() || token.length() > 32 || !token.matches("[A-Za-z0-9_.-]+")) {
                continue;
            }
            if (seen.add(token)) {
                try {
                    out.put(token);
                } catch (Exception ignored) {
                }
            }
        }
        return out;
    }

    private static boolean validDnsHostname(String host) {
        if (host == null) {
            return false;
        }
        String value = host.trim();
        if (value.isEmpty() || value.length() > 253 || value.indexOf('.') < 0) {
            return false;
        }
        for (String label : value.split("\\.", -1)) {
            if (label.isEmpty() || label.length() > 63) {
                return false;
            }
            if (label.startsWith("-") || label.endsWith("-")) {
                return false;
            }
            for (int i = 0; i < label.length(); i++) {
                char c = label.charAt(i);
                boolean ok = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z')
                        || (c >= '0' && c <= '9') || c == '-';
                if (!ok) {
                    return false;
                }
            }
        }
        return true;
    }

    private static boolean near(double value, double target) {
        return Math.abs(value - target) < 0.01;
    }

    private static List<String> tokenList(String raw) {
        List<String> out = new ArrayList<>();
        if (raw == null) {
            return out;
        }
        for (String token : raw.trim().split("\\s+")) {
            if (!token.isEmpty() && token.matches("[A-Za-z0-9_-]{1,24}") && !out.contains(token)) {
                out.add(token);
            }
        }
        return out;
    }

    /**
     * Reads every system-tweak target from the device in one root shell.
     * Capability flags stay false when the kernel or Android setting does not
     * expose a value, so the UI can show an honest unsupported state.
     */
    @JavascriptInterface
    public String extrasState() {
        JSONObject out = new JSONObject();
        try {
            out.put("available", false);
            out.put("animMode", "");
            out.put("animAvailable", false);
            out.put("dnsMode", "");
            out.put("dnsSpecifier", "");
            out.put("dnsAvailable", false);
            out.put("chargeSupported", false);
            out.put("chargePath", "");
            out.put("chargeCurrent", -1);
            out.put("tcpAvailable", new JSONArray());
            out.put("tcpCurrent", "");
            out.put("tcpDefault", "");
            out.put("cpuIdleAvailable", new JSONArray());
            out.put("cpuIdleCurrent", "");
            out.put("cpuIdleDefault", "");
            out.put("wifiPowerSaveSupported", false);
            out.put("wifiPowerSaveInterface", "");
            out.put("wifiPowerSave", false);
            out.put("wifiScanSupported", false);
            out.put("wifiScanThrottle", false);
            out.put("powerSupported", false);
            out.put("powerStatus", "");
            out.put("plugged", JSONObject.NULL);
            if (!root()) {
                return out.toString();
            }
            String command =
                    "echo @anim; settings get global window_animation_scale 2>/dev/null;"
                            + " settings get global transition_animation_scale 2>/dev/null;"
                            + " settings get global animator_duration_scale 2>/dev/null;"
                            + " echo @dnsMode; settings get global private_dns_mode 2>/dev/null;"
                            + " echo @dnsSpec; settings get global private_dns_specifier 2>/dev/null;"
                            + " echo @charge; found=0; ro=''; for p in " + chargeLimitCandidates() + "; do"
                            + " [ -f \"$p\" ] || continue;"
                            + " v=$(cat \"$p\" 2>/dev/null);"
                            + " case \"$v\" in ''|*[!0-9]*) continue;; esac;"
                            + " [ \"$v\" -ge 0 ] && [ \"$v\" -le 100 ] || continue;"
                            + " if [ -w \"$p\" ]; then echo \"$p $v w=1\"; found=1; break; fi;"
                            + " if [ -z \"$ro\" ]; then ro=\"$p $v w=0\"; fi;"
                            + " done; [ \"$found\" = 1 ] || [ -z \"$ro\" ] || echo \"$ro\";"
                            + " echo @tcp; cat /proc/sys/net/ipv4/tcp_available_congestion_control 2>/dev/null;"
                            + " echo @tcpCur; cat /proc/sys/net/ipv4/tcp_congestion_control 2>/dev/null;"
                            + " echo @cpuidle; cat /sys/devices/system/cpu/cpuidle/available_governors 2>/dev/null;"
                            + " echo @cpuidleCur; cat /sys/devices/system/cpu/cpuidle/current_governor 2>/dev/null;"
                            + " iface=$(for d in /sys/class/net/*; do [ -d \"$d/wireless\" ] && basename \"$d\" && break; done);"
                            + " echo @wifiIface; echo \"$iface\";"
                            + " echo @wifiPs; if [ -n \"$iface\" ]; then"
                            + " (iw dev \"$iface\" get power_save 2>/dev/null"
                            + " || /system/bin/iw dev \"$iface\" get power_save 2>/dev/null"
                            + " || /vendor/bin/iw dev \"$iface\" get power_save 2>/dev/null); fi;"
                            + " echo @wifiScan; settings get global wifi_scan_throttle_enabled 2>/dev/null;"
                            + " echo @power; cat /sys/class/power_supply/battery/status 2>/dev/null;"
                            + " echo @plugged; pl=unknown;"
                            + " for d in /sys/class/power_supply/*; do"
                            + " t=$(cat \"$d/type\" 2>/dev/null); o=$(cat \"$d/online\" 2>/dev/null);"
                            + " case \"$t\" in Mains|USB|Wireless|USB_C|USB_PD|Dock|Wired)"
                            + " if [ -n \"$o\" ]; then pl=0; if [ \"$o\" = 1 ]; then pl=1; break; fi; fi;; esac; done;"
                            + " echo \"$pl\"";
            String raw = exec(command, 20).out;
            out.put("available", raw != null && !raw.trim().isEmpty());

            String[] anim = field(raw, "@anim").split("\n");
            double animA = anim.length > 0 ? number(cleanSetting(anim[0]), -1) : -1;
            double animB = anim.length > 1 ? number(cleanSetting(anim[1]), -1) : -1;
            double animC = anim.length > 2 ? number(cleanSetting(anim[2]), -1) : -1;
            if (animA < 0) {
                animA = readAnimationScale("window_animation_scale");
            }
            if (animB < 0) {
                animB = readAnimationScale("transition_animation_scale");
            }
            if (animC < 0) {
                animC = readAnimationScale("animator_duration_scale");
            }
            if (animA >= 0 && animB >= 0 && animC >= 0) {
                out.put("animAvailable", true);
                String mode = "custom";
                if (near(animA, 0) && near(animB, 0) && near(animC, 0)) {
                    mode = "off";
                } else if (near(animA, 0.5) && near(animB, 0.5) && near(animC, 0.5)) {
                    mode = "fast";
                } else if (near(animA, 1) && near(animB, 1) && near(animC, 1)) {
                    mode = "normal";
                }
                out.put("animMode", mode);
            }

            String dnsMode = cleanSetting(field(raw, "@dnsMode"));
            String dnsSpec = cleanSetting(field(raw, "@dnsSpec"));
            if ("off".equals(dnsMode) || "opportunistic".equals(dnsMode) || "hostname".equals(dnsMode)) {
                out.put("dnsAvailable", true);
                out.put("dnsMode", dnsMode);
                if ("hostname".equals(dnsMode) && validDnsHostname(dnsSpec)) {
                    out.put("dnsSpecifier", dnsSpec.trim());
                }
            }

            String chargeRaw = field(raw, "@charge").trim();
            if (!chargeRaw.isEmpty()) {
                String[] bits = chargeRaw.split("\\s+");
                String path = bits[0];
                int current = bits.length > 1 ? (int) number(bits[1], -1) : -1;
                boolean writable = bits.length > 2 && bits[2].equals("w=1");
                if (path.startsWith("/sys/") && current >= 0) {
                    out.put("chargePath", path);
                    out.put("chargeCurrent", current);
                    out.put("chargeSupported", writable);
                    if (writable && !path.equals(prefs().getString("ui.chargeNode", ""))) {
                        prefs().edit().putString("ui.chargeNode", path).commit();
                    }
                }
            }

            JSONArray tcp = tokenArray(field(raw, "@tcp"));
            String tcpCurrent = firstToken(field(raw, "@tcpCur"));
            out.put("tcpAvailable", tcp);
            if (!tcpCurrent.isEmpty()) {
                out.put("tcpCurrent", tcpCurrent);
                String saved = cleanSetting(prefs().getString("ui.tcpCongestionDefault", ""));
                out.put("tcpDefault", saved.isEmpty() ? tcpCurrent : saved);
            }

            JSONArray idle = tokenArray(field(raw, "@cpuidle"));
            String idleCurrent = firstToken(field(raw, "@cpuidleCur"));
            out.put("cpuIdleAvailable", idle);
            if (!idleCurrent.isEmpty()) {
                out.put("cpuIdleCurrent", idleCurrent);
                String saved = cleanSetting(prefs().getString("ui.cpuIdleDefault", ""));
                out.put("cpuIdleDefault", saved.isEmpty() ? idleCurrent : saved);
            }

            String iface = firstToken(field(raw, "@wifiIface"));
            if (!iface.isEmpty() && iface.matches("[A-Za-z0-9_.-]{1,32}")) {
                out.put("wifiPowerSaveInterface", iface);
            }
            String wifiPs = field(raw, "@wifiPs").toLowerCase(Locale.US);
            if (wifiPs.contains("power save: on")) {
                out.put("wifiPowerSaveSupported", true);
                out.put("wifiPowerSave", true);
            } else if (wifiPs.contains("power save: off")) {
                out.put("wifiPowerSaveSupported", true);
                out.put("wifiPowerSave", false);
            }

            String scan = cleanSetting(field(raw, "@wifiScan"));
            if ("0".equals(scan) || "1".equals(scan)) {
                out.put("wifiScanSupported", true);
                out.put("wifiScanThrottle", "1".equals(scan));
            } else {
                int scanDefault = readWifiScanThrottle();
                if (scanDefault == 0 || scanDefault == 1) {
                    out.put("wifiScanSupported", true);
                    out.put("wifiScanThrottle", scanDefault == 1);
                }
            }

            String powerStatus = firstToken(field(raw, "@power"));
            if (!powerStatus.isEmpty() && powerStatus.matches("[A-Za-z ]{1,24}")) {
                out.put("powerSupported", true);
                out.put("powerStatus", powerStatus);
            }
            String pluggedRaw = firstToken(field(raw, "@plugged"));
            if ("1".equals(pluggedRaw)) {
                out.put("plugged", true);
            } else if ("0".equals(pluggedRaw)) {
                out.put("plugged", false);
            } else if ("Charging".equalsIgnoreCase(powerStatus)) {
                out.put("plugged", true);
            } else if ("Discharging".equalsIgnoreCase(powerStatus)) {
                out.put("plugged", false);
            }
        } catch (Exception ignored) {
        }
        return out.toString();
    }

    @JavascriptInterface
    public boolean applyAnimationScale(double scale) {
        if (!root()) {
            return false;
        }
        double value;
        if (near(scale, 0.0)) {
            value = 0.0;
        } else if (near(scale, 0.5)) {
            value = 0.5;
        } else if (near(scale, 1.0)) {
            value = 1.0;
        } else {
            return false;
        }
        String text = String.format(Locale.US, "%.1f", value);
        exec("settings put global window_animation_scale " + text
                + "; settings put global transition_animation_scale " + text
                + "; settings put global animator_duration_scale " + text, 15);
        String raw = exec("settings get global window_animation_scale;"
                + " settings get global transition_animation_scale;"
                + " settings get global animator_duration_scale", 15).out;
        String[] lines = raw.split("\n", -1);
        double afterWindow = verifiedAnimationScale(
                "window_animation_scale", lines.length > 0 ? lines[0] : "");
        double afterTransition = verifiedAnimationScale(
                "transition_animation_scale", lines.length > 1 ? lines[1] : "");
        double afterAnimator = verifiedAnimationScale(
                "animator_duration_scale", lines.length > 2 ? lines[2] : "");
        return near(afterWindow, value)
                && near(afterTransition, value)
                && near(afterAnimator, value);
    }

    @JavascriptInterface
    public boolean applyPrivateDns(String mode, String hostname) {
        if (!root() || mode == null) {
            return false;
        }
        String m = mode.trim();
        String expectedSpec = "";
        String command;
        if ("off".equals(m) || "opportunistic".equals(m)) {
            command = "settings put global private_dns_mode " + m;
        } else if ("hostname".equals(m)) {
            if (!validDnsHostname(hostname)) {
                return false;
            }
            expectedSpec = hostname.trim();
            command = "settings put global private_dns_mode hostname;"
                    + " settings put global private_dns_specifier " + q(expectedSpec);
        } else {
            return false;
        }
        exec(command, 15);
        String raw = exec("settings get global private_dns_mode;"
                + " settings get global private_dns_specifier", 15).out;
        String[] lines = raw.split("\n", -1);
        String afterMode = lines.length > 0 ? cleanSetting(lines[0]) : "";
        if (!m.equals(afterMode)) {
            return false;
        }
        if ("hostname".equals(m)) {
            String afterSpec = lines.length > 1 ? cleanSetting(lines[1]) : "";
            return expectedSpec.equalsIgnoreCase(afterSpec);
        }
        return true;
    }

    @JavascriptInterface
    public boolean applyChargeLimit(int percent) {
        if (!root() || percent < 60 || percent > 100) {
            return false;
        }
        String saved = cleanSetting(prefs().getString("ui.chargeNode", ""));
        if (!saved.startsWith("/sys/") || saved.contains(" ")
                || saved.contains("'") || saved.contains("\"")) {
            saved = "";
        }
        // Try every candidate (saved node first) and only accept a node whose
        // read-back equals the requested percentage. A node that is writable
        // by mode but rejects the value must not stop the next one from being
        // tried.
        String command = "for p in " + (saved.isEmpty() ? "" : q(saved) + " ")
                + chargeLimitCandidates() + "; do"
                + " [ -f \"$p\" ] || continue;"
                + " before=$(cat \"$p\" 2>/dev/null);"
                + " case \"$before\" in ''|*[!0-9]*) continue;; esac;"
                + " [ \"$before\" -ge 0 ] && [ \"$before\" -le 100 ] || continue;"
                + " [ -w \"$p\" ] || continue;"
                + " echo " + percent + " > \"$p\" 2>/dev/null;"
                + " v=$(cat \"$p\" 2>/dev/null);"
                + " if [ \"$v\" = \"" + percent + "\" ]; then echo \"$p\"; exit 0; fi;"
                + " done; exit 1";
        Result result = exec(command, 20);
        if (result.code != 0) {
            return false;
        }
        String node = "";
        for (String line : result.out.split("\n")) {
            String trimmed = line.trim();
            if (trimmed.startsWith("/sys/") && !trimmed.contains(" ")) {
                node = trimmed;
                break;
            }
        }
        if (!node.isEmpty()) {
            prefs().edit().putString("ui.chargeNode", node).commit();
        }
        return true;
    }

    @JavascriptInterface
    public boolean applyTcpCongestion(String value) {
        if (!root() || value == null) {
            return false;
        }
        List<String> available = tokenList(
                exec("cat /proc/sys/net/ipv4/tcp_available_congestion_control 2>/dev/null", 10).out);
        String current = firstToken(
                exec("cat /proc/sys/net/ipv4/tcp_congestion_control 2>/dev/null", 10).out);
        String requested = value.trim();
        String target;
        if (requested.isEmpty() || requested.equalsIgnoreCase("off")
                || requested.equalsIgnoreCase("default")) {
            String saved = cleanSetting(prefs().getString("ui.tcpCongestionDefault", ""));
            target = saved;
            if (target.isEmpty() && !current.isEmpty()
                    && (available.isEmpty() || available.contains(current))) {
                target = current;
            }
            if (target.isEmpty()) {
                if (available.contains("cubic")) {
                    target = "cubic";
                } else if (available.contains("reno")) {
                    target = "reno";
                } else if (!available.isEmpty()) {
                    target = available.get(0);
                }
            }
        } else {
            target = requested;
            if (!target.matches("[A-Za-z0-9_-]{1,24}")) {
                return false;
            }
            if (!available.isEmpty() && !available.contains(target)) {
                return false;
            }
            if (!current.isEmpty() && !prefs().contains("ui.tcpCongestionDefault")) {
                prefs().edit().putString("ui.tcpCongestionDefault", current).commit();
            }
        }
        if (target.isEmpty() || !target.matches("[A-Za-z0-9_-]{1,24}")) {
            return false;
        }
        if (!available.isEmpty() && !available.contains(target)) {
            return false;
        }
        exec("echo " + q(target) + " > /proc/sys/net/ipv4/tcp_congestion_control 2>/dev/null", 10);
        String after = firstToken(
                exec("cat /proc/sys/net/ipv4/tcp_congestion_control 2>/dev/null", 10).out);
        return target.equals(after);
    }

    @JavascriptInterface
    public boolean applyCpuIdleGovernor(String value) {
        if (!root() || value == null) {
            return false;
        }
        List<String> available = tokenList(
                exec("cat /sys/devices/system/cpu/cpuidle/available_governors 2>/dev/null", 10).out);
        String current = firstToken(
                exec("cat /sys/devices/system/cpu/cpuidle/current_governor 2>/dev/null", 10).out);
        String requested = value.trim();
        String target;
        if (requested.isEmpty() || requested.equalsIgnoreCase("off")
                || requested.equalsIgnoreCase("default")) {
            String saved = cleanSetting(prefs().getString("ui.cpuIdleDefault", ""));
            target = saved;
            if (target.isEmpty() && !current.isEmpty() && available.contains(current)) {
                target = current;
            }
            if (target.isEmpty()) {
                if (available.contains("menu")) {
                    target = "menu";
                } else if (!available.isEmpty()) {
                    target = available.get(0);
                }
            }
        } else {
            target = requested;
            if (!target.matches("[A-Za-z0-9_-]{1,24}") || !available.contains(target)) {
                return false;
            }
            if (!current.isEmpty() && !prefs().contains("ui.cpuIdleDefault")) {
                prefs().edit().putString("ui.cpuIdleDefault", current).commit();
            }
        }
        if (target.isEmpty() || !available.contains(target)) {
            return false;
        }
        exec("echo " + q(target) + " > /sys/devices/system/cpu/cpuidle/current_governor 2>/dev/null", 10);
        String after = firstToken(
                exec("cat /sys/devices/system/cpu/cpuidle/current_governor 2>/dev/null", 10).out);
        return target.equals(after);
    }

    @JavascriptInterface
    public boolean applyWifiPowerSave(boolean enabled) {
        if (!root()) {
            return false;
        }
        String state = enabled ? "on" : "off";
        String command = "iface=$(for d in /sys/class/net/*; do [ -d \"$d/wireless\" ] && basename \"$d\" && break; done);"
                + " [ -n \"$iface\" ] || exit 2;"
                + " iw dev \"$iface\" set power_save " + state + " 2>/dev/null"
                + " || /system/bin/iw dev \"$iface\" set power_save " + state + " 2>/dev/null"
                + " || /vendor/bin/iw dev \"$iface\" set power_save " + state + " 2>/dev/null";
        if (exec(command, 15).code != 0) {
            return false;
        }
        String read = "iface=$(for d in /sys/class/net/*; do [ -d \"$d/wireless\" ] && basename \"$d\" && break; done);"
                + " [ -n \"$iface\" ] && { iw dev \"$iface\" get power_save 2>/dev/null"
                + " || /system/bin/iw dev \"$iface\" get power_save 2>/dev/null"
                + " || /vendor/bin/iw dev \"$iface\" get power_save 2>/dev/null; }";
        String after = exec(read, 15).out.toLowerCase(Locale.US);
        return enabled ? after.contains("power save: on") : after.contains("power save: off");
    }

    @JavascriptInterface
    public boolean applyWifiScanThrottle(boolean enabled) {
        if (!root()) {
            return false;
        }
        String wanted = enabled ? "1" : "0";
        exec("settings put global wifi_scan_throttle_enabled " + wanted, 15);
        String after = cleanSetting(
                exec("settings get global wifi_scan_throttle_enabled 2>/dev/null", 15).out);
        if (wanted.equals(after)) {
            return true;
        }
        if (!after.isEmpty()) {
            return false;
        }
        // `settings get` prints nothing when the key has never been written
        // explicitly. Verify through the resolver without a default so a
        // failed write cannot be mistaken for success.
        return readGlobalInt("wifi_scan_throttle_enabled", -1) == (enabled ? 1 : 0);
    }

    /* ------------------------------------------------------------------ */
    /* FPS recorder: daemon protocol + summary listing + CSV export        */
    /* ------------------------------------------------------------------ */

    private static String basename(String path) {
        if (path == null) {
            return "";
        }
        int slash = path.lastIndexOf('/');
        return slash >= 0 ? path.substring(slash + 1) : path;
    }

    private static double optDouble(org.json.JSONObject source, String key, double fallback) {
        if (source == null || source.isNull(key)) {
            return fallback;
        }
        try {
            double value = source.getDouble(key);
            return Double.isFinite(value) ? value : fallback;
        } catch (Exception ignored) {
            return fallback;
        }
    }

    /**
     * Daemon-owned automation rules plus the status file written by the
     * background automation engine. A missing rule file reports
     * {@code exists=false} so the UI can migrate legacy app-side rules once.
     */
    @JavascriptInterface
    public String automationState() {
        JSONObject out = new JSONObject();
        try {
            out.put("available", false);
            out.put("exists", false);
            out.put("rules", new JSONArray());
            out.put("status", JSONObject.NULL);
            if (!root()) {
                return out.toString();
            }
            String raw = readFile(AUTOMATION_PATH).trim();
            JSONArray rules = new JSONArray();
            if (!raw.isEmpty()) {
                if (raw.startsWith("[")) {
                    rules = new JSONArray(raw);
                } else {
                    JSONArray wrapped = parseObject(raw).optJSONArray("rules");
                    if (wrapped != null) {
                        rules = wrapped;
                    }
                }
                out.put("exists", true);
            }
            out.put("available", true);
            out.put("rules", rules);
            JSONObject status = parseObject(readFile(AUTOMATION_STATUS_PATH));
            if (status.length() > 0) {
                out.put("status", status);
            }
        } catch (Exception ignored) {
        }
        return out.toString();
    }

    /**
     * Persists the rule list into the daemon automation file. Only supported
     * triggers and value ranges are accepted, mirroring the daemon parser.
     */
    @JavascriptInterface
    public boolean saveAutomationRules(String raw) {
        if (!root() || raw == null || raw.length() > 65536) {
            return false;
        }
        try {
            String trimmed = raw.trim();
            if (!trimmed.startsWith("[")) {
                return false;
            }
            JSONArray rules = new JSONArray(trimmed);
            if (rules.length() > 32) {
                return false;
            }
            JSONArray clean = new JSONArray();
            for (int i = 0; i < rules.length(); i++) {
                JSONObject rule = rules.optJSONObject(i);
                if (!validAutomationRule(rule)) {
                    return false;
                }
                clean.put(rule);
            }
            boolean ok = writeFile(AUTOMATION_PATH, clean.toString());
            if (ok) {
                snapshotBuiltAt = 0;
                requestSnapshot(true);
            }
            return ok;
        } catch (Exception ignored) {
            return false;
        }
    }

    private boolean validAutomationRule(JSONObject rule) {
        if (rule == null) {
            return false;
        }
        String id = rule.optString("id", "");
        String trigger = rule.optString("trigger", "");
        String value = rule.optString("value", "");
        int profile = rule.optInt("profile", 0);
        if (id.isEmpty() || id.length() > 48 || !id.matches("[A-Za-z0-9_-]+")) {
            return false;
        }
        if (profile < 1 || profile > 3) {
            return false;
        }
        int priority = rule.optInt("priority", 0);
        if (priority < -999 || priority > 999) {
            return false;
        }
        int lockMinutes = rule.optInt("lock_minutes", 0);
        if (lockMinutes < 0 || lockMinutes > 720) {
            return false;
        }
        String action = rule.optString("action", "profile");
        String actionValue = rule.optString("action_value", "");
        switch (action) {
            case "profile":
                if (!actionValue.isEmpty()) {
                    try {
                        int target = Integer.parseInt(actionValue);
                        if (target < 1 || target > 3) {
                            return false;
                        }
                    } catch (NumberFormatException error) {
                        return false;
                    }
                }
                break;
            case "refresh_rate":
                if (!actionValue.equals("auto")) {
                    try {
                        int hz = Integer.parseInt(actionValue);
                        if (hz < 30 || hz > 240) {
                            return false;
                        }
                    } catch (NumberFormatException error) {
                        return false;
                    }
                }
                break;
            case "tweak_on":
            case "tweak_off":
                if (!actionValue.matches("[a-z][a-z0-9_]{0,47}")
                        || actionValue.equals("auto_mode")
                        || actionValue.equals("disable_tweak")
                        || actionValue.equals("bypass_path")
                        || actionValue.equals("bypass_chg")) {
                    return false;
                }
                break;
            case "bypass_on":
            case "bypass_off":
            case "thermal_core_on":
            case "thermal_core_off":
            case "recorder_start":
            case "recorder_stop":
            case "dnd_on":
            case "dnd_off":
                if (!actionValue.isEmpty()) {
                    return false;
                }
                break;
            default:
                return false;
        }
        switch (trigger) {
            case "time":
                return value.matches("([01]?\\d|2[0-3]):[0-5]?\\d");
            case "battery":
                try {
                    int level = Integer.parseInt(value);
                    return level >= 1 && level <= 100;
                } catch (NumberFormatException error) {
                    return false;
                }
            case "temp":
                try {
                    int threshold = Integer.parseInt(value);
                    return threshold >= 20 && threshold <= 110;
                } catch (NumberFormatException error) {
                    return false;
                }
            case "charging":
                return value.equals("plugged") || value.equals("unplugged");
            case "screen_on":
                return value.equals("on");
            case "screen_off":
                return value.equals("off");
            case "game":
            case "game_stop":
                return value.equals("any")
                        || (value.length() <= 100
                                && value.contains(".")
                                && value.matches("[A-Za-z0-9_.]+"));
            default:
                return false;
        }
    }

    /**
     * Recorder status and saved session summaries read from the AZenith
     * daemon's files. No value is invented: a missing state file leaves
     * {@code state} empty (status unknown) and unreadable summaries are
     * skipped.
     */
    @JavascriptInterface
    public String recorderState() {
        JSONObject out = new JSONObject();
        try {
            out.put("available", false);
            out.put("state", "");
            out.put("activeFile", "");
            out.put("recordings", new JSONArray());
            if (!root()) {
                return out.toString();
            }
            String raw = exec(
                    "echo @state; (cat " + q(RECORD_STATE_PATH) + " 2>/dev/null"
                            + " || cat /data/data/zx.azenith/API/record_state 2>/dev/null);"
                            + " echo @list; for f in " + q(FRAMERATE_DIR) + "/*.json; do"
                            + " [ -f \"$f\" ] || continue;"
                            + " s=$(stat -c %s \"${f%.json}.csv\" 2>/dev/null || echo 0);"
                            + " echo \"$f|$s\"; done",
                    25).out;
            out.put("available", true);
            JSONObject config = parseObject(readFile(CONFIG_PATH));
            out.put("autoRecord", config.optBoolean("auto_record", true));
            String stateLine = firstNonEmptyLine(field(raw, "@state"));
            String state = "unknown";
            String active = "";
            if (stateLine.startsWith("recording")) {
                state = "recording";
                String rest = stateLine.substring("recording".length()).trim();
                if (!rest.isEmpty()) {
                    active = basename(rest);
                }
            } else if (stateLine.equals("idle")) {
                state = "idle";
            }
            out.put("state", state);
            if (!active.isEmpty()) {
                out.put("activeFile", active);
            }
            JSONArray recordings = new JSONArray();
            for (String line : field(raw, "@list").split("\n")) {
                String item = line.trim();
                if (item.isEmpty()) {
                    continue;
                }
                String[] parts = item.split("\\|", 2);
                String jsonPath = parts[0];
                if (!jsonPath.startsWith(FRAMERATE_DIR + "/")
                        || !jsonPath.endsWith(".json")
                        || jsonPath.contains("..")) {
                    continue;
                }
                long csvSize = parts.length > 1 ? (long) number(parts[1], 0) : 0;
                String summaryRaw = readFile(jsonPath);
                JSONObject summary = parseObject(summaryRaw);
                if (summary.length() == 0) {
                    continue;
                }
                String stem = basename(jsonPath);
                if (stem.endsWith(".json")) {
                    stem = stem.substring(0, stem.length() - 5);
                }
                JSONObject rec = new JSONObject();
                rec.put("name", stem + ".csv");
                rec.put("pkg", summary.optString("pkg", ""));
                rec.put("profile", summary.optString("profile", ""));
                rec.put("start", summary.optLong("start", 0));
                rec.put("duration", summary.optLong("duration", 0));
                JSONObject fps = summary.optJSONObject("fps");
                double avg = optDouble(fps, "avg", -1);
                double min = optDouble(fps, "min", -1);
                double low1 = optDouble(fps, "low1", -1);
                double low01 = optDouble(fps, "low01", -1);
                rec.put("fpsAvg", avg);
                rec.put("fpsMin", min);
                if (low1 >= 0) {
                    rec.put("low1", low1);
                } else {
                    rec.put("low1", JSONObject.NULL);
                }
                if (low01 >= 0) {
                    rec.put("low01", low01);
                } else {
                    rec.put("low01", JSONObject.NULL);
                }
                if (summary.isNull("jank")) {
                    rec.put("jank", JSONObject.NULL);
                } else {
                    rec.put("jank", summary.optInt("jank", 0));
                }
                JSONObject temp = summary.optJSONObject("temp");
                JSONObject power = summary.optJSONObject("power");
                rec.put("cpuTempMax", optDouble(temp, "cpu_max", -1));
                rec.put("powerAvgMw", optDouble(power, "avg_mw", -1));
                rec.put("stopReason", summary.optString("stop_reason", ""));
                rec.put("incomplete", summary.optBoolean("incomplete", false));
                rec.put("size", Math.max(0, csvSize));
                rec.put("csv", csvSize > 0);
                recordings.put(rec);
            }
            out.put("recordings", recordings);
        } catch (Exception ignored) {
        }
        return out.toString();
    }

    private static String firstNonEmptyLine(String raw) {
        if (raw == null) {
            return "";
        }
        for (String line : raw.split("\n")) {
            String trimmed = line.trim();
            if (!trimmed.isEmpty()) {
                return trimmed;
            }
        }
        return "";
    }

    @JavascriptInterface
    public boolean recordCommand(String cmd) {
        if (!root() || cmd == null) {
            return false;
        }
        String command = cmd.trim();
        if (!command.equals("start") && !command.equals("stop")) {
            return false;
        }
        String shell = "mkdir -p " + q(AZENITH_API_ROOT)
                + " && printf %s " + q(command) + " > " + q(RECORD_CMD_PATH);
        return exec(shell, 10).code == 0;
    }

    @JavascriptInterface
    public String exportRecording(String csvName) {
        if (!root() || csvName == null) {
            return "";
        }
        String name = csvName.trim();
        if (name.contains("..") || !name.matches("[A-Za-z0-9_-][A-Za-z0-9_.-]{0,120}\\.csv")) {
            return "";
        }
        String source = FRAMERATE_DIR + "/" + name;
        String dest = DOWNLOAD_DIR + "/" + name;
        String command = "[ -f " + q(source) + " ] || exit 3;"
                + " mkdir -p " + q(DOWNLOAD_DIR) + " &&"
                + " cp " + q(source) + " " + q(dest + ".tmp") + " &&"
                + " chmod 644 " + q(dest + ".tmp") + " &&"
                + " mv -f " + q(dest + ".tmp") + " " + q(dest);
        if (exec(command, 20).code != 0) {
            return "";
        }
        try {
            MediaScannerConnection.scanFile(context, new String[]{dest}, new String[]{"text/csv"}, null);
        } catch (Exception ignored) {
        }
        return dest;
    }

    @JavascriptInterface
    public String recorderCsv(String csvName) {
        if (!root() || csvName == null) {
            return "";
        }
        String name = csvName.trim();
        if (name.contains("..") || !name.matches("[A-Za-z0-9_-][A-Za-z0-9_.-]{0,120}\\.csv")) {
            return "";
        }
        String content = readFile(FRAMERATE_DIR + "/" + name);
        return content.length() > 524288 ? content.substring(0, 524288) : content;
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

    /**
     * Live logging and debug readings for the Logging & Debug preferences
     * card. Every value is read from the device in one root shell; when the
     * probe fails {@code available} stays false so the UI says "Status
     * unknown" instead of guessing.
     */
    @JavascriptInterface
    public String loggingStatus() {
        JSONObject out = new JSONObject();
        try {
            out.put("available", false);
            out.put("logd", "");
            out.put("traced", "");
            out.put("statsd", "");
            out.put("auditd", "");
            out.put("printk", "");
            out.put("dmesgRestrict", "");
            out.put("tracingOn", "");
            out.put("persistLogdSize", "");
            out.put("persistLogTag", "");
            out.put("logcatG", "");
            out.put("azenithLogBytes", 0L);
            out.put("azenithLogExists", false);
            if (!root()) {
                return out.toString();
            }
            String script = "echo @logd; getprop init.svc.logd"
                    + "; echo @traced; getprop init.svc.traced"
                    + "; echo @statsd; getprop init.svc.statsd"
                    + "; echo @auditd; getprop init.svc.auditd"
                    + "; echo @printk; cat /proc/sys/kernel/printk 2>/dev/null"
                    + "; echo @dmesg; cat /proc/sys/kernel/dmesg_restrict 2>/dev/null"
                    + "; echo @tracing; cat /sys/kernel/tracing/tracing_on 2>/dev/null"
                    + " || cat /sys/kernel/debug/tracing/tracing_on 2>/dev/null"
                    + "; echo @size; getprop persist.logd.size"
                    + "; echo @tag; getprop persist.log.tag"
                    + "; echo @logcat; if [ \"$(getprop init.svc.logd)\" = \"running\" ]; then"
                    + " logcat -g 2>/dev/null | head -n 12; fi"
                    + "; echo @bytes; for f in /data/adb/.config/AZenith/debug/AZenith*; do"
                    + " [ -f \"$f\" ] || continue;"
                    + " case \"${f##*/}\" in *.*) ;; *) continue ;; esac;"
                    + " s=$(stat -c %s \"$f\" 2>/dev/null || wc -c < \"$f\" 2>/dev/null | tr -d ' ');"
                    + " case \"$s\" in ''|*[!0-9]*) s=0 ;; esac;"
                    + " echo \"$s ${f##*/}\"; done"
                    + "; echo @end";
            Result result = exec(script, 20);
            if (result.code != 0) {
                return out.toString();
            }
            String logcatRaw = field(result.out, "@logcat");
            StringBuilder ring = new StringBuilder();
            Pattern ringPattern = Pattern.compile(
                    "^([a-z0-9_-]+):\\s*ring buffer is\\s*([0-9.]+\\s*[KMG]?i?B)");
            for (String line : logcatRaw.split("\n")) {
                Matcher m = ringPattern.matcher(line.trim());
                if (m.find()) {
                    if (ring.length() > 0) {
                        ring.append(" / ");
                    }
                    String size = m.group(2)
                            .replace(" ", "")
                            .replace("KiB", "K")
                            .replace("MiB", "M")
                            .replace("GiB", "G")
                            .replace("iB", "B");
                    ring.append(m.group(1)).append(' ').append(size);
                }
            }
            if (ring.length() == 0 && !logcatRaw.trim().isEmpty()) {
                String first = logcatRaw.trim().split("\n")[0].trim();
                if (first.length() > 80) {
                    first = first.substring(0, 80) + "...";
                }
                ring.append(first);
            }
            long totalBytes = 0L;
            boolean logExists = false;
            for (String line : field(result.out, "@bytes").split("\n")) {
                String item = line.trim();
                if (item.isEmpty()) {
                    continue;
                }
                int space = item.indexOf(' ');
                String sizeText = space < 0 ? item : item.substring(0, space);
                long size = (long) number(sizeText, 0);
                if (size > 0) {
                    totalBytes += size;
                }
                logExists = true;
            }
            out.put("available", true);
            out.put("logd", field(result.out, "@logd").trim());
            out.put("traced", field(result.out, "@traced").trim());
            out.put("statsd", field(result.out, "@statsd").trim());
            out.put("auditd", field(result.out, "@auditd").trim());
            out.put("printk", field(result.out, "@printk").trim());
            out.put("dmesgRestrict", field(result.out, "@dmesg").trim());
            out.put("tracingOn", field(result.out, "@tracing").trim());
            out.put("persistLogdSize", field(result.out, "@size").trim());
            out.put("persistLogTag", field(result.out, "@tag").trim());
            out.put("logcatG", ring.toString());
            out.put("azenithLogBytes", totalBytes);
            out.put("azenithLogExists", logExists);
            return out.toString();
        } catch (Exception ignored) {
            return out.toString();
        }
    }

    /**
     * Bounded tail of the AZenith daemon log files ({@code AZenith.log} and
     * {@code AZenithVerbose.log}). Returns an honest JSON envelope even when
     * root is missing or the files do not exist yet.
     */
    @JavascriptInterface
    public String logTail() {
        JSONObject out = new JSONObject();
        JSONArray files = new JSONArray();
        try {
            out.put("available", false);
            out.put("exists", false);
            out.put("files", files);
            out.put("text", "");
            if (!root()) {
                out.put("error", "Root access is required to read the daemon log");
                return out.toString();
            }
            String script = "D=/data/adb/.config/AZenith/debug; "
                    + "for n in AZenith.log AZenithVerbose.log; do "
                    + "f=\"$D/$n\"; "
                    + "if [ -f \"$f\" ]; then "
                    + "echo \"@@BEGIN:$n\"; "
                    + "tail -n 200 \"$f\" 2>/dev/null | tail -c 65536; "
                    + "echo \"@@END:$n\"; "
                    + "fi; done; echo \"@@DONE\"";
            Result result = exec(script, 20);
            if (result.code != 0) {
                out.put("error", "Could not read the daemon log");
                return out.toString();
            }
            String raw = result.out == null ? "" : result.out;
            Map<String, String> sections = new LinkedHashMap<>();
            int pos = 0;
            while (true) {
                int begin = raw.indexOf("@@BEGIN:", pos);
                if (begin < 0) {
                    break;
                }
                int nameStart = begin + "@@BEGIN:".length();
                int nameEnd = raw.indexOf('\n', nameStart);
                if (nameEnd < 0) {
                    break;
                }
                String name = raw.substring(nameStart, nameEnd).trim();
                String endMarker = "@@END:" + name;
                int end = raw.indexOf(endMarker, nameEnd);
                if (end < 0) {
                    break;
                }
                String body = raw.substring(nameEnd + 1, end);
                if (body.endsWith("\r\n")) {
                    body = body.substring(0, body.length() - 2);
                } else if (body.endsWith("\n")) {
                    body = body.substring(0, body.length() - 1);
                }
                sections.put(name, body);
                pos = end + endMarker.length();
            }
            boolean exists = !sections.isEmpty();
            out.put("available", true);
            out.put("exists", exists);
            if (!exists) {
                return out.toString();
            }
            StringBuilder combined = new StringBuilder();
            boolean multiple = sections.size() > 1;
            for (Map.Entry<String, String> entry : sections.entrySet()) {
                files.put(entry.getKey());
                if (multiple) {
                    combined.append("==> ").append(entry.getKey()).append(" <==\n");
                }
                combined.append(entry.getValue());
                if (combined.length() > 0
                        && combined.charAt(combined.length() - 1) != '\n') {
                    combined.append('\n');
                }
            }
            String text = combined.toString();
            if (text.length() > 80_000) {
                int cut = text.length() - 80_000;
                int newline = text.indexOf('\n', cut);
                text = newline >= 0 && newline + 1 < text.length()
                        ? text.substring(newline + 1)
                        : text.substring(cut);
            }
            out.put("text", text);
            return out.toString();
        } catch (Exception ignored) {
            return out.toString();
        }
    }

    /** Deletes the AZenith daemon log files via the daemon's own CLI. */
    @JavascriptInterface
    public boolean clearLogs() {
        if (!root()) {
            return false;
        }
        return exec(SERVICE_BIN + " --clearlogs", 45).code == 0;
    }

    /**
     * Config safety snapshot for the Safety & recovery panel and Doctor.
     * One root probe returns config validity, audit trail, startup attempts,
     * daemon health and module binary presence so the WebView can render
     * every check without extra shell round-trips.
     */
    @JavascriptInterface
    public String safetyState() {
        JSONObject out = new JSONObject();
        try {
            out.put("available", false);
            if (!root()) {
                out.put("error", "Root access is required to read config safety state");
                return out.toString();
            }
            // Collect pid/state/module sections before invoking the CLI so the
            // --safety-status process itself is never returned by pidof.
            String script = "echo @@PID; (pidof sys.azenith-service || /system/bin/toybox pidof sys.azenith-service) 2>/dev/null; "
                    + "echo @@STATE; getprop sys.azenith.state 2>/dev/null; "
                    + "echo @@SVC; getprop sys.azenith.service 2>/dev/null; "
                    + "echo @@MODULE; head -n 12 /data/adb/modules/AZenith/module.prop 2>/dev/null; "
                    + "echo @@BINS; "
                    + "[ -x " + q(SERVICE_BIN) + " ] && echo service=1 || echo service=0; "
                    + "[ -x " + q(PROFILE_BIN) + " ] && echo profilesettings=1 || echo profilesettings=0; "
                    + "[ -f " + q(CONFIG_PATH) + " ] && echo config=1 || echo config=0; "
                    + "echo @@PERMS; "
                    + "[ -w /data/adb/.config/AZenith ] && echo dir_writable=1 || echo dir_writable=0; "
                    + "[ -r /data/adb/modules/AZenith/module.prop ] && echo module_readable=1 || echo module_readable=0; "
                    + "echo config_mode=$(stat -c '%a' " + q(CONFIG_PATH) + " 2>/dev/null); "
                    + "echo service_mode=$(stat -c '%a' " + q(SERVICE_BIN) + " 2>/dev/null); "
                    + "echo @@SAFETY; " + SERVICE_BIN + " --safety-status 2>&1; "
                    + "echo @@DONE";
            Result result = exec(script, 25);
            if (result.code != 0) {
                out.put("error", "Could not read config safety state");
                return out.toString();
            }
            Map<String, String> sections = parseAtSections(result.out == null ? "" : result.out);
            JSONObject state = parseObject(sections.getOrDefault("SAFETY", "").trim());
            if (state.length() == 0) {
                out.put("error", "Config safety status was unreadable");
                return out.toString();
            }
            out.put("available", true);
            out.put("state", state);

            String pid = pidToken(sections.get("PID"));
            String daemonState = firstToken(sections.get("STATE"));
            String servicePid = pidToken(sections.get("SVC"));
            JSONObject daemon = new JSONObject();
            daemon.put("pid", pid);
            daemon.put("state", daemonState);
            daemon.put("service", servicePid);
            daemon.put("pid_matches_service", !pid.isEmpty() && pid.equals(servicePid));
            daemon.put("running",
                    !pid.isEmpty() && "running".equalsIgnoreCase(daemonState)
                            && pid.equals(servicePid));
            out.put("daemon", daemon);

            String prop = sections.getOrDefault("MODULE", "");
            String version = "";
            for (String line : prop.split("\n")) {
                if (line.startsWith("version=")) {
                    version = line.substring("version=".length()).trim();
                    break;
                }
            }
            String bins = sections.getOrDefault("BINS", "");
            JSONObject module = new JSONObject();
            module.put("prop_present", !prop.trim().isEmpty());
            module.put("version", version);
            module.put("service_bin", bins.contains("service=1"));
            module.put("profile_bin", bins.contains("profilesettings=1"));
            module.put("config_file", bins.contains("config=1"));
            String perms = sections.getOrDefault("PERMS", "");
            String configMode = "";
            String serviceMode = "";
            for (String line : perms.split("\n")) {
                String trimmed = line.trim();
                if (trimmed.startsWith("config_mode=")) {
                    configMode = trimmed.substring("config_mode=".length()).trim();
                } else if (trimmed.startsWith("service_mode=")) {
                    serviceMode = trimmed.substring("service_mode=".length()).trim();
                }
            }
            module.put("config_dir_writable", perms.contains("dir_writable=1"));
            module.put("module_prop_readable", perms.contains("module_readable=1"));
            module.put("config_mode", configMode);
            module.put("service_mode", serviceMode);
            out.put("module", module);
            return out.toString();
        } catch (Exception ignored) {
            return out.toString();
        }
    }

    /** Undoes the newest config change through the daemon CLI audit trail. */
    @JavascriptInterface
    public String undoLastConfig() {
        JSONObject out = new JSONObject();
        try {
            out.put("ok", false);
            if (!root()) {
                out.put("error", "Root access is required");
                return out.toString();
            }
            Result res = exec(SERVICE_BIN + " --undo-last", 20);
            String raw = res.out == null ? "" : res.out.trim();
            JSONObject parsed = parseObject(raw);
            if (parsed.length() > 0) {
                out = parsed;
            }
            out.put("ok", res.code == 0);
            if (res.code != 0) {
                out.put("error", raw.isEmpty() ? "Undo failed" : raw);
            } else {
                snapshotBuiltAt = 0;
                requestSnapshot(true);
            }
            return out.toString();
        } catch (Exception ignored) {
            return out.toString();
        }
    }

    /** Panic restore: releases charging nodes, stops daemons, disables every tweak. */
    @JavascriptInterface
    public String restoreStock() {
        JSONObject out = new JSONObject();
        try {
            out.put("ok", false);
            if (!root()) {
                out.put("error", "Root access is required");
                return out.toString();
            }
            Result res = exec(SERVICE_BIN + " --restore-stock", 40);
            String raw = res.out == null ? "" : res.out.trim();
            JSONObject parsed = parseObject(raw);
            if (parsed.length() > 0) {
                out = parsed;
            }
            out.put("ok", res.code == 0);
            if (res.code != 0) {
                out.put("error", raw.isEmpty() ? "Restore stock failed" : raw);
            } else {
                snapshotBuiltAt = 0;
                requestSnapshot(true);
            }
            return out.toString();
        } catch (Exception ignored) {
            return out.toString();
        }
    }

    /**
     * Validates and previews a config edit through `--dry-run` without writing
     * config.json, the app mirror or the audit log.
     */
    @JavascriptInterface
    public String dryRunConfig(String key, String value) {
        JSONObject out = new JSONObject();
        try {
            out.put("ok", false);
            if (!root()) {
                out.put("error", "Root access is required to preview config changes");
                return out.toString();
            }
            String cleanKey = key == null ? "" : key.trim();
            String cleanValue = value == null ? "" : value.trim();
            if (!validKey(cleanKey)) {
                out.put("error", "Invalid config key (lowercase letters, digits and _ only)");
                return out.toString();
            }
            if (!validValue(cleanValue)) {
                out.put("error", "Invalid config value");
                return out.toString();
            }
            Result res = exec(SERVICE_BIN + " --dry-run " + q(cleanKey) + " " + q(cleanValue), 15);
            String raw = stripAnsi(res.out == null ? "" : res.out).trim();
            JSONObject parsed = parseObject(raw);
            if (parsed.length() > 0) {
                return parsed.toString();
            }
            out.put("error", raw.isEmpty() ? "Dry-run preview failed" : raw);
            return out.toString();
        } catch (Exception error) {
            try {
                out.put("error", "Dry-run preview failed");
            } catch (Exception ignored) {
            }
            return out.toString();
        }
    }

    /**
     * Builds a redacted diagnostic bundle, writes it to Download and opens the
     * Android share sheet. Secrets and identifiers are masked before the text
     * is saved or shared; the raw log export is left untouched for intentional
     * local debugging.
     */
    @JavascriptInterface
    public String shareBugReport() {
        JSONObject out = new JSONObject();
        try {
            out.put("ok", false);
            if (!root()) {
                out.put("error", "Root access is required to build a bug report");
                return out.toString();
            }
            final String report = buildBugReportText();
            byte[] archive = buildBugReportZip(report);
            if (archive.length == 0) {
                out.put("error", "Could not assemble the bug report bundle");
                return out.toString();
            }
            String stamp = new SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(new Date());
            String target = DOWNLOAD_DIR + "/Stellarium_BugReport_" + stamp + ".zip";
            if (!writeBytes(target, archive)) {
                out.put("error", "Could not write the bug report bundle to Download");
                return out.toString();
            }
            MediaScannerConnection.scanFile(
                    context, new String[]{target}, new String[]{"application/zip"}, null);
            new Handler(Looper.getMainLooper()).post(() -> {
                try {
                    Intent send = new Intent(Intent.ACTION_SEND);
                    send.setType("text/plain");
                    send.putExtra(Intent.EXTRA_SUBJECT, "Stellarium redacted bug report");
                    send.putExtra(Intent.EXTRA_TEXT,
                            "Stellarium redacted bug report bundle saved to:\n" + target + "\n\n" + report);
                    Intent chooser = Intent.createChooser(send, "Share Stellarium bug report");
                    chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    context.startActivity(chooser);
                } catch (Exception ignored) {
                }
            });
            out.put("ok", true);
            out.put("path", target);
            out.put("bytes", archive.length);
            out.put("redacted", true);
            out.put("archive", true);
            return out.toString();
        } catch (Exception error) {
            try {
                out.put("error", "Could not build the bug report");
            } catch (Exception ignored) {
            }
            return out.toString();
        }
    }

    @JavascriptInterface
    public String shareTimelineReport(String title, String text) {
        JSONObject out = new JSONObject();
        try {
            out.put("ok", false);
            if (title == null || text == null || text.trim().isEmpty() || text.length() > 65536) {
                out.put("error", "Timeline report is empty or too large");
                return out.toString();
            }
            String safeTitle = title.trim();
            if (safeTitle.length() > 80) {
                safeTitle = safeTitle.substring(0, 80);
            }
            String stamp = new SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(new Date());
            String target = DOWNLOAD_DIR + "/Stellarium_Timeline_" + stamp + ".txt";
            byte[] data = text.getBytes(StandardCharsets.UTF_8);
            if (!writeBytes(target, data)) {
                out.put("error", "Could not write timeline report to Download");
                return out.toString();
            }
            MediaScannerConnection.scanFile(
                    context, new String[]{target}, new String[]{"text/plain"}, null);
            final String shareTitle = safeTitle;
            final String shareText = text;
            final String sharePath = target;
            new Handler(Looper.getMainLooper()).post(() -> {
                try {
                    Intent send = new Intent(Intent.ACTION_SEND);
                    send.setType("text/plain");
                    send.putExtra(Intent.EXTRA_SUBJECT, shareTitle);
                    send.putExtra(Intent.EXTRA_TEXT,
                            "Stellarium session report saved to:\n" + sharePath + "\n\n" + shareText);
                    Intent chooser = Intent.createChooser(send, "Share Stellarium session report");
                    chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    context.startActivity(chooser);
                } catch (Exception ignored) {
                }
            });
            out.put("ok", true);
            out.put("path", target);
            out.put("bytes", data.length);
            return out.toString();
        } catch (Exception error) {
            try {
                out.put("error", "Could not share timeline report");
            } catch (Exception ignored) {
            }
            return out.toString();
        }
    }

    /** Collects device, safety, config and log sections with sensitive data masked. */
    private String buildBugReportText() {
        StringBuilder sb = new StringBuilder();
        sb.append("Stellarium redacted bug report\n");
        SimpleDateFormat iso = new SimpleDateFormat("yyyy-MM-dd HH:mm:ss Z", Locale.US);
        iso.setTimeZone(java.util.TimeZone.getTimeZone("UTC"));
        sb.append("Generated: ").append(iso.format(new Date())).append(" UTC\n");
        String appVersion = "";
        long appCode = 0;
        try {
            android.content.pm.PackageInfo info = context.getPackageManager()
                    .getPackageInfo(context.getPackageName(), 0);
            appVersion = info.versionName == null ? "" : info.versionName;
            appCode = Build.VERSION.SDK_INT >= 28 ? info.getLongVersionCode() : info.versionCode;
        } catch (Exception ignored) {
        }
        sb.append("App: ").append(appVersion).append(" (").append(appCode).append(")\n");
        sb.append("Device: ").append(Build.MANUFACTURER).append(' ').append(Build.MODEL)
                .append(" · ").append(Build.DEVICE)
                .append(" · Android ").append(Build.VERSION.RELEASE)
                .append(" (SDK ").append(Build.VERSION.SDK_INT).append(")\n");

        sb.append("\n[Device properties]\n");
        String[] props = {
                "ro.build.version.release", "ro.build.version.sdk", "ro.build.display.id",
                "ro.build.version.security_patch", "ro.product.manufacturer", "ro.product.model",
                "ro.product.device", "ro.soc.manufacturer", "ro.soc.model",
                "ro.miui.ui.version.name", "ro.boot.verifiedbootstate", "ro.boot.flash.locked",
                "ro.debuggable", "ro.secure", "sys.azenith.state", "sys.azenith.service",
                "sys.azenith.litemode"
        };
        StringBuilder script = new StringBuilder();
        for (int i = 0; i < props.length; i++) {
            script.append("echo @@P").append(i).append("; getprop ")
                    .append(q(props[i])).append("; ");
        }
        script.append("echo @@DONE");
        Result propResult = exec(script.toString(), 20);
        Map<String, String> propSections = parseAtSections(
                propResult.out == null ? "" : propResult.out);
        for (int i = 0; i < props.length; i++) {
            String propValue = propSections.getOrDefault("P" + i, "").trim();
            sb.append(props[i]).append('=')
                    .append(propValue.isEmpty() ? "(unset)" : propValue).append('\n');
        }

        sb.append("\n[Safety status]\n");
        String safetyRaw = safetyState();
        JSONObject safetyJson = parseObject(safetyRaw);
        String safetyText = safetyRaw;
        if (safetyJson.length() > 0) {
            try {
                safetyText = safetyJson.toString(2);
            } catch (Exception ignored) {
                safetyText = safetyJson.toString();
            }
        }
        sb.append(redactSensitive(safetyText)).append('\n');

        sb.append("\n[Module]\n");
        String moduleProp = readFile("/data/adb/modules/AZenith/module.prop");
        boolean addedModuleLine = false;
        for (String line : moduleProp.split("\n")) {
            String trimmed = line.trim();
            if (trimmed.startsWith("id=") || trimmed.startsWith("name=") ||
                    trimmed.startsWith("version=") || trimmed.startsWith("versionCode=") ||
                    trimmed.startsWith("author=")) {
                sb.append(redactSensitive(trimmed)).append('\n');
                addedModuleLine = true;
            }
        }
        if (!addedModuleLine) {
            sb.append("(module.prop missing or unreadable)\n");
        }

        sb.append("\n[Config (redacted)]\n");
        JSONObject config = parseObject(readFile(CONFIG_PATH));
        if (config.length() == 0) {
            sb.append("(config.json missing or unreadable)\n");
        } else {
            List<String> names = new ArrayList<>();
            java.util.Iterator<String> keys = config.keys();
            while (keys.hasNext()) {
                names.add(keys.next());
            }
            Collections.sort(names);
            for (String name : names) {
                String value = String.valueOf(config.opt(name));
                if (isSensitiveKey(name)) {
                    sb.append(name).append("=[REDACTED]\n");
                } else {
                    sb.append(name).append('=').append(redactSensitive(value)).append('\n');
                }
            }
        }

        sb.append("\n[Last session (redacted)]\n");
        sb.append(redactedLastSessionJson()).append('\n');

        sb.append("\n[Daemon logs (redacted)]\n");
        JSONObject tail = parseObject(logTail());
        String logText = tail.optString("text", "");
        if (logText.trim().isEmpty()) {
            sb.append("(no daemon logs)\n");
        } else {
            sb.append(redactSensitive(logText)).append('\n');
        }

        sb.append("\n[Redaction]\nTokens, passwords, secrets, emails, IP addresses, MAC addresses, ")
                .append("serials/IMEI/MEID, Android/GSF/ad IDs, ICCID/IMSI and bot-style tokens ")
                .append("are masked before this report leaves the device.\n");

        String text = sb.toString();
        final int maxChars = 180_000;
        if (text.length() > maxChars) {
            int cut = text.lastIndexOf('\n', maxChars);
            if (cut < 0) {
                cut = maxChars;
            }
            text = text.substring(0, cut) + "\n[report truncated to 180 KB]\n";
        }
        return text;
    }

    /** Assembles the redacted zip bundle: report, config, last session and daemon logs. */
    private byte[] buildBugReportZip(String report) {
        ByteArrayOutputStream buffer = new ByteArrayOutputStream();
        try (ZipOutputStream zip = new ZipOutputStream(buffer, StandardCharsets.UTF_8)) {
            putZipEntry(zip, "report.txt", report);
            putZipEntry(zip, "config.json", redactedConfigJson());
            putZipEntry(zip, "last-session.json", redactedLastSessionJson());
            putZipEntry(zip, "daemon-log.txt", redactedDaemonLogText());
        } catch (Exception ignored) {
            return new byte[0];
        }
        return buffer.toByteArray();
    }

    private static void putZipEntry(ZipOutputStream zip, String name, String content) throws Exception {
        zip.putNextEntry(new ZipEntry(name));
        zip.write(content.getBytes(StandardCharsets.UTF_8));
        zip.closeEntry();
    }

    /** Config values with sensitive keys replaced, safe for the zip bundle. */
    private String redactedConfigJson() {
        JSONObject config = parseObject(readFile(CONFIG_PATH));
        if (config.length() == 0) {
            return "{\n  \"error\": \"config.json missing or unreadable\"\n}";
        }
        JSONObject clean = new JSONObject();
        try {
            List<String> names = new ArrayList<>();
            java.util.Iterator<String> keys = config.keys();
            while (keys.hasNext()) {
                names.add(keys.next());
            }
            Collections.sort(names);
            for (String name : names) {
                Object value = config.opt(name);
                if (isSensitiveKey(name)) {
                    clean.put(name, "[REDACTED]");
                } else if (value == null || value == JSONObject.NULL) {
                    clean.put(name, JSONObject.NULL);
                } else if (value instanceof Boolean || value instanceof Number) {
                    clean.put(name, value);
                } else {
                    clean.put(name, redactSensitive(String.valueOf(value)));
                }
            }
            return clean.toString(2);
        } catch (Exception ignored) {
            return "{}";
        }
    }

    /** Newest completed game session from history, with sensitive text masked. */
    private String redactedLastSessionJson() {
        String raw = readFile(SESSION_HISTORY_PATH).trim();
        if (raw.isEmpty()) {
            raw = readFile(SESSION_HISTORY_MIRROR).trim();
        }
        if (raw.isEmpty()) {
            return "{\n  \"status\": \"no completed game sessions recorded\"\n}";
        }
        try {
            JSONArray sessions = new JSONArray(raw);
            if (sessions.length() == 0) {
                return "{\n  \"status\": \"no completed game sessions recorded\"\n}";
            }
            JSONObject latest = sessions.optJSONObject(0);
            if (latest == null) {
                return "{}";
            }
            return redactSensitive(latest.toString(2));
        } catch (Exception ignored) {
            return "{\n  \"status\": \"session history unreadable\"\n}";
        }
    }

    private String redactedDaemonLogText() {
        JSONObject tail = parseObject(logTail());
        String logText = tail.optString("text", "");
        if (logText.trim().isEmpty()) {
            return "(no daemon logs)\n";
        }
        return redactSensitive(logText);
    }

    private boolean writeBytes(String path, byte[] data) {
        int slash = path.lastIndexOf('/');
        String dir = slash > 0 ? path.substring(0, slash) : "/";
        String encoded = Base64.encodeToString(data, Base64.NO_WRAP);
        String command = "mkdir -p " + q(dir)
                + " && printf %s " + q(encoded)
                + " | base64 -d > " + q(path + ".tmp")
                + " && chmod 644 " + q(path + ".tmp")
                + " && mv -f " + q(path + ".tmp") + " " + q(path);
        return exec(command, 25).code == 0;
    }

    private static boolean isSensitiveKey(String key) {
        String k = key == null ? "" : key.toLowerCase(Locale.US);
        return k.contains("token") || k.contains("secret") || k.contains("password")
                || k.contains("passwd") || k.contains("serial") || k.contains("imei")
                || k.contains("meid") || k.contains("mac") || k.contains("android_id")
                || k.contains("email") || k.contains("account") || k.contains("imei");
    }

    /** Masks common secret shapes in free-form diagnostic text. */
    private static String redactSensitive(String raw) {
        if (raw == null || raw.isEmpty()) {
            return "";
        }
        String out = raw;
        out = Pattern.compile(
                        "(?i)(\"?[A-Za-z0-9_.-]*(?:token|secret|password|passwd|pwd|api[_-]?key|authorization|bearer|cookie|session[_-]?id|access[_-]?key)[A-Za-z0-9_.-]*\"?\\s*[:=]\\s*)(\"[^\"]*\"|'[^']*'|[^\\s,;]+)")
                .matcher(out).replaceAll("$1[REDACTED]");
        out = Pattern.compile("(?i)\\b(?:\\d{1,3}\\.){3}\\d{1,3}\\b")
                .matcher(out).replaceAll("[redacted-ip]");
        out = Pattern.compile("(?i)\\b(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}\\b")
                .matcher(out).replaceAll("[redacted-mac]");
        out = Pattern.compile("(?i)[A-Z0-9._%+-]+@[A-Z0-9.-]+\\.[A-Z]{2,}")
                .matcher(out).replaceAll("[redacted-email]");
        out = Pattern.compile("(?i)\\b(imei|meid|serial(?:no|number)?|android[_-]?id|gsf[_-]?id|advertising[_-]?id|iccid|imsi)\\s*[=:]\\s*\\S+")
                .matcher(out).replaceAll("$1=[REDACTED]");
        out = Pattern.compile("\\b\\d{6,12}:[A-Za-z0-9_-]{30,}\\b")
                .matcher(out).replaceAll("[redacted-token]");
        out = Pattern.compile("(https?://)[^/\\s:@]+:[^/\\s@]+@")
                .matcher(out).replaceAll("$1[redacted]@");
        return out;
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

    /** Keeps the ongoing AZenith card in sync with the live daemon state. */
    @JavascriptInterface
    public boolean updateStatusNotification(int profile, boolean running) {
        DaemonNotifications.update(context, profile, running);
        return true;
    }

    /** Launcher icon for one package as a PNG data URI. Cached per process. */
    @JavascriptInterface
    public String appIcon(String pkg) {
        if (!validPackage(pkg)) {
            return "";
        }
        synchronized (iconCache) {
            String cached = iconCache.get(pkg);
            if (cached != null) {
                return cached;
            }
        }
        String data = "";
        try {
            Drawable drawable = context.getPackageManager().getApplicationIcon(pkg);
            int size = 128;
            Bitmap bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
            Canvas canvas = new Canvas(bitmap);
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                    && drawable instanceof AdaptiveIconDrawable) {
                // Draw the adaptive layers full-bleed instead of letting the
                // system mask them, so the CSS squircle is the only silhouette.
                AdaptiveIconDrawable adaptive = (AdaptiveIconDrawable) drawable;
                Drawable background = adaptive.getBackground();
                if (background != null) {
                    background.setBounds(0, 0, size, size);
                    background.draw(canvas);
                }
                Drawable foreground = adaptive.getForeground();
                if (foreground != null) {
                    foreground.setBounds(0, 0, size, size);
                    foreground.draw(canvas);
                }
            } else {
                drawable.setBounds(0, 0, size, size);
                drawable.draw(canvas);
            }
            ByteArrayOutputStream png = new ByteArrayOutputStream();
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, png);
            bitmap.recycle();
            data = "data:image/png;base64,"
                    + Base64.encodeToString(png.toByteArray(), Base64.NO_WRAP);
        } catch (Exception ignored) {
        }
        synchronized (iconCache) {
            iconCache.put(pkg, data);
        }
        return data;
    }

    /**
     * Writes the FPSGO force node directly.
     *
     * <p>The daemon binary only knows {@code /sys/kernel/fpsgo/common}, but a
     * number of MediaTek kernels expose the same switch under mtk_fpsgo,
     * /proc/fpsgo or pnpmgr. Probing all of them keeps the switch working on
     * devices where the daemon's fixed path is absent.
     */
    @JavascriptInterface
    public boolean setFpsgo(boolean enabled) {
        if (!root()) {
            return false;
        }
        // MediaTek FPSGO force_onoff is not a boolean. The daemon itself uses
        // 2 = free/active and 0 = disabled; writing 1 left the engine off.
        // pnpmgr's boost_enable is a plain boolean and expects 1 instead.
        StringBuilder command = new StringBuilder();
        for (String path : FPSGO_PATHS) {
            boolean forceNode = path.contains("force_onoff");
            boolean enableNode = path.contains("fpsgo_enable");
            String on = forceNode ? "2" : "1";
            command.append("if [ -e ").append(q(path)).append(" ]; then echo ")
                    .append(enabled ? on : "0").append(" > ").append(q(path))
                    .append(" && echo WROTE; fi; ");
        }
        Result result = exec(command.toString(), 15);
        return result.code == 0 && result.out.contains("WROTE");
    }

    /**
     * Removes Stellarium and marks the AZenith module for removal.
     *
     * <p>The packaged uninstall hook stops the daemons, clears their config and
     * uninstalls the app. It runs detached so it survives this process being
     * killed by the package uninstall.
     */
    @JavascriptInterface
    public boolean uninstallSelf() {
        if (!root()) {
            return false;
        }
        String script = "/data/adb/modules/AZenith/uninstall.sh";
        String command = "if [ -f " + q(script) + " ]; then "
                + "nohup /system/bin/sh " + q(script) + " >/dev/null 2>&1 & "
                + "else "
                + "mkdir -p /data/adb/modules/AZenith; "
                + ": > /data/adb/modules/AZenith/remove; "
                + "pm uninstall --user 0 dev.vzxen.stellarium >/dev/null 2>&1; "
                + "fi";
        // Do not wait for the script: it force-stops this process.
        new Thread(() -> exec(command, 10), "stellarium-uninstall").start();
        return true;
    }

    /* ------------------------------------------------------------------ */
    /* Bypass charging diagnostics                                        */
    /* ------------------------------------------------------------------ */

    /** Start the full compatibility scan on a worker thread. */
    @JavascriptInterface
    public boolean bypassScan() {
        if (!root() || diagRunning) {
            return false;
        }
        startDiag("scan");
        new Thread(() -> {
            StringBuilder log = new StringBuilder();
            try {
                String restore = exec(SERVICE_BIN + " -rp 2>&1", 60).out;
                if (restore.contains("Restored a charge node")) {
                    log.append("[restore] ")
                            .append(restore.trim())
                            .append('\n');
                }
                Result result = exec(SERVICE_BIN + " -cbc 2>&1", 240);
                String clean = stripAnsi(result.out);
                log.append(clean);
                Matcher matcher = Pattern
                        .compile("Found working node:\\s*(\\S+)")
                        .matcher(clean);
                finishDiag(matcher.find() ? matcher.group(1) : "", trim(log.toString()));
            } catch (Exception error) {
                finishDiag("", trim(log.append(error.getMessage()).toString()));
            }
        }, "stellarium-bypass-scan").start();
        return true;
    }

    /** Enumerate the charge nodes this kernel exposes. */
    @JavascriptInterface
    public boolean bypassNodes() {
        if (!root() || diagRunning) {
            return false;
        }
        startDiag("nodes");
        new Thread(() -> {
            try {
                String clean = stripAnsi(exec(SERVICE_BIN + " -bpl 2>&1", 120).out);
                JSONArray nodes = new JSONArray();
                java.util.Set<String> seen = new java.util.HashSet<>();
                for (String line : clean.split("\n")) {
                    String[] parts = line.split("\\|");
                    if (parts.length < 3) {
                        continue;
                    }
                    // Only rows the daemon marked as present on this kernel.
                    if (!parts[1].trim().equalsIgnoreCase("[FOUND]")) {
                        continue;
                    }
                    String name = parts[0].trim();
                    String path = parts[2].trim();
                    if (name.isEmpty() || !path.startsWith("/") || !seen.add(name)) {
                        continue;
                    }
                    JSONObject node = new JSONObject();
                    node.put("name", name);
                    node.put("path", path);
                    nodes.put(node);
                }
                synchronized (diagLock) {
                    diagNodes = nodes.toString();
                }
                finishDiag("", trim(clean));
            } catch (Exception error) {
                finishDiag("", trim(String.valueOf(error.getMessage())));
            }
        }, "stellarium-bypass-nodes").start();
        return true;
    }

    /** Test one charge node without saving it. */
    @JavascriptInterface
    public boolean bypassTest(String node) {
        if (!root() || diagRunning || !validNode(node)) {
            return false;
        }
        startDiag("test");
        new Thread(() -> {
            try {
                String clean = stripAnsi(exec(SERVICE_BIN + " -tb " + q(node) + " 2>&1", 180).out);
                boolean ok = clean.contains("Node is compatible");
                finishDiag(ok ? node : "", trim(clean));
            } catch (Exception error) {
                finishDiag("", trim(String.valueOf(error.getMessage())));
            }
        }, "stellarium-bypass-test").start();
        return true;
    }

    /** Poll the background diagnostics worker. */
    @JavascriptInterface
    public String bypassState() {
        JSONObject state = new JSONObject();
        try {
            state.put("running", diagRunning);
            state.put("done", diagDone);
            state.put("mode", diagMode);
            state.put("node", diagNode);
            state.put("output", diagOutput);
            state.put("nodes", new JSONArray(diagNodes));
        } catch (Exception ignored) {
        }
        return state.toString();
    }

    /** Save the charge node the daemon should use. */
    @JavascriptInterface
    public boolean bypassApply(String node) {
        if (!root() || !validNode(node)) {
            return false;
        }
        return setConfig("bypass_path", node);
    }

    /* ------------------------------------------------------------------ */
    /* Kernel features and real actions                                   */
    /* ------------------------------------------------------------------ */

    @JavascriptInterface
    public String features() {
        boolean hasRoot = root();
        return featuresFrom(parseObject(hasRoot ? readFile(CONFIG_PATH) : ""), hasRoot).toString();
    }

    @JavascriptInterface
    public boolean powerAction(String action) {
        if (!root() || action == null) {
            return false;
        }
        String command;
        switch (action) {
            case "reboot":
                command = "svc power reboot";
                break;
            case "recovery":
                command = "reboot recovery";
                break;
            case "bootloader":
                command = "reboot bootloader";
                break;
            case "download":
                command = "reboot download";
                break;
            case "edl":
                command = "reboot edl";
                break;
            default:
                return false;
        }
        // A reboot tears the shell down; do not make the UI wait for it.
        new Thread(() -> exec(command, 10), "stellarium-power").start();
        return true;
    }

    @JavascriptInterface
    public boolean fsTrim() {
        return profilesettings("FSTrimNow", "");
    }

    @JavascriptInterface
    public boolean clearBackground() {
        return profilesettings("ClearBg", "");
    }

    /** Asks Android's package manager to free cache files; never force-stops apps. */
    @JavascriptInterface
    public boolean trimAppCaches() {
        return exec("pm trim-caches 999999999999", 30).code == 0;
    }

    /** Current service daemon PID, or an empty string when it is not running. */
    private String servicePid() {
        Result result = exec("/system/bin/toybox pidof sys.azenith-service 2>/dev/null"
                + " || pidof sys.azenith-service 2>/dev/null", 10);
        return pidToken(result.out);
    }

    /**
     * Accepts a restart request and performs the stop/start/verify sequence on
     * a background thread. Returns false only when root is unavailable or the
     * request could not be queued; progress is reported through
     * {@link #restartState()}.
     */
    @JavascriptInterface
    public boolean restartService() {
        if (!root()) {
            return false;
        }
        synchronized (restartLock) {
            if (restartRunning) {
                return true;
            }
            restartRunning = true;
            restartDone = false;
            restartOk = false;
            restartMessage = "";
        }
        final String oldPid = servicePid();
        Thread worker = new Thread(() -> {
            boolean ok = false;
            String message = "";
            try {
                // profilesettings waits for a fresh PID with state=running and
                // exits non-zero when the daemon does not come back.
                Result result = exec(PROFILE_BIN + " restartservice", 75);
                int probes = result.code == 0 ? 12 : 2;
                String probeRaw = "";
                String freshPid = "";
                String state = "";
                String propPid = "";
                for (int attempt = 0; attempt < probes; attempt++) {
                    probeRaw = exec("echo @pid; /system/bin/toybox pidof sys.azenith-service"
                            + " 2>/dev/null || pidof sys.azenith-service 2>/dev/null;"
                            + " echo @state; getprop sys.azenith.state 2>/dev/null;"
                            + " echo @svc; getprop sys.azenith.service 2>/dev/null", 10).out;
                    freshPid = pidToken(field(probeRaw, "@pid"));
                    state = cleanSetting(field(probeRaw, "@state"));
                    propPid = pidToken(field(probeRaw, "@svc"));
                    boolean fresh = !freshPid.isEmpty()
                            && (oldPid.isEmpty() || !freshPid.equals(oldPid));
                    if (fresh && propPid.equals(freshPid) && "running".equalsIgnoreCase(state)) {
                        break;
                    }
                    if (attempt + 1 < probes) {
                        try {
                            Thread.sleep(250);
                        } catch (InterruptedException ignored) {
                            break;
                        }
                    }
                }
                boolean fresh = !freshPid.isEmpty()
                        && (oldPid.isEmpty() || !freshPid.equals(oldPid));
                boolean propMatch = !propPid.isEmpty() && propPid.equals(freshPid);
                boolean running = "running".equalsIgnoreCase(state);
                if (fresh && propMatch && running) {
                    ok = true;
                } else if (result.code != 0) {
                    message = "restart command failed (exit " + result.code + ")";
                } else if (!fresh) {
                    message = "daemon did not report running";
                } else if (!propMatch) {
                    message = "daemon PID mismatch";
                } else if (!running) {
                    message = state.isEmpty()
                            ? "daemon did not report running"
                            : "daemon state is " + state;
                } else {
                    message = "daemon did not report running";
                }
            } catch (Exception error) {
                message = "restart failed";
            } finally {
                synchronized (restartLock) {
                    restartOk = ok;
                    restartMessage = message;
                    restartRunning = false;
                    restartDone = true;
                }
            }
        }, "stellarium-restart");
        worker.setDaemon(true);
        worker.start();
        return true;
    }

    /** Background restart progress for the WebView poll loop. */
    @JavascriptInterface
    public String restartState() {
        JSONObject state = new JSONObject();
        try {
            synchronized (restartLock) {
                state.put("running", restartRunning);
                state.put("done", restartDone);
                state.put("ok", restartOk);
                state.put("message", restartMessage);
            }
        } catch (Exception ignored) {
        }
        return state.toString();
    }

    @JavascriptInterface
    public boolean setAdb(boolean enabled) {
        if (!root()) {
            return false;
        }
        String port = enabled ? "5555" : "-1";
        String command = "setprop persist.adb.tcp.port " + port
                + "; setprop service.adb.tcp.port " + port
                + "; settings put global adb_enabled " + (enabled ? "1" : "0")
                + "; stop adbd; start adbd";
        return exec(command, 30).code == 0;
    }

    @JavascriptInterface
    public boolean setLowPower(boolean enabled) {
        if (!root()) {
            return false;
        }
        boolean ok = exec("settings put global low_power " + (enabled ? "1" : "0"), 20).code == 0;
        if (ok) {
            // Update the Eco/Balanced card immediately instead of waiting for
            // the daemon broadcast or the next WebView telemetry poll.
            DaemonNotifications.applyPowerSave(context, enabled);
        }
        return ok;
    }

    /** Write a diagnostics archive to Download and return its path. */
    @JavascriptInterface
    public String exportLog() {
        if (!root()) {
            return "";
        }
        String stamp = new SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(new Date());
        String staging = "/data/local/tmp/stellarium_logs";
        String target = DOWNLOAD_DIR + "/Stellarium_Logs_" + stamp + ".tar.gz";
        String command = "rm -rf " + q(staging)
                + " && mkdir -p " + q(staging)
                + " && cp " + q(CONFIG_PATH) + " " + q(staging + "/config.json") + " 2>/dev/null"
                + " && cp " + q(APPLIST_PATH) + " " + q(staging + "/applist.json") + " 2>/dev/null"
                + " && cp /data/adb/modules/AZenith/module.prop " + q(staging) + " 2>/dev/null"
                + " && cp /data/adb/.config/AZenith/*.log " + q(staging) + " 2>/dev/null"
                + " && cp /data/adb/modules/AZenith/*.log " + q(staging) + " 2>/dev/null"
                + " ; mkdir -p " + q(staging + "/debug")
                + " && cp /data/adb/.config/AZenith/debug/*.log* " + q(staging + "/debug") + " 2>/dev/null"
                + " ; logcat -d -t 3000 > " + q(staging + "/logcat.txt") + " 2>/dev/null"
                + " ; dmesg > " + q(staging + "/dmesg.txt") + " 2>/dev/null"
                + " ; getprop > " + q(staging + "/props.txt") + " 2>/dev/null"
                + " ; ls -laR /data/adb/modules/AZenith > " + q(staging + "/module-files.txt") + " 2>/dev/null"
                + " ; tar -czf " + q(target) + " -C " + q(staging) + " . 2>/dev/null"
                + " && chmod 644 " + q(target)
                + " && echo " + q(target);
        Result result = exec(command, 150);
        String path = result.out.trim();
        if (path.isEmpty()) {
            return "";
        }
        MediaScannerConnection.scanFile(context, new String[]{path}, null, null);
        return path;
    }

    /** Encrypted AZenith-compatible config backup. */
    @JavascriptInterface
    public String exportBackup() {
        if (!root()) {
            return "";
        }
        JSONObject config = parseObject(readFile(CONFIG_PATH));
        if (config.length() == 0) {
            return "";
        }
        JSONObject backup = new JSONObject();
        try {
            for (String key : BACKUP_KEYS) {
                if (config.has(key)) {
                    backup.put(key, String.valueOf(config.opt(key)));
                }
            }
            Cipher cipher = Cipher.getInstance("AES/ECB/PKCS5Padding");
            cipher.init(
                    Cipher.ENCRYPT_MODE,
                    new SecretKeySpec(BACKUP_KEY.getBytes(StandardCharsets.UTF_8), "AES"));
            byte[] encrypted = cipher.doFinal(backup.toString().getBytes(StandardCharsets.UTF_8));
            String encoded = Base64.encodeToString(encrypted, Base64.NO_WRAP);
            String stamp = new SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(new Date());
            String target = DOWNLOAD_DIR + "/Stellarium_Backup_" + stamp + ".azenith";
            if (!writeFileRaw(target, encoded)) {
                return "";
            }
            MediaScannerConnection.scanFile(context, new String[]{target}, null, null);
            return target;
        } catch (Exception ignored) {
            return "";
        }
    }

    @JavascriptInterface
    public boolean launchApp(String pkg) {
        if (!validPackage(pkg)) {
            return false;
        }
        Intent intent = context.getPackageManager().getLaunchIntentForPackage(pkg);
        if (intent == null) {
            return false;
        }
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        try {
            context.startActivity(intent);
            return true;
        } catch (Exception ignored) {
            return false;
        }
    }

    @JavascriptInterface
    public boolean openGameSpace() {
        try {
            Intent intent = new Intent(context, GameSpaceActivity.class);
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            context.startActivity(intent);
            return true;
        } catch (Exception ignored) {
            return false;
        }
    }

    @JavascriptInterface
    public boolean closeApp() {
        Activity current = activity.get();
        if (current == null) {
            return false;
        }
        main.post(current::finish);
        return true;
    }

    @JavascriptInterface
    public boolean setGameSpaceShortcut(boolean enabled) {
        try {
            ComponentName alias = new ComponentName(
                    context,
                    "dev.vzxen.stellarium.GameSpaceLauncher");
            context.getPackageManager().setComponentEnabledSetting(
                    alias,
                    enabled
                            ? PackageManager.COMPONENT_ENABLED_STATE_ENABLED
                            : PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
                    PackageManager.DONT_KILL_APP);
            return true;
        } catch (Exception ignored) {
            return false;
        }
    }

    /* ------------------------------------------------------------------ */
    /* Launcher alias + external links                                    */
    /* ------------------------------------------------------------------ */

    @JavascriptInterface
    public boolean launcherVisible() {
        try {
            ComponentName alias = new ComponentName(
                    context,
                    "dev.vzxen.stellarium.Launcher");
            int state = context.getPackageManager().getComponentEnabledSetting(alias);
            return state != PackageManager.COMPONENT_ENABLED_STATE_DISABLED
                    && state != PackageManager.COMPONENT_ENABLED_STATE_DISABLED_USER;
        } catch (Exception ignored) {
            return true;
        }
    }

    @JavascriptInterface
    public boolean setLauncherIcon(boolean enabled) {
        try {
            ComponentName alias = new ComponentName(
                    context,
                    "dev.vzxen.stellarium.Launcher");
            context.getPackageManager().setComponentEnabledSetting(
                    alias,
                    enabled
                            ? PackageManager.COMPONENT_ENABLED_STATE_ENABLED
                            : PackageManager.COMPONENT_ENABLED_STATE_DISABLED,
                    PackageManager.DONT_KILL_APP);
            return true;
        } catch (Exception ignored) {
            return false;
        }
    }

    @JavascriptInterface
    public boolean openUrl(String url) {
        if (url == null) {
            return false;
        }
        String trimmed = url.trim();
        Uri uri = Uri.parse(trimmed);
        String scheme = uri.getScheme();
        if (!"https".equalsIgnoreCase(scheme) && !"http".equalsIgnoreCase(scheme)) {
            return false;
        }
        final Activity current = activity.get();
        main.post(() -> {
            try {
                Intent intent = new Intent(Intent.ACTION_VIEW, uri);
                if (current != null) {
                    current.startActivity(intent);
                } else {
                    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    context.startActivity(intent);
                }
            } catch (Exception ignored) {
                // No browser installed; the UI has already reported the tap.
            }
        });
        return true;
    }

    /* ------------------------------------------------------------------ */
    /* Local preferences for controls with no daemon key                  */
    /* ------------------------------------------------------------------ */

    @JavascriptInterface
    public boolean prefSet(String key, String value) {
        if (key == null || !key.matches("[A-Za-z0-9_.]{1,64}") || value == null
                || value.length() > 256 || value.indexOf('\n') >= 0) {
            return false;
        }
        return prefs().edit().putString(key, value).commit();
    }

    /** Snapshot of Stellarium-only preferences. */
    private android.content.SharedPreferences prefs() {
        return context.getSharedPreferences("stellarium_prefs", Context.MODE_PRIVATE);
    }

    private JSONObject prefsJson() {
        JSONObject out = new JSONObject();
        for (Map.Entry<String, ?> entry : prefs().getAll().entrySet()) {
            try {
                out.put(entry.getKey(), String.valueOf(entry.getValue()));
            } catch (Exception ignored) {
            }
        }
        return out;
    }

    private JSONObject featuresFrom(JSONObject config, boolean hasRoot) {
        JSONObject features = new JSONObject();
        try {
            String soc = config.optString("soc_type", "");
            String hardware = (Build.HARDWARE + " " + Build.BOARD).toLowerCase(Locale.US);
            boolean qualcomm = "2".equals(soc)
                    || hardware.contains("qcom")
                    || hardware.contains("snapdragon")
                    || hardware.contains("sm8")
                    || hardware.contains("msm")
                    || hardware.contains("kalama");
            boolean mediatek = "1".equals(soc)
                    || hardware.startsWith("mt")
                    || hardware.contains("mediatek");
            features.put("soc", qualcomm ? "qualcomm" : mediatek ? "mediatek" : "other");
            features.put("walttunes", config.optBoolean("walttunes", false));
            features.put("preloadBudget", config.optString("preload_budget", "500M"));
            features.put("bypassPath", config.optString("bypass_path", ""));
            features.put("surfaceFlinger", "running".equals(readProp("init.svc.surfaceflinger")));
            if (hasRoot) {
                // KSM gets its own short probe: the node presence and the real
                // /sys/kernel/mm/ksm/run value are cheap to read and must never
                // be lost because another probe is slow. A missing answer keeps
                // the feature flags absent so the UI reports "Status unknown".
                Result ksmResult = exec(
                        "if [ -e /sys/kernel/mm/ksm/run ]; then echo ksm=1;"
                                + " v=$(cat /sys/kernel/mm/ksm/run 2>/dev/null);"
                                + " if [ \"$v\" = \"0\" ] || [ \"$v\" = \"1\" ]; then echo ksmOn=$v; fi;"
                                + " else echo ksm=0; fi",
                        5);
                if (ksmResult.code == 0) {
                    for (String line : ksmResult.out.split("\n")) {
                        String value = line.trim();
                        if ("ksm=1".equals(value)) {
                            features.put("ksm", true);
                        } else if ("ksm=0".equals(value)) {
                            features.put("ksm", false);
                        } else if ("ksmOn=1".equals(value)) {
                            features.put("ksmOn", true);
                        } else if ("ksmOn=0".equals(value)) {
                            features.put("ksmOn", false);
                        }
                    }
                }
                // One root shell probes the optional kernel interfaces. A flag
                // stays absent when the probe yields no answer, so the UI can
                // say "status unknown" instead of a false negative.
                String probe = exec(
                        "( if [ -e /proc/gpufreqv2/gpu_working_opp_table ]"
                                + " || [ -e /proc/gpufreqv2/gpu_signed_opp_table ]"
                                + " || [ -e /proc/gpufreqv2/stack_working_opp_table ]"
                                + " || [ -e /proc/gpufreq/gpufreq_opp_dump ]; then echo gpuOpp=1; else echo gpuOpp=0; fi );"
                                + " ( ls -d /sys/devices/system/cpu/cpufreq/policy*/walt >/dev/null 2>&1 && echo walt=1 || echo walt=0 );"
                                + " ( if ls -d /sys/devices/platform/soc/*mali*/scheduling >/dev/null 2>&1"
                                + " || [ -d /sys/class/misc/mali0/scheduling ]"
                                + " || [ -d /sys/class/misc/mali0/device/scheduling ]; then echo mali=1; else echo mali=0; fi );"
                                + " ( [ -e /sys/kernel/ged/gpu_tuner/custom_hint_set ] && echo gedAniso=1 || echo gedAniso=0 );"
                                + " ( cat /sys/devices/system/cpu/cpufreq/policy*/scaling_available_frequencies 2>/dev/null | grep -q '[0-9]' && echo cpuFreqs=1 || echo cpuFreqs=0 );"
                                + " ( ls /sys/devices/system/cpu/cpufreq/policy*/schedhorizon/up_delay /sys/devices/system/cpu/cpufreq/policy*/schedutil/rate_limit_us 2>/dev/null | grep -q . && echo schedtune=1 || echo schedtune=0 );"
                                + " ( f=0; for p in /sys/kernel/fpsgo/common/force_onoff /sys/kernel/debug/fpsgo/common/force_onoff /sys/module/mtk_fpsgo/parameters/force_onoff /proc/fpsgo/force_onoff /sys/kernel/fpsgo/fstb/force_onoff /sys/kernel/fpsgo/common/fpsgo_enable /sys/pnpmgr/fpsgo_boost/boost_enable; do [ -e \"$p\" ] && f=1; done; echo fpsgo=$f );"
                                + " ( [ -d /sys/kernel/ged ] && echo ged=1 || echo ged=0 )",
                        10).out;
                LinkedHashMap<String, String> probed = new LinkedHashMap<>();
                for (String line : probe.split("\n")) {
                    String value = line.trim();
                    int eq = value.indexOf('=');
                    if (eq > 0) {
                        probed.put(value.substring(0, eq), value.substring(eq + 1));
                    }
                }
                if (probed.containsKey("walt")) {
                    features.put("walt", "1".equals(probed.get("walt")));
                }
                if (probed.containsKey("gpuOpp")) {
                    features.put("gpuOpp", "1".equals(probed.get("gpuOpp")));
                }
                if (probed.containsKey("mali")) {
                    features.put("mali", "1".equals(probed.get("mali")));
                }
                if (probed.containsKey("gedAniso")) {
                    features.put("gedAniso", "1".equals(probed.get("gedAniso")));
                }
                if (probed.containsKey("cpuFreqs")) {
                    features.put("cpuFreqs", "1".equals(probed.get("cpuFreqs")));
                }
                if (probed.containsKey("schedtune")) {
                    features.put("schedtune", "1".equals(probed.get("schedtune")));
                }
                if (probed.containsKey("fpsgo")) {
                    features.put("fpsgo", "1".equals(probed.get("fpsgo")));
                }
                if (probed.containsKey("ged")) {
                    features.put("ged", "1".equals(probed.get("ged")));
                }
                // Touch polling lives in Settings; query it separately so a
                // slow settings provider times out as "unknown" instead of
                // dragging down the filesystem probes.
                Result touchResult = exec(
                        "settings get system high_touch_polling_rate_enable 2>/dev/null"
                                + " || /system/bin/settings get system high_touch_polling_rate_enable 2>/dev/null",
                        5);
                if (touchResult.code == 0) {
                    String touch = touchResult.out.trim();
                    if (!touch.isEmpty()) {
                        features.put("touchRate", !"null".equals(touch));
                    }
                }
            }
        } catch (Exception ignored) {
        }
        return features;
    }

    /**
     * Real CPU/GPU frequency tables read from the kernel. Empty arrays are
     * returned when the nodes are unreadable so the UI can say "Status
     * unknown" instead of inventing a frequency list.
     */
    private JSONObject hardware(boolean hasRoot) {
        JSONObject hardware = new JSONObject();
        JSONArray gpuOpp = new JSONArray();
        JSONArray cpuClusters = new JSONArray();
        if (!hasRoot) {
            try {
                hardware.put("gpuOpp", gpuOpp);
                hardware.put("cpuClusters", cpuClusters);
            } catch (Exception ignored) {
            }
            return hardware;
        }
        try {
            String command =
                    "echo @opp;"
                            + " for t in /proc/gpufreqv2/gpu_working_opp_table"
                            + " /proc/gpufreqv2/gpu_signed_opp_table"
                            + " /proc/gpufreqv2/stack_working_opp_table"
                            + " /proc/gpufreq/gpufreq_opp_dump; do"
                            + " if [ -r \"$t\" ]; then echo \"#table=$t\"; cat \"$t\" 2>/dev/null; echo; fi;"
                            + " done;"
                            + " echo @cpu;"
                            + " for d in /sys/devices/system/cpu/cpufreq/policy*; do"
                            + " [ -d \"$d\" ] || continue;"
                            + " p=$(basename \"$d\");"
                            + " m=$(cat \"$d/cpuinfo_max_freq\" 2>/dev/null);"
                            + " f=$(cat \"$d/scaling_available_frequencies\" 2>/dev/null);"
                            + " echo \"cluster|$p|$m|$f\";"
                            + " done";
            String raw = exec(command, 15).out;

            // First OPP table with at least one valid row wins; the signed or
            // legacy tables are only fallbacks when the working table is absent.
            String currentTable = "";
            List<JSONObject> currentRows = new ArrayList<>();
            List<List<JSONObject>> tableRows = new ArrayList<>();
            for (String line : field(raw, "@opp").split("\n")) {
                String trimmed = line.trim();
                if (trimmed.startsWith("#table=")) {
                    if (!currentTable.isEmpty()) {
                        tableRows.add(currentRows);
                    }
                    currentTable = trimmed.substring("#table=".length());
                    currentRows = new ArrayList<>();
                    continue;
                }
                JSONObject row = parseOppRow(trimmed);
                if (row != null) {
                    currentRows.add(row);
                }
            }
            if (!currentTable.isEmpty()) {
                tableRows.add(currentRows);
            }
            for (List<JSONObject> rows : tableRows) {
                if (!rows.isEmpty()) {
                    for (JSONObject row : rows) {
                        gpuOpp.put(row);
                    }
                    break;
                }
            }

            for (String line : field(raw, "@cpu").split("\n")) {
                String[] parts = line.split("\\|", 4);
                if (parts.length < 3 || !"cluster".equals(parts[0].trim())) {
                    continue;
                }
                String policy = parts[1].trim();
                long maxKhz = (long) number(parts[2], 0);
                JSONArray freqs = new JSONArray();
                if (parts.length >= 4) {
                    HashSet<Long> seen = new HashSet<>();
                    List<Long> values = new ArrayList<>();
                    for (String token : parts[3].trim().split("\\s+")) {
                        long khz = (long) number(token, 0);
                        if (khz > 0 && seen.add(khz)) {
                            values.add(khz);
                        }
                    }
                    Collections.sort(values);
                    for (Long value : values) {
                        freqs.put(value);
                    }
                    if (maxKhz <= 0 && !values.isEmpty()) {
                        maxKhz = values.get(values.size() - 1);
                    }
                }
                JSONObject cluster = new JSONObject();
                cluster.put("policy", policy);
                if (maxKhz > 0) {
                    cluster.put("maxKhz", maxKhz);
                }
                cluster.put("freqsKhz", freqs);
                cpuClusters.put(cluster);
            }

            hardware.put("gpuOpp", gpuOpp);
            hardware.put("cpuClusters", cpuClusters);
        } catch (Exception ignored) {
        }
        return hardware;
    }

    /** Parses one OPP table row such as {@code [00] freq: 1750000, volt: 108750, power: 2505}. */
    private static JSONObject parseOppRow(String line) {
        if (line == null || line.isEmpty()) {
            return null;
        }
        String lower = line.toLowerCase(Locale.US);
        Matcher freqMatch = Pattern.compile("freq\\s*[:=]\\s*(\\d+)").matcher(lower);
        if (!freqMatch.find()) {
            return null;
        }
        long rawFreq = (long) number(freqMatch.group(1), 0);
        long freqMhz = rawFreq > 100_000L ? rawFreq / 1000L : rawFreq;
        if (freqMhz < 100L || freqMhz > 3000L) {
            return null;
        }
        try {
            JSONObject row = new JSONObject();
            int index = -1;
            Matcher indexMatch = Pattern.compile("\\[\\s*(\\d+)\\s*\\]").matcher(lower);
            if (indexMatch.find()) {
                index = (int) number(indexMatch.group(1), -1);
            }
            if (index < 0) {
                Matcher namedIndex = Pattern.compile("index\\s*[:=]\\s*(\\d+)").matcher(lower);
                if (namedIndex.find()) {
                    index = (int) number(namedIndex.group(1), -1);
                }
            }
            row.put("index", Math.max(0, index));
            row.put("freqMhz", freqMhz);
            Matcher voltMatch = Pattern.compile("volt\\s*[:=]\\s*(-?\\d+)").matcher(lower);
            if (voltMatch.find()) {
                double rawVolt = number(voltMatch.group(1), 0);
                if (rawVolt > 0) {
                    // Kernel ABI reports voltage in 0.01 mV (108750 -> 1087.5 mV).
                    row.put("voltMv", Math.round(rawVolt / 100.0 * 10.0) / 10.0);
                }
            }
            Matcher powerMatch = Pattern.compile("power\\s*[:=]\\s*(\\d+)").matcher(lower);
            if (powerMatch.find()) {
                long power = (long) number(powerMatch.group(1), 0);
                if (power > 0) {
                    row.put("powerMw", power);
                }
            }
            return row;
        } catch (Exception ignored) {
            return null;
        }
    }

    private void startDiag(String mode) {
        synchronized (diagLock) {
            diagRunning = true;
            diagDone = false;
            diagOutput = "";
            diagNode = "";
            diagMode = mode;
            if (!"nodes".equals(mode)) {
                diagNodes = "[]";
            }
        }
    }

    private void finishDiag(String node, String output) {
        synchronized (diagLock) {
            diagNode = node == null ? "" : node;
            diagOutput = output == null ? "" : output;
            diagDone = true;
            diagRunning = false;
        }
    }

    private static String stripAnsi(String raw) {
        return raw == null ? "" : raw.replaceAll("\u001B\\[[;\\d]*m", "");
    }

    private static String trim(String raw) {
        if (raw == null) {
            return "";
        }
        String value = raw.trim();
        return value.length() > 12_000 ? value.substring(value.length() - 12_000) : value;
    }

    private static boolean validNode(String node) {
        return node != null
                && node.length() <= 128
                && node.matches("[A-Za-z0-9_./ :+-]{1,128}");
    }

    /** Writes ASCII content through base64 so no shell quoting is needed. */
    private boolean writeFileRaw(String path, String content) {
        String encoded = Base64.encodeToString(
                content.getBytes(StandardCharsets.UTF_8), Base64.NO_WRAP);
        String command = "printf %s " + q(encoded)
                + " | base64 -d > " + q(path + ".tmp")
                + " && chmod 644 " + q(path + ".tmp")
                + " && mv -f " + q(path + ".tmp") + " " + q(path);
        return exec(command, 20).code == 0;
    }

    /* ------------------------------------------------------------------ */
    /* Status                                                             */
    /* ------------------------------------------------------------------ */

    private JSONObject status() {
        String command =
                "echo @profile; cat /data/adb/.config/AZenith/API/current_profile 2>/dev/null; " +
                "echo @mode; cat /data/adb/.config/AZenith/API/current_modes 2>/dev/null; " +
                "echo @game; if g=$(cat /data/adb/.config/AZenith/API/gameinfo 2>/dev/null); then printf '%s\\n' \"$g\"; fi; " +
                "echo @gamepid; p=$(printf '%s\\n' \"$g\" | head -n 1 | cut -d ' ' -f1); " +
                "case \"$p\" in ''|NULL|*[!a-zA-Z0-9_.]*) echo unknown;; *) " +
                "/system/bin/toybox pidof \"$p\" 2>/dev/null; r=$?; " +
                "if [ \"$r\" = 1 ]; then echo stopped; elif [ \"$r\" != 0 ]; then echo unknown; fi;; esac; " +
                "echo @fps; cat /data/adb/.config/AZenith/API/current_fps 2>/dev/null; " +
                "echo @frametime; cat /data/adb/.config/AZenith/API/current_frametime 2>/dev/null; " +
                "echo @battery; cat /sys/class/power_supply/battery/capacity 2>/dev/null; " +
                "echo @temp; cat /sys/class/power_supply/battery/temp 2>/dev/null; " +
                "cat /sys/class/thermal/thermal_zone*/temp 2>/dev/null | sort -n | tail -n 1; " +
                "echo @uptime; cut -d. -f1 /proc/uptime 2>/dev/null; " +
                "echo @load; cat /proc/loadavg 2>/dev/null; " +
                "echo @refresh; settings get system peak_refresh_rate 2>/dev/null; " +
                "echo @running; /system/bin/toybox pidof sys.azenith-service 2>/dev/null; " +
                "echo @fpsgo; for p in /sys/kernel/fpsgo/common/force_onoff /sys/kernel/debug/fpsgo/common/force_onoff /sys/module/mtk_fpsgo/parameters/force_onoff /proc/fpsgo/force_onoff /sys/kernel/fpsgo/fstb/force_onoff /sys/kernel/fpsgo/common/fpsgo_enable /sys/pnpmgr/fpsgo_boost/boost_enable; do [ -e \"$p\" ] && echo \"$p=$(cat \"$p\" 2>/dev/null)\"; done; " +
                "echo @gpufreq; if [ -r /sys/kernel/ged/hal/current_freqency ]; then echo \"ged $(cat /sys/kernel/ged/hal/current_freqency 2>/dev/null)\"; else for p in /sys/class/devfreq/*mali*/cur_freq /sys/class/devfreq/*gpu*/cur_freq /sys/class/kgsl/kgsl-3d0/devfreq/cur_freq; do if [ -r \"$p\" ]; then echo \"hz $(cat \"$p\" 2>/dev/null)\"; break; fi; done; fi; " +
                "echo @gputemp; for z in /sys/class/thermal/thermal_zone*; do t=$(cat \"$z/type\" 2>/dev/null | tr 'A-Z' 'a-z'); case \"$t\" in *gpu*) v=$(cat \"$z/temp\" 2>/dev/null); [ -n \"$v\" ] && echo \"z $v\";; esac; done; " +
                "echo @state; getprop sys.azenith.state 2>/dev/null; " +
                "echo @service; getprop sys.azenith.service 2>/dev/null; " +
                "echo @zram; cat /sys/block/zram0/disksize 2>/dev/null; " +
                "echo @meminfo; cat /proc/meminfo 2>/dev/null";
        String raw = exec(command, 20).out;

        JSONObject status = new JSONObject();
        String profileRaw = field(raw, "@profile");
        int profile = profileNumber(profileRaw);
        try {
            status.put("profile", profile);
            status.put("profileName", profileName(profile));
            status.put("gameSession", gameSessionText(field(raw, "@game"), field(raw, "@gamepid")));
            String mode = field(raw, "@mode").trim();
            status.put("gameMode", (profile >= 1 && profile <= 3)
                    ? "Daemon profile: " + (profile == 1 ? "Performance" : profile == 2 ? "Balanced" : "Eco")
                    + ("1".equals(mode) ? " · Auto" : "0".equals(mode) ? " · Manual" : " · Mode unknown")
                    : "Daemon profile unavailable");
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
            String fpsgoPath = "";
            int fpsgoNode = -1;
            int forceValue = -1;
            int boostValue = -1;
            String boostPath = "";
            for (String line : field(raw, "@fpsgo").split("\n")) {
                int eq = line.indexOf('=');
                if (eq <= 0) {
                    continue;
                }
                String path = line.substring(0, eq).trim();
                int value = (int) number(line.substring(eq + 1), -1);
                if (!path.startsWith("/") || value < 0) {
                    continue;
                }
                if (path.contains("force_onoff")) {
                    // Several MediaTek kernels alias the same FPSGO switch
                    // under common/fstb/mtk_fpsgo. Any enabled alias means the
                    // engine is on, even when another one reads back zero.
                    if (value > forceValue) {
                        forceValue = value;
                        fpsgoPath = path;
                    }
                } else {
                    // pnpmgr's boost_enable is a separate switch; only use it
                    // when the kernel exposes no canonical force_onoff node.
                    boostValue = value;
                    boostPath = path;
                }
            }
            if (forceValue >= 0) {
                fpsgoNode = forceValue;
            } else if (boostValue >= 0) {
                fpsgoNode = boostValue;
                fpsgoPath = boostPath;
            }
            status.put("fpsgoNode", fpsgoNode);
            status.put("fpsgoPath", fpsgoPath);
            double gpuFreq = parseGpuFreqMhz(field(raw, "@gpufreq"));
            if (gpuFreq > 0) {
                status.put("gpuFreq", gpuFreq);
            }
            double gpuTemp = parseGpuTempC(field(raw, "@gputemp"));
            if (gpuTemp > 0) {
                status.put("gpuTemp", gpuTemp);
            }
            if (notBlank(running)) {
                status.put("pid", running.trim().split("\\s+")[0]);
            }

            long totalKb = 0;
            long availableKb = 0;
            long swapTotalKb = 0;
            long swapFreeKb = 0;
            String mem = field(raw, "@meminfo");
            if (mem != null) {
                for (String line : mem.split("\n")) {
                    if (line.startsWith("MemTotal:")) {
                        totalKb = (long) number(line.replaceAll("[^0-9]", ""), 0);
                    } else if (line.startsWith("MemAvailable:")) {
                        availableKb = (long) number(line.replaceAll("[^0-9]", ""), 0);
                    } else if (line.startsWith("SwapTotal:")) {
                        swapTotalKb = (long) number(line.replaceAll("[^0-9]", ""), 0);
                    } else if (line.startsWith("SwapFree:")) {
                        swapFreeKb = (long) number(line.replaceAll("[^0-9]", ""), 0);
                    }
                }
            }
            long zramBytes = (long) number(field(raw, "@zram"), 0);
            if (swapTotalKb > 0 || zramBytes > 0) {
                status.put("swapTotalKb", swapTotalKb);
                status.put("swapFreeKb", swapFreeKb);
            }
            if (zramBytes > 0) {
                status.put("zramDisksizeBytes", zramBytes);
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
            device.put("kernel", System.getProperty("os.version", ""));
            device.put("soc", socName());
            device.put("rootManager", rootManager());
            device.put("gpu", gpu());
            Activity current = activity.get();
            if (current != null) {
                Display display = current.getWindowManager().getDefaultDisplay();
                device.put("width", display.getWidth());
                device.put("height", display.getHeight());
                device.put("refresh", Math.round(display.getRefreshRate()));
                JSONArray rates = new JSONArray();
                try {
                    java.util.TreeSet<Integer> unique = new java.util.TreeSet<>();
                    for (Display.Mode mode : display.getSupportedModes()) {
                        int hz = Math.round(mode.getRefreshRate());
                        if (hz >= 30 && hz <= 240) {
                            unique.add(hz);
                        }
                    }
                    for (Integer hz : unique) {
                        rates.put(hz);
                    }
                } catch (Exception ignored) {
                }
                device.put("refreshRates", rates);
            }
            android.content.pm.PackageInfo info = context.getPackageManager()
                    .getPackageInfo(context.getPackageName(), 0);
            device.put("appVersion", info.versionName);
            device.put("appVersionCode", info.getLongVersionCode());
            device.put("appPackage", context.getPackageName());
            device.put("appUpdated", new SimpleDateFormat("yyyy-MM-dd", Locale.US)
                    .format(new Date(info.lastUpdateTime)));
            device.put("cache", cacheSize());
        } catch (Exception ignored) {
        }
        return device;
    }

    @JavascriptInterface
    public String cacheSize() {
        return formatBytes(treeSize(context.getCacheDir()));
    }

    @JavascriptInterface
    public boolean clearCache() {
        try {
            deleteTree(context.getCacheDir());
            return true;
        } catch (Exception ignored) {
            return false;
        }
    }

    private static long treeSize(File file) {
        if (file == null || !file.exists()) {
            return 0;
        }
        if (file.isFile()) {
            return file.length();
        }
        File[] children = file.listFiles();
        long total = 0;
        if (children != null) {
            for (File child : children) {
                total += treeSize(child);
            }
        }
        return total;
    }

    private static void deleteTree(File file) {
        if (file == null || !file.exists()) {
            return;
        }
        File[] children = file.listFiles();
        if (children != null) {
            for (File child : children) {
                deleteTree(child);
            }
        }
        //noinspection ResultOfMethodCallIgnored
        file.delete();
    }

    private static String formatBytes(long bytes) {
        if (bytes <= 0) {
            return "0 B";
        }
        String[] units = {"B", "KB", "MB", "GB"};
        int unit = 0;
        double value = bytes;
        while (value >= 1024 && unit < units.length - 1) {
            value /= 1024;
            unit++;
        }
        return String.format(Locale.US, unit == 0 ? "%.0f %s" : "%.1f %s", value, units[unit]);
    }

    /** Read the engine contract from the installed module, not a hardcoded UI string. */
    private JSONObject engine(boolean hasRoot) {
        JSONObject engine = new JSONObject();
        if (!hasRoot) {
            return engine;
        }
        String prop = readFile("/data/adb/modules/AZenith/module.prop");
        for (String line : prop.split("\n")) {
            int equals = line.indexOf('=');
            if (equals <= 0) {
                continue;
            }
            String key = line.substring(0, equals).trim();
            String value = line.substring(equals + 1).trim();
            try {
                if (key.equals("version")) {
                    engine.put("version", value);
                } else if (key.equals("versionCode")) {
                    engine.put("versionCode", value);
                }
            } catch (Exception ignored) {
            }
        }
        return engine;
    }

    private static String socName() {
        if (Build.VERSION.SDK_INT >= 31) {
            String model = Build.SOC_MODEL;
            if (model != null && !model.isEmpty()
                    && !model.equalsIgnoreCase("unknown")) {
                return model;
            }
        }
        String hardware = Build.HARDWARE == null ? "" : Build.HARDWARE.trim();
        return hardware.isEmpty() ? "Unknown SoC" : hardware.toUpperCase(Locale.US);
    }

    /** Root manager is a normal installed app, so this works before root is granted. */
    private String rootManager() {
        String cached = rootManagerCache;
        if (cached != null) {
            return cached;
        }
        String[][] known = {
                {"me.weishu.kernelsu", "KernelSU"},
                {"com.rifsxd.ksunext", "KernelSU Next"},
                {"me.bmax.apatch", "APatch"},
                {"com.topjohnwu.magisk", "Magisk"}
        };
        PackageManager manager = context.getPackageManager();
        for (String[] entry : known) {
            try {
                String version = manager.getPackageInfo(entry[0], 0).versionName;
                String label = entry[1]
                        + (version == null || version.isEmpty() ? "" : " " + version);
                rootManagerCache = label;
                return label;
            } catch (Exception ignored) {
            }
        }
        rootManagerCache = "Unknown";
        return rootManagerCache;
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

    /** Every app with a launcher entry that is actually installed on the phone. */
    private JSONArray installedApps() {
        JSONArray out = new JSONArray();
        try {
            PackageManager manager = context.getPackageManager();
            Intent launcher = new Intent(Intent.ACTION_MAIN);
            launcher.addCategory(Intent.CATEGORY_LAUNCHER);
            List<ResolveInfo> resolved = manager.queryIntentActivities(launcher, 0);
            java.util.Set<String> seen = new java.util.HashSet<>();
            List<JSONObject> rows = new ArrayList<>();
            String self = context.getPackageName();
            for (ResolveInfo info : resolved) {
                ActivityInfo activity = info.activityInfo;
                if (activity == null) {
                    continue;
                }
                String pkg = activity.packageName;
                if (pkg == null || pkg.equals(self) || pkg.equals("zx.azenith")
                        || !seen.add(pkg)) {
                    continue;
                }
                ApplicationInfo app = activity.applicationInfo;
                if (app == null) {
                    continue;
                }
                // Pure system apps (Settings, launcher, phone) are not tuning
                // targets and would bury the user's games under dozens of rows.
                if ((app.flags & ApplicationInfo.FLAG_SYSTEM) != 0
                        && (app.flags & ApplicationInfo.FLAG_UPDATED_SYSTEM_APP) == 0) {
                    continue;
                }
                JSONObject row = new JSONObject();
                row.put("pkg", pkg);
                row.put("label", app.loadLabel(manager).toString());
                try {
                    String version = manager.getPackageInfo(pkg, 0).versionName;
                    if (version != null) {
                        row.put("version", version);
                    }
                } catch (Exception ignored) {
                }
                String category = "tools";
                String categoryLabel = "Tools";
                if (app.category == ApplicationInfo.CATEGORY_GAME) {
                    category = "game";
                    categoryLabel = "Game";
                } else if (app.category == ApplicationInfo.CATEGORY_AUDIO
                        || app.category == ApplicationInfo.CATEGORY_VIDEO
                        || app.category == ApplicationInfo.CATEGORY_IMAGE) {
                    category = "media";
                    categoryLabel = "Media";
                }
                row.put("category", category);
                row.put("cat", categoryLabel);
                row.put("system", (app.flags & ApplicationInfo.FLAG_SYSTEM) != 0
                        && (app.flags & ApplicationInfo.FLAG_UPDATED_SYSTEM_APP) == 0);
                rows.add(row);
            }
            Collections.sort(rows, new Comparator<JSONObject>() {
                @Override
                public int compare(JSONObject left, JSONObject right) {
                    return left.optString("label").toLowerCase(Locale.US)
                            .compareTo(right.optString("label").toLowerCase(Locale.US));
                }
            });
            for (JSONObject row : rows) {
                out.put(row);
            }
        } catch (Exception ignored) {
        }
        return out;
    }

    /**
     * GPU family and renderer capabilities used to keep the UI honest.
     *
     * <p>The renderer list mirrors the daemon's {@code normalize_renderer}:
     * SkiaVK only exists when {@code ro.hwui.use_vulkan} is enabled, otherwise
     * every Vulkan request collapses to SkiaGL. Cached because telemetry is
     * polled frequently.
     */
    private JSONObject gpu() {
        if (gpuCache != null) {
            return gpuCache;
        }
        JSONObject gpu = new JSONObject();
        try {
            String egl = readProp("ro.hardware.egl").toLowerCase(Locale.US);
            String hardware = Build.HARDWARE == null
                    ? ""
                    : Build.HARDWARE.toLowerCase(Locale.US);
            String soc = socName().toLowerCase(Locale.US);
            boolean maliNode = new File("/sys/class/misc/mali0").exists()
                    || new File("/sys/class/misc/mali0/device").exists();
            boolean kgslNode = new File("/sys/class/kgsl/kgsl-3d0").exists();

            String vendor;
            if (egl.contains("mali") || maliNode
                    || hardware.startsWith("mt") || soc.startsWith("mt")) {
                vendor = "Mali";
            } else if (egl.contains("adreno") || kgslNode
                    || hardware.startsWith("qcom") || soc.contains("snapdragon")) {
                vendor = "Adreno";
            } else {
                vendor = "Unknown";
            }

            boolean vulkan = truthy(readProp("ro.hwui.use_vulkan"));
            JSONArray renderers = new JSONArray();
            renderers.put("Default");
            if (vulkan) {
                renderers.put("SkiaVK");
            }
            renderers.put("SkiaGL");

            JSONArray drivers = new JSONArray();
            if ("Mali".equals(vendor)) {
                drivers.put("Stock Mali");
            } else if ("Adreno".equals(vendor)) {
                drivers.put("Turnip 24.1");
                drivers.put("Mesa 24.2");
                drivers.put("Stock Adreno");
            } else {
                drivers.put("System driver");
            }

            String model = "";
            for (String path : new String[]{
                    "/sys/class/misc/mali0/device/gpuinfo",
                    "/sys/kernel/gpu/gpu_model",
                    "/sys/class/kgsl/kgsl-3d0/gpu_model"
            }) {
                model = firstLine(readTextFile(new File(path)));
                if (!model.isEmpty()) {
                    break;
                }
            }
            if (model.isEmpty()) {
                model = "Mali".equals(vendor) ? "Mali GPU"
                        : "Adreno".equals(vendor) ? "Adreno GPU" : socName();
            }

            gpu.put("vendor", vendor);
            gpu.put("model", model);
            gpu.put("vulkan", vulkan);
            gpu.put("renderers", renderers);
            gpu.put("drivers", drivers);
        } catch (Exception ignored) {
        }
        gpuCache = gpu;
        return gpu;
    }

    private static boolean truthy(String value) {
        String raw = value == null ? "" : value.trim().toLowerCase(Locale.US);
        return raw.equals("1") || raw.equals("true") || raw.equals("on")
                || raw.equals("yes");
    }

    private static String firstLine(String raw) {
        if (raw == null) {
            return "";
        }
        for (String line : raw.split("\n")) {
            String value = line.trim();
            if (!value.isEmpty()) {
                return value;
            }
        }
        return "";
    }

    /** Reads a world-readable proc/sysfs node without waking the root shell. */
    private static String readTextFile(File file) {
        if (file == null || !file.isFile() || !file.canRead()) {
            return "";
        }
        try (InputStream input = new java.io.FileInputStream(file)) {
            ByteArrayOutputStream buffer = new ByteArrayOutputStream();
            byte[] chunk = new byte[2048];
            int read;
            while ((read = input.read(chunk)) != -1) {
                buffer.write(chunk, 0, read);
                if (buffer.size() > 8192) {
                    break;
                }
            }
            return text(buffer).trim();
        } catch (Exception ignored) {
            return "";
        }
    }

    /** Reads a system property without requiring root. */
    private static String readProp(String key) {
        try {
            Process process = new ProcessBuilder("getprop", key).start();
            ByteArrayOutputStream buffer = new ByteArrayOutputStream();
            try (InputStream input = process.getInputStream()) {
                byte[] chunk = new byte[512];
                int read;
                while ((read = input.read(chunk)) != -1) {
                    buffer.write(chunk, 0, read);
                }
            }
            process.waitFor();
            return text(buffer).trim();
        } catch (Exception ignored) {
            return "";
        }
    }


    private static String gameSessionText(String raw, String pids) {
        String game = raw.trim();
        String pkg = game.isEmpty() ? "" : game.split("\\s+")[0];
        if ("NULL".equals(pkg)) {
            return "No game session detected";
        }
        if (!pkg.matches("[a-zA-Z0-9_]+(?:\\.[a-zA-Z0-9_]+)+")) {
            return "Game status unavailable";
        }
        String process = pids.trim();
        return pkg + " · " + (process.matches("[0-9]+(?:\\s+[0-9]+)*")
                ? "Main process running · daemon session detected"
                : "stopped".equals(process)
                ? "Main process stopped · daemon session still present"
                : "Process status unknown · daemon session detected");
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
            app.put("sustained_gaming", "default");
            app.put("dynamic_gpu_cap", "default");
            app.put("ged_aniso", "default");
            app.put("cpu_big_cap", "default");
            app.put("cpu_little_cap", "default");
            app.put("thermal_guard_temp", "default");
            app.put("thermal_guard_battery", "default");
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

    /** Splits `@@MARKER` line-delimited output into trimmed section bodies. */
    private static Map<String, String> parseAtSections(String raw) {
        Map<String, String> sections = new LinkedHashMap<>();
        String current = null;
        StringBuilder body = new StringBuilder();
        for (String line : raw.split("\n", -1)) {
            String trimmed = line.trim();
            if (trimmed.startsWith("@@") && trimmed.length() > 2 && !trimmed.contains(" ")) {
                if (current != null) {
                    sections.put(current, body.toString());
                }
                current = trimmed.substring(2);
                body = new StringBuilder();
            } else if (current != null) {
                if (body.length() > 0) {
                    body.append('\n');
                }
                body.append(line);
            }
        }
        if (current != null) {
            sections.put(current, body.toString());
        }
        return sections;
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

    /**
     * Completed game sessions written by the AZenith daemon. Missing or
     * unreadable history is reported as an empty array so the WebView never
     * shows a fabricated summary.
     */
    private JSONArray sessionHistory(boolean hasRoot) {
        if (!hasRoot) {
            return new JSONArray();
        }
        JSONArray list = parseArray(readFile(SESSION_HISTORY_PATH));
        if (list.length() == 0) {
            list = parseArray(readFile(SESSION_HISTORY_MIRROR));
        }
        return list;
    }

    private static JSONArray parseArray(String raw) {
        if (raw == null || raw.trim().isEmpty()) {
            return new JSONArray();
        }
        try {
            return new JSONArray(raw);
        } catch (Exception ignored) {
            return new JSONArray();
        }
    }

    private static double num(String raw) {
        return number(raw, 0);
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

    /**
     * Live GPU clock in MHz from {@code @gpufreq}. MTK GED reports
     * {@code "<opp index> <kHz>"} (wrapped as {@code ged ...}); devfreq/KGSL
     * fallbacks report {@code cur_freq} in Hz (wrapped as {@code hz ...}).
     */
    private static double parseGpuFreqMhz(String raw) {
        if (raw == null) {
            return 0;
        }
        for (String line : raw.split("\n")) {
            String[] parts = line.trim().split("\\s+");
            if (parts.length == 0) {
                continue;
            }
            if ("ged".equals(parts[0]) && parts.length >= 3) {
                double khz = number(parts[2], 0);
                if (khz > 0) {
                    return Math.round(khz / 100.0) / 10.0;
                }
            } else if ("hz".equals(parts[0]) && parts.length >= 2) {
                double hz = number(parts[1], 0);
                if (hz > 0) {
                    return Math.round(hz / 100_000.0) / 10.0;
                }
            }
        }
        return 0;
    }

    /* ------------------------------------------------------------------ */
    /* Scheduled backups and selective restore                            */
    /* ------------------------------------------------------------------ */

    @JavascriptInterface
    public String backupList() {
        try {
            if (!root()) return "[]";
            Result result = exec("\"" + SERVICE_BIN + "\" --backup-list 2>/dev/null", 20);
            String raw = result.out == null ? "" : result.out.trim();
            if (raw.startsWith("[")) return raw;
            return "[]";
        } catch (Exception ignored) {
            return "[]";
        }
    }

    @JavascriptInterface
    public String backupCreate() {
        try {
            if (!root()) return "{\"ok\":false,\"error\":\"Root access is required\"}";
            Result result = exec("\"" + SERVICE_BIN + "\" --backup-now 2>&1", 30);
            String raw = result.out == null ? "" : result.out.trim();
            return raw.isEmpty() ? "{\"ok\":false,\"error\":\"Backup did not report a result\"}" : raw;
        } catch (Exception e) {
            return "{\"ok\":false,\"error\":\"Backup failed\"}";
        }
    }

    @JavascriptInterface
    public String backupRestore(String file, String sections, boolean dryRun) {
        try {
            if (!root()) return "{\"ok\":false,\"error\":\"Root access is required\"}";
            String safeFile = file == null ? "" : file.trim();
            String safeSections = sections == null ? "" : sections.trim();
            if (!safeFile.matches("[A-Za-z0-9._-]{1,80}") || safeFile.contains("..")) {
                return "{\"ok\":false,\"error\":\"Invalid backup file\"}";
            }
            if (!safeSections.matches("[a-z,]{1,120}")) {
                return "{\"ok\":false,\"error\":\"Invalid restore sections\"}";
            }
            String cmd = "\"" + SERVICE_BIN + "\" --restore-backup " + safeFile + " " + safeSections
                    + (dryRun ? " --dry-run" : "") + " 2>&1";
            Result result = exec(cmd, 40);
            String raw = result.out == null ? "" : result.out.trim();
            return raw.isEmpty() ? "{\"ok\":false,\"error\":\"Restore did not report a result\"}" : raw;
        } catch (Exception e) {
            return "{\"ok\":false,\"error\":\"Restore failed\"}";
        }
    }

    /* ------------------------------------------------------------------ */
    /* Battery & charging telemetry (read-only)                           */
    /* ------------------------------------------------------------------ */

    @JavascriptInterface
    public String chargeState() {
        JSONObject out = new JSONObject();
        try {
            if (!root()) {
                out.put("available", false);
                return out.toString();
            }
            String script = "D=/sys/class/power_supply/battery; "
                    + "if [ ! -d \"$D\" ]; then D=$(grep -l -i '^battery$' /sys/class/power_supply/*/type 2>/dev/null | head -n 1 | xargs -r dirname); fi; "
                    + "for n in capacity voltage_now current_now temp cycle_count charge_full charge_full_design health status; do "
                    + "echo \"BAT_$n=$(cat \"$D/$n\" 2>/dev/null | tr -d '\\r\\n')\"; done; "
                    + "for c in ac usb wireless dc; do echo \"${c}_online=$(cat /sys/class/power_supply/$c/online 2>/dev/null | tr -d '\\r\\n')\"; done; ";
            String bat = exec(script, 15).out;
            java.util.Map<String, String> v = new java.util.HashMap<>();
            for (String line : bat.split("\n")) {
                int eq = line.indexOf('=');
                if (eq > 0) {
                    v.put(line.substring(0, eq).trim(), line.substring(eq + 1).trim());
                }
            }
            double voltageNow = num(v.get("BAT_voltage_now"));
            double voltageMv = voltageNow > 100000.0 ? voltageNow / 1000.0 : voltageNow;
            double curUa = Math.abs(num(v.get("BAT_current_now")));
            double curMa = curUa > 30000.0 ? curUa / 1000.0 : curUa;
            double tempRaw = num(v.get("BAT_temp"));
            double tempC = tempRaw > 120.0 ? tempRaw / 10.0 : tempRaw;
            String status = v.containsKey("BAT_status") && v.get("BAT_status") != null ? v.get("BAT_status") : "";
            boolean online = num(v.get("ac_online")) > 0.5 || num(v.get("usb_online")) > 0.5
                    || num(v.get("wireless_online")) > 0.5 || num(v.get("dc_online")) > 0.5
                    || status.equalsIgnoreCase("Charging") || status.equalsIgnoreCase("Full");
            double percent = num(v.get("BAT_capacity"));
            boolean available = v.containsKey("BAT_capacity") || v.containsKey("BAT_voltage_now") || v.containsKey("BAT_temp");
            boolean charging = status.equalsIgnoreCase("Charging") || (online && !status.equalsIgnoreCase("Full") && curMa > 30.0);
            double watt = voltageMv > 100.0 && curMa > 0.0 ? (voltageMv / 1000.0) * (curMa / 1000.0) : 0.0;
            out.put("available", available);
            out.put("percent", (int) Math.round(percent));
            out.put("voltage_mv", Math.round(voltageMv));
            out.put("current_ma", Math.round(curMa));
            out.put("watt", Math.round(watt * 100.0) / 100.0);
            out.put("temp_c", Math.round(tempC * 10.0) / 10.0);
            out.put("charging", charging);
            out.put("charger_online", online);
            out.put("status", status);
            out.put("cycle_count", v.containsKey("BAT_cycle_count") ? (long) num(v.get("BAT_cycle_count")) : -1L);
            out.put("charge_full", num(v.get("BAT_charge_full")));
            out.put("charge_full_design", num(v.get("BAT_charge_full_design")));
            out.put("health", v.containsKey("BAT_health") ? v.get("BAT_health") : "");

            JSONObject config = parseObject(readFile(CONFIG_PATH));
            out.put("schedule_enabled", config.optBoolean("charge_hold_enabled", false));
            out.put("hold_level", config.optInt("charge_hold_level", 80));
            out.put("hold_until", config.optString("charge_hold_until", "06:00"));
            out.put("alerts_enabled", config.optBoolean("battery_alerts", true));
            out.put("alert_temp", config.optInt("battery_alert_temp", 45));

            JSONArray history = parseArray(readFile("/data/adb/.config/AZenith/charge_history.json"));
            out.put("history", history);
            JSONObject health = parseObject(readFile("/data/adb/.config/AZenith/battery_health.json"));
            out.put("health_data", health);
            JSONObject eco = parseObject(readFile("/data/adb/.config/AZenith/eco_stats.json"));
            out.put("eco", eco);

            String latestCurve = exec("ls -t /data/adb/.config/AZenith/charge_curves/*.csv 2>/dev/null | head -n 1", 10).out.trim();
            JSONArray curve = new JSONArray();
            if (!latestCurve.isEmpty()) {
                String[] lines = readFile(latestCurve).split("\n");
                int start = Math.max(1, lines.length - 180);
                for (int i = start; i < lines.length; i++) {
                    String[] parts = lines[i].trim().split(",");
                    if (parts.length < 6) continue;
                    JSONArray row = new JSONArray();
                    for (int j = 0; j < 6; j++) {
                        try { row.put(Double.parseDouble(parts[j])); } catch (Exception ex) { row.put(0); }
                    }
                    curve.put(row);
                }
            }
            out.put("curve", curve);
        } catch (Exception e) {
            try { out.put("available", false); } catch (Exception ignored) {}
        }
        return out.toString();
    }

    /** Hottest thermal zone whose type contains "gpu", in Celsius. */
    private static double parseGpuTempC(String raw) {
        if (raw == null) {
            return 0;
        }
        double hottest = 0;
        for (String line : raw.split("\n")) {
            String[] parts = line.trim().split("\\s+");
            if (parts.length < 2) {
                continue;
            }
            double millic = number(parts[parts.length - 1], 0);
            if (millic <= 0) {
                continue;
            }
            double celsius = millic / 1000.0;
            if (celsius < 1.0 || celsius > 200.0) {
                continue;
            }
            hottest = Math.max(hottest, Math.round(celsius * 10.0) / 10.0);
        }
        return hottest;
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
