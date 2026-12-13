package dev.vzxen.stellarium;

import android.app.Application;
import android.content.ContentValues;
import android.content.Context;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.MediaStore;
import android.util.Log;
import android.webkit.WebView;

import java.io.File;
import java.io.FileWriter;
import java.io.OutputStream;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;

/**
 * Installs a crash reporter before any activity starts.
 *
 * <p>The shell is a thin WebView, so the most useful failure report includes
 * the WebView provider version next to the app version and device build. The
 * report is written to Downloads and can also be shared from the fallback
 * screen MainActivity shows when the WebView cannot be created.
 */
public final class StellariumApp extends Application {
    private static final String TAG = "StellariumCrash";

    @Override
    public void onCreate() {
        super.onCreate();
        DaemonNotifications.createChannel(this);
        final Thread.UncaughtExceptionHandler previous =
                Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((thread, error) -> {
            String report = report(this, error);
            Log.e(TAG, report);
            writeReport(this, report);
            if (previous != null) {
                previous.uncaughtException(thread, error);
            }
        });
    }

    static String report(Context context, Throwable error) {
        StringWriter buffer = new StringWriter();
        PrintWriter out = new PrintWriter(buffer);
        out.println("Stellarium crash report");
        out.println("time: " + new SimpleDateFormat(
                "yyyy-MM-dd HH:mm:ss", Locale.US).format(new Date()));
        out.println("device: " + Build.MANUFACTURER + " " + Build.MODEL
                + " / Android " + Build.VERSION.RELEASE
                + " (SDK " + Build.VERSION.SDK_INT + ")");
        try {
            android.content.pm.PackageInfo info = context.getPackageManager()
                    .getPackageInfo(context.getPackageName(), 0);
            out.println("app: " + info.versionName + " (" + info.getLongVersionCode() + ")");
        } catch (Throwable ignored) {
            out.println("app: unknown");
        }
        try {
            android.content.pm.PackageInfo web = WebView.getCurrentWebViewPackage();
            out.println("webview: " + (web == null
                    ? "missing"
                    : web.packageName + " " + web.versionName));
        } catch (Throwable ignored) {
            out.println("webview: unavailable");
        }
        out.println();
        error.printStackTrace(out);
        out.flush();
        return buffer.toString();
    }

    static void writeReport(Context context, String report) {
        // A plain file is the easiest thing to pull with a file manager. It
        // fails harmlessly on Android 11+ scoped storage; the MediaStore copy
        // below is the supported path there.
        try {
            File dir = new File(Environment.getExternalStoragePublicDirectory(
                    Environment.DIRECTORY_DOWNLOADS), "Stellarium");
            if (dir.isDirectory() || dir.mkdirs()) {
                File file = new File(dir, "crash.txt");
                try (FileWriter writer = new FileWriter(file, false)) {
                    writer.write(report);
                }
            }
        } catch (Throwable ignored) {
        }
        try {
            ContentValues values = new ContentValues();
            values.put(MediaStore.MediaColumns.DISPLAY_NAME, "Stellarium-crash.txt");
            values.put(MediaStore.MediaColumns.MIME_TYPE, "text/plain");
            Uri uri = context.getContentResolver()
                    .insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
            if (uri != null) {
                try (OutputStream stream = context.getContentResolver().openOutputStream(uri)) {
                    if (stream != null) {
                        stream.write(report.getBytes(StandardCharsets.UTF_8));
                    }
                }
            }
        } catch (Throwable ignored) {
        }
    }
}
