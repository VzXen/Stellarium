## Stellarium 5.7.1
- Stack Apps titles, packages and enabled-state labels with consistent spacing; remove the unapplied graphics and texture controls while accepting legacy backups, and remeasure native cache size after clearing.
- Align Settings and Game Space tile spacing, remove redundant theme/version summaries, make Reset all profiles one confirmed action, and keep cache size beside its label.
- Add a compact Stellarium identity header to Settings, align Help and about rows, and simplify About with the app logo while preserving maintainer links and component attribution.
- Make Apps and global search fields transparent within their wrappers and reduce Settings row padding and section gaps.
- Reorganize Settings by task, shorten descriptions, and remove Display name, device/root information and Field guide entries from Settings and search while retaining internal detection.
- Replace focus and search rings with surface/text states, contain Theme preview navigation corners, and simplify Preferences tools, presets and changed rows.
- Show the daemon's detected game session, main-process status and actual profile on Home, with explicit unavailable and cached states.
- Match exact daemon profile notification titles so FPS Recorder alerts cannot falsely display Eco or trigger a profile toast.
- Make Auto Mode choose Balanced directly after a game when Battery Saver is off, without an intermediate Eco transition.
- Fixed Auto Mode so game entry and exit do not briefly select Eco when Battery Saver is off
- Fixed Auto Mode keeping an active game in Performance instead of applying Eco or Balanced after the screen grace period
- Restored the 10-second Battery Saver debounce in Auto Mode so brief Android power-state changes no longer force an unexpected switch to Eco or Balanced
- Keep an active foreground game in Performance when Android briefly hides its process from the PID list
- Reworked Settings and Tweaks navigation: Display calibration now merges the display preset and RGB controls, Filesystem Trim and the new Trim app caches live in Maintenance, ADB moved to Developer tools, power actions moved to Service tools behind confirmation, and the logging-off switch moved to Diagnostics under an honest name
- Replaced the fake ZRAM toggles with a live Swap / ZRAM monitor, removed the local-only CPU scheduler, core isolation, swappiness slider and Start on boot controls, and hid probe-unsupported scheduler/WALT rows
- Stopped profile switches from force-stopping background apps; legacy clear_bg config is ignored and cache trimming uses pm trim-caches instead
- Added an Indonesian feature guide covering app controls, device requirements, demo and experimental limits, automation, recording, backups and recovery, linked from the README
- Aligned the Android launcher icon and Stellarium build-post thumbnail with the existing copper orbital-S logo, retaining adaptive-icon safe padding and leaving AZenith branding unchanged
- Fixed the Safety config status description so unreadable config files no longer claim successful parsing, while valid and missing states keep their respective explanations
- Made About component credits tappable source-repository links and removed their decorative initial badges
- Removed the outdated concept-release disclaimer from About and expanded Open-source components with the actual Rust/WASM libraries, fonts and upstream components and references
- Corrected the FPSGO explanation and replaced development notes in the Tab wave, Lunar clock and Battery moon Archive concepts with user-facing preview descriptions
- Added an explicit Copper palette for fresh appearances, restored true Periwinkle and runtime accent intensity/Material You colors, and preserved saved palette keys and theme packs without storage migration
- Fixed narrow-screen preset and backup sheet wrapping, enlarged residual tool labels with text-size support, and expanded small history, safety, charging and banner controls to 44px touch targets
- Redesigned the web UI with the Preview V2 graphite/copper theme, adaptive profile skies, readable system monitor, streamlined Apps and Settings, lightweight motion and matching phone preview while retaining existing controls and preferences
- Kept the watchdog PID numeric guard ShellCheck-clean with a scoped SC2249 disable instead of an unreachable default branch
- Fixed ShellCheck SC2249 in the watchdog PID validator by adding an explicit default case to its numeric case statement
- Fixed the service watchdog refusing to start after a reboot when .watchdog.pid held a stale PID now owned by an unrelated process; the module, restart helper and daemon safety checks now verify /proc/<pid>/cmdline before treating the watchdog as alive or signalling it
- Fixed the Android build for the battery panel and 32-bit devices: the read-only battery node script now compiles cleanly in RootBridge and the charge schedule clock handles 32-bit time values
- Charging & battery health panel reads live battery nodes (capacity, voltage, current, power, temperature, cycles, health) and logs charging sessions, curves, alerts, scheduled charge hold and Eco stats without hardcoding unsupported nodes
- Battery alerts now notify for hot charging, slow chargers and bypass triggers that did not activate, using configurable thresholds and the existing AZenith status notification channel
- Scheduled daily backups of config.json and automation.json with rotation (5 newest by default), a backup list sheet, manual Back up now, and selective restore (charging, display, thermal, tweaks, automation) with dry-run preview before applying
- Community preset packs bundle app overrides, automation rules and themes into one shareable JSON file with deep link import, preview validation, an Export community pack button, a built-in starter pack sample and a Telegram channel link
- Neutralized root update.json and made every Check for updates control a disabled placeholder, with no network fetch or download action
- Added App Freezer per-app override (Freeze / Keep running whitelist): daemon pauses selected background apps with SIGSTOP while a game runs, resumes them automatically when the game ends, crashes, the daemon restarts or panic restore runs, and never freezes system, launcher, input, audio, call or manager packages
### • Changelog
- Settings > Maintenance now has Share preset: export one app override set, automation rule or custom theme pack as JSON with a stellarium://import link, and import a pasted link or JSON behind a validated preview before applying it
- Per-game thermal guard now has its own temperature and battery threshold in App settings, Game Session Summary and history record ping latency, and Session history adds an Auto-tune wizard that turns target FPS, temperature and battery into applicable settings
- Stellarium now exposes an automation surface: stellarium://profile/<performance|balanced|eco> and stellarium://recorder/start|stop deep links, a permission-guarded broadcast API to set the profile, control the recorder and query status, long-press app shortcuts for the three profiles and recording, profile buttons on the ongoing notification, and a home screen widget with profile switcher, compact FPS/temperature/battery readout and a recorder toggle
- About now shows a disabled "Check for updates" row labelled "Updater belum tersedia · build privat" as an in-app updater placeholder, mainfiles/module.prop no longer points root managers at the old AZenith update.json, and the root update.json example gains a sha256 field ready for CI
- Automation rules can now do more than switch profiles: bypass charging on/off, set the refresh rate, toggle ThermalCore and Do Not Disturb, start or stop the FPS recorder, and change one boolean tweak; rules carry a priority with conflict logging, profile locks pause other rules for a set duration, the sheet adds Night Eco, Charging Game and Thermal Pause presets plus a dry-run Test button, and action fields are validated by the daemon and app
- Session history now includes benchmark tools: A/B comparison of two sessions, session timeline charts from recorder CSV with share report, stability/soak tests with a stability score and drop episodes, weekly playtime summary, tuning recommendations, and an auto-record toggle that starts the FPS recorder when a game opens and saves it when the game closes
- Automation rules now live in the AZenith daemon (`/data/adb/.config/AZenith/automation.json`), so they keep switching profiles while Stellarium is closed; new triggers cover SoC temperature, screen on/off and game exit alongside time, battery, charger and game launch, and the Automation sheet shows the daemon status and last fired rule while migrating legacy app-only rules once
- Appearance now offers a Material You engine built on Noph UI tonal roles, with Material Expressive keeping the fixed-accent palette; the accent intensity slider recolours the whole interface instead of only the preview
- Settings opens with a Governor Settings card, the bypass screen uses a live detected-node board, and the navigation bar was redesigned with floating/docked styles, tab gap and corner radius controls
- Display colour in Settings applies the Natural, Vivid, Warm, Cool and AMOLED presets immediately, while Tweaks > Color Scheme remains the exact RGB balance and saturation editor behind them
- App icons, search results and Game Space logos now share one squircle shape, and long-press no longer selects text or opens a context menu
- Expressive blur now covers every glass surface and switches off cleanly, and banner gradient opacity drives a real two-axis scrim
- Added the native Get Started tour as a four-step first-run flow (welcome, root probe, basic toggles, summary) that only appears in the Android shell until it is finished, and can be replayed from About > Setup
- The launcher icon can now be hidden and restored from onboarding or Settings; a `.Launcher` activity alias keeps the KSU Action and explicit intents working while the icon is gone
- About now opens the real support group, update channel and source repository instead of showing demo toasts
- The renderer menu now lists only the pipelines Android 14+ HWUI really implements: Default, Skia GL, and Skia Vulkan when the ROM enables Vulkan HWUI. The old Vulkan, OpenGL ES and threaded entries were silently falling back to Skia GL because HWUI only reads `debug.hwui.renderer` and only the exact value `skiavk` selects Vulkan
- Vulkan is hidden on ROMs that leave `ro.hwui.use_vulkan` off; forcing `skiavk` there aborts every app in `VulkanManager::initialize` when the GPU driver exposes a single graphics queue (reproduced on Mali/MT6789)
- The Current Render Engine tile now reports the pipeline that is actually running, folds legacy config values onto it, and stops writing the `debug.renderengine.backend`/`render_thread`/`skia.threaded_mode` properties that HWUI no longer reads
- Vulkan HWUI is now probed against the driver at boot (`sys.azenith-profilesettings vulkanprobe`): the menu only offers Skia Vulkan when `libvulkan` can give HWUI two queues from the first graphics family and exposes the swapchain/external-semaphore extensions, instead of trusting `ro.hwui.use_vulkan` alone
- Added a Quick Settings tile that cycles the panel's supported refresh rates and shows the rate Android currently reports
- The in-game floating monitor can now show the active refresh rate alongside FPS, CPU/GPU load, temperature, ping, battery and profile
- Added a Device Capabilities dashboard that reports the SoC, GPU, HWUI pipeline, Vulkan support, refresh modes, GPU OPP table, CPU governor, ThermalCore state, active profile and root status
- Added a Thermal & Battery Guard: in Auto Mode, a running game drops from Performance to Balanced above the configured SoC temperature or below the configured battery level, then returns to Performance after it cools down or charging starts. The same thresholds and the live SoC temperature are shown in Device Capabilities
- Added Game Launch Boost: for a configurable 10–60 seconds after a game starts, Sustained Gaming and GPU-cap ceilings are lifted so assets and shaders load faster; the normal caps return automatically. A separate Launch Memory &amp; I/O Boost compacts memory and raises the storage read-ahead queue once at session start, then restores the normal game I/O preset. Both are Auto Mode only and are configured in Preferences
- Launch Boost and Memory &amp; I/O Boost can now be overridden per game (on, off, or follow the global default), including a per-game duration; the same rows are available in GameSpace and the classic per-app settings
- Launch Boost now reads the SoC temperature first: it is skipped when the SoC is already at the guard limit and shortened to 10 seconds when there is little headroom, so the boost does not fight ThermalCore
- Eco/Balanced switching from Battery Saver is debounced for 1 second (down from 10) and the daemon wakes exactly when the debounce expires, fixing the profile flapping that occurred right around the 15% battery mark without the long delay
- The guard and boost keys now accept their legacy `persist.sys.azenithconf.*` properties, so old configs and automation scripts keep working
- Added a Game Session Summary notification: when a game closes, AZenith reports the session duration, average FPS, 1% low, peak SoC temperature, battery delta and how long the launch boost was active. It samples in memory only and can be turned off in Preferences
- Completed sessions are also kept in a rolling history (last 50, at least 10 seconds each). Expand the Game Space home wall to see the Recent sessions card with the same stats and a clear action
- The Recent sessions card now opens a full Session history page: browse every saved session, filter by game, and see the 0.1% low and jank count in addition to the card stats. Clear works from both places
- The Quick access tools in the side panel now perform real actions: Screenshot captures to Pictures/Screenshots and adds it to the gallery, Screen record starts and stops the daemon recorder, Bypass charging toggles the real config, and Memory cleanup drops caches and kills background processes while reporting the freed RAM. The record and bypass tiles mirror their actual state
- GPU Power Cap and per-game GPU Cap now read the OPP table one file at a time and no longer fall back to a hardcoded Helio G99 clock list; on devices without `/proc/gpufreq/gpufreq_opp_dump` the menu previously showed those fixed numbers because the last `cat` failed
- Added Auto Cut-Off Charging to the Bypass Charging screen as a separate feature: pick any level from 50% to 100%, charging stops there and resumes automatically once the battery drops below it
- Auto Cut-Off only works while charging outside a game and outside the Performance profile; it uses `/proc/mtk_battery_cmd/en_power_path` and releases the node on unplug, toggle-off, daemon stop, module disable and uninstall
- Added the SurfaceFlinger Image Pipeline toggle: composition and render-presentation tuning that is separate from SF Latency and the color scheme
- Added the High Touch Polling Rate toggle: flips the ROM's `high_touch_polling_rate_enable` setting live and on boot, and stays hidden-but-safe on ROMs without that row
- SurfaceFlinger tuning does not raise in-game FPS because games render their own frames; it only lowers present latency and composition overhead
- Game Space now uses the AZenith landscape wall: Games/Settings tabs, a home and game rail, current profile and module cards, a game library, device details, recent games, a wallpaper panel with quick controls, and General/Tweaks/Appearance/About settings panes
- The Game Space module card shows the daemon PID when the root bridge reports one; the wallpaper panel reuses the banner photo when set and falls back to the MoonShot artwork
- The manager's Game Space Appearance resets now use the same RestartAlt icon as General and Audio
- Telegram delivery now sends only the flashable module ZIP; the standalone APK upload was removed because the ZIP already installs the same build
- Governor Settings moved from Settings to Tweaks as a dedicated card while the old Quick access tiles were removed; the CPU governor, I/O scheduler and GPU governor arrows on that screen now follow the text colour, and the Haptic Feedback toggle was removed from Settings
- Bypass Charging now picks its node from a modern card list instead of a dropdown, remembers the selection for Apply/Test, and shows an empty state before the first scan
- Adaptive Android app icons are rendered full-bleed and clipped to the shared squircle, and search results and Game Space logos use the same icon treatment
- The Stellarium brand is visible again in the app-mode top bar and stays on the mobile Game Space top bar
- About lists Vzxen as Fork maintainer with the original AZenith maintainers (Zexshia) below, wired to the real GitHub, X and Telegram destinations
- Example 1 and Example 2 were removed from the app library and shipped applists; com.example.* packages are ignored on the phone
- Battery Saver keeps the status card in step: the Eco/Balanced debounce is cut to 1 second with an exact debounce wake-up, system Battery Saver broadcasts and app resume sync the card, and toggling Saver in Tweaks flips the profile and notification immediately while the next poll reconciles
- Banner gradient opacity now scales the hero, banner preview and Banner Studio scrims from fully clear (0%) to full strength (100%)
- Personalization now survives closing and reopening the app: theme, palette, corner shape, navigation style, tab labels and sliders are saved from the first drag, mirrored between the host and local storage, restored before the first paint, and reset actions write defaults back so the theme no longer switches and the font no longer jumps to 125%
- The WebView now keeps the app's own theme and font scale instead of following system dark mode or text zoom, and CSS text-size-adjust stops font inflation after rotation or relaunch
- Tweaks restores the three Quick access cards for CPU governor, GPU governor and I/O scheduler alongside the Governor Settings card
- The Home greeting name is stored with the other preferences and restored after a reboot instead of falling back to Rina
- Removed the leftover "Full parity" labels from Settings and the prototype chrome
- Every reset control now uses one shared Reset button style across Tweaks, Advanced, FPSGO, Governor, Color Scheme, Preferences, Personalization, Banner Studio, Archive and Game Space, with reset-all shown as a row action
- Motion is smoother and consistent: shared easing and duration tokens, calmer screen entrances, a light stagger on Quick access cards and sheet options, sheet and modal timings matched to the close animation, scroll reset on navigation, and complete reduced-motion handling
- The Telegram changelog now posts only the bullets added by the push, with a newest-entries fallback when the diff has none, and the Pages workflow also runs when the Telegram script changes
- Tweaks dropped the three Quick access cards again: the Tuning section now has one Governor Settings card that shows the live CPU, GPU and I/O values as compact chips, so the screen stays clean while every status stays one glance away
- Every reset button now uses the same polished pill style with an icon badge and one circular-arrow glyph, and the apps-screen rescan button shares that glyph for a consistent toolbar
- Profile switches now raise a native Android toast: Performance mode while a game runs, Balanced mode when it ends, and Eco mode when Battery Saver turns on (and Balanced when it turns off), even while the WebView is suspended behind a game. The Show Toast Notifications switch is mirrored into app storage so the native receiver and toast honour it, and each transition is announced once
- About now pulls the Vzxen and Zexshia profile pictures straight from GitHub, so a changed avatar refreshes automatically, with the mascot as the offline fallback; With thanks gained a Nightly testers row
- The crescent-moon mascot from About is now the Stellarium logo everywhere: the browser favicon, the desktop brand mark, the Android adaptive launcher icon and the ongoing status notification icon
- CI no longer uploads the signed Stellarium APK or flashable module zips as public Actions artifacts; the build outputs go only to the Telegram chat configured by the CHAT_ID secret, while GitHub Pages keeps the public web preview, and Telegram API responses are no longer echoed into public logs
- Stellarium App builds sent to Telegram are 64-bit only: the flashable module zip now ships just the arm64-v8a daemons, and its name drops the `-arm64-v8a` suffix
- AZenith CI no longer uploads the signed manager APK as a public Actions artifact; the package job builds the APK in place and only the final zip delivered to Telegram carries it, while all older APK artifacts were removed
- Telegram build delivery is now split by topic: Stellarium App builds post to the Stellarium App topic and AZenith builds to the Azenith Web topic, leaving General untouched
- Telegram build captions always source the Changelog section from the real changelog.md entries for each action, never from the commit message block below
- Telegram build captions now summarise the Changelog bullets as complete lines that fit the caption limit, instead of cutting the last bullet mid-sentence with an ellipsis
- Reliability & safety is now complete: the watchdog sends a notification when it restarts the daemon or rolls back to the last-known-good config, the audit log labels each change as Manual, Automation, Auto mode, Profile or Startup, Stellarium Doctor also checks module-vs-app versions, config directory and file permissions and out-of-range config values, and the redacted bug report is a .zip bundle that includes the last game session
- Telegram build captions for both topics now always read the root changelog.md (the Stellarium App workflow was diffing its own stellarium-rust/changelog.md and repeating the same six old bullets), so each post's top Changelog shows the new bullet from that commit
- Stellarium App module zips now carry freshly built arm64-v8a AZenith daemons (archdaemon, thermalcore, binprofiles and sysdaemon are compiled in the Stellarium App workflow) and the updated watchdog service.sh with restart and rollback notifications, so the Stellarium App download includes the safety commands and never ships stale prebuilt binaries again
- Stellarium Doctor now compares the module and app on their semantic version, so the pinned `5.7.1 (2847-...)` module.prop matches the `5.7.1` app instead of warning about a false mismatch
- The module watchdog now also supervises the app monitoring companion: if it exits after an ActivityManager restart it is launched again before the daemon restarts, so the daemon no longer loops with "java companion absent" after a framework restart
- Restore stock now stops every AZenith background process by scanning `/proc` and signalling the daemon, thermalcore, companion and FPS client directly instead of relying on `pkill -f`, so the app monitoring companion no longer survives a panic restore
- The Stellarium Doctor recovery row no longer says `ago ago`, since the relative time already includes the suffix (`Stock settings restored · 6m ago · restored safe defaults`)
- Added SAFETY_DOCTOR.md, a plain-language guide with a complete table of every Stellarium Doctor check, what each green, yellow and red result means, and notes for the recovery and startup grace entries

