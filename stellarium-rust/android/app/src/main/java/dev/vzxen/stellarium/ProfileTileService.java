package dev.vzxen.stellarium;

import android.graphics.drawable.Icon;
import android.os.Handler;
import android.os.Looper;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

import org.json.JSONObject;

/**
 * Cycles Performance → Balanced → Eco and shows the active profile.
 * A manual pick clears auto mode first, exactly like the in-app picker.
 */
public final class ProfileTileService extends TileService {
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
            int current = TileSupport.currentProfile(this);
            int next = current == 1 ? 2 : current == 2 ? 3 : 1;
            TileSupport.applyProfile(this, next);
            main.post(this::updateState);
        }, "stellarium-profile-tile").start();
    }

    private void updateState() {
        new Thread(() -> {
            int profile = TileSupport.currentProfile(this);
            String label = TileSupport.profileLabel(profile);
            main.post(() -> {
                Tile tile = getQsTile();
                if (tile == null) {
                    return;
                }
                tile.setLabel("Stellarium · " + label);
                tile.setSubtitle(label + " profile");
                tile.setState(Tile.STATE_ACTIVE);
                try {
                    tile.setIcon(Icon.createWithResource(this, R.mipmap.ic_launcher));
                } catch (Exception ignored) {
                }
                tile.updateTile();
            });
        }, "stellarium-profile-tile-state").start();
    }
}
