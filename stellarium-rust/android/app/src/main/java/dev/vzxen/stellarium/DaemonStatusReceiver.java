package dev.vzxen.stellarium;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.PowerManager;

import java.util.Locale;

/**
 * Keeps the ongoing status card honest while a game is in front.
 *
 * <p>The daemon broadcasts profile transitions to the old manager package.
 * Stellarium cannot own that package, so it registers this matching receiver
 * and mirrors the transition into its own notification. The WebView may be
 * suspended in the background, so relying on the Rust refresh alone left the
 * card stuck on the profile from before the game launched.
 */
public final class DaemonStatusReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null) {
            return;
        }
        String action = intent.getAction();
        if (PowerManager.ACTION_POWER_SAVE_MODE_CHANGED.equals(action)) {
            // System Battery Saver can flip from Quick Settings or on its own
            // at the low-battery mark; reflect it before the daemon catches up.
            DaemonNotifications.syncPowerSaveMode(context.getApplicationContext());
            return;
        }
        if (!"zx.azenith.ACTION_MANAGE".equals(action)) {
            return;
        }
        String title = intent.getStringExtra("notifytitle");
        if (title == null) {
            return;
        }
        int profile = profileFor(title);
        if (profile > 0) {
            DaemonNotifications.update(context.getApplicationContext(), profile, true);
            return;
        }
        String text = intent.getStringExtra("notifytext");
        String message = text == null ? "" : text.trim();
        if (!message.isEmpty()) {
            DaemonNotifications.showAlert(context.getApplicationContext(), title, message);
        }
    }

    private static int profileFor(String title) {
        String value = title.trim().toLowerCase(Locale.US);
        if (value.equals("performance guard")) {
            // The thermal guard lowers the running session to Balanced.
            return 2;
        }
        if (value.equals("performance profile")) {
            return 1;
        }
        if (value.equals("eco mode")) {
            return 3;
        }
        if (value.equals("balanced profile")) {
            return 2;
        }
        return -1;
    }
}
