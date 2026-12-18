# Stellar Archive — blueprint 6 + 26

Status: **terpasang di aplikasi** — 6 egg live aktif dan 26 concept tampil di
Stellar Archive sebagai kartu dengan demo preview. Implementasinya ada di
Rust/WASM:

- `src/catalog.json` — katalog 32 entri yang dimuat aplikasi.
- `src/eggs.rs` — trigger tap/long-press, sheet, render archive, demo/reset.
- `src/banner.rs` — night whisper dan whisper banner.
- `src/lib.rs` + `index.html` — delegasi event, target `data-egg` / `data-egg-press`, layar archive.
- `styles.css` — animasi dan gaya archive.

Dokumen ini adalah acuan rancangan awal; potongan JS di bawah tidak dipakai
aplikasi. `docs/stellar-archive-catalog.js` tetap disimpan sebagai referensi
data, sedangkan yang dimuat saat runtime adalah `src/catalog.json`.

---

## 1. Keputusan desain

- **6 egg live** tersebar di 4 permukaan utama: Home, Banner, Apps, About.
- **26 ide concept** hanya hidup di dalam Stellar Archive sebagai kartu + preview demo.
- Tujuan: ide tetap terdokumentasi, tapi UI harian tidak penuh trigger tersembunyi.
- Egg live tidak boleh mengubah setting nyata. Semua efek visual, toast, atau konten baca.
- Egg live tidak boleh merebut aksi utama tombol. Kalau benturan tidak bisa dihindari, pakai long-press + suppression, atau jangan dipromosikan.

### Prinsip teknis (jangan dilanggar)

1. **Satu delegated listener** untuk semua `data-egg` / `data-egg-press`. Jangan 32 listener.
2. **Tanpa timer per egg.** Hitungan tap memakai timestamp di satu objek. Long-press memakai maksimal satu timer aktif.
3. **Archive lazy.** Baru render saat pertama kali dibuka; rebuild hanya saat found-count atau mode demo berubah.
4. **Tanpa aset baru.** Semua efek CSS/SVG inline. Tidak ada gambar, font, atau audio tambahan.
5. **Satu animasi berjalan.** Kalau egg lain dipicu saat animasi masih jalan, selesaikan atau abaikan dengan rapi.
6. **Hormati reduced motion.** `state.appearance.reduceMotion` dan `prefers-reduced-motion` harus mematikan gerakan, bukan efeknya.
7. **Progress in-memory.** Ikut aturan prototype: reset saat reload. Kalau nanti butuh persist, pakai satu key `stellarium.eggs.v1`, jangan menambah storage lain.
8. **Jangan pakai angka ajaib berulang.** Simpan `TAP_COUNT`, `TAP_WINDOW`, `PRESS_MS` di satu konfigurasi.

---

## 2. Arsitektur yang disarankan

Catatan: aplikasi mengikuti bentuk yang sama dalam Rust (`EggState`,
`App::handle_egg_tap`, `App::start_egg_press`, `App::render_archive`), dengan
katalog dibaca dari `src/catalog.json`. Cuplikan JavaScript berikut adalah
rancangan awal dan disimpan sebagai referensi.

### 2.1 Data dan state

```js
const EGG_TAP = { count: 7, window: 3000 };
const EGG_PRESS = { ms: 700, moveTolerance: 10 };

const eggState = {
  found: new Set(),        // id egg yang sudah ditemukan
  taps: new Map(),         // id -> array timestamp
  archiveUnlocked: false,
  demo: false
};
```

Jangan simpan `found` di `state` utama kalau tidak perlu; cukup satu objek terpisah. Tapi sediakan `eggFound(id)` supaya archive dan toast memakai satu sumber.

### 2.2 Helper tap (tanpa timer)

```js
function eggTap(id, count = EGG_TAP.count, windowMs = EGG_TAP.window) {
  const now = Date.now();
  const list = (eggState.taps.get(id) || []).filter((t) => now - t < windowMs);
  list.push(now);
  eggState.taps.set(id, list);
  if (list.length < count) return false;
  eggState.taps.delete(id);
  return true;
}
```

Pemanggil cukup:

```js
if (eggTap('quiet-moon')) triggerQuietMoon();
```

### 2.3 Helper long-press (satu timer global)

```js
let eggPress = null; // { id, el, x, y, timer, fired }

function startEggPress(event, el, id) { /* pointerdown */ }
function moveEggPress(event) { /* batalkan jika geser > tolerance */ }
function endEggPress(event) { /* clearTimeout; jika fired, suppress click berikutnya */ }
```

