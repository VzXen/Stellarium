<p align="center">
  <img src="mainfiles/module.banner.jpg" alt="Stellarium banner" width="100%">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Status-Stable-green?style=for-the-badge" alt="Status">
  <img src="https://img.shields.io/badge/License-Apache%202.0-blue?style=for-the-badge" alt="License">
  <img src="https://img.shields.io/badge/Android-10+-blue?style=for-the-badge&logo=android" alt="Android Version">
  <img src="https://img.shields.io/github/downloads/VzXen/Stellarium/total?style=for-the-badge" alt="Downloads">
</p>

---

## Overview

Stellarium is the MoonShot control surface for the AZenith performance engine. It ships as a flashable KernelSU, Magisk or APatch module and pairs a Rust/WASM interface with the daemons that do the real work on your device.

Four daemons share the load. `archdaemon` owns profiles, bypass charging and frametime recording. `sysdaemon` watches the foreground app over binder and feeds the FPS client. `binprofiles` applies the boot profile, and `thermalcore` keeps temperatures in check. The interface reads their state and writes the same config keys they expect, so a profile switch never needs a shell fork.

Nothing is forced. Auto Mode can follow the foreground game, or you can turn it off and pick Performance, Balanced or Eco yourself. Thermal limits, bypass charging and the optional tweaks stay opt-in, and every change is written to the daemon config so it survives a reboot.

---

## Features

Panduan berbahasa Indonesia: [fitur, cara pakai, syarat perangkat, dan batas dukungan](docs/FEATURES.md). Panduan ini membedakan implementasi APK saat ini dari demo web, fitur experimental, dan konsep.

### Game Space

Game Space is the landscape shell you open from Stellarium or the Game Space shortcut. It is built for a controller first: D-pad or stick to move, A to select, B to go back, L1/R1 to change tabs. Touch still works.

- One dashboard for the game library, app tiles, spotlight, BGM, wallpapers, battery, service PID, games tracked, FPS, CPU/GPU load and temperatures
- Ambient BGM with shuffle, repeat and sequential modes, volume control and long-press quick actions
- Material You theming, spring transitions and a boot hand-off that links, scans, tunes and reports ready
- Quick toggles for profile, refresh rate and the tweaks you use most
- Settings for appearance (panel side, sensitivity, length, thickness, opacity, blur, custom images), audio, launch behaviour, renderer, refresh rate, frame target, resolution downscale, FPSGO/GED/WAL/SFL/thermal/scheduler tweaks, and About
- Floating app windows and a crosshair overlay on top of the game

### Sidepanel and FPS monitor

The sidepanel is an edge bar that expands into a Material 3 dock, so the controls you need sit inside the game instead of behind it.

- Handle bar with swipe-to-expand, drag-to-reposition and configurable side, length and thickness
- Shown for games in your list, apps on the launch list, or whenever force-sidepanel is enabled
- In-game profile switch, battery and temperature readouts, and a live framerate display
- FPS meter with a small `FPS` badge, frame time (`1000 / fps` ms) and an estimated 1% low
- FPS Recorder with one-tap start and stop, a session timer and CSV/JSON summaries using real `ft_avg`, `ft_max`, `low1`, `low01` and `jank` values from the frametime histogram
- Customizable widgets (FPS, CPU, GPU, temperature, ping, battery, profile) with global and per-app HUD layouts
- Quick Apps row, brightness and volume sliders, auto-mode toggle, profile switcher and toasts

### Per-app tuning

Per-app overrides beat the global setting whenever the selected game is in front. Everything falls back to the global value when it leaves.

- Lite Mode (cap at roughly 90% CPU frequency and use the mid-frequency ladder)
- Renderer override (default, SkiaVulkan, SkiaGLES or software)
- Refresh rate target from the modes your panel actually reports
- Resolution downscale from 0 to 100%, plus a target FPS slider
- Do Not Disturb, process priority and game preload with a memory budget
- The downscale badge always shows the live divider

Display colour is a panel-wide setting, not a per-app filter.

### Profiles

Auto Mode picks Performance while a game is in front, Eco when battery saver is on, and Balanced the rest of the time. It waits 10 seconds after the screen turns off and 30 seconds after the game leaves the foreground before dropping back.

