use std::collections::HashMap;

use crate::state::{AppProfile, BannerConf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette {
    pub name: String,
    pub hex: String,
    pub hex2: String,
    pub ink: String,
    pub light_text: String,
    pub dark_text: String,
}

/// True when `value` is a `#rrggbb` colour, the only shape the palette
/// preference accepts from storage.
pub fn is_hex_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

impl Palette {
    fn builtin(
        name: &str,
        hex: &str,
        hex2: &str,
        ink: &str,
        light_text: &str,
        dark_text: &str,
    ) -> Self {
        Self {
            name: name.to_string(),
            hex: hex.to_string(),
            hex2: hex2.to_string(),
            ink: ink.to_string(),
            light_text: light_text.to_string(),
            dark_text: dark_text.to_string(),
        }
    }

    /// Compact preference form: `name|hex|hex2|ink|light_text|dark_text`.
    pub fn encode(&self) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}",
            self.name, self.hex, self.hex2, self.ink, self.light_text, self.dark_text
        )
    }

    /// Parses the stored preference form, rejecting anything that is not six
    /// well-formed fields.
    pub fn decode(raw: &str) -> Option<Self> {
        let mut parts = raw.split('|');
        let name = parts.next()?.trim();
        if name.is_empty() || name.chars().count() > 24 {
            return None;
        }
        let mut field = || -> Option<String> {
            let value = parts.next()?.trim();
            is_hex_color(value).then(|| value.to_string())
        };
        let hex = field()?;
        let hex2 = field()?;
        let ink = field()?;
        let light_text = field()?;
        let dark_text = field()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            name: name.to_string(),
            hex,
            hex2,
            ink,
            light_text,
            dark_text,
        })
    }
}

pub fn palette(key: &str) -> Palette {
    match key {
        "copper" => Palette::builtin(
            "Copper", "#ffad79", "#ed8b50", "#25170f", "#974418", "#ffad79",
        ),
        "mint" => Palette::builtin("Mint", "#9fe8c4", "#6ccfa1", "#0f2b20", "#187a52", "#9fe8c4"),
        "peach" => Palette::builtin("Peach", "#ffc9b8", "#f0a088", "#3a1a10", "#a94f31", "#ffc9b8"),
        "rose" => Palette::builtin("Rose", "#ffb7c9", "#f18aab", "#3b1020", "#b03a5e", "#ffb7c9"),
        "sky" => Palette::builtin("Sky", "#a8d8f5", "#78bee8", "#0e2433", "#24678f", "#a8d8f5"),
        "gold" => Palette::builtin("Gold", "#f4d68c", "#dfb95c", "#2e2409", "#8a6414", "#f4d68c"),
        _ => Palette::builtin(
            "Periwinkle",
            "#b5a2ff",
            "#957cf4",
            "#211539",
            "#6042ae",
            "#b5a2ff",
        ),
    }
}

pub fn theme_label(key: &str) -> &'static str {
    match key {
        "light" => "Light",
        "auto" => "Auto",
        "system" => "System",
        "black" => "Black",
        _ => "Dark",
    }
}

/// Resolves the clock-driven theme: Light from 06:00 to 17:59 local time and
/// Dark through the night. Only the concrete `light` or `dark` look is
/// returned so callers can apply it directly.
pub fn auto_theme_for_hour(hour: u32) -> &'static str {
    if (6..18).contains(&hour) {
        "light"
    } else {
        "dark"
    }
}

pub fn corner_label(key: &str) -> &'static str {
    match key {
        "smooth" => "Smooth",
        "soft" => "Soft",
        _ => "Rounded",
    }
}

pub fn default_banner_layout() -> HashMap<String, BannerConf> {
    let mut map = HashMap::new();
    let entries: [(&str, f64, f64, f64, i32); 5] = [
        ("kernel", 17.4, 12.8, 1.0, 2),
        ("alive", 82.8, 12.8, 1.0, 2),
        ("word", 24.9, 67.8, 1.0, 3),
        ("beta", 52.2, 72.5, 1.0, 3),
        ("status", 22.8, 86.9, 1.0, 2),
    ];
    for (key, x, y, opacity, z) in entries {
        map.insert(
            key.into(),
            BannerConf {
                x,
                y,
                on: true,
                opacity,
                z,
            },
        );
    }
    map
}

/// Built-in banner layout presets shown in Banner Studio.
pub const BANNER_PRESETS: [(&str, &str); 6] = [
    ("default", "Default"),
    ("balanced", "Balanced"),
    ("minimal", "Minimal"),
    ("left", "Left"),
    ("center", "Center"),
    ("bottom", "Bottom"),
];

/// Positions, visibility, opacity (1.0) and layer order for a named layout
/// preset. Unknown keys return `None`.
pub fn banner_preset(key: &str) -> Option<HashMap<String, BannerConf>> {
    if key == "default" {
        return Some(default_banner_layout());
    }
    let rows: [(&str, f64, f64, bool, i32); 5] = match key {
        "balanced" => [
            ("kernel", 20.0, 13.0, true, 2),
            ("alive", 80.0, 13.0, true, 2),
            ("word", 30.0, 63.0, true, 3),
            ("beta", 57.5, 67.5, true, 3),
            ("status", 27.0, 85.0, true, 2),
        ],
        "minimal" => [
            ("kernel", 17.4, 12.8, false, 2),
            ("alive", 82.8, 12.8, false, 2),
            ("word", 50.0, 74.0, true, 3),
            ("beta", 52.2, 72.5, false, 3),
            ("status", 22.8, 86.9, false, 2),
        ],
        "left" => [
            ("kernel", 17.4, 12.8, true, 2),
            ("alive", 22.0, 25.0, true, 2),
            ("word", 25.0, 65.0, true, 3),
            ("beta", 52.0, 69.5, true, 3),
            ("status", 22.8, 86.9, true, 2),
        ],
        "center" => [
            ("kernel", 34.0, 11.0, true, 2),
            ("alive", 66.0, 11.0, true, 2),
            ("word", 50.0, 55.0, true, 3),
            ("beta", 50.0, 67.0, true, 3),
            ("status", 50.0, 86.0, true, 2),
        ],
        "bottom" => [
            ("kernel", 20.0, 59.0, true, 2),
            ("alive", 80.0, 59.0, true, 2),
            ("word", 27.0, 79.0, true, 3),
            ("beta", 55.0, 83.5, true, 3),
            ("status", 25.0, 93.5, true, 2),
        ],
        _ => return None,
    };
    let mut map = HashMap::new();
    for (key, x, y, on, z) in rows {
        map.insert(
            key.into(),
            BannerConf {
                x,
                y,
                on,
                opacity: 1.0,
                z,
            },
        );
    }
    Some(map)
}

pub fn banner_label(key: &str) -> &'static str {
    match key {
        "kernel" => "Kernel active",
        "alive" => "Alive · PID",
        "word" => "MoonShot",
        "beta" => "Beta",
        "status" => "Balanced · SOT",
        _ => "Custom text",
    }
}

pub fn banner_font_stack(value: &str) -> Option<&'static str> {
    match value {
        "sans" => Some("var(--sans)"),
        "serif" => Some("var(--serif)"),
        "mono" => Some("var(--mono)"),
        _ => None,
    }
}