Aturan:

- `pointerdown` → simpan posisi, mulai timer.
- `pointermove` → kalau geser > 10px, batalkan (biar scroll tidak memicu).
- `pointerup` / `pointercancel` / `pointerleave` → bersihkan.
- Setelah trigger, set flag `suppressNextClick` untuk elemen itu; handler klik utama membaca flag dan berhenti.
- Keyboard: `Shift+Enter` (atau long-press alternatif) hanya untuk egg yang aman. Jangan buat long-press satu-satunya jalan bagi pengguna keyboard.

### 2.4 Satu pintu masuk event

Di listener klik global yang sudah ada (dekat handler `[data-action]`):

```js
const eggEl = event.target.closest('[data-egg]');
if (eggEl) {
  // egg tap dulu, baru aksi normal
}
```

Untuk long-press, delegated `pointerdown` di `document`, lalu cari `closest('[data-egg-press]')`.
Jangan menaruh listener di setiap tombol.

### 2.5 Penanda ditemukan

```js
function markEggFound(id) {
  if (eggState.found.has(id)) return;
  eggState.found.add(id);
  updateArchiveBadge();
  if (activeScreen === 'archive') renderArchive();
  showToast(`Secret found · ${eggName(id)} (${eggState.found.size}/6)`, 'sparkles');
}
```

Toast ditemukan hanya untuk 6 egg live. Concept yang dibuka dari demo **tidak** menambah counter.

---

## 3. Enam egg live

### L01 — Quiet moon (`quiet-moon`)

- **Target:** `.top-head .eyebrow` di Home.
- **Perilaku sebelum egg:** teks statis “Stellarium”; tidak ada aksi.
- **Trigger:** 7 tap dalam 3 detik.
- **Efek:** titik `eyebrow-dot` membesar jadi crescent, ring pulse, lalu whisper “you knocked. it answered.”
- **Selesai:** `markEggFound('quiet-moon')` + kelas sementara `is-egg-found`.
- **A11y:** ubah `<p class="eyebrow">` menjadi `<button type="button" class="eyebrow">` dengan reset border/padding; `Enter`/`Space` dihitung satu tap.
- **Guard:** jangan pasang di `.avatar-btn` (itu navigasi ke More). Jangan ubah `#homeUserName`.
- **Reduced motion:** crescent statis + toast, tanpa pulse.
- **Effort:** S · **Phase:** 2.

### L02 — Observatory (`observatory`)

- **Target:** `#appSearch` + `renderApps()`.
- **Perilaku sebelum egg:** input memfilter `apps`; `#appEmpty` muncul kalau kosong.
- **Trigger:** query persis `moon` atau `observatory` (case-insensitive, trim).
- **Efek:** satu hasil tersembunyi di atas daftar: “Observatory · not installed · the sky is”. Klik membuka sheet `observatory`.
- **Isi sheet:** star map SVG sederhana, fase bulan hari ini, satu fakta acak dari 5 baris.
- **Selesai:** `markEggFound('observatory')` saat sheet dibuka.
- **Guard:** jangan mengubah array `apps`; sisipkan hasil di render, bukan di data. Pastikan `#appEmpty` tetap `hidden` saat hasil egg ada. Hapus hasil saat query berubah. Jangan aktif saat filter kategori menyembunyikan semua app — egg tetap boleh muncul sebagai hasil pencarian.
- **A11y:** hasil egg harus `<button>` di dalam list yang sama, bisa di-`Enter`.
- **Effort:** M · **Phase:** 2.

### L03 — Night whisper (`night-whisper`)

- **Target:** `#bannerWhisperLayer` + `showBannerWhisper()`.
- **Perilaku sebelum egg:** satu timer self-rescheduling 12–28 detik, memilih dari `BANNER_WHISPERS`, menghormati `state.appearance.reduceMotion`.
- **Trigger:** waktu lokal 00:00–00:02, 03:33–03:35, atau fase bulan penuh (iluminasi > 98%).
- **Efek:** baris khusus menggantikan whisper acak: “you're up late”, “3:33, make a wish”, “the moon is full tonight”.
- **Selesai:** `markEggFound('night-whisper')` saat baris khusus pertama muncul.
- **Guard:** hanya saat Home aktif dan `document.visibilityState === 'visible'`. Sekali per kondisi per sesi (`sessionFlags`). Jangan menambah timer baru; pakai jadwal yang sudah ada.
- **Fase bulan:** hitung dari `(Date.now() - Date.UTC(2000,0,6,18,14)) / 86400000 % 29.53058867`; iluminasi ≈ `(1 - cos(2π × phase / 29.53)) / 2`.
- **Effort:** M · **Phase:** 3.

