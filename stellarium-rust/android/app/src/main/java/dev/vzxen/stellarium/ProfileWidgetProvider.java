package dev.vzxen.stellarium;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.widget.RemoteViews;

import org.json.JSONObject;

import java.util.Locale;

/**
 * Home screen widget: one-tap profile switcher, compact FPS/temperature/normal
 * battery readout, and a recorder toggle.
 */
public final class ProfileWidgetProvider extends AppWidgetProvider {
    @Override
    public void onUpdate(Context context, AppWidgetManager manager, int[] appWidgetIds) {
        final Context app = context.getApplicationContext() != null
                ? context.getApplicationContext() : context;
        updateAsync(app, appWidgetIds);
    }

    @Override
    public void onEnabled(Context context) {
        super.onEnabled(context);
        requestUpdate(context);
    }

    static void requestUpdate(Context context) {
        if (context == null) {
            return;
        }
        Context app = context.getApplicationContext() != null
                ? context.getApplicationContext() : context;
        AppWidgetManager manager = AppWidgetManager.getInstance(app);
        int[] ids = manager.getAppWidgetIds(new ComponentName(app, ProfileWidgetProvider.class));
        if (ids != null && ids.length > 0) {
            updateAsync(app, ids);
        }
    }

    private static void updateAsync(Context app, int[] ids) {
        if (ids == null || ids.length == 0) {
            return;
        }
        new Thread(() -> {
            JSONObject status = AutomationActions.status(app);
            AppWidgetManager manager = AppWidgetManager.getInstance(app);
            for (int id : ids) {
                try {
                    manager.updateAppWidget(id, buildViews(app, status));
                } catch (Exception ignored) {
                }
            }
        }, "stellarium-widget-update").start();
    }

    private static RemoteViews buildViews(Context app, JSONObject status) {
        RemoteViews views = new RemoteViews(app.getPackageName(), R.layout.widget_profile);
        int profile = status.optInt("profile", 2);
        boolean recording = status.optBoolean("recording", false);
        boolean running = status.optBoolean("daemonRunning", false);

        String profileLabel = AutomationActions.profileName(profile);
        String recorder = recording ? " · REC" : "";
        views.setTextViewText(R.id.widget_profile, profileLabel + recorder);
        views.setTextViewText(R.id.widget_stats, formatStats(status, running));

        views.setOnClickPendingIntent(R.id.widget_perf,
                AutomationActions.pendingProfile(app, 1));
        views.setOnClickPendingIntent(R.id.widget_balanced,
                AutomationActions.pendingProfile(app, 2));
        views.setOnClickPendingIntent(R.id.widget_eco,
                AutomationActions.pendingProfile(app, 3));
        views.setOnClickPendingIntent(R.id.widget_record,
                AutomationActions.pendingRecorder(app, recording ? "stop" : "start"));
        views.setTextViewText(R.id.widget_record, recording ? "Stop" : "Record");
        return views;
    }

    private static String formatStats(JSONObject status, boolean running) {
        double fps = status.optDouble("fps", 0);
        double temp = status.optDouble("temperature", 0);
        int battery = status.optInt("battery", -1);
        StringBuilder out = new StringBuilder();
        if (!running) {
            out.append("Daemon offline");
        } else if (fps > 0) {
            out.append(String.format(Locale.US, "%.0f FPS", fps));
        } else {
            out.append("Idle");
        }
        if (running) {
            if (out.length() > 0) {
                out.append(" · ");
            }
            out.append(temp > 0 ? String.format(Locale.US, "%.0f°C", temp) : "Temp —");
            if (battery >= 0) {
                out.append(" · ").append(battery).append("%");
            }
        }
        return out.toString();
    }
}
