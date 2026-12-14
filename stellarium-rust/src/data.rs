use std::collections::HashMap;

use crate::state::{AppProfile, BannerConf};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub name: &'static str,
    pub hex: &'static str,
    pub hex2: &'static str,
    pub ink: &'static str,
    pub light_text: &'static str,
    pub dark_text: &'static str,
}

pub const PERIWINKLE: Palette = Palette {
    name: "Periwinkle",
    hex: "#bcc7ff",
    hex2: "#8e9dff",
    ink: "#20264a",
    light_text: "#4d5bc9",
    dark_text: "#bcc7ff",
};

pub fn palette(key: &str) -> Palette {
    match key {
        "mint" => Palette {
            name: "Mint",
            hex: "#9fe8c4",
            hex2: "#6ccfa1",
            ink: "#0f2b20",
            light_text: "#187a52",
            dark_text: "#9fe8c4",
        },
        "peach" => Palette {
            name: "Peach",
            hex: "#ffc9b8",
            hex2: "#f0a088",
            ink: "#3a1a10",
            light_text: "#a94f31",
            dark_text: "#ffc9b8",
        },
        "rose" => Palette {
            name: "Rose",
            hex: "#ffb7c9",
            hex2: "#f18aab",
            ink: "#3b1020",
            light_text: "#b03a5e",
            dark_text: "#ffb7c9",
        },
        "sky" => Palette {
            name: "Sky",
            hex: "#a8d8f5",
            hex2: "#78bee8",
            ink: "#0e2433",
            light_text: "#24678f",
            dark_text: "#a8d8f5",
        },
        "gold" => Palette {
            name: "Gold",
            hex: "#f4d68c",
            hex2: "#dfb95c",
            ink: "#2e2409",
            light_text: "#8a6414",
            dark_text: "#f4d68c",
        },
        _ => PERIWINKLE,
    }
}

pub fn theme_label(key: &str) -> &'static str {
    match key {
        "light" => "Light",
        "system" => "System",
        "black" => "Black",
        _ => "Dark",
    }
}

pub fn corner_label(key: &str) -> &'static str {
    match key {
        "smooth" => "Smooth",
        "soft" => "Soft",
        _ => "Rounded",
    }
}

pub const DEVICE_GPU_OPP: [&str; 12] = [
    "Disabled",
    "1750 MHz",
    "1700 MHz",
    "1650 MHz",
    "1600 MHz",
    "1550 MHz",
    "1500 MHz",
    "1400 MHz",
    "1300 MHz",
    "1200 MHz",
    "1100 MHz",
    "1003 MHz",
];

pub fn default_banner_layout() -> HashMap<String, BannerConf> {
    let mut map = HashMap::new();
    map.insert(
        "kernel".into(),
        BannerConf {
            x: 17.4,
            y: 12.8,
            on: true,
        },
    );
    map.insert(
        "alive".into(),
        BannerConf {
            x: 82.8,
            y: 12.8,
            on: true,
        },
    );
    map.insert(
        "word".into(),
        BannerConf {
            x: 24.9,
            y: 67.8,
            on: true,
        },
    );
    map.insert(
        "beta".into(),
        BannerConf {
            x: 52.2,
            y: 72.5,
            on: true,
        },
    );
    map.insert(
        "status".into(),
        BannerConf {
            x: 22.8,
            y: 86.9,
            on: true,
        },
    );
    map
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

pub fn default_toggles() -> HashMap<String, bool> {
    let mut map = HashMap::new();
    let entries: [(&str, bool); 45] = [
        ("performanceLite", false),
        ("gamePreloading", true),
        ("memoryCleaner", false),
        ("appPriorityControl", true),
        ("dndGaming", false),
        ("filesystemTrim", true),
        ("thermalCore", true),
        ("hapticFeedback", true),
        ("toastNotifications", true),
        ("profileNotifications", true),
        ("disableAutoMode", false),
        ("disableTweaks", false),
        ("profileTimeout", false),
        ("showAppIcon", true),
        ("verboseLogging", false),
        ("fpsgoEnabled", true),
        ("fpsgoGed", false),
        ("bypassEnabled", true),
        ("autoCutOff", true),
        ("bypassUseThreshold", true),
        ("prefSchedulerTuning", true),
        ("walttunes", false),
        ("prefSurfaceFlingerLatency", true),
        ("prefSurfaceFlingerImage", false),
        ("prefHighTouchPolling", false),
        ("prefJitCompilation", true),
        ("prefDisableTracing", true),
        ("prefDisableSystemLogging", true),
        ("prefGpuScheduling", true),
        ("prefSustainedGaming", false),
        ("prefDynamicGpuCap", true),
        ("prefUe4ThreadAffinity", false),
        ("prefDisableAnisotropic", true),
        ("prefKsm", false),
        ("prefGameMemoryPreset", false),
        ("prefGameIoPreset", false),
        ("prefDisableThermal", false),
        ("prefExternalThermal", true),
        ("gameSpaceShortcut", false),
        ("sidePanel", false),
        ("thermalGuard", true),
        ("gameLaunchBoost", true),
        ("launchMemoryBoost", true),
        ("gameSessionSummary", true),
        ("bypassUseThreshold", true),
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

pub const SEARCH_PAGES: [SearchPage; 15] = [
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
        "hapticFeedback" => "Haptic feedback",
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