### L04 — Stella tickle (`stella-tickle`)

- **Target:** `#screen-about .about-avatar`.
- **Perilaku sebelum egg:** statis.
- **Trigger:** 5 tap dalam 2,5 detik.
- **Efek:** avatar hop/squish, toast “Stella says hi.”, dan baris tersembunyi “made with moonlight” muncul di bawah versi.
- **Selesai:** `markEggFound('stella-tickle')`.
- **Guard:** jangan pakai `.maint-card .avatar` (itu A20, karakter berbeda). Jangan navigasi.
- **Reduced motion:** squash statis 300ms.
- **Effort:** S · **Phase:** 2.

### L05 — Wish star (`wish-star`)

- **Target:** `.hero-banner` di Home.
- **Perilaku sebelum egg:** tap/Enter membuka `#bannerMenuLayer`.
- **Trigger:** long-press 650ms, hanya 21:00–04:00 waktu lokal (bukan tema banner—tema bisa dikunci).
- **Efek:** shooting star melintas di banner + toast “wish received · look up”.
- **Selesai:** `markEggFound('wish-star')`.
- **Guard:** setelah long-press, klik berikutnya **tidak boleh** membuka banner menu. Batalkan saat pointer bergeser > 10px, `pointercancel`, atau `pointerleave`. Jangan pasang di tombol Power.
- **Keyboard:** `Shift+Enter` pada banner memicu efek yang sama.
- **Reduced motion:** bintang statis + toast.
- **Effort:** M · **Phase:** 3.

### L06 — Stellar Archive (`stellar-archive`)

- **Target:** `#screen-about .about-version`.
- **Perilaku sebelum egg:** teks statis “Version 5.7.1 (2829-…-MoonShot-Beta)”.
- **Trigger:** 7 tap dalam 3 detik.
- **Efek:** buka `#screen-archive`, catat secret `stellar-archive`, dan tampilkan toast unlock. Row “Stellar Archive” di About selalu terlihat dan bisa membuka archive langsung dengan satu tap.
- **Selesai:** `markEggFound('stellar-archive')` + `eggState.archiveUnlocked = true`.
- **Guard:** ini egg meta. Setelah terbuka, 7 tap lagi tetap membuka archive (bukan toast “sudah terbuka” yang membingungkan). Kalau user menekan row archive, satu tap cukup.
- **A11y:** jadikan versi sebuah `<button class="about-version">` dengan `aria-label="Version details"`; `Enter`/`Space` dihitung tap.
- **Effort:** M · **Phase:** 1.

---

## 4. Stellar Archive (layar)

### 4.1 Unlock

- Row di About, section **Extras** (di atas Fork maintainer), selalu tampil:
  `Stellar Archive` · sub “6 live secrets hidden in the app, with hints for every one.” · hitungan `0/6`.
- `go('archive')` tersedia langsung; `render_archive()` membangun kedua grid saat layar dibuka.
- Tombol back dari archive kembali ke About (`parentScreen.archive = 'about'`).
- 7 tap pada `#aboutVersion` tetap menjadi jalan unlock: menandai secret
  `stellar-archive`, menampilkan toast “Stellar Archive unlocked · 6 secrets live here”,
  dan membuka archive. 7 tap berikutnya membuka archive tanpa toast unlock lagi.

### 4.2 Struktur layar

```html
<section class="screen is-detail" id="screen-archive" data-screen="archive" aria-label="Stellar Archive">
  <div class="detail-bar">
    <button class="icon-btn" data-back aria-label="Back to About">…</button>
    <div class="detail-titles"><h1>Stellar Archive</h1></div>
    <div class="detail-actions"><span class="chip chip-accent" id="archiveCount">0/6</span></div>
  </div>
  <div class="page-body detail-body">
    <p class="archive-lead">Some things are found, not installed.</p>
    <div class="archive-progress">…</div>
    <div class="section-head"><h2>Live secrets</h2></div>
    <div class="archive-grid" id="archiveLiveGrid"></div>
    <div class="section-head"><h2>Concept shelf</h2></div>
    <div class="archive-grid" id="archiveConceptGrid"></div>
    <div class="archive-foot">…Demo mode + reset…</div>
  </div>
</section>
```

