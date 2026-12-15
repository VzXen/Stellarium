package dev.vzxen.stellarium;

import android.content.Context;
import android.content.SharedPreferences;
import android.os.Handler;
import android.os.Looper;
import android.widget.Toast;

/**
 * Native Android toast for profile changes.
 *
 * <p>Game launch, game exit and Battery Saver can all change the active profile
 * while the WebView is suspended in the background, so the message cannot rely
 * on the HTML toast. The "Show Toast Notifications" switch is stored by the
 * root bridge in the same SharedPreferences file and defaults to on.
 */
final class ProfileToasts {
    private static final String PREFS = "stellarium_prefs";
    private static final String KEY_ENABLED = "ui.toastNotifications";
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private ProfileToasts() {
    }

    static String label(int profile) {
        if (profile == 1) {
            return "Performance mode";
        }
        if (profile == 3) {
            return "Eco mode";
        }
        return "Balanced mode";
    }

    static boolean enabled(Context context) {
        if (context == null) {
            return true;
        }
        try {
            SharedPreferences prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
            String raw = prefs.getString(KEY_ENABLED, "true");
            if (raw == null) {
                return true;
            }
            String value = raw.trim();
            return !("false".equalsIgnoreCase(value) || "0".equals(value) || "off".equalsIgnoreCase(value));
        } catch (Exception ignored) {
            return true;
        }
    }

    /** Shows the android toast for the active profile when the user allows toasts. */
    static boolean show(Context context, int profile) {
        if (context == null || profile < 1 || profile > 3) {
            return false;
        }
        Context app = context.getApplicationContext();
        if (app == null) {
            app = context;
        }
        if (!enabled(app)) {
            return false;
        }
        return showText(app, label(profile));
    }

    /** Shows a plain Android toast on the main thread. */
    static boolean showText(Context context, String text) {
        if (context == null || text == null) {
            return false;
        }
        final String trimmed = text.trim();
        if (trimmed.isEmpty() || trimmed.length() > 120) {
            return false;
        }
        final Context app = context.getApplicationContext() != null
                ? context.getApplicationContext()
                : context;
        MAIN.post(() -> {
            try {
                Toast.makeText(app, trimmed, Toast.LENGTH_SHORT).show();
            } catch (Exception ignored) {
            }
        });
        return true;
    }
}