## Stellarium 5.7.0
### • Changelog
- GPU Power Cap and per-game GPU Cap now select an exact clock in MHz instead of a percentage, and the list is read from the real kernel OPP table (Helio G99: 1750, 1700, 1650, 1500, 1400, 1300, 1100, 1003)
- The 5.6.9 MT6789 1650 MHz hard cap is gone, so 1700 and 1750 MHz are selectable again; the value you pick is authoritative
- ThermalCore reads the ceiling as MHz and still accepts old percentage files, so existing configs keep working without a reset
- Dynamic GPU Cap still lowers from temperature and power; it now respects the exact selected clock as its ceiling
- The Heavy UE4 preset now sets a 1400 MHz GPU cap instead of 80%


## Stellarium 5.6.9
### • Changelog
- On Helio G99 (MT6789), 1650 MHz is now the GPU table top: both the static and dynamic cap skip 1700 and 1750 MHz, so a 100% ceiling means 1650 MHz
- The Performance profile pins the 1650 MHz OPP even when GPU Power Cap is Disabled, so gaming cannot fall back to the higher steps
- Dynamic GPU Cap still derates from temperature and power below 1650 MHz; other MediaTek SoCs keep their real OPP table
- Balanced and Powersave still release the OPP node, so normal UI use is unchanged


