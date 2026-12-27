package dev.vzxen.stellarium;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.HashMap;
import java.util.Locale;

/**
 * Tiny native shell for the Rust/WASM Stellarium UI.
 *
 * <p>The Trunk output is bundled under assets/www. Serving it from a
 * synthetic https origin keeps ES modules, WASM streaming and DOM storage on
 * a normal secure origin without exposing files or requiring a local server.
 */
public class MainActivity extends Activity {
    private static final String HOST = "appassets.androidplatform.net";
    private static final String ROOT = "/assets/www/";
    protected static final String START_URL = "https://" + HOST + ROOT + "index.html?app=1";
    private static final int FILE_CHOOSER_REQUEST = 41;
    private static final int NOTIFICATION_PERMISSION_REQUEST = 42;

    private WebView web;
    private ValueCallback<Uri[]> fileChooserCallback;
    private String pendingPresetImport;
    private boolean pageReady;
    private int presetDeliveryAttempts;

    @SuppressLint("SetJavaScriptEnabled")
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        try {
            startShell();
            requestNotificationPermission();
            handleAutomationIntent(getIntent());
        } catch (Throwable error) {
            showFatal(error);
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        handleAutomationIntent(intent);
    }

    /** Applies stellarium:// deep links without blocking the WebView UI thread. */
    private void handleAutomationIntent(Intent intent) {
        if (intent == null || !Intent.ACTION_VIEW.equals(intent.getAction())) {
            return;
        }
        final Uri uri = intent.getData();
        if (uri == null || !"stellarium".equalsIgnoreCase(uri.getScheme())) {
            return;
        }
        if ("import".equalsIgnoreCase(uri.getHost())) {
            String payload = uri.getQueryParameter("data");
            if (payload == null || payload.trim().isEmpty()) {
                payload = uri.getQueryParameter("payload");
            }
            if (payload != null && !payload.trim().isEmpty()) {
                pendingPresetImport = payload;
                presetDeliveryAttempts = 0;
                flushPendingPresetImport();
            }
            return;
        }
        final Context app = getApplicationContext();
        new Thread(() -> {
            String message = AutomationActions.handleUri(app, uri);
            if (message != null && !message.isEmpty() && ProfileToasts.enabled(app)) {
                ProfileToasts.showText(app, message);
            }
        }, "stellarium-deep-link").start();
    }

    /** Hands a stellarium://import payload to the WASM preview once it is ready. */
    private void flushPendingPresetImport() {
        if (!pageReady || web == null || pendingPresetImport == null) {
            return;
        }
        if (presetDeliveryAttempts++ > 25) {
            pendingPresetImport = null;
            return;
        }
        web.evaluateJavascript(
                "!!(window.wasmBindings && window.wasmBindings.importPresetLink)",
                value -> {
                    if ("true".equals(value)) {
                        String payload = pendingPresetImport;
                        pendingPresetImport = null;
                        if (payload != null && web != null) {
                            web.evaluateJavascript(
                                    "window.wasmBindings.importPresetLink("
                                            + JSONObject.quote(payload) + ")", null);
                        }
                    } else if (pageReady && web != null && pendingPresetImport != null) {
                        web.postDelayed(this::flushPendingPresetImport, 400);
                    }
                });
    }

    @SuppressLint("SetJavaScriptEnabled")
    private void startShell() {
        getWindow().setBackgroundDrawableResource(R.color.stellarium_bg);
        applySystemBars();

        WebView view = new ZoomLockedWebView(this);
        view.setBackgroundColor(Color.rgb(8, 8, 12));
        view.setLayoutParams(new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT));
        view.setOverScrollMode(View.OVER_SCROLL_NEVER);