/// Default switch values. Kept in lockstep with `archconfig::AZenithConfig`'s
/// `Default` impl so a sparse or missing config.json never lights a switch for
/// a feature the daemon has off by default.
pub fn default_toggles() -> HashMap<String, bool> {
    let mut map = HashMap::new();
    let entries: [(&str, bool); 45] = [
        ("performanceLite", false),      // cpu_limit
        ("gamePreloading", false),       // app_preload
        ("memoryCleaner", false),        // clear_bg
        ("appPriorityControl", true),    // app_priority
        ("dndGaming", false),            // dnd
        ("filesystemTrim", false),       // fstrim
        ("thermalCore", false),          // thermalcore
        ("toastNotifications", false),   // show_toast
        ("profileNotifications", true),  // profile_notifications
        ("disableAutoMode", false),      // !auto_mode
        ("disableTweaks", false),        // disable_tweak
        ("profileTimeout", false),       // drop_foreground
        ("showAppIcon", true),           // app-local
        ("verboseLogging", false),       // debug_mode
        ("fpsgoEnabled", false),         // use_fpsgo
        ("fpsgoGed", false),             // fpsged
        ("bypassEnabled", false),        // bypass_chg
        ("autoCutOff", false),           // auto_cutoff_charging
        ("bypassUseThreshold", true),    // bypass_chg_threshold_enabled
        ("prefSchedulerTuning", false),  // schedtunes
        ("walttunes", false),            // walttunes
        ("prefSurfaceFlingerLatency", false), // sfl
        ("prefSurfaceFlingerImage", false),   // sf_image
        ("prefHighTouchPolling", false),      // touch_rate
        ("prefJitCompilation", false),        // justintime
        ("prefDisableTracing", false),        // disable_trace
        ("prefDisableSystemLogging", false),  // kill_logd
        ("prefDisableAuditd", false),         // disable_auditd
        ("prefDisablePrintk", false),         // disable_printk
        ("prefGpuScheduling", false),         // mali_sched
        ("prefSustainedGaming", false),       // sustained_gaming
        ("prefDynamicGpuCap", false),         // dynamic_gpu_cap
        ("prefUe4ThreadAffinity", false),     // ue4_affinity
        ("prefDisableAnisotropic", false),    // ged_aniso
        ("prefKsm", false),                   // ksm
        ("prefGameMemoryPreset", false),      // gaming_memory
        ("prefGameIoPreset", false),          // gaming_io
        ("prefDisableThermal", false),        // disable_thermal
        ("prefExternalThermal", false),       // external_thermal
        ("gameSpaceShortcut", false),         // app-local
        ("sidePanel", false),                 // force_sidepanel
        ("thermalGuard", true),               // thermal_guard
        ("gameLaunchBoost", true),            // launch_boost
        ("launchMemoryBoost", true),          // launch_mem_io
        ("gameSessionSummary", true),         // session_summary
    ];
    for (key, value) in entries {
        map.insert(key.to_string(), value);
    }
    map
}

pub fn default_governor() -> HashMap<String, String> {
    let mut map = HashMap::new();
    map.insert("cpuDefault".into(), "schedutil".into());
    map.insert("cpuPerformance".into(), "performance".into());
    map.insert("cpuPowersave".into(), "powersave".into());
    map.insert("ioBalanced".into(), "none".into());
    map.insert("ioPerformance".into(), "bfq".into());
    map.insert("ioPowersave".into(), "none".into());
    map.insert("gpuBalanced".into(), "simple_ondemand".into());
    map.insert("gpuPerformance".into(), "performance".into());
    map.insert("gpuPowersave".into(), "powersave".into());
    map.insert("offset".into(), "100".into());
    map
}

pub fn parity_governors(kind: &str) -> Vec<&'static str> {
    match kind {
        "cpu" => vec![
            "sugov_ext",
            "conservative",
            "powersave",
            "performance",
            "schedutil",
        ],
        "io" => vec!["none", "bfq"],
        "gpu" => vec![
            "dummy",
            "userspace",
            "powersave",
            "performance",
            "simple_ondemand",
        ],
        _ => Vec::new(),
    }
}

pub fn seed_apps() -> Vec<AppProfile> {
    let rows = [
        (
            "ml",
            "Moonlight",
            "com.moonlight.stream",
            "12.1.0",
            "Media",
            "media",
            "ml",
            "ML",
            60.0,
            100.0,
            "Balanced",
            "High",
            true,
            false,
            true,
            false,
        ),
        (
            "ww",
            "Wuthering Waves",
            "com.kurogame.wutheringwaves",
            "1.3.2",
            "Game",
            "game",
            "ww",
            "WW",
            60.0,
            90.0,
            "High",
            "High",
            true,
            false,
            true,
            true,
        ),
        (
            "gfn",
            "GeForce NOW",
            "com.nvidia.geforcenow",
            "6.10.0",
            "Game",
            "game",
            "gfn",
            "GF",
            120.0,
            100.0,
            "Quality",
            "High",
            true,
            false,
            false,
            false,
        ),
        (
            "p5r",
            "Persona 5 Royal",
            "com.sega.p5r",
            "1.0.4",
            "Game",
            "game",
            "p5r",
            "P5",
            60.0,
            100.0,
            "Quality",
            "High",
            true,
            false,
            true,
            true,
        ),
        (
            "pp",
            "PPSSPP",
            "org.ppsspp.ppsspp",
            "1.17.1",
            "Tool",
            "tools",
            "pp",
            "PP",
            60.0,
            100.0,
            "Balanced",
            "Medium",
            true,
            false,
            true,
            false,
        ),
        (
            "rq",
            "Reverse: 1999",
            "com.bluepoch.reverse1999",
            "1.9.0",
            "Game",
            "game",
            "rq",
            "R9",
            60.0,
            100.0,
            "Balanced",
            "High",
            true,
            false,
            true,
            false,
        ),
        (
            "rb",
            "Retro Bowl",
            "com.newstargames.retrobowl",
            "1.5.9",
            "Game",
            "game",
            "rb",
            "RB",
            60.0,
            100.0,
            "Performance",
            "Medium",
            true,
            false,
            true,
            false,
        ),
        (
            "ys",
            "Yousician",
            "com.yousician.yousician",
            "5.1.0",
            "Media",
            "media",
            "ys",
            "YS",
            60.0,
            100.0,
            "Balanced",
            "High",
            true,
            false,
            true,
            false,
        ),
        (
            "cf",
            "Clash",
            "com.github.kr328.clash",
            "2.5.12",
            "Tool",
            "tools",
            "cf",
            "CF",
            60.0,
            100.0,
            "Battery saver",
            "Medium",
            true,
            false,
            false,
            false,
        ),
    ];
    rows.into_iter()
        .map(
            |(
                id,
                name,
                pkg,
                version,
                cat,
                category,
                icon,
                initials,
                fps,
                res,
                graphics,
                texture,
                bypass,
                boot,
                service,
                ue4,
            )| AppProfile {
                id: id.into(),
                name: name.into(),
                pkg: pkg.into(),
                version: version.into(),
                cat: cat.into(),
                category: category.into(),
                icon: icon.into(),
                icon_data: String::new(),
                initials: initials.into(),
                fps,
                res,
                graphics: graphics.into(),
                texture: texture.into(),
                bypass,
                boot,
                service,
                ue4,
                overrides: HashMap::new(),
            },
        )
        .collect()
}

pub struct SearchPage {
    pub screen: &'static str,
    pub title: &'static str,
    pub sub: &'static str,
    pub icon: &'static str,
    pub keywords: &'static str,
}