## Stellarium 5.6.8
### • Changelog
- UE4 Thread Affinity is now re-applied every few seconds while a game runs, so threads that UE4 creates after startup (`GameThread`, `RHIThread`, `RenderThread 1`) are pinned as well
- The first pass at game start pinned only 2 threads on Helio G99; the periodic pass catches the rest without blocking the profile
- Dynamic GPU Cap is unchanged: on a cool GPU with a 100% ceiling it now holds the top 1750 MHz OPP, and derates as the GPU heats up


## Stellarium 5.6.7
### • Changelog
- Fixed UE4 Thread Affinity on ROMs where games run in the `background`/`foreground` cpuset that only allows the little cores: matching render and game threads are moved to the `top-app` cpuset before being pinned to the big cluster
- Verified on Helio G99 with Wuthering Waves: `RenderThread`, `GameThread`, `RHIThread`, and `RenderThread 1` stay on CPU 6-7 after the move
- Raised the Dynamic GPU Cap cool-temperature power budget to 2600 mW so a 100% ceiling can use the top 1750 MHz OPP instead of stopping at 1700 MHz
- Both features remain off by default and only act in the Performance profile


## Stellarium 5.6.6
### • Changelog
- Added Dynamic GPU Cap for MediaTek `gpufreqv2` kernels: ThermalCore lowers the GPU OPP from the GPU temperature and the OPP table's nominal power budget, while the static or per-game GPU cap stays the hard ceiling
- The cap lowers immediately when the GPU heats up and only rises after three seconds of headroom, so it does not oscillate around a threshold
- While Dynamic GPU Cap is on, the profiles only publish the ceiling and ThermalCore is the single writer of `/proc/gpufreqv2/fix_target_opp_index`. Turning it off restores the static cap immediately
- Dynamic GPU Cap requires ThermalCore and the Performance profile, is off by default, and falls back to the static cap when the `gpufreqv2` table is missing
- Added an experimental UE4 Thread Affinity toggle (off by default): known render and game threads are pinned to the big CPU cluster when a game starts, while worker threads keep normal scheduling
- External Thermal Controller mode still works: ThermalCore keeps reading temperatures but continues to own only the GPU OPP, which LickingT does not write