### 4.3 Kartu

- **Live, locked:** chip `Hidden`, kode (`L01`), nama, permukaan (“Home brand mark”), hint, status “Still out there”.
- **Live, found:** chip `Found`, kode, nama, permukaan, baris `found`, status “Found in this session” (in-memory).
- **Concept:** chip `Concept`, kode (`A01`), nama, permukaan, trigger, tombol **Preview** (hanya terlihat saat Demo mode aktif).
- **Preview:** membuka sheet dengan kicker `Concept <kode>` dan sub “Demo · not wired”, menjelaskan trigger asli + mock efek. Tidak menambah `found`.

### 4.4 Demo mode dan reset

- Toggle “Demo mode” di Archive tools: menampilkan tombol Preview di semua kartu concept dan toast “Demo mode · concept previews unlocked” / “Demo mode off”.
- “Reset progress” (`#archiveResetRow`) hanya tampil saat demo mode aktif; membuka modal konfirmasi, lalu mengosongkan `found`, flag whisper, dan demo. Kalau archive sudah pernah di-unlock, `stellar-archive` dipertahankan di `found` supaya tidak mentok.
- Progress disimpan in-memory untuk sesi itu saja; footer archive menyatakannya (“Progress lives in this session only. Nothing here changes device settings.”).
- Tidak ada “Show all easter eggs” di Settings; archive dibuka lewat row About.

### 4.5 Performa

- Render archive sekali saat pertama dibuka.
- Simpan node kartu di fragment; jangan re-render seluruh grid saat satu egg ditemukan—cukup update kartu terkait dan counter.
- Tidak ada animasi loop di archive. Efek hanya saat kartu di-preview.

---

## 5. Peta tombol — 26 concept

Kolom **Aksi normal** penting: egg tidak boleh merusak perilaku ini.

### Home

| Kode | Nama | Target | Aksi normal | Trigger egg | Guard |
|---|---|---|---|---|---|
| A01 | Echo greeting | `.head-title` | statis | tap 3x | jangan ubah nama user; revert 2 dtk |
| A02 | Tab wave | `.tab-item.is-active` | pindah tab | tap tab aktif 5x | navigasi tetap jalan |
| A03 | Update patch notes | `#updateCard` | buka modal update | long-press 800ms | suppress click; tetap benar setelah update terpasang |
| A04 | Lunar clock | `#statusTime` | statis (status bar `aria-hidden`) | tap 3x | perlu restrukturisasi aksesibilitas dulu |

### Banner

| Kode | Nama | Target | Aksi normal | Trigger egg | Guard |
|---|---|---|---|---|---|
| A05 | Kernel log | `[data-banner-el="alive"] .chip` | buka banner menu | long-press 700ms | suppress banner menu; modal monospace |
| A06 | Beta constellation | `[data-banner-el="beta"] .banner-beta` | buka banner menu | tap 3x | `stopPropagation`; overlay SVG |
| A07 | Moon label | `#bannerCustomInput` | input label | tambah label “moon” | jangan blokir Add; sekali per label |
| A08 | Photo orbit | `#screen-home .banner-photo` | background | drag melingkar 3x | gesture mahal; tunda |
| A09 | Theme eclipse | `[data-banner-theme-choice]` | ganti tema | 4 tema dalam 2 dtk | jangan ubah pilihan akhir user |

### Apps

| Kode | Nama | Target | Aksi normal | Trigger egg | Guard |
|---|---|---|---|---|---|
| A10 | Lost in space | `#appSearch` | filter app | cari “404” | hasil tersembunyi; `#appEmpty` tetap benar |
| A11 | The Answer | `#appSearch` | filter app | cari “42” persis | exact match |
| A12 | Icon jiggle | `.app-row .app-icon` | buka app | long-press 600ms | suppress row click; tap luar berhenti |
| A13 | Stella app | `#appList` | daftar app | muncul setelah 3 egg found | butuh gate; demo 10 dtk |
| A14 | Hello, human | `#appSearch` | filter app | cari “hello” | respons inline, bukan hasil app |

### Performance / Tweaks

| Kode | Nama | Target | Aksi normal | Trigger egg | Guard |
|---|---|---|---|---|---|
| A15 | Supernova boost | `[data-toggle="boost"]` | toggle boost | off/on 3x dalam 2 dtk | visual saja; state boost tidak diubah |
| A16 | Thermal campfire | `.telemetry .metric:nth-child(2)` | statis | tap 3x | jangan ubah angka telemetri |
| A17 | Governor zodiac | `#screen-governor .detail-titles h1` | statis | long-press 600ms | copy saja; governor tidak berubah |
| A18 | GPU constellation | `[data-choice="gpuPowerCap"]` | buka sheet pilihan | long-press 700ms | suppress sheet; plot OPP |
| A19 | Battery moon | `.status-battery` | statis (`aria-hidden`) | tap 3x | perlu aksesibilitas dulu |

