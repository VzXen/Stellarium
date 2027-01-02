# Apps state and cache QA

Run with Playwright Core and Microsoft Edge:

    NODE_PATH=<playwright-core node_modules parent> node qa/apps-status/apps-status.cjs

The default server is http://127.0.0.1:8145; QA_URL can select another build.

Coverage: 360/390/430 px, light/dark, text 100%/125%; three installed-app fixtures (short title, long title, long package, Tools/Media/Game categories). Checks measure row padding, 4 px text gaps, package ellipsis, chevron separation and icon alignment. App name/package search, removal of both graphics controls and search entries, Inactive → Active → Inactive with a page reload after each change, legacy JSON backup import, and cache remeasurement after clear run through the actual WASM UI.

Native boundary: the browser test installs a clearly synthetic StellariumHost bridge. It persists enabled-profile membership in test localStorage, reports 22.3 MB before clearing and 4 KB afterwards, proving the UI reads cacheSize rather than assuming zero. These are test fixtures, never production defaults. Real Android cache contents, native daemon persistence and force-stop/restart remain untested because adb devices returned no attached device.

Rust: 95 unit tests passed, including a legacy backup test that keeps a valid launchBoost override while skipping obsolete graphics/texture values. Trunk release build passed with existing warnings. apps-status.json contains measured browser results; final-contact.jpg contains the six text-125% screenshots.