## Stellarium 5.6.5
### • Changelog
- Added External Thermal Controller mode: when another module (for example LickingT) owns thermal policy, Stellarium still reads temperatures but never writes thermal zones, EARA, battery-OC, PPM policy, `cpufreq_power_mode`, or GPU power limits
- Added Sustained Gaming: caps CPU at 90% and GPU at 80% for long UE4 sessions instead of pinning maximum. The static/per-game GPU cap stays the ceiling, and Sustained Gaming can only lower it
- Added Game Memory Preset: zram-friendly swappiness, a 32 MB free-page reserve, and KSM paused while the game runs; the original values and KSM state are restored when the game exits
- Added Game I/O Preset: 128 KB read-ahead and queue depth 128 while gaming, restored to the active profile's values afterwards
- Added per-game GPU cap and per-game FPSGO overrides in both the normal and GameSpace app settings. `Default` follows the global value, and only one component writes each node
- Added a one-tap Heavy UE4 preset: about 720p, a 45 fps target, 80% GPU cap, FPSGO on, DND and bypass charging
- Every new sysfs write is opt-in, guarded by node existence, and reversible. ThermalCore also stops writing cooling devices while External Thermal Controller mode is active


## Stellarium 5.6.4
### • Changelog
- Added a MediaTek GPU power cap for the Performance profile (90/80/70/60/50% of the top OPP), using the real `gpufreqv2` OPP index so the Mali-G57 on Helio G99 stays cooler and draws less power
- Added a MediaTek GED "Disable anisotropic filtering" toggle for higher GPU fill rate in games (reversible, guarded by node existence)
- Added an opt-in Kernel Samepage Merging (KSM) toggle to deduplicate memory pages on RAM-constrained devices
- All three options are off/unchanged by default, do nothing when the kernel node is missing, and can be reverted from the same screen
- The GPU cap applies immediately when the Performance profile is active and on the next profile switch otherwise