### About / Meta

| Kode | Nama | Target | Aksi normal | Trigger egg | Guard |
|---|---|---|---|---|---|
| A20 | Maintainer's cat | `.maint-card .avatar` | statis | tap 3x | beda dari L04; jangan tertukar |
| A21 | Star confetti | `.social-btn` | toast sosial | tap 3x | link/toast tetap jalan |
| A22 | Credits star | `#screen-about` (scroll) | scroll | sampai bawah | sekali per sesi; `.screen` yang scroll, bukan `.detail-body` |
| A23 | Reboot to the Moon | `[data-power="reboot"]` | toast reboot | long-press 800ms | suppress toast normal; tutup menu |
| A24 | Sleeping moon | `[data-action="power"]` | buka power menu | long-press 800ms | suppress power menu |
| A25 | Changelog from the Moon | `[data-action="changelog"]` | buka changelog | long-press 700ms | tambah entri, jangan ganti isi |
| A26 | Moon notification | `#toast` | toast | 00:00 atau setelah 3 sesi | konten-heavy; tunda |

### Catatan per concept

- **A01** hanya mengubah tampilan `.head-title` sementara; `#homeGreeting` dan `#homeUserName` tetap.
- **A02** aman karena tab aktif sudah tujuan yang sama; jangan pasang di tab non-aktif.
- **A03** setelah update terpasang, kartu berubah jadi “You're up to date”; long-press tetap boleh menampilkan patch notes palsu.
- **A04/A19** berada di `.statusbar[aria-hidden="true"]`. Kalau dipromosikan, status bar harus punya tombol nyata dan label; jangan hanya `div`.
- **A05/A06** adalah anak `.hero-banner` yang punya `data-action="banner-menu"`. Wajib `stopPropagation` atau suppression.
- **A08** bertabrakan dengan drag banner dan tap menu; butuh desain gesture khusus. Jangan dipromosikan sebelum ada waktu.
- **A09** hanya overlay; tema yang dipilih user tetap yang terakhir.
- **A12** harus membatalkan `openApp` pada click setelah long-press.
- **A13** bergantung pada `eggState.found.size >= 3`; jangan render sebelum itu.
- **A15** hanya kelas visual; jangan memanggil jalur toggle dua kali.
- **A17** jangan menyentuh `state.governor`.
- **A18** jangan memanggil sheet `gpuPowerCap` setelah long-press.
- **A22** `#screen-about` adalah scroll container (`.screen { overflow-y: auto }`), bukan `.detail-body`.
- **A23/A24** berada di alur daya; long-press harus benar-benar menahan aksi normal.
- **A26** pakai `showToast` yang ada, bukan notification API.

---

## 6. Urutan implementasi

Phase 0–2 dan 4 sudah terpasang; item QA manual yang belum dicakup otomasi
dibiarkan tidak dicentang.

### Phase 0 — fondasi

- [x] Tambah `data-egg` / `data-egg-press` ke target.
- [x] Tambah state egg, helper tap, `mark_egg_found`, dan nama dari katalog (`EggState` di `state.rs`, helper di `eggs.rs`).
- [x] Tambah satu delegasi `pointerdown/move/up` untuk long-press.
- [x] Tambah `@media (prefers-reduced-motion: reduce)` untuk kelas egg.
- [x] Tidak ada `setInterval` baru (hanya `Timeout` yang sudah ada).

### Phase 1 — archive (L06)

- [x] Row Extras di About (selalu tampil, membuka archive langsung).
- [x] `#screen-archive` + back ke About.
- [x] Render live + concept grid dari `src/catalog.json`.
- [x] Counter, demo toggle, reset.
- [x] Unlock 7 tap di `.about-version`.
- [ ] QA manual: Escape, focus return, search `Ctrl+K` tidak bocor (back dan alur buka/unlock dicakup `verify_prefs.mjs`).

### Phase 2 — egg mudah

- [x] L01 Quiet moon.
- [x] L04 Stella tickle.
- [x] L02 Observatory.
- [ ] Cek manual accidental tap: 7 tap pada eyebrow tidak memicu navigasi; 5 tap avatar tidak membuka apa pun.

