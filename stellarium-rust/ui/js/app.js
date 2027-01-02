// The Rust application owns navigation, controls and device state. Offer a
// recovery path even if the browser fails to fetch or initialize the WASM.
(() => {
  const root = document.documentElement;
  const startup = document.querySelector(".startup");
  const retry = startup.querySelector("a");
  retry.href = location.href;
  const timer = setTimeout(() => {
    if (root.classList.contains("rust-ready")) return;
    startup.querySelector("span").textContent = "Stellarium is taking longer than usual to load. Check your connection or retry.";
    retry.hidden = false;
  }, 12000);
  const ready = () => {
    if (!root.classList.contains("rust-ready")) return;
    clearTimeout(timer);
    observer.disconnect();
    for (const screen of document.querySelectorAll("[data-screen]")) {
      screen.dataset.aiId ||= screen.dataset.screen;
    }
  };
  const observer = new MutationObserver(ready);
  observer.observe(root, { attributes: true, attributeFilter: ["class"] });
  ready();
})();

// Battery & charging health panel on the Bypass Charging screen.
(() => {
  const host = window.StellariumHost;
  if (!host || typeof host.chargeState !== "function") return;
  const $ = (id) => document.getElementById(id);
  const fmtDur = (sec) => {
    sec = Math.max(0, Math.round(sec || 0));
    const h = Math.floor(sec / 3600), m = Math.floor((sec % 3600) / 60);
    if (h > 0) return `${h}h ${m}m`;
    if (m > 0) return `${m}m ${sec % 60}s`;
    return `${sec}s`;
  };
  const fmtTime = (ts) => {
    if (!ts) return "";
    const d = new Date(ts * 1000);
    return d.toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
  };
  let last = null;
  let timer = null;

  const save = (key, value) => {
    try { host.setConfig(key, String(value)); } catch (_) {}
    setTimeout(refresh, 600);
  };

  const renderCurve = (curve) => {
    const watt = $("chargeWattLine"), temp = $("chargeTempLine"), meta = $("chargeCurveMeta");
    if (!watt || !temp) return;
    if (!Array.isArray(curve) || curve.length < 2) {
      watt.setAttribute("points", ""); temp.setAttribute("points", "");
      if (meta) meta.textContent = "No curve yet";
      return;
    }
    const W = 320, H = 120, P = 6;
    const maxW = Math.max(1, ...curve.map((r) => Number(r[4]) || 0));
    const temps = curve.map((r) => Number(r[5]) || 0).filter((t) => t > 0);
    const minT = temps.length ? Math.min(...temps) : 20;
    const maxT = temps.length ? Math.max(...temps) : 45;
    const tRange = Math.max(1, maxT - minT);
    const ptsW = [], ptsT = [];
    curve.forEach((r, i) => {
      const x = P + (i / (curve.length - 1)) * (W - P * 2);
      const wv = Number(r[4]) || 0;
      const tv = Number(r[5]) || 0;
      ptsW.push(`${x.toFixed(1)},${(H - P - (wv / maxW) * (H - P * 2)).toFixed(1)}`);
      if (tv > 0) ptsT.push(`${x.toFixed(1)},${(H - P - ((tv - minT) / tRange) * (H - P * 2)).toFixed(1)}`);
    });
    watt.setAttribute("points", ptsW.join(" "));
    temp.setAttribute("points", ptsT.join(" "));
    const lastRow = curve[curve.length - 1];
    if (meta) meta.textContent = `${lastRow[1]}% · ${Number(lastRow[4]).toFixed(1)} W · ${Number(lastRow[5]).toFixed(1)} °C`;
  };

  const renderHistory = (history) => {
    const box = $("chargeHistoryList"), count = $("chargeSessionCount");
    if (!box) return;
    box.textContent = "";
    if (!Array.isArray(history) || history.length === 0) {
      const row = document.createElement("div"); row.className = "row";
      const main = document.createElement("span"); main.className = "row-main";
      const sub = document.createElement("span"); sub.className = "row-sub"; sub.textContent = "No charging sessions recorded yet.";
      main.appendChild(sub); row.appendChild(main); box.appendChild(row);
      if (count) count.textContent = "";
      return;
    }
    if (count) count.textContent = `${history.length} saved`;
    history.slice(0, 10).forEach((s) => {
      const row = document.createElement("div"); row.className = "row";
      const main = document.createElement("span"); main.className = "row-main";
      const title = document.createElement("span"); title.className = "row-title";
      title.textContent = `${s.from_pct}% → ${s.to_pct}%`;
      const sub = document.createElement("span"); sub.className = "row-sub";
      sub.textContent = `${fmtDur(s.duration_s)} · avg ${Number(s.avg_w || 0).toFixed(1)} W · max ${Number(s.max_w || 0).toFixed(1)} W · ${Number(s.max_temp_c || 0).toFixed(1)} °C · ${fmtTime(s.start)}`;
      main.appendChild(title); main.appendChild(sub); row.appendChild(main); box.appendChild(row);
    });
  };

  const renderEco = (eco) => {
    const title = $("batteryEcoTitle"), sub = $("batteryEcoSub");
    if (!title || !sub) return;
    const days = (eco && eco.days) || {};
    const now = new Date();
    const key = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
    const todaySec = Number(days[key] || 0);
    const totalSec = Object.values(days).reduce((a, b) => a + (Number(b) || 0), 0);
    const saved = Number(eco && eco.saved_mah || 0);
    title.textContent = `Battery Saver today: ${fmtDur(todaySec)}`;
    sub.textContent = `7-day total ${fmtDur(totalSec)} · estimated saved ${saved.toFixed(0)} mAh (Eco ≈ 250 mA lower draw)`;
  };

  const render = (s) => {
    if (!s || typeof s !== "object") return;
    last = s;
    const avail = s.available !== false;
    const note = $("batteryUnavailable"), live = $("batteryLiveGroup"), healthTitle = $("batteryHealthTitle");
    if (note) note.hidden = avail;
    if (live) live.style.display = avail ? "" : "none";
    if (healthTitle && !avail) { healthTitle.textContent = "Battery health unavailable"; }
    const updated = $("batteryUpdated");
    if (updated) updated.textContent = "Updated " + new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

    if (avail) {
      const t = $("batteryLiveTitle"), sub = $("batteryLiveSub"), chip = $("batteryStatusChip");
      if (t) t.textContent = `Battery ${s.percent}%`;
      if (sub) sub.textContent = `${s.status || "—"} · ${s.voltage_mv} mV · ${s.current_ma} mA · ${Number(s.watt || 0).toFixed(2)} W · ${Number(s.temp_c || 0).toFixed(1)} °C`;
      if (chip) chip.textContent = s.charging ? "Charging" : (s.status || "—");
    }
    const h = s.health_data || {};
    const hasSoh = h.soh_pct !== undefined && h.soh_pct !== null;
    const cycles = h.cycle_count !== undefined ? h.cycle_count : s.cycle_count;
    if (healthTitle) {
      healthTitle.textContent = avail
        ? `Health: ${hasSoh ? Number(h.soh_pct).toFixed(1) + "%" : "Unavailable"}${cycles >= 0 ? " · " + cycles + " cycles" : ""}`
        : "Battery health unavailable";
    }
    const hSub = $("batteryHealthSub");
    if (hSub) {
      const parts = [];
      if (h.max_temp_c !== undefined) parts.push(`Max temp ${Number(h.max_temp_c).toFixed(1)} °C`);
      if (s.charge_full > 0) parts.push(`Full ${Math.round(s.charge_full)} / design ${Math.round(s.charge_full_design || 0)}`);
      if (s.health) parts.push(`Health ${s.health}`);
      hSub.textContent = parts.length ? parts.join(" · ") : "Cycle count and charge capacity are not exposed by this kernel";
    }
    renderEco(s.eco || {});
    renderCurve(s.curve || []);
    renderHistory(s.history || []);

    const toggle = $("chargeHoldToggle");
    if (toggle) toggle.setAttribute("aria-checked", s.schedule_enabled ? "true" : "false");
    const level = $("chargeHoldLevel"), levelVal = $("chargeHoldLevelValue");
    if (level && document.activeElement !== level) level.value = String(s.hold_level || 80);
    if (levelVal) levelVal.textContent = `${s.hold_level || 80}%`;
    const until = $("chargeHoldUntil");
    if (until && document.activeElement !== until) until.value = s.hold_until || "06:00";
    const holdState = $("chargeHoldState");
    if (holdState) holdState.textContent = s.schedule_enabled
      ? `Active — holding at ${s.hold_level}% until ${s.hold_until} (after that charging resumes until unplugged).`
      : "Schedule off. Turn on to hold at the chosen level until the target time.";
    const alerts = $("batteryAlertsToggle");
    if (alerts) alerts.setAttribute("aria-checked", s.alerts_enabled !== false ? "true" : "false");
    const temp = $("batteryAlertTemp"), tempVal = $("batteryAlertTempValue");
    if (temp && document.activeElement !== temp) temp.value = String(s.alert_temp || 45);
    if (tempVal) tempVal.textContent = `${s.alert_temp || 45} °C`;
  };

  function refresh() {
    try {
      const raw = host.chargeState();
      if (raw) render(JSON.parse(raw));
    } catch (_) {}
  }

  const wire = () => {
    const toggle = $("chargeHoldToggle");
    if (toggle) toggle.addEventListener("click", () => {
      const next = toggle.getAttribute("aria-checked") !== "true";
      toggle.setAttribute("aria-checked", next ? "true" : "false");
      save("charge_hold_enabled", next);
    });
    const level = $("chargeHoldLevel"), levelVal = $("chargeHoldLevelValue");
    if (level) {
      level.addEventListener("input", () => { if (levelVal) levelVal.textContent = `${level.value}%`; });
      level.addEventListener("change", () => save("charge_hold_level", level.value));
    }
    const until = $("chargeHoldUntil");
    if (until) until.addEventListener("change", () => { if (/^\d{2}:\d{2}$/.test(until.value)) save("charge_hold_until", until.value); });
    const alerts = $("batteryAlertsToggle");
    if (alerts) alerts.addEventListener("click", () => {
      const next = alerts.getAttribute("aria-checked") !== "true";
      alerts.setAttribute("aria-checked", next ? "true" : "false");
      save("battery_alerts", next);
    });
    const temp = $("batteryAlertTemp"), tempVal = $("batteryAlertTempValue");
    if (temp) {
      temp.addEventListener("input", () => { if (tempVal) tempVal.textContent = `${temp.value} °C`; });
      temp.addEventListener("change", () => save("battery_alert_temp", temp.value));
    }
  };

  const startPolling = () => {
    if (timer) return;
    refresh();
    timer = setInterval(refresh, 10000);
  };
  const stopPolling = () => {
    if (timer) { clearInterval(timer); timer = null; }
  };

  wire();
  const screen = $("screen-bypass");
  if (screen) {
    const onActive = () => screen.classList.contains("is-active") ? startPolling() : stopPolling();
    new MutationObserver(onActive).observe(screen, { attributes: true, attributeFilter: ["class"] });
    onActive();
  }
})();