## Stellarium 5.6.3
### • Changelog
- Memory Cleaner, App Priority Control, Filesystem Trim, JIT Compilation, Disable Tracing, and Disable System Logging are now visible without the hidden Full Mode gate
- The per-app App Priority override is now visible in both the normal and GameSpace app settings
- Added "Clear background apps now" to run the memory cleaner on demand
- Added "Trim filesystem now" to run fstrim on demand without waiting for the next boot
- DND while gaming behaviour is unchanged
- Existing saved settings are respected; no migration needed


## Stellarium 5.6.2
### • Changelog
- Added an on/off toggle for the Bypass Charge charging threshold
- When the toggle is off, bypass charging starts as soon as the charger is connected instead of waiting for the threshold
- Added quick 20/30/40/50 presets under the threshold slider
- The threshold toggle is also available inside the GameSpace bypass settings
- Existing configs keep the old behaviour: the threshold stays enabled by default


## Stellarium 5.6.1
### • Changelog
- Fixed the daemon integrity check that rejected the Stellarium module name ("Trying to rename me?")
- The check now accepts both Stellarium and the legacy AZenith火 name, and the ArchHaven author prefix
- KernelSU description now reports Stellarium as alive instead of AZenith


## Stellarium 5.6.0
### • Changelog
- Restored Bypass Charge with the charging-threshold slider
- Restored `bypass_chg`, `bypass_path`, and `bypass_chg_threshold` configuration keys
- Existing Standby Charge config values are still read when upgrading
- Removed the stale `bypasschgconfig` inotify watch and legacy handlers
- Renamed the app display to Stellarium and credited the fork to VzXen
- Removed the Support Us card from the home screen


## Stellarium 5.3
### • Changelog
- Fixed an issue where daemon use 100% of cpu usage
- Fixed an issue where Profile failed to rotate in many A16 Roms
- Rewrite Preferenced settings to rust
- Added new Bypass charging path 
- Small Optimization in backend flow


## Stellarium 5.2
### • Changelog
- Minor UI Improvement: Implemented a scrollable page and simplified design
- Fixed a blank icons on notifications
- Fixed an issue where profiler failed to apply in some devices
- Fixed a false positive issue in bypass charge diagnostic
- Added Presets on Color Scheme settings
- Added options to disable the persistence profile notifications
- Added options to disable all tweaks
- Added options to enable profile timeout
- Added Per-App resolution Downscale for game apps
- Added global renderer options
- Added support for KSU Emulated soft reboot
- Removed many outdated and unused tweak settings
- Removed Refreshrate settings in both per-app and global settings
- Tweaks Optimization: Removed some related pbm tweaks and cpu/perf tweak with some adjustments
- Optimized Daemon Flow...