        WebSettings settings = view.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setDatabaseEnabled(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setAllowFileAccess(false);
        // The banner studio accepts images and custom fonts through a file
        // chooser, so content:// access must stay available to the WebView.
        settings.setAllowContentAccess(true);
        // Stellarium is an app UI, not a zoomable web page. Lock pinch zoom at
        // every layer: WebView settings, the viewport meta tag, CSS touch-action
        // and the ZoomLockedWebView multi-touch guard. The in-app text-size
        // setting scales CSS inside the page instead of zooming the viewport.
        settings.setSupportZoom(false);
        settings.setBuiltInZoomControls(false);
        settings.setDisplayZoomControls(false);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(false);
        settings.setTextZoom(100);
        // Keep the WebView from re-tinting the page or boosting text when the
        // system is in dark mode or has a larger font scale: Stellarium draws
        // its own themes and text sizes.
        view.setForceDarkAllowed(false);
        if (Build.VERSION.SDK_INT >= 33) {
            settings.setAlgorithmicDarkeningAllowed(false);
        } else if (Build.VERSION.SDK_INT >= 29) {
            settings.setForceDark(WebSettings.FORCE_DARK_OFF);
        }
        settings.setCacheMode(WebSettings.LOAD_NO_CACHE);
        settings.setUserAgentString(settings.getUserAgentString() + " StellariumApp/1.0");

        view.setWebViewClient(new AssetClient());
        view.setWebChromeClient(new ChromeClient());
        // The page is only ever loaded from the bundled asset origin, so the
        // root bridge is not reachable from remote content.
        view.addJavascriptInterface(new RootBridge(this), "StellariumHost");
        web = view;
        setContentView(view);
        view.loadUrl(startUrl());
    }

