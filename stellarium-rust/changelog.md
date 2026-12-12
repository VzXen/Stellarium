## Stellarium App 5.7.1
- Added the native Get Started tour as a four-step first-run flow (welcome, root probe, basic toggles, summary) that only appears in the Android shell until it is finished, and can be replayed from About > Setup
- The launcher icon can now be hidden and restored from onboarding or Settings; a `.Launcher` activity alias keeps the KSU Action and explicit intents working while the icon is gone
- About now opens the real support group, update channel and source repository instead of showing demo toasts
- The MoonShot control surface now ships as a real Android app manager instead of a KernelSU WebUI: the same Rust/WASM bundle runs full-bleed inside a tiny native WebView shell
- The APK is wrapped in a flashable KernelSU/Magisk module that installs the app on first flash; the module Action button opens it again
- App mode hides the presentation chrome and stretches the phone frame edge to edge, while every screen, sheet, modal, setting and all six eggs / 26 archive concepts stay exactly the same
- GitHub Actions still builds with Trunk and publishes Pages, signs the APK, packages the module, and sends the flashable module ZIP to Telegram as the only deliverable
- The landscape Game Space was redesigned around the AZenith wall: Games/Settings tabs, game rail, profile/module/library/device cards, recent games, wallpaper quick controls and a four-section settings overlay
- The Game Space module card reads the daemon PID from the root bridge when available, and the wallpaper panel reuses the banner photo when one is set