## Stellarium 5.1
### • Changelog
- Fixed an issue where app Force Closed issue in Miui and HyperOS Roms
- Fixed an issue where MediaTek Settings / Snapdragon Settings Labeled as unavailable in some Roms
- Fixed an issue where profile got stuck between powersave and balanced profiles
- Fixed an issue where module installation got stuck while installing manager apps
- Update the FSTrim script
- Optimizing Daemon Flows
- feat(i18n): expand localization from 17 to 84 languages with revised translations
- Add 67 new language localizations (af, am, as, az, be, bg, bn, bs,
  ca, cs, da, el, en-rAU, en-rCA, en-rGB, en-rIN, es-rUS, et, eu, fa,
  fi, fr-rCA, gl, gu, hr, hu, hy, iw, ka, kk, km, kn, ko, ky, lo, lt,
  lv, mk, ml, mn, mr, ms, my, nb, ne, nl, or, pa, pt-rBR, pt-rPT, ro,
  si, sk, sl, sq, sr, b+sr+Latn, sv, sw, ta, te, th, uk, ur, uz, zh-rHK,
  zh-rTW, zu) by @YIDYIF
- Revise all existing translations (ar, de, es, fr, hi, in, it, ja, ko,
  pl, pt, ru, tl, tr, vi, zh-rCN) by @YIDYIF


## Stellarium 5.0.4
### • Changelog
- Fixed an Anti-Bootloop issue on KSU Metamodule mode
- Refactored AZenith Service to a **Fully Event-Driven** 
- Removed the refresh rates mapping data (everything related to refresh rates are maintained by manager now)
- Try Fix an issue where Java Daemon always crashed in Miui Roms
- Lower the minimum supported Android to **Android 10 (SDK 29)**


## Stellarium 5.0
### • Changelog
- **Major UI Overhaul**: Implemented a significant redesign of the user interface for a cleaner and more modern experience.
- Added a new Setup Screen/Onboarding wizard for first-time installations.
- Added a shortcut button in the top-right corner to quickly access Reboot options.
- Added options to Backup and Export configurations.
- Enhanced the "Save Log" feature with options to either share/send or save the log files directly.
- Added a feature to explicitly select available Bypass Charging paths on the user's device.
- Added a **Quick Settings (QS) Tile** shortcut to easily switch profiles while in Manual Mode.
- Added a new toggle option to enable or disable **FPSGO** in the Performance Profile.
- Added an option to change the **Custom Governor** specifically for the Performance Profile.
- Added an option to change the **Mali GPU Governor** (for MediaTek devices).
- Added a new toggle option allowing users to enable or disable the homescreen banner.
- Added a new "ExpressiveBlur" option.
- Added a new "Spec2025" option.
- Removed the option to manually select renderers directly from the Tweak Page.
- Added translations for Arabic, German, Spanish, French, Hindi, Indonesian, Italian, Japanese, Korean, Polish, Portuguese, Russian, Tagalog, Turkish, Vietnamese, and Chinese.

**Backend & Performance:**
- **Compatibility Update**: Raised the minimum supported Android version to **Android 11 (SDK 30)**.
- Fully migrated the **Tweak script** and **Utility script** to **Rust** for maximum execution speed and safety.
- Integrated a new **Java Companion (System Monitor)** directly into the AZenith App.
- Refactored AZenith Service to a **semi Event-Driven** architecture for faster response times and improved efficiency.
- Added a simple **Antibootloop** protection mechanism to prevent system hangs on startup.
- Added file-based configuration saving for **Refresh Rate mapping**, fixing a widespread bug where devices incorrectly applied refresh rate values.
- Added new system optimizations including **TCP tweaks, Schedstat, IO tweaks, and Virtual Memory (VM) tuning**.
- Fixed an issue where **DND (Do Not Disturb) Mode** would automatically turn off upon exiting a game, even if it was manually enabled beforehand.
- Fixed erratic behavior in the **Renderer engine** where it occasionally failed to apply selected renderers or fallback to correct default values.
- Fixed an issue where some devices unexpectedly locked to the lowest frequency continuously.
- Fixed a bug where **MediaTek** devices failed to lock to maximum frequencies in Performance Mode.


## Stellarium 4.5
### • Changelog - CI 1213-57ff2ab
- Fix initiate logic on Limit Freq slider 
- Added flag to restore normal frequencies when limit freq is Disabled

### • Changelog - CI 1210-b24daOd
- Migrate manager from WebUI to Manager APP
- Improved Bypass Charging logic, and added Compatibility Checks, Go to **Tweak Settings > Bypass Charging > Compatibility Check.**
- Added Per-Apps Tweak Settings
- Fix a bug where **JIT Compiler** causing screen freeze at Startup
- Refactoring Disable Thermal Script
- Added more nodes for Bypass Charge
- Improved Daemon flow and fixes some Bugs
- Added 10s wait after screen off in **Performance Profile**
- Adjusted Polling Interval to 1s
- Revert Daemon state use properties, and use .lock file instead


## Stellarium 4.3
### • Changelog - CI 1070-b60aaa9
- Fix data in Device Recognition Files

