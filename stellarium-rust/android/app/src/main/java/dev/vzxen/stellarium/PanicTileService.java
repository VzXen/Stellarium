package dev.vzxen.stellarium;

import android.graphics.drawable.Icon;
import android.os.Handler;
import android.os.Looper;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;
import android.widget.Toast;

import org.json.JSONObject;

/**
 * Panic restore from the Quick Settings shade.
 *
 * <p>One tap (after unlocking if the shade is opened over the keyguard) runs
 * the same {@code --restore-stock} path as the app's confirmation dialog:
 * watchdog and daemon stop, charging bypass nodes return to normal charging,
 * and safe defaults with every tweak disabled are saved. The tile reports the
 * actual CLI exit status instead of assuming success.
 */
public final class PanicTileService extends TileService {
    private final Handler main = new Handler(Looper.getMainLooper());
    private boolean busy;

    @Override
    public void onStartListening() {
        super.onStartListening();
        refreshState();
    }

    @Override
    public void onClick() {
        super.onClick();
        // Do not run a destructive restore on a locked device; wait for unlock.
        unlockAndRun(() -> {
            if (busy) {
                return;
            }
            busy = true;
            render(true, false);
            new Thread(() -> {
                boolean restored = false;
                try {
                    TileSupport.Result result = TileSupport.restoreStock();
                    restored = result.code == 0;
                } catch (Exception ignored) {
                }
                final boolean ok = restored;
                busy = false;
                main.post(() -> {
                    if (ok) {
                        render(false, true);
                    } else {
                        refreshState();
                    }
                    Toast.makeText(
                            getApplicationContext(),
                            ok ? "Stock settings restored"
                                    : "Restore stock failed — open Stellarium",
                            Toast.LENGTH_SHORT).show();
                });
            }, "stellarium-panic-restore").start();
        });
    }

    private void refreshState() {
        if (busy) {
            render(true, false);
            return;
        }
        new Thread(() -> {
            JSONObject config = TileSupport.config(this);
            boolean stockMode = config.optBoolean("disable_tweak", false);
            main.post(() -> {
                if (!busy) {
                    render(false, stockMode);
                }
            });
        }, "stellarium-panic-state").start();
    }

    /** Must be called on the main thread. */
    private void render(boolean restoring, boolean stockMode) {
        Tile tile = getQsTile();
        if (tile == null) {
            return;
        }
        tile.setLabel(getString(R.string.tile_panic_name));
        if (restoring) {
            tile.setState(Tile.STATE_UNAVAILABLE);
            tile.setSubtitle("Restoring stock…");
        } else if (stockMode) {
            tile.setState(Tile.STATE_INACTIVE);
            tile.setSubtitle("Stock mode active · tap to restore again");
        } else {
            tile.setState(Tile.STATE_INACTIVE);
            tile.setSubtitle("Tap to disable tweaks & restore stock");
        }
        try {
            tile.setIcon(Icon.createWithResource(this, R.mipmap.ic_launcher));
        } catch (Exception ignored) {
        }
        tile.updateTile();
    }
}