pub const SEARCH_PAGES: [SearchPage; 16] = [
    SearchPage {
        screen: "home",
        title: "Home",
        sub: "Telemetry, profiles and device overview",
        icon: "home",
        keywords: "dashboard overview device",
    },
    SearchPage {
        screen: "apps",
        title: "Apps",
        sub: "Per-app profiles and overrides",
        icon: "apps",
        keywords: "games applications",
    },
    SearchPage {
        screen: "tweaks",
        title: "Tweaks",
        sub: "CPU, GPU, thermal and charging",
        icon: "sliders",
        keywords: "performance governor bypass",
    },
    SearchPage {
        screen: "more",
        title: "Settings",
        sub: "Device, maintenance and support",
        icon: "more",
        keywords: "more about device",
    },
    SearchPage {
        screen: "app",
        title: "App settings",
        sub: "Open the selected app profile",
        icon: "apps",
        keywords: "game profile per app",
    },
    SearchPage {
        screen: "advanced",
        title: "Advanced",
        sub: "Scheduler, swappiness and GPU driver",
        icon: "wrench",
        keywords: "kernel root",
    },
    SearchPage {
        screen: "appearance",
        title: "Appearance",
        sub: "Theme, palette, corners and motion",
        icon: "palette",
        keywords: "personalization colors",
    },
    SearchPage {
        screen: "banner",
        title: "Banner studio",
        sub: "Custom photo, labels, positions and visibility",
        icon: "image",
        keywords: "banner photo layout drag hide custom text label moonshot beta kernel alive sot",
    },
    SearchPage {
        screen: "history",
        title: "Session history",
        sub: "Per-game FPS, temperature and battery trends",
        icon: "clock",
        keywords: "game sessions history trends fps battery temperature",
    },
    SearchPage {
        screen: "preferences",
        title: "Preferences",
        sub: "GPU cap, thermal guard and launch boost",
        icon: "sliders",
        keywords: "gpu power cap thermal battery guard boost",
    },
    SearchPage {
        screen: "experimental",
        title: "Experimental",
        sub: "Game Space shortcut, sidepanel and preview features",
        icon: "star",
        keywords: "game space sidepanel overlay",
    },
    SearchPage {
        screen: "fpsgo",
        title: "FPSGO",
        sub: "MediaTek frame-rate governor controls",
        icon: "gauge",
        keywords: "mediatek frame rate",
    },
    SearchPage {
        screen: "governor",
        title: "Governors",
        sub: "CPU, GPU and I/O governor offsets",
        icon: "cpu",
        keywords: "cpu gpu io offset",
    },
    SearchPage {
        screen: "bypass",
        title: "Bypass charging",
        sub: "Charge threshold and cut-off level",
        icon: "battery",
        keywords: "charging battery threshold",
    },
    SearchPage {
        screen: "color",
        title: "Color scheme",
        sub: "Display color, RGB channels and saturation",
        icon: "contrast",
        keywords: "display colors",
    },
    SearchPage {
        screen: "about",
        title: "About Stellarium",
        sub: "Version, licenses and maintainers",
        icon: "info",
        keywords: "license source version",
    },
];

pub const SEARCH_SHORTCUTS: [SearchPage; 6] = [
    SearchPage {
        screen: "experimental",
        title: "Game Space shortcut",
        sub: "Home and app-list shortcut",
        icon: "gamepad",
        keywords: "game space shortcut overlay sidepanel",
    },
    SearchPage {
        screen: "preferences",
        title: "GPU Power Cap",
        sub: "Device OPP clock list",
        icon: "gpu",
        keywords: "gpu opp power cap clocks",
    },
    SearchPage {
        screen: "preferences",
        title: "Thermal & Battery Guard",
        sub: "Temperature and battery limits",
        icon: "shield",
        keywords: "thermal guard battery temperature",
    },
    SearchPage {
        screen: "preferences",
        title: "Game launch boost",
        sub: "Boost duration and memory / I/O",
        icon: "zap",
        keywords: "launch boost memory io duration",
    },
    SearchPage {
        screen: "preferences",
        title: "Sustained Gaming",
        sub: "Long-session stability controls",
        icon: "gauge",
        keywords: "sustained gaming thermal",
    },
    SearchPage {
        screen: "appearance",
        title: "Appearance",
        sub: "Theme, palette and motion",
        icon: "palette",
        keywords: "theme colors corners",
    },
];

/// One individual control reachable from global search. `target` is a CSS
/// selector evaluated inside the screen element, so deep links only ever
/// scroll and highlight a control that actually exists in the markup.
pub struct SearchSetting {
    pub screen: &'static str,
    pub title: &'static str,
    pub sub: &'static str,
    pub icon: &'static str,
    pub keywords: &'static str,
    pub target: &'static str,
}

const fn setting(
    screen: &'static str,
    title: &'static str,
    sub: &'static str,
    icon: &'static str,
    keywords: &'static str,
    target: &'static str,
) -> SearchSetting {
    SearchSetting {
        screen,
        title,
        sub,
        icon,
        keywords,
        target,
    }
}