### • Changelog - CI 1061-1cd43a4
- Implement native parsing for dumpsys and dropped grep and awk filter
- Improve App Process detection by switching from /proc/{}/cmdline to dumpsys activity activities for more accurate PID detections
- Reduced Daemon loops from 5s all condition to 2s and 700ms in-game
- Adjusted Performance Profiles in Lite mode to minimize lag in game scenario
- Fully rewrite the game preload logic... preloaded all apk files with budget 500MB
- Fixed an issue where the profiler settings did not trigger the Profile changes
- Update WebUI with a cleaner, and modern layout
- Added support for Monet(Material You) Dynamic Color via Webuix/KSU API
- Reworked Applist settings
- Added Save and Load Config/Presets, Supported in: 
   • KernelSU 2.1.1 
   • KernelSU Next CI/Upcoming Updates
   • KowSU
- Added Custom Banner (same compatibility as load config)
- Update Chipset Name recognition databases with 900+ Entries
- Added Device Name recognition databases with 3000+ Entries
- Saved applist now doesn't replace the old one after updating azenith
- Refactor uninstaller script


## Stellarium 4.2
### • Changelog
- Added ID, KR, JA, JV, and ZN translation in the WebUI
- Added gpu mali 'power_policy' for MediaTek
- Fix an issue where I/O Scheduler setting didn't show up in some device
- Added AI ThermalCore Service by: @rianixia
- Improve I/O Sched Parser in Initialization
- Improve Game Preload Logic, fixed ram overload if user were in game for too long
- Fixed an issue where performance profile always reapplies if Game Preload is active
- Some refining in the WebUI, make the cleaner looks
- Fully fixed random reboot in WebUI
- Improving log message for better readability.
- Fix Game Preload toggle won't checked


## Stellarium 4.0
### • Changelog
- Underscale settings now using option based on percentage
- Added light theme on webui(follow system)
- Readded Manual/Idle Mode with new logic
- Expose the Profiler Interface in the daemon | access by running "sys.azenith-profiler 1|2|3"
- Drop "dumpsys" detection to reduce overhead
- Fix CPUfreq limiter to correctly apply the selected frequency
- Reduce loop interval from 15sec to 5sec (45sec if Preload is active)
- Improve logging message for more detailed Information 
- Fixed random reboot on WebUI
- Reduced load time when opening WebUI
- Some redesign in the WebUI with new banner, avatar, layout etc...
- Minor optimization in daemon flow...


## Stellarium 3.8
### • Changelog
- Added I/O Scheduler settings
- Fix an issue where webui causing a random reboot
- Update sf settings based on carlotta render tweak
- Remove button to change profile in Idle mode
- Fix an issue where game preload keep reapplying performance profile while running
- Some optimization in background flow...


## Stellarium 3.6
### • Changelog
- Re Added Lite mode
- Add Resolution Changer / Underscale
- Color Scheme a.k.a Color boost now applied on boot
- Migrate restover azenith config into persistence properties
- Remove force target opp index
- Remove custom game governor(performance by default)
- Limit cpu frequency now applied in both balanced and powersaves profiles
- Fixed an anomaly where GamePreload left zombie processes
- Frequency now applied periodically to keep its value
- Other improvements in backend services


## Stellarium 3.4
### • Changelog 
- Major changes in backend flow
- Replace file-based saving value with persistence.prop.
- Add an option to enable or disable Toast notification(enabled by default).
- switch cat with getprop to increase efficiency.
- Resolved issue where cpufreq locked at max in Powersave mode.
- Implement android logcat (system logging) in daemon and sh script, check using "logcat | grep -i azenith"
- Add Disable tracing option.
- Add JIT(Just In Time) Option.
- Updated uninstaller.sh to correctly remove symlinks from /ksu/bin and /ap/bin.
- Daemon state is now stored in system prop, check using "getprop | grep azenith"
- Improving logging messages for better readability
- Restructuring codes...


## Stellarium 3.3
### • Changelog
- Fix CPU Governor Permission and Cpu Frequency anomalies
- Fix Webui Governor Settings (missing permissions)
- Remove Scheduler settings
- Remove all vm settings
- Remove tcp settings
- Remove Swappines settings
- Improving flow mechanism
- Added tweak script for exynos, tensor, and unisoc
- Reducing module size
- Improving soc recognition logic
- Improve ksu exec logic


## Stellarium 3.1
### • Changelog
- Add searchbar for gamelist edit in WebUi
- Update mediatek disable thermal
- Refactoring codes...


## Stellarium 3.0
### • Changelog
- Compile with ndk-build to support MultiArch
- Rebrand to universal performance module
- Fix missing function call in script
- Add module banner for KernelSU Next
- Use symlink for ksu/apatch
- Fix cpu recognition not detecting some specific chipset
- Add verify sha256
- Fix missing custom governor file in installation


## Stellarium 2.8
### • Changelog
- Update : Initial Support for Snapdragon
- Change : FSTrim is not set on boot now
- Update : Added an Option to Change Performance Governor
- Update : Added Lock Mode / Disable AI, Run Performance and Powersave Profile through the WebUI
- Change : Fix An issue where WebUI is lag on some devices
- Update : Disable Vsync now supports 60hz/90hz/120hz
- Change : Refactoring script and other improvement on flow and Logic


## Stellarium 2.6
### • Changelog
- Change : Change the logic of the slider in webUi and optimize it for low end devices
- Change : Compress webui and convert it gif to Webp
- Change : Restructure the webui script to make it lighter
- Change : increase the interval for Real time monitoring