You can also take over: turn off Auto Mode in Settings and choose Performance, Balanced or Eco from Home.

### Custom governor

Each profile can use its own CPU governor, I/O scheduler and Mali GPU governor instead of the stock defaults.

- Custom CPU governor per profile (`custom_*_cpu_gov`)
- Custom I/O scheduler per profile (`custom_*_IO`)
- Custom Mali GPU governor per profile (`custom_*_maligpu_gov`)
- Stock values stay in place until you override them; Balanced can also restore the saved baseline
- `disabletweak` master switch

### Thermalcore

Thermalcore watches CPU and GPU temperatures and adjusts the limits as heat builds. The goal is a stable FPS floor instead of a sudden thermal crash.

### Bypass charging

Bypass charging is available on supported devices.

- A diagnostic pass checks whether the device really supports the feature before you enable it
- Adjustable start threshold and cut-off level for the way you use the battery
- Charging-state aware bypass while a game is running

### Preference tweaks

The extra tweaks apply immediately when you flip them in the Tweaks screen.

- schedtunes and WALT tuning
- FPSGO and GED parameters on MediaTek, plus the Mali scheduler
- SFL latency and display colour presets

Display colour in Settings is the quick path: pick Natural, Vivid, Warm, Cool or AMOLED and the preset is written to the panel. Tweaks > Color Scheme opens the same calibration with the exact RGB balance and saturation sliders, so you can adjust a preset by hand or build your own.

### Appearance

- Light, dark, black and system themes, with a live preview before you commit
- Material Expressive, or a Material You engine built on Noph UI's colour role set
- Accent palettes with an intensity slider that changes the actual accent, not just a preview
- Roundness, text size, navigation radius, tab gap and icon scale
- Floating or docked navigation, with a modern icon capsule for the active tab
- Banner studio for photos, movable labels, gradient opacity and expressive blur

---

## Installation

> **Requirements:** Android 10 (API 29) or newer, with Magisk / KernelSU / APatch.
> **Deprecation notice:** Support for Android 10–11 (API 29–30) is **deprecated** and may be dropped in a future release. Android 12+ (API 31+) is recommended for full Material You, blur effects, and long-term support.

Magisk module — install through your root manager (KernelSU /
Magisk):

1. Flash the release zip.
2. Reboot.
3. Enjoy

---

## For Developers (ROM Integration)

**ROM-Integrated AZenith**: system-level service for custom ROMs —
single `vendor.azenith-service` binary, AIDL interface, init rc,
sepolicy. See the
[RomIntegratedAZenith](https://github.com/Liliya2727/RomIntegratedAZenith)
repository.

---

## Contributing & Bug Reports

We welcome contributions!

- **Report Bugs:** open an issue with a log.
- **Feature Requests:** open an issue to discuss.
- **Pull Requests:** fork, create a branch, submit a PR with a clear
  description.

---

## Credits & Acknowledgements

| Role | Developer |
| :--- | :--- |
| **Author** | [@Zexshia](https://github.com/Liliya2727) |
| **Collaborators** | [@rianixia](https://github.com/ryanistr), [@kanaochar](https://github.com/kanaodnd) |

| Area | Credits |
| :--- | :--- |
| App Translation & Internationalization | @YIDYIF |
| Tweak Sources | @Rem01Gaming, @MiAzami, @KanagawaYamadaVTeacher, @ShiraXblood, @Laynsb, @Koneko_dev |
| Game Preload | @HoyoSlave, @KutuMoba, @Feravolt, @iamlooper |

---

## Stay Updated

<p align="left">
  <a href="https://t.me/ZeshArch">
    <img src="https://img.shields.io/badge/Telegram-Channel-blue?style=for-the-badge&logo=telegram" alt="Telegram Channel">
  </a>
  <a href="https://t.me/Zexshia">
    <img src="https://img.shields.io/badge/Support-Author-red?style=for-the-badge&logo=telegram" alt="Support">
  </a>
</p>

---

## License

This project is licensed under the **Apache License, Version 2.0** —
see [LICENSE](LICENSE) for the full text and [NOTICE.md](NOTICE.md)
for third-party notices.
