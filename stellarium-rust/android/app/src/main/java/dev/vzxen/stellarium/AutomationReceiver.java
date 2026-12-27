package dev.vzxen.stellarium;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;

import org.json.JSONObject;

/**
 * Broadcast control surface for automation apps (Tasker, MacroDroid) and the
 * app's own notification/widget actions.
 *
 * <p>Manifest declares this receiver with the custom normal permission
 * {@code dev.vzxen.stellarium.permission.AUTOMATION}; require callers to hold
 * it and validate every action/extra before touching the daemon.
 */
public final class AutomationReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context context, Intent intent) {
        if (intent == null || intent.getAction() == null) {
            return;
        }
        final Context app = context.getApplicationContext() != null
                ? context.getApplicationContext() : context;
        final String action = intent.getAction();

        if (AutomationActions.ACTION_QUERY_STATUS.equals(action)) {
            final PendingResult pending = goAsync();
            new Thread(() -> {
                try {
                    JSONObject status = AutomationActions.status(app);
                    Bundle extras = new Bundle();
                    Intent intentOut = new Intent(AutomationActions.ACTION_STATUS);
                    AutomationActions.putStatusExtras(intentOut, status);
                    extras.putString(AutomationActions.EXTRA_STATUS, status.toString());
                    extras.putInt("profile", status.optInt("profile", 2));
                    extras.putString("profileName", status.optString("profileName", "Balanced"));
                    extras.putString("recorderState", status.optString("recorderState", "idle"));
                    extras.putBoolean("recording", status.optBoolean("recording", false));
                    extras.putDouble("fps", status.optDouble("fps", 0.0));
                    extras.putDouble("temperature", status.optDouble("temperature", 0.0));
                    extras.putInt("battery", status.optInt("battery", -1));
                    extras.putBoolean("daemonRunning", status.optBoolean("daemonRunning", false));
                    setResultCode(Activity.RESULT_OK);
                    setResultData(status.toString());
                    setResultExtras(extras);
                    try {
                        app.sendBroadcast(intentOut);
                    } catch (Exception ignored) {
                    }
                } finally {
                    pending.finish();
                }
            }, "stellarium-status-broadcast").start();
            return;
        }

        if (AutomationActions.ACTION_SET_PROFILE.equals(action)) {
            final int profile = AutomationActions.profileFromExtra(intent);
            if (profile == 0) {
                return;
            }
            final PendingResult pending = goAsync();
            new Thread(() -> {
                try {
                    AutomationActions.applyProfile(app, profile);
                } finally {
                    pending.finish();
                }
            }, "stellarium-broadcast-profile").start();
            return;
        }

        if (AutomationActions.ACTION_RECORDER.equals(action)) {
            final String command = AutomationActions.recorderCommandFromExtra(intent);
            if (command == null) {
                return;
            }
            final PendingResult pending = goAsync();
            new Thread(() -> {
                try {
                    AutomationActions.recorderCommand(app, command);
                } finally {
                    pending.finish();
                }
            }, "stellarium-broadcast-recorder").start();
        }
    }
}
