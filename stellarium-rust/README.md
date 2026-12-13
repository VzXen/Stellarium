# Stellarium - Rust/WASM app manager

This is the Rust/WASM rewrite of the Stellarium MoonShot control surface.
The existing HTML/CSS design is preserved; interaction, state, archive data,
and all Easter eggs are implemented in Rust.

The same bundle ships in two forms:

- **GitHub Pages** - a static web preview at
  https://vzxen.github.io/Stellarium/
- **Stellarium App** - a tiny native Android shell around the same WASM UI,
  packaged as a flashable KernelSU/Magisk module. The module installs the APK
  on first flash and its Action button opens the app.

## Build the web bundle

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
trunk serve
```

Open http://127.0.0.1:8138. The production bundle is written to `dist/` by:

```sh
trunk build --release --public-url ./
```

## Build the Android app and module

The Gradle project lives in `android/` and copies `dist/` into the APK assets
(served to the WebView from `https://appassets.androidplatform.net`). Build the
web bundle first, then:

```sh
cd android
gradle assembleRelease
```

The signed APK is written to `android/app/build/outputs/apk/release/`. If
`android/app/stellarium.jks` is absent the release build falls back to the
debug key, so CI decodes the shared keystore before building.

Package the APK into a flashable module:

```sh
python3 scripts/package_module.py \
  "Stellarium-5.7.1-<version-code>.apk" \
  "5.7.1" "<version-code>"
```

The result is two architecture-specific zips:
`Stellarium-App-5.7.1-<version-code>-arm64-v8a.zip` and
`Stellarium-App-5.7.1-<version-code>-armeabi-v7a.zip`. Each one contains
`module.prop`, the installer scripts, `Stellarium.apk` and only the daemons
for that CPU. Pass one or more architecture names as extra arguments to build
a subset. Flashing the wrong one aborts with a message naming the right
package. There is no `webroot`, so KernelSU does not show a WebUI button.

## Easter eggs

Six live secrets and twenty-six archive concepts are implemented. The Stellar
Archive is unlocked by tapping the About version seven times.
