package dev.vzxen.stellarium;

import android.app.PendingIntent;
import android.content.Intent;
import android.graphics.drawable.Icon;
import android.os.Build;
import android.service.quicksettings.Tile;
import android.service.quicksettings.TileService;

/** Opens the landscape Game Space shell from Quick Settings. */
public final class GameSpaceTileService extends TileService {
    @Override
    public void onStartListening() {
        super.onStartListening();
        Tile tile = getQsTile();
        if (tile == null) {
            return;
        }
        tile.setLabel("Game Space");
        tile.setSubtitle("Open Stellarium Game Space");
        tile.setState(Tile.STATE_INACTIVE);
        try {
            tile.setIcon(Icon.createWithResource(this, R.mipmap.ic_launcher));
        } catch (Exception ignored) {
        }
        tile.updateTile();
    }

    @Override
    public void onClick() {
        super.onClick();
        try {
            Intent intent = new Intent(this, GameSpaceActivity.class);
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
            if (Build.VERSION.SDK_INT >= 34) {
                PendingIntent pending = PendingIntent.getActivity(
                        this,
                        0,
                        intent,
                        PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
                startActivityAndCollapse(pending);
            } else {
                startGameSpaceLegacy(intent);
            }
        } catch (Exception ignored) {
        }
    }

    @SuppressWarnings("deprecation")
    private void startGameSpaceLegacy(Intent intent) {
        startActivityAndCollapse(intent);
    }
}
