package dev.vzxen.stellarium;

import android.graphics.drawable.Icon;
import android.os.Handler;
import android.os.Looper;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

import java.util.List;

/** Cycles the refresh rates this panel actually reports. */
public final class RefreshRateTileService extends TileService {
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
            List<Integer> rates = TileSupport.refreshRates(this);
            if (rates.isEmpty()) {
                return;
            }
            int current = TileSupport.currentRefresh(this);
            int next = rates.get(0);
            for (int rate : rates) {
                if (rate > current) {
                    next = rate;
                    break;
                }
            }
            TileSupport.setRefresh(this, next);
            main.post(this::updateState);
        }, "stellarium-refresh-tile").start();
    }

    private void updateState() {
        new Thread(() -> {
            int hz = TileSupport.currentRefresh(this);
            main.post(() -> {
                Tile tile = getQsTile();
                if (tile == null) {
                    return;
                }
                tile.setLabel(hz + " Hz");
                tile.setSubtitle("Stellarium refresh rate");
                tile.setState(Tile.STATE_ACTIVE);
                try {
                    tile.setIcon(Icon.createWithResource(this, R.mipmap.ic_launcher));
                } catch (Exception ignored) {
                }
                tile.updateTile();
            });
        }, "stellarium-refresh-tile-state").start();
    }
}