    /**
     * Replaces the shell with a native error report when WebView cannot be
     * created (for example on a ROM with Android System WebView disabled).
     * Without this fallback the process would simply disappear.
     */
    private void showFatal(Throwable error) {
        String report = StellariumApp.report(this, error);
        StellariumApp.writeReport(this, report);

        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(Color.rgb(8, 8, 12));

        TextView text = new TextView(this);
        text.setText(report);
        text.setTextSize(11);
        text.setTextColor(Color.WHITE);
        text.setTextIsSelectable(true);
        text.setPadding(32, 32, 32, 32);

        ScrollView scroll = new ScrollView(this);
        scroll.addView(text, new ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT));
        root.addView(scroll, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f));

        Button share = new Button(this);
        share.setText("Share crash log");
        share.setOnClickListener(clicked -> {
            Intent send = new Intent(Intent.ACTION_SEND);
            send.setType("text/plain");
            send.putExtra(Intent.EXTRA_TEXT, report);
            try {
                startActivity(Intent.createChooser(send, "Share crash log"));
            } catch (ActivityNotFoundException ignored) {
            }
        });
        root.addView(share, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT));

        setContentView(root);
    }

    /** The URL this shell opens. Game Space overrides it with its own screen. */
    protected String startUrl() {
        return START_URL;
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        if (requestCode == FILE_CHOOSER_REQUEST) {
            Uri[] result = null;
            if (resultCode == RESULT_OK && data != null) {
                ClipData clip = data.getClipData();
                if (clip != null) {
                    result = new Uri[clip.getItemCount()];
                    for (int i = 0; i < clip.getItemCount(); i++) {
                        result[i] = clip.getItemAt(i).getUri();
                    }
                } else if (data.getData() != null) {
                    result = new Uri[]{data.getData()};
                }
            }
            if (fileChooserCallback != null) {
                fileChooserCallback.onReceiveValue(result);
                fileChooserCallback = null;
            }
            return;
        }
        super.onActivityResult(requestCode, resultCode, data);
    }

    private void applySystemBars() {
        // Keep the status and navigation bars visible. The old shell hid both
        // with immersive-sticky flags, which also swallowed the standard
        // insets the WebView needs for its bottom tab bar.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            getWindow().setDecorFitsSystemWindows(true);
            WindowInsetsController controller = getWindow().getDecorView()
                    .getWindowInsetsController();
            if (controller != null) {
                controller.show(WindowInsets.Type.systemBars());
                controller.setSystemBarsBehavior(
                        WindowInsetsController.BEHAVIOR_DEFAULT);
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_LAYOUT_STABLE);
        }
    }

    private void requestNotificationPermission() {
        if (Build.VERSION.SDK_INT >= 33
                && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)
                != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(
                    new String[]{Manifest.permission.POST_NOTIFICATIONS},
                    NOTIFICATION_PERMISSION_REQUEST);
        }
    }

    @Override
    public void onRequestPermissionsResult(
            int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        if (requestCode == NOTIFICATION_PERMISSION_REQUEST && web != null) {
            // The next telemetry poll posts the card with the new permission.
            web.evaluateJavascript(
                    "window.wasmBindings && window.wasmBindings.refreshNotification"
                            + " ? window.wasmBindings.refreshNotification() : null",
                    null);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            applySystemBars();
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (web != null) {
            web.onResume();
        }
        DaemonNotifications.syncPowerSaveMode(getApplicationContext());
    }

    @Override
    protected void onPause() {
        if (web != null) {
            web.onPause();
        }
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        if (web != null) {
            web.destroy();
            web = null;
        }
        super.onDestroy();
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (web == null) {
            super.onBackPressed();
            return;
        }
        // The Rust shell owns navigation. It closes layers and search first,
        // then walks back to the parent screen; only a main screen reports
        // false so the native activity can finish.
        web.evaluateJavascript(
                "(function(){try{return !!(window.wasmBindings"
                        + " && window.wasmBindings.back"
                        + " && window.wasmBindings.back());}"
                        + "catch(e){return false;}})()",
                value -> {
                    if (!"true".equals(value)) {
                        finishShell();
                    }
                });
    }

    private void finishShell() {
        super.onBackPressed();
    }

    private final class ChromeClient extends WebChromeClient {
        @Override
        public boolean onShowFileChooser(
                WebView view,
                ValueCallback<Uri[]> callback,
                WebChromeClient.FileChooserParams params) {
            if (fileChooserCallback != null) {
                fileChooserCallback.onReceiveValue(null);
            }
            fileChooserCallback = callback;

            Intent intent = new Intent(Intent.ACTION_GET_CONTENT);
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            // Banner images and custom fonts both use this chooser.
            intent.setType("*/*");
            if (params != null
                    && params.getMode() == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE) {
                intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true);
            }
            try {
                startActivityForResult(
                        Intent.createChooser(intent, "Choose a file"),
                        FILE_CHOOSER_REQUEST);
                return true;
            } catch (ActivityNotFoundException missing) {
                fileChooserCallback = null;
                return false;
            }
        }
    }

    private final class AssetClient extends WebViewClient {
        @Override
        public void onPageFinished(WebView view, String url) {
            super.onPageFinished(view, url);
            pageReady = true;
            flushPendingPresetImport();
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            Uri uri = request.getUrl();
            if (uri != null && HOST.equals(uri.getHost())) {
                return false;
            }
            if (uri != null) {
                String scheme = uri.getScheme();
                if ("http".equals(scheme) || "https".equals(scheme)) {
                    try {
                        startActivity(new Intent(Intent.ACTION_VIEW, uri));
                    } catch (ActivityNotFoundException ignored) {
                        // No browser installed; keep the app on its local page.
                    }
                }
            }
            return true;
        }

        @Override
        public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
            Uri uri = request.getUrl();
            if (uri == null || !HOST.equals(uri.getHost())) {
                return null;
            }
            String path = uri.getPath();
            if (path == null) {
                return null;
            }
            if (path.equals("/assets/www")) {
                path = ROOT;
            }
            if (!path.startsWith(ROOT)) {
                return null;
            }
            String asset = path.substring(ROOT.length());
            if (asset.isEmpty()) {
                asset = "index.html";
            }
            try {
                InputStream data = getAssets().open("www/" + asset);
                return new WebResourceResponse(mimeOf(asset), encodingOf(asset), data);
            } catch (IOException missing) {
                return new WebResourceResponse(
                        "text/plain",
                        "utf-8",
                        404,
                        "Not Found",
                        new HashMap<>(),
                        new ByteArrayInputStream(new byte[0]));
            }
        }
    }

    private static String extensionOf(String name) {
        int slash = name.lastIndexOf('/');
        int dot = name.lastIndexOf('.');
        if (dot <= slash) {
            return "";
        }
        return name.substring(dot + 1).toLowerCase(Locale.US);
    }

    private static String mimeOf(String name) {
        switch (extensionOf(name)) {
            case "html":
            case "htm":
                return "text/html";
            case "js":
            case "mjs":
                return "text/javascript";
            case "css":
                return "text/css";
            case "wasm":
                return "application/wasm";
            case "json":
                return "application/json";
            case "svg":
                return "image/svg+xml";
            case "png":
                return "image/png";
            case "jpg":
            case "jpeg":
                return "image/jpeg";
            case "webp":
                return "image/webp";
            case "ico":
                return "image/x-icon";
            case "woff2":
                return "font/woff2";
            case "woff":
                return "font/woff";
            case "ttf":
                return "font/ttf";
            case "otf":
                return "font/otf";
            default:
                return "application/octet-stream";
        }
    }

    private static String encodingOf(String name) {
        String mime = mimeOf(name);
        if (mime.startsWith("text/")
                || mime.equals("application/json")
                || mime.equals("image/svg+xml")) {
            return "utf-8";
        }
        return null;
    }
}
