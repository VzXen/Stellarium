package dev.vzxen.stellarium;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.os.PowerManager;

/**
 * Ongoing AZenith status card: daemon state first, active profile second.
 *
 * <p>It is posted by the app, not the daemon. The daemon still broadcasts to
 * the old {@code zx.azenith} receiver, which this package cannot own, so the
 * manager keeps the card current itself. The update is de-duplicated because
 * the Rust UI refreshes telemetry frequently.
 */
final class DaemonNotifications {
    static final String CHANNEL_ID = "stellarium_daemon_status";
    private static final String ALERT_CHANNEL_ID = "stellarium_safety_alerts";
    private static final int ALERT_NOTIFICATION_ID = 0x2848;
    private static final int NOTIFICATION_ID = 0x2847;
    private static final String PREFS = "stellarium_status_card";
    private static final String KEY_PROFILE = "profile";
    private static final String KEY_RUNNING = "running";
    private static String lastTitle = "";
    private static String lastText = "";
    // Last posted state, remembered across process restarts so a broadcast can
    // flip only the mode while keeping the daemon online/offline state intact.
    private static boolean stateLoaded = false;
    private static boolean stateKnown = false;
    private static int lastProfile = 2;
    private static boolean lastRunning = false;

    private DaemonNotifications() {
    }

    private static synchronized void loadState(Context context) {
        if (stateLoaded) {
            return;
        }
        stateLoaded = true;
        try {
            SharedPreferences prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
            stateKnown = prefs.contains(KEY_RUNNING);
            int profile = prefs.getInt(KEY_PROFILE, 2);
            if (profile >= 1 && profile <= 3) {
                lastProfile = profile;
            }
            lastRunning = prefs.getBoolean(KEY_RUNNING, false);
        } catch (Exception ignored) {
        }
    }

    private static synchronized void remember(Context context, int profile, boolean running) {
        loadState(context);
        stateKnown = true;
        lastProfile = profile;
        lastRunning = running;
        try {
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
                    .edit()
                    .putInt(KEY_PROFILE, profile)
                    .putBoolean(KEY_RUNNING, running)
                    .apply();
        } catch (Exception ignored) {
        }
    }

    /**
     * Mirrors a Battery Saver flip right away: Eco while the saver is on and
     * Balanced when it turns off, without waiting for the daemon broadcast.
     */
    static synchronized void applyPowerSave(Context context, boolean enabled) {
        Context app = context.getApplicationContext();
        loadState(app);
        // Never invent a status card before the app has posted a real state.
        if (!stateKnown) {
            return;
        }
        if (enabled) {
            if (lastProfile != 1) {
                update(app, 3, lastRunning);
            }
        } else if (lastProfile == 3) {
            update(app, 2, lastRunning);
        }
    }

    /** Reads the system Battery Saver flag and syncs the status card to it. */
    static synchronized void syncPowerSaveMode(Context context) {
        Context app = context.getApplicationContext();
        PowerManager power = (PowerManager) app.getSystemService(Context.POWER_SERVICE);
        if (power != null) {
            applyPowerSave(app, power.isPowerSaveMode());
        }
    }