// Scheduled backups and selective restore.
(() => {
  const host = window.StellariumHost;
  if (!host || typeof host.backupList !== "function") return;
  const $ = (id) => document.getElementById(id);
  const esc = (value) => String(value == null ? "" : value).replace(/[&<>"']/g, (c) => ({"&":"&amp;","<":"&lt;",">":"&gt;","\"":"&quot;","'":"&#39;"}[c]));
  const fmtTs = (ts) => {
    if (!ts) return "—";
    const d = new Date(ts * 1000);
    return d.toLocaleString([], { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });
  };
  const fmtBytes = (n) => {
    n = Number(n) || 0;
    if (n > 1048576) return (n / 1048576).toFixed(2) + " MB";
    if (n > 1024) return (n / 1024).toFixed(1) + " KB";
    return n + " B";
  };
  const toast = (message) => {
    try {
      if (typeof window.stellariumToast === "function") window.stellariumToast(message);
    } catch (_) {}
  };
  let selected = "";
  let lastPreviewSections = "";

  const parse = (raw, fallback) => {
    try { return JSON.parse(raw); } catch (_) { return fallback; }
  };
  const sections = () => Array.from(document.querySelectorAll("[data-backup-section]:checked"))
    .map((box) => box.getAttribute("data-backup-section")).filter(Boolean).join(",");

  const renderResult = (box, data, applied) => {
    if (!box) return;
    if (!data || !data.ok) {
      box.hidden = false;
      box.textContent = (data && data.error) || "Restore failed";
      return;
    }
    const changes = Array.isArray(data.changes) ? data.changes : [];
    const skipped = Array.isArray(data.skipped) ? data.skipped : [];
    const head = applied
      ? `Restored ${data.file} · ${changes.length} key(s) changed`
      : `Preview ${data.file} · ${changes.length} key(s) would change`;
    const rows = changes.slice(0, 80).map((c) => {
      const before = typeof c.before === "object" ? JSON.stringify(c.before) : c.before;
      const after = typeof c.after === "object" ? JSON.stringify(c.after) : c.after;
      return `<li><b>${esc(c.key)}</b>: ${esc(before)} &rarr; ${esc(after)}</li>`;
    }).join("");
    const autoNote = data.automation_requested
      ? `<p>${data.automation_available ? (applied ? "Automation rules restored." : "Automation rules will be restored.") : "No automation rules in this backup."}</p>`
      : "";
    const skippedNote = skipped.length ? `<p>Skipped invalid keys: ${esc(skipped.join(", "))}</p>` : "";
    box.hidden = false;
    box.innerHTML = `<p>${esc(head)}</p>${autoNote}${rows ? `<ul class="safety-preview-list">${rows}</ul>` : "<p>No config keys differ for the selected sections.</p>"}${skippedNote}`;
  };

  const load = () => {
    let list = [];
    try { list = parse(host.backupList(), []); } catch (_) { list = []; }
    if (!Array.isArray(list)) list = [];
    const box = $("backupList");
    const summary = $("backupSummary");
    if (summary) summary.textContent = list.length ? `${list.length} backup(s) stored · newest first` : "No backups yet. Tap Back up now.";
    if (!box) return;
    if (!list.length) {
      box.innerHTML = '<p class="safety-doctor-empty">No backups yet. Daily backup creates the first one automatically.</p>';
      return;
    }
    box.innerHTML = list.map((item) => {
      const file = String(item.file || "");
      const active = file === selected ? " style=\"background:var(--surface-3);color:var(--accent-text)\"" : "";
      const detail = `${fmtTs(item.ts)} · ${fmtBytes(item.size)} · ${item.config_keys || 0} config keys` + (item.has_automation ? " · automation" : "") + (item.manual ? " · manual" : " · auto");
      return `<button class="row" type="button" data-backup-file="${esc(file)}"${active}><span class="row-main"><span class="row-title">${esc(file)}</span><span class="row-sub">${esc(detail)}</span></span><span class="row-tail">Select</span></button>`;
    }).join("");
  };

  const selectFile = (file) => {
    selected = file;
    lastPreviewSections = "";
    const section = $("backupRestoreSection"), label = $("backupSelectedLabel"), result = $("backupRestoreResult"), apply = $("backupApplyBtn");
    if (section) section.hidden = false;
    if (label) label.textContent = `Selected: ${file}`;
    if (result) { result.hidden = true; result.innerHTML = ""; }
    if (apply) apply.disabled = true;
    load();
  };

  const preview = () => {
    if (!selected) { toast("Select a backup first"); return; }
    const picked = sections();
    if (!picked) { toast("Pick at least one section"); return; }
    let data = null;
    try { data = parse(host.backupRestore(selected, picked, true), null); } catch (_) {}
    renderResult($("backupRestoreResult"), data, false);
    const ok = data && data.ok;
    lastPreviewSections = ok ? picked : "";
    const apply = $("backupApplyBtn");
    if (apply) apply.disabled = !ok;
  };

  const apply = () => {
    if (!selected) { toast("Select a backup first"); return; }
    const picked = sections();
    if (!picked) { toast("Pick at least one section"); return; }
    if (picked !== lastPreviewSections) { toast("Preview this selection first"); return; }
    let data = null;
    try { data = parse(host.backupRestore(selected, picked, false), null); } catch (_) {}
    renderResult($("backupRestoreResult"), data, true);
    if (data && data.ok) {
      toast(`Backup restored · ${(data.changes || []).length} key(s)`);
      lastPreviewSections = "";
      const btn = $("backupApplyBtn");
      if (btn) btn.disabled = true;
    }
  };

  document.addEventListener("click", (event) => {
    const target = event.target instanceof Element ? event.target : null;
    if (!target) return;
    if (target.closest('[data-action="backup-open"]')) {
      setTimeout(load, 80);
      return;
    }
    const pick = target.closest("[data-backup-file]");
    if (pick) {
      selectFile(pick.getAttribute("data-backup-file") || "");
      return;
    }
    if (target.closest("#backupRefreshBtn")) { load(); return; }
    if (target.closest("#backupNowBtn")) {
      let data = null;
      try { data = parse(host.backupCreate(), null); } catch (_) {}
      if (data && data.ok) {
        toast(`Backup created · ${data.file || ""}`);
        load();
      } else {
        toast((data && data.error) || "Backup failed");
      }
      return;
    }
    if (target.closest("#backupPreviewBtn")) { preview(); return; }
    if (target.closest("#backupApplyBtn")) { apply(); return; }
  });
  document.addEventListener("change", (event) => {
    const target = event.target instanceof Element ? event.target : null;
    if (target && target.matches("[data-backup-section]")) {
      lastPreviewSections = "";
      const applyBtn = $("backupApplyBtn");
      if (applyBtn) applyBtn.disabled = true;
    }
  });
})();

// Compact monitor readings and theme-color follow the rendered device theme.
(() => {
  const device = document.querySelector("#device");
  const compact = document.querySelector("#compactMonitor");
  const readings = document.querySelector("#monitorReadings");
  if (compact && readings) {
    const key = "stellarium.compact";
    const showCompact = (enabled) => {
      compact.setAttribute("aria-pressed", String(enabled));
      readings.classList.toggle("compact", enabled);
    };
    try { showCompact(localStorage.getItem(key) === "true"); } catch { /* Session only. */ }
    compact.addEventListener("click", () => {
      const enabled = !readings.classList.contains("compact");
      showCompact(enabled);
      try { localStorage.setItem(key, String(enabled)); } catch { /* Session only. */ }
    });
  }
  if (device) {
    const meta = document.querySelector('meta[name="theme-color"]');
    const updateTheme = () => {
      if (!meta) return;
      const value = getComputedStyle(device).getPropertyValue("--bg").trim();
      if (value) meta.content = value;
    };
    new MutationObserver(updateTheme).observe(device, { attributes: true, attributeFilter: ["data-theme"] });
    updateTheme();
  }
})();