pub const SETTING_ENTRIES: &[SearchSetting] = &[
    /* Tweaks */
    setting("tweaks", "Governor Settings", "Tweaks · CPU, I/O and Mali policies for each profile", "cpu", "governor cpu io gpu mali policies profiles tuning", r#"[data-nav="governor"]"#),
    setting("tweaks", "Performance Lite", "Tweaks · Limit CPU max frequency in performance mode", "gauge", "cpu frequency performance lite limit", r#"[data-toggle="performanceLite"]"#),
    setting("tweaks", "FPSGO Settings", "Tweaks · MediaTek frame-rate governor", "gauge", "fpsgo mediatek frame rate ged", r#"[data-nav="fpsgo"]"#),
    setting("tweaks", "Game Preloading", "Tweaks · Preload runtime libraries at game start", "zap", "preload game libraries launch runtime", r#"[data-toggle="gamePreloading"]"#),
    setting("tweaks", "Preload budget", "Tweaks · Memory the daemon spends warming runtimes", "database", "preload budget memory runtime", r#"[data-choice="preloadBudget"]"#),
    setting("tweaks", "Memory Cleaner", "Tweaks · Free RAM when a game starts", "droplet", "memory cleaner ram free", r#"[data-toggle="memoryCleaner"]"#),
    setting("tweaks", "Clear background apps now", "Tweaks · Force-stop hidden background apps", "trash", "clear background apps ram force stop", r#"[data-action="clear-background"]"#),
    setting("tweaks", "App Priority Control", "Tweaks · Boost I/O priority of the foreground game", "sort", "priority io foreground app", r#"[data-toggle="appPriorityControl"]"#),
    setting("tweaks", "Do Not Disturb While Gaming", "Tweaks · Silence notifications while a game is in front", "moon", "dnd do not disturb notifications gaming", r#"[data-toggle="dndGaming"]"#),
    setting("tweaks", "Filesystem Trim", "Tweaks · Reclaim unused flash blocks on system partitions", "drive", "trim fstrim filesystem flash", r#"[data-toggle="filesystemTrim"]"#),
    setting("tweaks", "Trim filesystem now", "Tweaks · Run fstrim immediately", "wrench", "trim fstrim run now", r#"[data-action="trim-now"]"#),
    setting("tweaks", "Refresh rate", "Tweaks · Display refresh rate mode", "smartphone", "refresh rate hz display screen", r#"[data-choice="refresh"]"#),
    setting("tweaks", "Current Render Engine", "Tweaks · Only backends supported by this device", "gpu", "render engine gpu backend hwui skia vulkan", r#"[data-choice="renderEngine"]"#),
    setting("tweaks", "Bypass Charging", "Tweaks · Configure AZenith bypass charging", "battery", "bypass charging battery", r#"[data-nav="bypass"]"#),
    setting("tweaks", "ThermalCore Service", "Tweaks · Regulate thermal policy without overheating", "shield", "thermal core thermalcore service", r#"[data-toggle="thermalCore"]"#),
    setting("tweaks", "Color Scheme", "Tweaks · Screen saturation and RGB channel intensity", "palette", "color scheme saturation rgb display", r#"[data-nav="color"]"#),
    setting("tweaks", "Preferences", "Tweaks · Additional configurations applied on boot", "wrench", "preferences boot tweaks", r#"[data-nav="preferences"]"#),
    setting("tweaks", "Advanced kernel", "Tweaks · Scheduler, swappiness and developer controls", "cpu", "advanced kernel scheduler developer", r#"[data-nav="advanced"]"#),
    setting("tweaks", "ZRAM", "Tweaks · Compressed swap in RAM", "layers", "zram swap memory", r#"[data-toggle="zram"]"#),
    setting("tweaks", "ZRAM writeback", "Tweaks · Flush idle pages", "download", "zram writeback flush pages", r#"[data-toggle="zramWriteback"]"#),
    setting("tweaks", "Battery saver", "Tweaks · Memory & power", "battery", "battery saver powersave eco", r#"[data-toggle="batterySaver"]"#),
    /* Settings */
    setting("more", "Display name", "Settings · Shown in the Home greeting", "user", "name display profile greeting", r#"[data-action="edit-name"]"#),
    setting("more", "Personalization", "Settings · Accent color, banner image and effects", "palette", "personalization appearance theme accent", r#"[data-nav="appearance"]"#),
    setting("more", "Banner studio", "Settings · Photo, movable labels and visibility", "image", "banner studio photo labels visibility", r#"[data-nav="banner"]"#),
    setting("more", "Session history", "Settings · Per-game sessions, FPS trends and battery", "clock", "session history game sessions trends fps battery temperature", r#"[data-nav="history"]"#),
    setting("more", "Display color", "Settings · Panel color preset", "sun", "display color preset natural vivid warm cool amoled", r#"[data-choice="displayColor"]"#),
    setting("more", "Show Toast Notifications", "Settings · In-app toast messages", "info", "toast notifications", r#"[data-toggle="toastNotifications"]"#),
    setting("more", "Show Current Profile Notifications", "Settings · Profile status notification", "user", "profile notifications status", r#"[data-toggle="profileNotifications"]"#),
    setting("more", "Disable Auto Mode", "Settings · Set the profile yourself from Home", "sparkles", "auto mode profile manual", r#"[data-toggle="disableAutoMode"]"#),
    setting("more", "Disable Tweaks", "Settings · Stop applying governor and I/O settings", "sliders", "disable tweaks governor io", r#"[data-toggle="disableTweaks"]"#),
    setting("more", "Performance Profile Timeout", "Settings · Exit performance mode after backgrounding", "clock", "performance profile timeout background", r#"[data-toggle="profileTimeout"]"#),
    setting("more", "Show App Icon on Home Screen", "Settings · Launcher icon visibility", "apps", "app icon home screen launcher", r#"[data-toggle="showAppIcon"]"#),
    setting("more", "Restart Service", "Settings · Reinitialize the daemon", "refresh", "restart service daemon", r#"[data-action="restart-service"]"#),
    setting("more", "Experimental", "Settings · Preview features", "star", "experimental preview features", r#"[data-action="experimental"]"#),
    setting("more", "Device information", "Settings · Model, SoC, display and kernel", "smartphone", "device information model soc", r#"[data-action="device-info"]"#),
    setting("more", "Back up profiles", "Settings · Export profile configuration", "cloud", "backup profiles export cloud", r#"[data-action="backup"]"#),
    setting("more", "Export backup JSON", "Settings · Save UI preferences, app overrides, theme presets and banner layout", "download", "backup export json preferences overrides presets banner layout", r#"[data-action="backup-export-json"]"#),
    setting("more", "Import backup JSON", "Settings · Restore UI preferences, app overrides, theme presets and banner layout", "upload", "backup import restore json preferences overrides presets banner layout", r#"[data-action="backup-import-json"]"#),
    setting("more", "Clear app cache", "Settings · Free stored cache data", "database", "clear cache storage", r#"[data-action="clear-cache"]"#),
    setting("more", "Field guide", "Settings · Quick safety rules before tuning", "book", "field guide safety tips help tuning", r#"[data-action="guide"]"#),
    setting("more", "About Stellarium", "Settings · Version, changelog, licenses and maintainers", "info", "about version license maintainers source support", r#"[data-nav="about"]"#),
    setting("more", "Changelog", "Settings · Release notes from the bundled changelog", "file-lines", "changelog release notes", r#"[data-action="changelog"]"#),
    setting("more", "Support group", "Settings · Ask for help in the Telegram group", "telegram", "telegram support group community help chat", r#"[data-action="social"][data-social="Telegram"]"#),
    setting("more", "Report a bug", "Settings · Open the Stellarium issue tracker on GitHub", "github", "report bug github issue tracker", r#"[data-action="social"][data-social="GitHub"]"#),
    setting("more", "Uninstall Stellarium", "Settings · Remove the app and AZenith module", "trash", "uninstall remove app module", r#"[data-action="uninstall-self"]"#),
    setting("more", "Reset all profiles", "Settings · Restore every profile to defaults", "alert", "reset all profiles default", r#"[data-action="reset-all"]"#),
    /* Advanced */
    setting("advanced", "CPU scheduler", "Advanced · Kernel scheduler", "cpu", "cpu scheduler cfs eevdf kernel", r#"[data-choice="scheduler"]"#),
    setting("advanced", "CPU boost", "Advanced · Kernel CPU boost", "gauge", "cpu boost kernel", r#"[data-toggle="boost"]"#),
    setting("advanced", "Core isolation", "Advanced · Isolate cores for foreground work", "shield", "core isolation kernel", r#"[data-toggle="coreIsolation"]"#),
    setting("advanced", "WALT governor tuning", "Advanced · Qualcomm WALT task placement", "cpu", "walt governor tuning scheduler qualcomm", r#"[data-toggle="walttunes"]"#),
    setting("advanced", "Swappiness", "Advanced · Memory reclaim aggressiveness", "layers", "swappiness memory reclaim swap", "#swappinessSlider"),
    setting("advanced", "GPU driver", "Advanced · Developer driver selection", "gpu", "gpu driver turnip mesa adreno", r#"[data-choice="gpuDriver"]"#),
    setting("advanced", "ADB over network", "Advanced · Wireless debugging bridge", "link", "adb network wireless debug", r#"[data-toggle="adb"]"#),
    setting("advanced", "Force GPU rendering", "Advanced · Use GPU for 2D rendering", "image", "force gpu rendering", r#"[data-toggle="forceGpu"]"#),
    /* FPSGO */
    setting("fpsgo", "Enable FPSGO in performance mode", "FPSGO · Frame-rate governor in Performance", "gauge", "fpsgo enable performance mediatek", r#"[data-toggle="fpsgoEnabled"]"#),
    setting("fpsgo", "FPSGO & GED Parameters", "FPSGO · Extra boost and frame-pacing parameters", "cpu", "fpsgo ged parameters boost pacing", r#"[data-toggle="fpsgoGed"]"#),
    /* Governor Settings */
    setting("governor", "Default CPU Governor", "Governors · Balanced profile CPU policy", "cpu", "default cpu governor balanced schedutil", r#"[data-choice="govCpuDefault"]"#),
    setting("governor", "Performance CPU Governor", "Governors · Performance profile CPU policy", "gauge", "performance cpu governor", r#"[data-choice="govCpuPerformance"]"#),
    setting("governor", "Powersave CPU Governor", "Governors · Eco profile CPU policy", "battery", "powersave cpu governor eco", r#"[data-choice="govCpuPowersave"]"#),
    setting("governor", "Frequency offset", "Governors · Scale target clock for CPU policies", "gauge", "frequency offset clock target", "#govOffset"),
    setting("governor", "Balanced I/O Scheduler", "Governors · Balanced profile I/O policy", "drive", "io scheduler balanced", r#"[data-choice="govIoBalanced"]"#),
    setting("governor", "Performance I/O Scheduler", "Governors · Performance profile I/O policy", "drive", "io scheduler performance", r#"[data-choice="govIoPerformance"]"#),
    setting("governor", "Powersave I/O Scheduler", "Governors · Eco profile I/O policy", "drive", "io scheduler powersave", r#"[data-choice="govIoPowersave"]"#),
    setting("governor", "Balanced GPU Governor", "Governors · Balanced profile GPU policy", "gpu", "gpu governor balanced mali", r#"[data-choice="govGpuBalanced"]"#),
    setting("governor", "Performance GPU Governor", "Governors · Performance profile GPU policy", "gpu", "gpu governor performance mali", r#"[data-choice="govGpuPerformance"]"#),
    setting("governor", "Powersave GPU Governor", "Governors · Eco profile GPU policy", "gpu", "gpu governor powersave mali", r#"[data-choice="govGpuPowersave"]"#),
    /* Bypass Charging */
    setting("bypass", "Enable Bypass Charging", "Bypass · Power the device without charging the battery", "zap", "enable bypass charging", r#"[data-toggle="bypassEnabled"]"#),
    setting("bypass", "Use charging threshold", "Bypass · Start bypass after the battery passes the threshold", "battery", "charging threshold bypass start", r#"[data-toggle="bypassUseThreshold"]"#),
    setting("bypass", "Charging threshold", "Bypass · Battery level after which bypass can start", "battery", "charging threshold bypass level", "#bypassThreshold"),
    setting("bypass", "Cut-off level", "Bypass · Stop bypass when the battery reaches this level", "battery", "cut off level bypass stop", "#cutOffLevel"),
    setting("bypass", "Scan charge nodes", "Bypass · Discover charge node candidates", "search", "scan nodes charge bypass discover", r#"[data-action="bypass-nodes"]"#),
    setting("bypass", "Test selected charge node", "Bypass · Verify the selected node with a charger plugged in", "zap", "test selected node charge bypass verify", r#"[data-action="bypass-test"]"#),
    setting("bypass", "Apply charge node", "Bypass · Save the selected charge node to the daemon config", "check-circle", "apply save node charge bypass config", r#"[data-action="bypass-apply"]"#),
    setting("bypass", "Full compatibility scan", "Bypass · Restore interrupted charges, then run -cbc", "shield", "compatibility scan check bypass", r#"[data-action="bypass-check"]"#),
    setting("bypass", "Auto Cut-Off Charging", "Bypass · End bypass automatically at the cut-off level", "clock", "auto cut off charging", r#"[data-toggle="autoCutOff"]"#),
    /* Color Scheme */
    setting("color", "Color presets", "Color scheme · Default, Vivid, Warm, Cool, AMOLED, Custom", "palette", "color presets vivid warm cool amoled custom", ".color-presets"),
    setting("color", "Red channel", "Color scheme · Red balance slider", "contrast", "red channel rgb balance", "#colorR"),
    setting("color", "Green channel", "Color scheme · Green balance slider", "contrast", "green channel rgb balance", "#colorG"),
    setting("color", "Blue channel", "Color scheme · Blue balance slider", "contrast", "blue channel rgb balance", "#colorB"),
    setting("color", "Saturation", "Color scheme · Panel saturation slider", "droplet", "saturation color vibrance", "#colorSat"),
    /* Preferences */
    setting("preferences", "Scheduler Tuning", "Preferences · Optimize frequency scaling for CPU clusters", "cpu", "scheduler tuning frequency scaling", r#"[data-toggle="prefSchedulerTuning"]"#),
    setting("preferences", "SurfaceFlinger Latency", "Preferences · Reduce display latency and improve touch response", "layers", "surfaceflinger latency touch response", r#"[data-toggle="prefSurfaceFlingerLatency"]"#),
    setting("preferences", "SurfaceFlinger Image Pipeline", "Preferences · Tune composition and frame presentation", "image", "surfaceflinger image pipeline composition", r#"[data-toggle="prefSurfaceFlingerImage"]"#),
    setting("preferences", "High Touch Polling Rate", "Preferences · Enable the highest touch sampling rate", "wind", "touch polling rate sampling", r#"[data-toggle="prefHighTouchPolling"]"#),
    setting("preferences", "JIT Compilation", "Preferences · Improve app performance with JIT", "zap", "jit compilation just in time", r#"[data-toggle="prefJitCompilation"]"#),
    setting("preferences", "Disable Tracing", "Preferences · Disable kernel and framework tracing", "gauge", "disable tracing kernel framework", r#"[data-toggle="prefDisableTracing"]"#),
    setting("preferences", "Disable System Logging", "Preferences · Reduce background logging load", "file-lines", "disable system logging logd", r#"[data-toggle="prefDisableSystemLogging"]"#),
    setting("preferences", "Disable auditd", "Preferences · Stop the audit daemon and kernel auditing", "shield", "disable auditd audit kernel logging auditctl", r#"[data-toggle="prefDisableAuditd"]"#),
    setting("preferences", "Disable printk & dmesg", "Preferences · Quiet kernel console logs and restrict dmesg", "lock", "disable printk dmesg kernel console logging", r#"[data-toggle="prefDisablePrintk"]"#),
    setting("preferences", "Disable all logs", "Preferences · Turn off every logging option and quiet logcat", "x", "disable all logs off logging verbose logcat silent", r#"[data-action="disable-all-logs"]"#),
    setting("preferences", "GPU Mali Scheduling", "Preferences · Process GPU tasks in series for stability", "gpu", "gpu mali scheduling", r#"[data-toggle="prefGpuScheduling"]"#),
    setting("preferences", "CPU big-core cap", "Preferences · Kernel frequency ceiling for the fastest CPU cluster", "cpu", "cpu big core cap ceiling frequency cluster a76", r#"[data-choice="cpuBigCap"]"#),
    setting("preferences", "CPU little-core cap", "Preferences · Kernel frequency ceiling for the efficiency CPU cluster", "cpu", "cpu little core cap ceiling frequency cluster a55", r#"[data-choice="cpuLittleCap"]"#),
    setting("preferences", "GPU Power Cap", "Preferences · Pick a clock from the GPU OPP table with its real voltage", "cpu", "gpu power cap opp clock voltage millivolt", r#"[data-choice="gpuPowerCap"]"#),
    setting("preferences", "Dynamic GPU Cap", "Preferences · Let ThermalCore lower the GPU OPP from temperature", "gauge", "dynamic gpu cap thermal opp", r#"[data-toggle="prefDynamicGpuCap"]"#),
    setting("preferences", "UE4 Thread Affinity", "Preferences · Pin UE4 game threads to the big cluster", "gamepad", "ue4 thread affinity experimental", r#"[data-toggle="prefUe4ThreadAffinity"]"#),
    setting("preferences", "Disable Anisotropic Filtering", "Preferences · Raise GPU fill rate at the cost of texture sharpness", "image", "anisotropic filtering texture sharpness", r#"[data-toggle="prefDisableAnisotropic"]"#),
    setting("preferences", "Kernel Samepage Merging", "Preferences · Deduplicate identical memory pages (KSM)", "database", "ksm kernel samepage merging memory", r#"[data-toggle="prefKsm"]"#),
    setting("preferences", "Game Memory Preset", "Preferences · Tune zram swappiness and pause KSM while gaming", "layers", "game memory preset zram swappiness", r#"[data-toggle="prefGameMemoryPreset"]"#),
    setting("preferences", "Game I/O Preset", "Preferences · Raise block read-ahead and queue depth while gaming", "drive", "game io preset read ahead queue", r#"[data-toggle="prefGameIoPreset"]"#),
    setting("preferences", "Disable Thermal Control", "Preferences · Stop the thermal control service", "thermometer", "disable thermal control service", r#"[data-toggle="prefDisableThermal"]"#),
    setting("preferences", "External Thermal Controller", "Preferences · Another module owns thermal policy", "wind", "external thermal controller", r#"[data-toggle="prefExternalThermal"]"#),
    setting("preferences", "Thermal & Battery Guard", "Preferences · Pause boost and step clocks down when the guard trips", "shield", "thermal battery guard protection limits", r#"[data-toggle="thermalGuard"]"#),
    setting("preferences", "Sustained Gaming", "Preferences · Cap CPU and GPU clocks to a sustainable level", "thermometer", "sustained gaming thermal stability", r#"[data-toggle="prefSustainedGaming"]"#),
    setting("preferences", "Guard temperature", "Preferences · Temperature at which boost pauses", "thermometer", "guard temperature limit thermal", "#guardTemp"),
    setting("preferences", "Guard battery level", "Preferences · Battery level that stops launch boost", "battery", "guard battery level limit", "#guardBattery"),
    setting("preferences", "Game launch boost", "Preferences · Lift CPU and GPU ceilings briefly when a game opens", "zap", "game launch boost", r#"[data-toggle="gameLaunchBoost"]"#),
    setting("preferences", "Launch memory & I/O boost", "Preferences · Compact memory and burst storage I/O during launch", "database", "launch memory io boost", r#"[data-toggle="launchMemoryBoost"]"#),
    setting("preferences", "Game session summary", "Preferences · Show frame rate, temperature and power after a session", "file-lines", "game session summary", r#"[data-toggle="gameSessionSummary"]"#),
    setting("preferences", "Boost duration", "Preferences · How long raised ceilings stay after launch", "clock", "boost duration launch timer", "#boostDuration"),
    setting("preferences", "Logcat buffer size", "Preferences · Ring buffer size for Android system logs", "database", "logcat buffer size logd ring logs", r#"[data-choice="logcatBuffer"]"#),
    setting("preferences", "Logcat verbosity", "Preferences · Global minimum priority written to logcat", "file-lines", "logcat verbosity level warnings errors silent log tag", r#"[data-choice="logcatVerbosity"]"#),
    setting("preferences", "Daemon verbose logging", "Preferences · Detailed AZenith daemon logs", "file-lines", "verbose logging daemon log debug", r#"[data-toggle="verboseLogging"]"#),
    setting("preferences", "Save Log", "Preferences · Export debug logs to /sdcard", "download", "save log export debug diagnostics", r#"[data-action="save-log"]"#),
    setting("preferences", "Clear AZenith logs", "Preferences · Delete AZenith daemon log files", "trash", "clear logs delete azenith log files", r#"[data-action="clear-logs"]"#),
    setting("preferences", "Recent daemon log", "Preferences · View the tail of the AZenith daemon log", "file-lines", "recent daemon log view tail azenith", r#"[data-action="recent-log"]"#),
    /* Personalization */
    setting("appearance", "Theme", "Personalization · Dark, Light, Auto, System or Black", "moon", "theme dark light auto clock time day night system black", "#themeSeg"),
    setting("appearance", "Color engine", "Personalization · Material You or Material Expressive", "palette", "color engine material you expressive noph", "#colorEngineSeg"),
    setting("appearance", "Accent palette", "Personalization · Copper, Periwinkle, Mint, Peach, Rose, Sky, Gold or photo", "palette", "accent palette color swatch copper periwinkle mint peach rose sky gold photo custom", "#paletteGrid"),
    setting("appearance", "Photo palette", "Personalization · Sample an accent palette from your banner photo", "image", "photo palette banner wallpaper extract sample colors match", "#photoPaletteRow"),
    setting("appearance", "Match banner colors", "Personalization · Sample accent colors from the banner photo", "palette", "match banner colors photo palette sample extract", "#photoPaletteRow"),
    setting("appearance", "Accent intensity", "Personalization · Muted, default or vivid accent", "sliders", "accent intensity slider", "#accentIntensity"),
    setting("appearance", "Roundness", "Personalization · Rounded, Smooth or Soft corners", "smartphone", "roundness corners shape rounded smooth soft", "#cornerSeg"),
    setting("appearance", "Text size", "Personalization · Interface text scale", "file-lines", "text size scale font", "#textSize"),
    setting("appearance", "Navbar corner radius", "Personalization · Square to pill navigation corners", "smartphone", "navbar corner radius", "#navCorner"),
    setting("appearance", "Navbar spacing", "Personalization · Tab gap spacing", "sliders", "navbar spacing tab gap", "#navSpacing"),
    setting("appearance", "Navbar size", "Personalization · Icon and label scale", "sliders", "navbar size icon label scale", "#navSize"),
    setting("appearance", "Bar style", "Personalization · Floating or docked navigation bar", "smartphone", "bar style floating docked navbar", "#navStyleSeg"),
    setting("appearance", "Tab labels", "Personalization · Always, selected only or never", "file-lines", "tab labels navigation always selected never", "#tabLabelsSeg"),
    setting("appearance", "Navbar vibrant colors", "Personalization · Tint the bar with the accent color", "palette", "navbar vibrant colors tint", r#"[data-toggle="navVibrant"]"#),
    setting("appearance", "Expressive Blur", "Personalization · Interface blur effect", "droplet", "expressive blur glass effect", r#"[data-toggle="blurEffects"]"#),
    setting("appearance", "Use Scroll Animation", "Personalization · Swipe animation between pages", "wind", "scroll animation motion swipe", r#"[data-toggle="scrollAnimation"]"#),
    setting("appearance", "Enable Banner Image", "Personalization · Show banner artwork on Home", "image", "banner image show artwork", r#"[data-toggle="bannerImage"]"#),
    setting("appearance", "Select banner photo", "Personalization · Choose a photo from media", "image", "banner photo select media wallpaper", r#"[data-action="banner-select"]"#),
    setting("appearance", "Reset banner photo", "Personalization · Restore the default banner", "rotate", "reset banner photo default restore", r#"[data-action="banner-default"]"#),
    setting("appearance", "Gradient opacity", "Personalization · Banner gradient depth", "contrast", "gradient opacity banner dim", "#bannerGradient"),
    setting("appearance", "Customize banner", "Personalization · Drag elements, hide labels and set a photo", "sliders", "customize banner layout studio", r#"[data-nav="banner"]"#),
    /* Banner studio */
    setting("banner", "Match accent to photo", "Banner studio · Sample an accent palette from the banner photo", "palette", "match accent photo banner palette colors sample", "#bannerPaletteMatch"),
    setting("banner", "Banner theme", "Banner studio · Morning, afternoon, evening or night", "sun", "banner theme morning afternoon evening night", r#"[data-action="banner-theme-picker"]"#),
    setting("banner", "Follow time of day", "Banner studio · Banner theme follows the local clock", "clock", "follow time day banner clock", r#"[data-banner-follow]"#),
    setting("banner", "Kernel active label", "Banner studio · Show the Kernel active chip", "shield", "kernel active hide show banner label", r#"[data-banner-toggle="kernel"]"#),
    setting("banner", "Alive · PID label", "Banner studio · Show the Alive · PID chip", "clock", "alive pid daemon banner label", r#"[data-banner-toggle="alive"]"#),
    setting("banner", "MoonShot title", "Banner studio · Show the MoonShot banner title", "moon", "moonshot word title banner", r#"[data-banner-toggle="word"]"#),
    setting("banner", "Beta label", "Banner studio · Show the Beta build label", "star", "beta label build banner", r#"[data-banner-toggle="beta"]"#),
    setting("banner", "Status chip", "Banner studio · Show profile and screen-on time", "gauge", "status balanced sot banner label", r#"[data-banner-toggle="status"]"#),
    setting("banner", "Custom banner text", "Banner studio · Add a label up to 32 characters", "plus", "custom banner text add label", "#bannerCustomInput"),
    setting("banner", "Banner text element", "Banner studio · Pick which label to style", "file-lines", "banner text element target choose label", "#bannerTextTarget"),
    setting("banner", "Banner font", "Banner studio · Font for the selected label", "file-lines", "banner font typeface typography", "#bannerFontSelect"),
    setting("banner", "Banner text size", "Banner studio · Selected label size", "file-lines", "banner text size typography label", "#bannerTextSize"),
    /* Experimental */
    setting("experimental", "Game Space shortcut", "Experimental · Home screen and app list shortcut", "gamepad", "game space shortcut overlay", r#"[data-toggle="gameSpaceShortcut"]"#),
    setting("experimental", "Sidepanel", "Experimental · In-game sidepanel overlay", "layers", "sidepanel overlay in game", r#"[data-toggle="sidePanel"]"#),
    setting("experimental", "Enter Game Space", "Experimental · Jump to the Game Space dashboard", "external", "enter game space open dashboard", r#"[data-action="enter-game-space"]"#),
];

pub fn search_archive_page() -> SearchPage {
    SearchPage {
        screen: "archive",
        title: "Stellar Archive",
        sub: "6 secrets live · 26 on the shelf",
        icon: "sparkles",
        keywords: "easter egg secrets stellar archive hidden",
    }
}

pub fn egg_look(preview: &str) -> (&'static str, &'static str) {
    match preview {
        "moon-ring" => ("moon", "moon"),
        "observatory-sheet" => ("globe", "moon"),
        "special-whisper" => ("wind", "stars"),
        "mascot-hop" => ("sparkles", "confetti"),
        "shooting-star" => ("star", "rocket"),
        "archive-unlock" => ("sparkles", "stars"),
        "greeting-shimmer" => ("sparkles", "moon"),
        "tab-wave" => ("apps", "stars"),
        "patch-notes" => ("file-lines", "terminal"),
        "lunar-time" => ("clock", "moon"),
        "kernel-terminal" => ("cpu", "terminal"),
        "beta-stars" => ("star", "constellation"),
        "moon-label" => ("moon", "moon"),
        "photo-orbit" => ("image", "rocket"),
        "eclipse-sweep" => ("contrast", "eclipse"),
        "lost-in-space" => ("globe", "stars"),
        "answer-42" => ("info", "terminal"),
        "icon-jiggle" => ("apps", "confetti"),
        "stella-mini-game" => ("gamepad", "confetti"),
        "hello-human" => ("user", "chat"),
        "supernova" => ("zap", "warm"),
        "campfire" => ("thermometer", "warm"),
        "zodiac-governors" => ("star", "constellation"),
        "gpu-stars" => ("gpu", "constellation"),
        "battery-moons" => ("battery", "battery"),
        "maint-cat" => ("user", "cat"),
        "star-confetti" => ("sparkles", "confetti"),
        "credits-star" => ("star", "stars"),
        "reboot-rocket" => ("refresh", "rocket"),
        "sleeping-moon" => ("moon", "moon"),
        "moon-changelog" => ("file-lines", "terminal"),
        "moon-chat" => ("telegram", "chat"),
        _ => ("star", "stars"),
    }
}

pub fn egg_demo(id: &str) -> &'static str {
    match id {
        "echo-greeting" => "The greeting flickers to “evening, star.” for two seconds, then returns to Rina. Your saved name never changes.",
        "tab-wave" => "A staggered bounce rolls across Home, Apps, Tweaks and Settings. Navigation still works normally.",
        "patch-notes" => "Fake release notes: “Fixed: moon phase drift · Improved: comet throughput · Known issue: tides.”",
        "lunar-time" => "The clock opens a small lunar calendar with phase, illumination, and the day of the synodic month.",
        "kernel-terminal" => "A monospace sheet with an ASCII moon and a kernel log from PID 3329. Nothing is executed.",
        "beta-stars" => "Five stars connect around the Beta chip and draw a tiny constellation over the banner.",
        "moon-label" => "Adding the label “moon” gives it a soft crescent glow and a whisper: “that’s you.”",
        "photo-orbit" => "Dragging an uploaded banner photo in a circle adds a parallax orbit and a fading star trail.",
        "eclipse-sweep" => "A dark disc sweeps across the banner when four themes are changed quickly. The chosen theme stays.",
        "lost-in-space" => "Searching “404” returns a hidden result: “No signal. No apps. Just stars.”",
        "answer-42" => "Searching “42” returns The Answer. “Don’t panic. It’s just a prototype.”",
        "icon-jiggle" => "A long-press on an app icon makes the grid jiggle and adds a tiny moon badge. The app does not open.",
        "stella-mini-game" => "A hidden Stella app with a ten-second star-catcher demo. It appears after three live secrets are found.",
        "hello-human" => "Typing “hello” in app search replies inline: “hello, human.” It is not a result and clears with the query.",
        "supernova" => "Toggling Boost off and on three times triggers a star burst. The actual boost state is never overridden.",
        "campfire" => "Three taps on the temperature metric light a tiny CSS campfire: “41 degrees, cozy.” Telemetry stays honest.",
        "zodiac-governors" => "The Governors title cycles through Aries, Taurus, Gemini and Cancer. Only the copy changes.",
        "gpu-stars" => "A long-press on GPU Power Cap plots the OPP clocks as stars and connects them into a constellation.",
        "battery-moons" => "The battery icon previews 0, 25, 50, 75 and 100% as five moon phases.",
        "maint-cat" => "Three taps on the maintainer avatar reveal a pair of cat ears and a very quiet “meow.”",
        "star-confetti" => "Three taps on a social button adds star confetti to the existing toast. The link still works.",
        "credits-star" => "Scrolling to the bottom of About sends one shooting star across the credits.",
        "reboot-rocket" => "A long-press on Reboot draws a rocket and a fake lunar boot log instead of the normal toast.",
        "sleeping-moon" => "A long-press on Power dims the screen to a sleeping crescent: “goodnight, Rina.”",
        "moon-changelog" => "A long-press on Changelog appends a hidden “v5.7.1 — Moonlight” entry with joke lines.",
        "moon-chat" => "A rare toast from the moon opens three canned replies. No notification permission is involved.",
        _ => "Demo · not wired",
    }
}

pub const BANNER_WHISPERS: [&str; 12] = [
    "the moon is listening",
    "PID 3329 says hi",
    "kernel is purring",
    "a comet just passed by",
    "balanced, as all things are",
    "still here, still yours",
    "orbit stabilized",
    "SOT looks cozy today",
    "someone left stardust here",
    "quiet sky, warm chip",
    "the stars approve",
    "tap me again, I dare you",
];

pub const BANNER_WHISPER_SPOTS: [(f64, f64); 8] = [
    (60.0, 40.0),
    (40.0, 34.0),
    (29.0, 50.0),
    (68.0, 62.0),
    (58.0, 88.0),
    (71.0, 38.0),
    (38.0, 52.0),
    (52.0, 28.0),
];

pub const OBSERVATORY_FACTS: [&str; 5] = [
    "A day on the moon lasts about 29.5 Earth days.",
    "The far side is not dark; it gets just as much sunlight.",
    "The moon drifts about 3.8 cm farther from Earth every year.",
    "Moon dust smells a little like spent gunpowder, according to Apollo crews.",
    "There is water ice in permanently shadowed craters near the poles.",
];

pub const MOON_PHASE_NAMES: [&str; 8] = [
    "New moon",
    "Waxing crescent",
    "First quarter",
    "Waxing gibbous",
    "Full moon",
    "Waning gibbous",
    "Last quarter",
    "Waning crescent",
];

pub fn color_preset(preset: &str) -> Option<[f64; 4]> {
    match preset {
        "Default" => Some([1000.0, 1000.0, 1000.0, 1000.0]),
        "Vivid" => Some([1000.0, 1000.0, 1000.0, 1250.0]),
        "Warm" => Some([1050.0, 1000.0, 950.0, 1100.0]),
        "Cool" => Some([950.0, 950.0, 1050.0, 1000.0]),
        "AMOLED" => Some([1020.0, 1020.0, 1020.0, 1150.0]),
        _ => None,
    }
}

/// The Settings row uses "Natural" for the daemon's stock `Default` preset.
pub fn display_color_label(preset: &str) -> &str {
    if preset == "Default" {
        "Natural"
    } else {
        preset
    }
}

pub fn display_color_key(label: &str) -> &str {
    if label == "Natural" {
        "Default"
    } else {
        label
    }
}

pub fn tweak_meta(kind: &str, value: &str) -> (&'static str, &'static str) {
    match kind {
        "cpu" => match value {
            "performance" => ("Performance", "Peak clocks · more heat"),
            "powersave" => ("Powersave", "Low clocks · long battery"),
            _ => ("Schedutil", "Balanced scheduler"),
        },
        "gpu" => match value {
            "performance" => ("Mali boost", "Peak GPU clocks · hotter"),
            "powersave" => ("Mali powersave", "Lower clocks · longer battery"),
            _ => ("Mali balanced", "Dynamic scaling · recommended"),
        },
        "io" => match value {
            "bfq" => ("BFQ", "Fair queueing · balanced"),
            "none" => ("None", "Minimal overhead"),
            _ => ("MQ Deadline", "Low-latency queueing"),
        },
        "thermal" => match value {
            "performance" => ("Performance", "Sustained clocks · warmer"),
            "battery" => ("Battery first", "Lower skin temp · quieter"),
            _ => ("Balanced", "Thermal profile active"),
        },
        _ => ("Default", ""),
    }
}

/// Human label for a live value. Known presets get their polished copy;
/// arbitrary kernel governors are shown verbatim instead of pretending to be
/// Schedutil.
pub fn tweak_display(kind: &str, value: &str) -> (String, String) {
    if value.is_empty() {
        return ("Unavailable".into(), "Not reported by the kernel".into());
    }
    match kind {
        "cpu" => match value {
            "schedutil" => meta_pair(kind, value),
            "performance" => meta_pair(kind, value),
            "powersave" => meta_pair(kind, value),
            other => (other.to_string(), "Kernel CPU governor".into()),
        },
        "gpu" => match value {
            "simple_ondemand" => meta_pair(kind, value),
            "performance" => meta_pair(kind, value),
            "powersave" => meta_pair(kind, value),
            other => (other.to_string(), "Mali GPU policy".into()),
        },
        "io" => match value {
            "bfq" => meta_pair(kind, value),
            "none" => meta_pair(kind, value),
            "mq-deadline" => meta_pair(kind, value),
            other => (other.to_string(), "Kernel I/O scheduler".into()),
        },
        "thermal" => meta_pair(kind, value),
        _ => meta_pair(kind, value),
    }
}

fn meta_pair(kind: &str, value: &str) -> (String, String) {
    let (label, sub) = tweak_meta(kind, value);
    (label.to_string(), sub.to_string())
}

pub fn toggle_label(key: &str) -> String {
    let label = match key {
        "performanceLite" => "Performance Lite",
        "gamePreloading" => "Game preloading",
        "memoryCleaner" => "Memory cleaner",
        "appPriorityControl" => "App priority control",
        "dndGaming" => "Do Not Disturb while gaming",
        "filesystemTrim" => "Filesystem trim",
        "thermalCore" => "ThermalCore",
        "toastNotifications" => "Toast notifications",
        "profileNotifications" => "Profile notifications",
        "disableAutoMode" => "Disable auto mode",
        "disableTweaks" => "Disable tweaks",
        "profileTimeout" => "Performance profile timeout",
        "showAppIcon" => "Home screen app icon",
        "verboseLogging" => "Verbose logging",
        "fpsgoEnabled" => "FPSGO",
        "fpsgoGed" => "FPSGO & GED parameters",
        "bypassEnabled" => "Bypass charging",
        "autoCutOff" => "Auto cut-off",
        "bypassUseThreshold" => "Charging threshold",
        "prefSchedulerTuning" => "Scheduler tuning",
        "walttunes" => "WALT governor tuning",
        "prefSurfaceFlingerLatency" => "SurfaceFlinger latency",
        "prefSurfaceFlingerImage" => "SurfaceFlinger image pipeline",
        "prefHighTouchPolling" => "High touch polling",
        "prefJitCompilation" => "JIT compilation",
        "prefDisableTracing" => "Disable tracing",
        "prefDisableSystemLogging" => "Disable system logging",
        "prefDisableAuditd" => "Disable auditd",
        "prefDisablePrintk" => "Disable printk & dmesg",
        "prefGpuScheduling" => "Mali GPU scheduling",
        "prefSustainedGaming" => "Sustained gaming",
        "prefDynamicGpuCap" => "Dynamic GPU cap",
        "prefUe4ThreadAffinity" => "UE4 thread affinity",
        "prefDisableAnisotropic" => "Disable anisotropic filtering",
        "prefKsm" => "Kernel samepage merging",
        "prefGameMemoryPreset" => "Game memory preset",
        "prefGameIoPreset" => "Game I/O preset",
        "prefDisableThermal" => "Disable thermal control",
        "prefExternalThermal" => "External thermal controller",
        "gameSpaceShortcut" => "Game Space shortcut",
        "sidePanel" => "Sidepanel",
        "thermalGuard" => "Thermal & Battery Guard",
        "gameLaunchBoost" => "Game launch boost",
        "launchMemoryBoost" => "Launch memory & I/O boost",
        "gameSessionSummary" => "Game session summary",
        _ => "",
    };
    if label.is_empty() {
        key.to_string()
    } else {
        label.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copper_is_an_explicit_palette_and_the_fresh_appearance_default() {
        let copper = palette("copper");
        assert_eq!(copper.name, "Copper");
        assert_eq!(copper.hex, "#ffad79");
        assert_eq!(Palette::decode(&copper.encode()), Some(copper));
        assert_eq!(crate::state::Appearance::default().palette, "copper");
        assert_eq!(palette("periwinkle").hex, "#b5a2ff");
        assert_eq!(palette("mint").hex, "#9fe8c4");
        for key in ["copper", "periwinkle", "mint"] {
            let hex = palette(key).hex;
            assert_ne!(
                crate::theme::accent_hex(&hex, 0.4),
                crate::theme::accent_hex(&hex, 1.0)
            );
        }
    }

    #[test]
    fn auto_theme_is_light_during_the_day_and_dark_at_night() {
        for hour in 0..24 {
            let expected = if (6..18).contains(&hour) { "light" } else { "dark" };
            assert_eq!(auto_theme_for_hour(hour), expected, "hour {hour}");
        }
        assert_eq!(theme_label("auto"), "Auto");
        assert_eq!(palette("missing").name, "Periwinkle");
    }
}