## Stellarium 2.5
### • Changelog
- Update : Added color scheme settings based on Zirelia 1.0
- Change : Removed Lite Mode
- Change : Migrate to C Daemon based on Encore 4.5 (Thanks to Rem01Project for OpenSource EncoreDaemon)
- Fix : Fixed a condition where cpu frequency won't set to default after using ECO Mode
- Update : Added toggle to enable GPU Mali Scheduling
- Update : Added toggle to enable FPSGO and GED Parameters (it was applied by default before)
- Update : Added toggle to enable Scheduler Tunes (it was applied by default before)
- Change : Removed ML Prior and Replace it to App priority settings
- Update : Added Real time monitoring Ram Usage and Cpu Frequency on WebUI
- Change : Refine WebUI a little bit to improve UX
- Change : Change UP_RATE limit from 7000 => 7500
- Change : Change DOWN_RATE limit from 15000 => 14000
- Change : Increase Swappiness from 10 => 20
- Change : Increase nr_request from 64 => 128
- Change : Increase read_ahead_kb from 128 => 256
- Change : Decrease dirty_background_ratio from 35 => 10
- Change : Decrease dirty_ratio from 30 => 20
- Change : Decrease vfs_cache_pressure from 120 => 80
- Change : Decrease dirty_expire_centisecs from 400 => 300
- Change : Decrease dirty_writeback_centisecs from 6000 => 3000
- Change : Increase stat_interval from 10 => 20
- Change : Disable compaction_proactiveness from 1 => 0
- Change : Disable watermark_boost_factor from 1 => 0
- Change : Decrease watermark_scale_factor from 50 => 20
- Change : Decrease vfs_cache_pressure from 100 => 40
- Change : Decrease perf_cpu_time_max_percent from 3 => 1


## Stellarium 2.4
### • Changelog
- Changes : Redesign the WebUI a little bit to enhance stability and user experiences
- Updates : Add 2 new profiles, ECO Mode(Powersave) and Balanced Performance(Lite Mode)
- Updates : Remove toggle to force performance profile manually because it's buggy and unstable
- Fixes : Fix a problem where webui won't load after restarting Daemon
- Fixes : Restarting Daemon now doesn't take times and restart immediately (It took 45 Seconds in AZenith 2.0)
- Changes : Remove button to Kill the service since we don't really have to use it
- Changes : Move all startup process from service.sh to main AZenith Process for faster process and reduce child process
- Update : Add new logic to change from Balanced profile to ECO Mode and vice versa
- Change : New Logging method for better Readability, I also added Preload Log to check all game libraries that has been processed by VMT
- Update : New Logic to change profiler, using 2 different dumpsys in different flow but still in the same loop, this is prevent a bug where performance profile always run without opening any games.
- Changes : Daemon now run directly to improve responsiveness and faster process
- Changes : Move all AZenith file libraries from /AZenith/libs to /AZenith/system/bin
- Changes : Merge some small process to one single flow
- Updates : Add toggle to enable Lite Mode (balanced Performance)
- Changes : Limit Max Frequency now only work on ECO Mode and Lock High Frequency works only in High Performance Mode
- Updates : Add new path to bypass charging : /mt-battery/disable_charger


## Stellarium 2.0
### • Changelog
- Increase Loop delay to 35 Seconds when Using GamePreload to reduce usage
- Fix bootloop issue on some devices
- Fix Bypass Charge Checking when Installing Module
- Adjust Surfaceflinger Value
- Removed System.prop 
- Bypass charge now only supports Specific Devices!


## Stellarium 1.9
### • Changelog
- Introducing Game Preload, Preload game libs to memory to reduce load time and minimize lag
- Ram Freed, Kill background apps when entering performance profiles to reduce ram usage
- WebUi: added loading screen on WebUI, let everything to load before accessing WebUI
- WebUi: Now chipset automatically detect name, it'll use it's marketing name instead using the codename
- Removed the script to kill mlbb when it's in the background for too long
- Adjust the monitoring loops to 15 S
- Drop PID detection and using dumpsys activity recents instead
- Refining Module Logging, now it has 2 logging files, /data/AZenith/AZenith.log && /data/AZenith/AZenithMon.log thanks to @kanaochar


## Stellarium 1.8 R2
### • Changelog
- Fix Profiler, some settings wouldn't work without this one


## Stellarium 1.8 R1
### • Changelog
- Optimizing Script
- Added a script to clear background apps on Performance Profiles


## Stellarium 1.7
### • Changelog
- Optimize Performance Script and Tweak
- Added Feature to Underclock CPU Frequency
- Rebrand to Universal MediaTek Modules
- Optimize Monitoring Service
- Fix a bug where service won't start after being restarted
- Added KillLogger
- Fix a bug where ML High Prior always killed the Monitoring Service


## Stellarium 1.2
### • Changelog
- Fix a bug where service won't start again after being disabled
- Fix Volt Opt wont save the Value before Disabling it
- Adjust monitoring loop to 10 Seconds
- Change some shell Notification
- Reworked Something in WebUI
- Droped Kill Logger
- Some rework on Monitoring Service (Background Service)


## Stellarium 1.0
### • Changelog
- Initial Release on Github
- Sync with Encore 2.3 WebUi
- Added FSTrim (Adjustable in Webui)
- Fixed Bypass Charge won't active in Perf Mode
- Add Zenith Thermal (Adjustable in Webui)
- Add Disable Vsync (Can be Applied in Webui)
- Add Kill Logger
- Adjustable Performance mode (Automatically kill the Service)
- Fix a bug PID is running twice when restarting services
- Restarting Service now will took 15 Seconds until its start the service.