### Phase 3 — ambient & gesture

- [x] L03 Night whisper (tanpa timer baru).
- [x] L05 Wish star (suppress banner menu).
- [ ] Tes manual reduced motion, pointer cancel, scroll di banner, keyboard.

### Phase 4 — concept

- [x] Preview A01–A26 dari archive (mock saja).
- [ ] Promosikan concept hanya kalau guard di tabel sudah teruji.
- [x] Jumlah live tetap 6.

---

## 7. QA checklist

**Interaksi**

- [ ] 6 egg live bisa dipicu, dan tidak ada yang memicu aksi normal yang salah.
- [ ] Long-press tidak memicu klik setelahnya (banner, update, boost, power, GPU, app row).
- [ ] Tap cepat berulang tidak meninggalkan state setengah jadi.
- [ ] Egg tidak muncul saat layar lain aktif.
- [ ] Setelah reload, progress kembali 0 (atau konsisten kalau nanti dipersist).

**Keyboard & screen reader**

- [ ] Semua target egg bisa difokus dengan `Tab`.
- [ ] `Enter`/`Space` bekerja pada target yang berupa tombol.
- [ ] Long-press punya alternatif keyboard.
- [ ] Fokus kembali ke pemicu setelah modal/sheet ditutup.
- [ ] `aria-live` toast tidak menumpuk; satu pesan per trigger.

**Reduced motion**

- [ ] Tidak ada animasi loop saat `reduceMotion` aktif.
- [ ] Semua efek tetap punya representasi statis.
- [ ] Whisper tetap terbaca, hanya tanpa gerak.

**Visual**

- [ ] 4 tema banner: egg tidak merusak kontras.
- [ ] Light/dark theme: archive grid terbaca.
- [ ] 320px–desktop: archive tidak overflow horizontal.
- [ ] Egg di banner tidak menutupi status “Balanced”.

**Regresi**

- [ ] Banner tap masih membuka menu.
- [ ] Update card masih membuka modal update.
- [ ] Search app masih menampilkan `#appEmpty` dengan benar.
- [ ] Boost, GPU cap, power menu, social, changelog masih berfungsi.
- [ ] `cargo test --lib` dan harness browser (`verify_prefs.mjs`) bersih; tidak ada ID ganda.

---

## 8. Copy bank

**Archive**

- Lead: “Some things are found, not installed.”
- Locked hint: “Kept somewhere between the stars.”
- Found: “Found · {date}” (opsional)
- Unlock toast: “Stellar Archive unlocked · 6 secrets live here”
- Counter: `{found}/6 live · 26 on the shelf`
- Demo label: “Demo · not wired”
- Reset: “Reset egg progress? Found secrets will be hidden again.”

**Whisper**

- 00:00 — “you're up late”
- 03:33 — “3:33, make a wish”
- Full moon — “the moon is full tonight”
- Quiet moon — “you knocked. it answered.”
- Wish — “wish received · look up”

**Toast**

- `Secret found · Quiet moon (1/6)`
- `Stella says hi.`
- `wish received · look up`
- `hello, human.`

---

## 9. Jangan diubah

- Tap utama `.hero-banner` → `#bannerMenuLayer`.
- `#updateCard` → `showUpdateModal()`.
- `#appSearch` → `renderApps()` dan `#appEmpty`.
- `[data-toggle="boost"]` → state boost.
- `[data-choice="gpuPowerCap"]` → choice sheet.
- `[data-action="power"]` → power menu; `[data-power="reboot"]` → toast.
- `.social-btn` → toast sosial.
- `[data-action="changelog"]` → `showChangelog()`.
- Banner theme, typography, dan whisper scheduler yang sudah ada.

Kalau sebuah egg memaksa salah satu di atas berubah, egg itu belum siap dipromosikan.

---

## 10. Saat mulai coding

1. Buka `src/catalog.json`; pilih egg berdasarkan `phase`.
2. Cek `selector` di `index.html`; kalau markup berubah, update katalog **dan** dokumen ini.
3. Tambah `data-egg="<id>"` (atau `data-egg-press`) ke target.
4. Tambah handler di `eggs.rs` / delegasi event yang sudah ada; jangan bikin listener baru per tombol.
5. Tambah CSS di blok egg, bukan menyebar.
6. Update `status` di `src/catalog.json`: `spec` → `partial` → `done`.
7. Jalankan QA checklist di atas sebelum menaikkan counter live.
