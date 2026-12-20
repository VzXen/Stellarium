//! Browser-only sample readings. This leaves Android connection, root and
//! daemon flags off and never installs a mock bridge or saves a host snapshot.
use crate::dom;
use crate::modals::ModalOptions;
use crate::state::{App, HostStatus, TelemetryHistory};

pub fn active() -> bool {
    !crate::host::present() && !crate::onboard::app_mode()
}

const CPU: [u8; TelemetryHistory::CAP] = [
    14, 16, 23, 20, 17, 18, 27, 38, 21, 18, 15, 19, 27, 24, 22, 31, 46, 37, 23, 26, 21, 18, 17, 22,
    32, 29, 23, 24,
];
const TEMP: [u8; TelemetryHistory::CAP] = [
    34, 34, 35, 36, 36, 36, 35, 35, 36, 38, 39, 39, 38, 37, 36, 36, 36, 37, 38, 38, 38, 37, 36, 36,
    37, 37, 38, 38,
];
const RAM: [u8; TelemetryHistory::CAP] = [
    42, 42, 43, 45, 46, 45, 46, 46, 43, 42, 43, 43, 42, 42, 44, 46, 47, 48, 47, 45, 45, 46, 46, 48,
    48, 45, 44, 45,
];

impl App {
    pub fn init_preview(&mut self) {
        dom::set_attr("#device", "data-preview", "true");
        self.host = HostStatus {
            model: "OnePlus 12".into(),
            android: "15".into(),
            soc_model: "Snapdragon 8 Gen 3".into(),
            display: "1440 × 3168".into(),
            kernel: "6.1.75-android14".into(),
            app_version: include_str!("../version").trim().into(),
            app_package: "dev.vzxen.stellarium".into(),
            battery: 78,
            profile: 2,
            refresh: 120,
            ..HostStatus::default()
        };
        self.tweaks.refresh = self.host.refresh.to_string();
        self.parity.toggles.insert("disableAutoMode".into(), true);
        self.render_host_identity();
        dom::set_text("#homeServiceChip", "12 GB RAM");
        dom::set_text("#homeBatterySub", "Discharging");
        dom::set_text("#settingsVersionCode", "Preview");
        dom::set_text("#settingsBuildDate", "Web preview");
        for (key, label) in [("kernel", "Preview"), ("alive", "Offline")] {
            for el in dom::qsa(&format!("[data-banner-el='{key}'] .chip")) {
                dom::set_text_el(&el, label);
            }
        }
        for ((cpu, temp), ram) in CPU.into_iter().zip(TEMP).zip(RAM) {
            self.telemetry_history
                .push(cpu as f64, temp as f64, Some(ram as f64));
        }
        self.render_preview();
    }

    pub fn next_preview_sample(&mut self) {
        let (base, heat) = match self.host.profile {
            1 => (42, 42),
            3 => (9, 32),
            _ => (17, 36),
        };
        let shift = |range: i32| (js_sys::Math::random() * range as f64) as i32;
        let mut cpu = base + shift(15);
        if cpu == self.host.cpu {
            cpu += 1;
        }
        self.telemetry_history.push(
            cpu as f64,
            (heat + shift(4)) as f64,
            Some((42 + shift(7)) as f64),
        );
        self.render_preview();
    }

    fn render_preview(&mut self) {
        let history = &self.telemetry_history;
        self.host.cpu = history.cpu.back().copied().unwrap_or_default() as i32;
        self.host.temperature = history.temp.back().copied().unwrap_or_default();
        self.host.ram_percent = history.ram.back().copied().unwrap_or_default() as i32;
        self.host.ram_used = self.host.ram_percent as f64 * 12.0 / 100.0;
        let profile = match self.host.profile {
            1 => "Performance",
            3 => "Eco",
            _ => "Balanced",
        };
        for el in dom::qsa("[data-banner-el='status'] .banner-status") {
            dom::set_text_el(&el, &format!("{profile} · Preview"));
        }
        self.render_monitor(false, "");
    }

    pub fn show_preview_info(&mut self) {
        let mut options = ModalOptions::new("Web preview");
        options.icon = "i-monitor".into();
        options.body = "This dashboard uses sample apps and readings from a simulated OnePlus 12. Change the profile or refresh the monitor to try another sample. Your phone’s settings stay unchanged.".into();
        options.confirm_label = "Got it".into();
        options.hide_cancel = true;
        self.open_modal(options);
    }
}
