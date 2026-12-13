package dev.vzxen.stellarium;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;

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
    private static final int NOTIFICATION_ID = 0x2847;
    private static String lastTitle = "";
    private static String lastText = "";

    private DaemonNotifications() {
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

    static synchronized void update(Context context, int profile, boolean running) {
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null) {
            return;
        }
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
                .setColor(0xFF6C8CFF);
        try {
            manager.notify(NOTIFICATION_ID, builder.build());
            lastTitle = title;
            lastText = detail;
        } catch (Exception ignored) {
        }
    }
}
