package dev.vzxen.stellarium;

/**
 * Landscape Game Space shell.
 *
 * <p>It reuses the exact same bundled WASM UI and root bridge as the manager;
 * only the start URL differs, and the Rust boot code opens the Game Space
 * screen when it sees {@code screen=gamespace}. This keeps the app light: no
 * second Compose stack and no extra assets.
 */
public final class GameSpaceActivity extends MainActivity {
    @Override
    protected String startUrl() {
        return START_URL + "&screen=gamespace";
    }
}