    static void createChannel(Context context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
            return;
        }
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null) {
            return;
        }
        NotificationChannel channel = new NotificationChannel(
                CHANNEL_ID,
                "AZenith service status",
                NotificationManager.IMPORTANCE_LOW);
        channel.setDescription("Ongoing daemon and profile status from Stellarium.");
        channel.setShowBadge(false);
        channel.setSound(null, null);
        manager.createNotificationChannel(channel);
    }

    /**
     * Posts a non-ongoing safety alert, used by the watchdog and recovery
     * broadcasts that are not profile transitions (daemon restarted, config
     * rollback). Uses its own high-priority channel so it reaches the user.
     */
    static void showAlert(Context context, String title, String text) {
        if (context == null) {
            return;
        }
        Context app = context.getApplicationContext();
        if (app == null) {
            app = context;
        }
        NotificationManager manager = app.getSystemService(NotificationManager.class);
        if (manager == null) {
            return;
        }
        if (Build.VERSION.SDK_INT >= 33
                && app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                != PackageManager.PERMISSION_GRANTED) {
            return;
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            NotificationChannel channel = new NotificationChannel(
                    ALERT_CHANNEL_ID,
                    "AZenith safety alerts",
                    NotificationManager.IMPORTANCE_HIGH);
            channel.setDescription("Watchdog restarts and automatic config rollback notices.");
            manager.createNotificationChannel(channel);
        }
        Intent open = new Intent(app, MainActivity.class);
        open.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        PendingIntent content = PendingIntent.getActivity(app, 1, open, flags);
        Notification.Builder builder = new Notification.Builder(app, ALERT_CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_zenith_notification)
                .setContentTitle(title == null ? "AZenith" : title)
                .setContentText(text == null ? "" : text)
                .setStyle(new Notification.BigTextStyle().bigText(text == null ? "" : text))
                .setContentIntent(content)
                .setAutoCancel(true)
                .setCategory(Notification.CATEGORY_STATUS)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setColor(0xFF6C8CFF);
        try {
            manager.notify(ALERT_NOTIFICATION_ID, builder.build());
        } catch (Exception ignored) {
        }
    }

    static synchronized void update(Context context, int profile, boolean running) {
        Context app = context.getApplicationContext();
        loadState(app);
        boolean known = stateKnown;
        int previous = lastProfile;
        remember(app, profile, running);
        // One Android toast per real profile transition. This is the single
        // funnel for daemon broadcasts, Battery Saver flips and the Rust poll,
        // so the same switch never announces twice.
        if (known && previous != profile) {
            ProfileToasts.show(app, profile);
        }
        NotificationManager manager = app.getSystemService(NotificationManager.class);
        if (manager == null) {
            return;
        }
        context = app;
        if (Build.VERSION.SDK_INT >= 33
                && context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                != PackageManager.PERMISSION_GRANTED) {
            return;
        }
        createChannel(context);

        String mode = profile == 1
                ? "Performance Mode"
                : profile == 3 ? "Eco Mode" : "Balanced Mode";
        // Keep the shade card in the shape the user expects while a game is
        // running: "Stellarium" on top, the live profile underneath.
        String title = "Stellarium";
        String line = running ? mode : "Daemon stopped";
        String detail = running
                ? mode + " · AZenith daemon online"
                : mode + " · AZenith daemon offline";

        boolean active = false;
        try {
            for (android.service.notification.StatusBarNotification posted
                    : manager.getActiveNotifications()) {
                if (posted.getId() == NOTIFICATION_ID) {
                    active = true;
                    break;
                }
            }
        } catch (Exception ignored) {
        }
        if (active && title.equals(lastTitle) && detail.equals(lastText)) {
            return;
        }

        Intent open = new Intent(context, MainActivity.class);
        open.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            flags |= PendingIntent.FLAG_IMMUTABLE;
        }
        PendingIntent content = PendingIntent.getActivity(context, 0, open, flags);

        Notification.Builder builder = new Notification.Builder(context, CHANNEL_ID)
                .setSmallIcon(R.drawable.ic_zenith_notification)
                .setContentTitle(title)
                .setContentText(line)
                .setStyle(new Notification.BigTextStyle().bigText(detail))
                .setContentIntent(content)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setShowWhen(false)
                .setCategory(Notification.CATEGORY_SERVICE)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setColor(0xFF6C8CFF)
                .addAction(profileAction(context, 1, "Performance"))
                .addAction(profileAction(context, 2, "Balanced"))
                .addAction(profileAction(context, 3, "Eco"));
        try {
            manager.notify(NOTIFICATION_ID, builder.build());
            lastTitle = title;
            lastText = detail;
        } catch (Exception ignored) {
        }
    }

    private static Notification.Action profileAction(
            Context context, int profile, String label) {
        return new Notification.Action.Builder(
                Icon.createWithResource(context, R.drawable.ic_zenith_notification),
                label,
                AutomationActions.pendingProfile(context, profile)).build();
    }
}
