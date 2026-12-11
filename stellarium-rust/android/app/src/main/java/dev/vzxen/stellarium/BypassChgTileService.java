package dev.vzxen.stellarium;

import android.graphics.drawable.Icon;
import android.os.Handler;
import android.os.Looper;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

import org.json.JSONObject;

/** Toggles the daemon's charging bypass without opening the app. */
public final class BypassChgTileService extends TileService {
    private final Handler main = new Handler(Looper.getMainLooper());

    @Override
    public void onStartListening() {
        super.onStartListening();
        updateState();
    }

    @Override
    public void onClick() {
        super.onClick();
        new Thread(() -> {
            JSONObject config = TileSupport.config(this);
            boolean enabled = config.optBoolean("bypass_chg", false);
            TileSupport.setConfig(this, "bypass_chg", enabled ? "false" : "true");
            main.post(this::updateState);
        }, "stellarium-bypass-tile").start();
    }

    private void updateState() {
        new Thread(() -> {
            JSONObject config = TileSupport.config(this);
            boolean unsupported = "UNSUPPORTED".equals(config.optString("bypass_path", ""));
            boolean enabled = !unsupported && config.optBoolean("bypass_chg", false);
            main.post(() -> {
                Tile tile = getQsTile();
                if (tile == null) {
                    return;
                }
                tile.setLabel("Bypass charging");
                tile.setSubtitle(unsupported
                        ? "Not supported on this kernel"
                        : enabled ? "On · charging bypassed" : "Off · normal charging");
                tile.setState(unsupported
                        ? Tile.STATE_UNAVAILABLE
                        : enabled ? Tile.STATE_ACTIVE : Tile.STATE_INACTIVE);
                try {
                    tile.setIcon(Icon.createWithResource(this, R.mipmap.ic_launcher));
                } catch (Exception ignored) {
                }
                tile.updateTile();
            });
        }, "stellarium-bypass-tile-state").start();
    }
}
