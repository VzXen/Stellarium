package dev.vzxen.stellarium;

import android.graphics.drawable.Icon;
import android.os.Handler;
import android.os.Looper;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

import org.json.JSONObject;

/**
 * One-tap Performance profile ("Boost now").
 *
 * <p>Clears auto mode first so the daemon accepts {@code --profile 1}, exactly
 * like the in-app picker and the profile tile. The tile only reports the
 * profile it reads back from the daemon; it does not claim a timed launch
 * boost.
 */
public final class BoostTileService extends TileService {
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
            if (config.optBoolean("auto_mode", true)) {
                TileSupport.setConfig(this, "auto_mode", "false");
            }
            TileSupport.applyProfile(this, 1);
            main.post(this::updateState);
        }, "stellarium-boost-tile").start();
    }

    private void updateState() {
        new Thread(() -> {
            int profile = TileSupport.currentProfile(this);
            boolean active = profile == 1;
            main.post(() -> {
                Tile tile = getQsTile();
                if (tile == null) {
                    return;
                }
                tile.setLabel("Boost now");
                tile.setSubtitle(active
                        ? "Performance profile active"
                        : "Tap for Performance profile");
                tile.setState(active ? Tile.STATE_ACTIVE : Tile.STATE_INACTIVE);
                try {
                    tile.setIcon(Icon.createWithResource(this, R.mipmap.ic_launcher));
                } catch (Exception ignored) {
                }
                tile.updateTile();
            });
        }, "stellarium-boost-tile-state").start();
    }
}
