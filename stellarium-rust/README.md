# Stellarium — Rust/WASM

This is the Rust/WASM rewrite of the Stellarium MoonShot control surface.
The existing HTML/CSS design is preserved; interaction, state, archive data,
and all easter eggs are implemented in Rust.

## Build

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
trunk serve
```

Open http://127.0.0.1:8138.

## Production

```sh
trunk build --release
```

The static site is written to `dist/`. GitHub Actions builds it and deploys
`dist/` to GitHub Pages on every push to `main`.

## Easter eggs

Six live secrets and twenty-six archive concepts are implemented. The Stellar
Archive is unlocked by tapping the About version seven times.
