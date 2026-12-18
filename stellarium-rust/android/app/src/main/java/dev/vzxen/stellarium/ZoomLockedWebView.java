package dev.vzxen.stellarium;

import android.content.Context;
import android.view.MotionEvent;
import android.webkit.WebView;

/**
 * WebView that never passes a multi-finger gesture to the zoom machinery.
 *
 * <p>Disabling the WebView zoom settings plus the restrictive viewport meta tag
 * already blocks pinch zoom on stock Android System WebView. This guard keeps
 * the app UI at 1:1 on ROMs or WebView builds that ignore those flags: when a
 * second finger lands, the active single-finger stream is cancelled and the
 * rest of the pinch is swallowed until every finger lifts. Single-finger
 * scrolling, taps and drags still take the normal WebView path.
 */
final class ZoomLockedWebView extends WebView {
    private boolean pinchActive;

    ZoomLockedWebView(Context context) {
        super(context);
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        final int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            pinchActive = false;
        }
        if (event.getPointerCount() > 1) {
            if (!pinchActive) {
                pinchActive = true;
                MotionEvent cancel = MotionEvent.obtain(event);
                cancel.setAction(MotionEvent.ACTION_CANCEL);
                super.onTouchEvent(cancel);
                cancel.recycle();
            }
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                pinchActive = false;
            }
            return true;
        }
        if (pinchActive) {
            if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) {
                pinchActive = false;
            }
            return true;
        }
        return super.onTouchEvent(event);
    }
}
