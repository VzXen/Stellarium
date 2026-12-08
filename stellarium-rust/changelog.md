## Stellarium Web 5.7.1
- The MoonShot control surface now runs as a static Rust/WASM build with the original HTML and CSS kept intact
- Every screen, sheet, modal, search flow, reset and setting is wired in Rust, with no framework runtime and a small wasm bundle
- All six live Easter eggs and the 26-concept Stellar Archive are part of the Rust state machine, including the seven-tap About unlock
- GitHub Actions builds the release with Trunk, publishes it to GitHub Pages, and sends the build zip to Telegram
