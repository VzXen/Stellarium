## Stellarium App 5.7.1
- The MoonShot control surface now ships as a real Android app manager instead of a KernelSU WebUI: the same Rust/WASM bundle runs full-bleed inside a tiny native WebView shell
- The APK is wrapped in a flashable KernelSU/Magisk module that installs the app on first flash; the module Action button opens it again
- App mode hides the presentation chrome and stretches the phone frame edge to edge, while every screen, sheet, modal, setting and all six eggs / 26 archive concepts stay exactly the same
- GitHub Actions still builds with Trunk and publishes Pages, and now also signs the APK, packages the module, and sends both files to Telegram
