# Panduan fitur Stellarium

Stellarium mengatur profil dan konfigurasi mesin AZenith dari aplikasi Android. Panduan ini menjelaskan kontrol yang ada di source Stellarium 5.7.1, diperiksa pada commit `13c29917`. Nama menu dipertahankan dalam bahasa Inggris agar cocok dengan aplikasi.

Situs [Stellarium](https://vzxen.github.io/Stellarium/) adalah pratinjau antarmuka. Mengganti profil di situs tidak mengubah CPU, pengisian daya, atau konfigurasi ponsel yang membukanya.

## Daftar isi

- [Syarat dan status dukungan](#syarat-dan-status-dukungan)
- [Mulai dari mana](#mulai-dari-mana)
- [Home dan profil](#home-dan-profil)
- [Apps dan pengaturan per aplikasi](#apps-dan-pengaturan-per-aplikasi)
- [Tweaks](#tweaks)
- [Governor dan FPSGO](#governor-dan-fpsgo)
- [Preferences](#preferences)
- [Advanced dan System tweaks](#advanced-dan-system-tweaks)
- [Bypass Charging dan baterai](#bypass-charging-dan-baterai)
- [Warna layar](#warna-layar)
- [Game Space dan Experimental](#game-space-dan-experimental)
- [Automation](#automation)
- [Recorder dan Session history](#recorder-dan-session-history)
- [Backup dan berbagi preset](#backup-dan-berbagi-preset)
- [Safety dan recovery](#safety-dan-recovery)
- [Personalisasi dan Banner studio](#personalisasi-dan-banner-studio)
- [Integrasi Android dan pemeliharaan](#integrasi-android-dan-pemeliharaan)
- [About dan Stellar Archive](#about-dan-stellar-archive)
- [Batas fitur dan masalah umum](#batas-fitur-dan-masalah-umum)
- [Peta cakupan source](#peta-cakupan-source)

## Syarat dan status dukungan

APK saat ini menargetkan Android 10 ke atas, dengan `minSdk = 29`. Tuning perangkat membutuhkan root yang diberikan ke aplikasi, modul AZenith/Stellarium yang sesuai, dan daemon yang berjalan. Kernel, SoC, driver, serta firmware menentukan kontrol mana yang bisa digunakan. Root saja tidak menambahkan node kernel yang tidak ada.

Panduan memakai pembagian berikut:

| Status | Artinya |
| --- | --- |
| Terhubung ke perangkat | Ada jalur aplikasi ke Android/daemon. Keberhasilannya tetap bergantung pada dukungan perangkat dan hasil pembacaan balik. |
| Experimental | Kontrol percobaan atau yang diberi label demikian di aplikasi. Bukan jaminan stabil di semua perangkat. |
| Konsep/tampilan saja | Elemen dapat dilihat atau dicoba, tetapi tidak boleh dianggap menjalankan tuning yang disebut namanya. |
| Demo web | Data contoh atau perubahan antarmuka lokal tanpa Android host. Bukan hasil pengukuran perangkat. |
| Tidak tersedia | Dukungan tidak ditemukan, belum bisa diperiksa, atau syarat host belum terpenuhi. |

`Needs live host`, `Status unknown`, dan strip pengganti angka berarti bukti atau data belum tersedia. Jangan membacanya sebagai nol, aktif, atau didukung. Label risiko `Safe` juga bukan jaminan bebas risiko pada setiap kernel.

Ada dua jenis penyimpanan yang berbeda. Preferensi tampilan disimpan secara lokal, melalui penyimpanan browser dan/atau preferensi aplikasi Android. Tuning yang didukung diteruskan ke konfigurasi daemon atau pengaturan Android. Daemon membaca ulang konfigurasi, tetapi beberapa nilai baru digunakan saat profil atau sesi game berikutnya aktif. Panduan menandai perbedaan itu pada bagian terkait; tidak semua kontrol perlu restart, dan tidak semua nilai lokal berarti sudah diterapkan ke perangkat.

Sumber: [konfigurasi APK](../stellarium-rust/android/app/build.gradle.kts), [Android bridge](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/RootBridge.java), [sinkronisasi host](../stellarium-rust/src/sync.rs), [demo web](../stellarium-rust/src/preview.rs).

## Mulai dari mana

1. Buka Stellarium di Android dan selesaikan pengenalan awal. Berikan root melalui pengelola root ketika diminta.
2. Periksa status perangkat dan daemon di Home. Jika gagal terhubung, gunakan `Retry` atau buka pengelola root dari pesan koneksi.
3. Buka `Settings → Safety & recovery → Run check` untuk memeriksa kondisi awal. Pemeriksaan ini berbeda dari tombol restore.
4. Simpan backup sebelum mengubah konfigurasi yang sudah dipakai sehari-hari.
5. Ubah satu pengaturan, periksa hasilnya, lalu bandingkan sesi dengan kondisi yang serupa. Hindari mengaktifkan seluruh tweak sekaligus.

Hasil awal yang diharapkan adalah identitas perangkat dan status host nyata, bukan sekadar angka yang bergerak. Performa, panas, dan konsumsi daya harus dinilai pada perangkat sendiri. Panduan ini tidak menjanjikan tambahan FPS atau penghematan baterai universal.

Pengenalan awal bisa dibuka lagi dari `Settings → About Stellarium → Setup`. Pencarian global dapat dibuka dari ikon pencarian Home atau `Ctrl+K`; pencarian Apps berada di halaman Apps. Keduanya membantu menemukan kontrol tanpa mengubah nilainya.

## Home dan profil

Home menampilkan profil aktif, System monitor, Quick controls, dan Device info. Banner horizon mengikuti Balanced, Performance, atau Eco; ilustrasi bukan indikator keberhasilan tuning. Tombol compact menyederhanakan monitor, bukan mengubah frekuensi pengambilan data menjadi benchmark.

| Pilihan | Kegunaan |
| --- | --- |
| Performance | Meminta kebijakan performa mesin AZenith. Batas kernel dan perlindungan termal tetap berpengaruh. |
| Balanced | Kebijakan seimbang untuk penggunaan biasa. |
| Eco | Kebijakan hemat daya. Bukan angka konsumsi daya yang dijamin. |

Untuk memilih manual, aktifkan `Settings → Disable Auto Mode`, lalu gunakan `Home → Change profile` dan pilih profil. Nama switch itu berbentuk negatif: ketika `Disable Auto Mode` aktif, pemilihan otomatis dimatikan.

Saat Auto Mode digunakan, mesin dapat mengikuti game di foreground dan status hemat daya. `Performance Profile Timeout` mengatur penundaan keluar dari Performance setelah game masuk background. Automation dan penguncian profil juga dapat memengaruhi profil yang berlaku; periksa keduanya bila profil kembali berubah sendiri.

Monitor menampilkan pembacaan CPU, suhu, memori, dan baterai yang tersedia. Device info memuat informasi perangkat, Android, kernel, root, dan layanan. Nilai yang hilang harus tetap diperlakukan sebagai tidak diketahui. Angka pada mode demo berasal dari sampel, bukan sensor browser.

Sumber: [tampilan Home](../stellarium-rust/index.html), [render](../stellarium-rust/src/render.rs), [sinkronisasi profil](../stellarium-rust/src/sync.rs), [daemon](../archdaemon/src/daemon.rs).

## Apps dan pengaturan per aplikasi

Gunakan `Apps` untuk mencari paket, menyaring daftar, dan membuka detail aplikasi. Filter `Overrides` membantu menemukan aplikasi yang tidak sepenuhnya mengikuti pengaturan global. Status `Profile service` menentukan apakah konfigurasi aplikasi tersebut diikutkan dalam layanan.

1. Buka aplikasi yang ingin diatur dari daftar Apps.
2. Aktifkan `Profile service` jika diperlukan. Sebagian kontrol terkunci selama layanan profil aplikasi itu dimatikan.
3. Biarkan `Default` pada baris yang harus mengikuti nilai global. Pilih nilai khusus hanya untuk perilaku yang memang ingin dibedakan.
4. Jalankan aplikasi dan periksa pembacaan perangkat. Override berlaku ketika aplikasi yang sesuai berada di foreground, bukan sebagai perubahan permanen untuk semua aplikasi.

Kelompok override mencakup:

| Kelompok | Kontrol |
| --- | --- |
| Performa dan peluncuran | Performance Lite, Game Preloading, App Priority, Launch Boost, Boost Duration, Memory & I/O Boost |
| Gangguan dan pengisian | Do Not Disturb Mode, Bypass Charging |
| Tampilan | Refresh Rate, Current Render Engine |
| CPU/GPU | Per-game GPU Cap, big-core cap, little-core cap, Sustained Gaming, Dynamic GPU Cap, Disable Anisotropic Filtering |
| Perlindungan dan proses | Thermal Guard temperature, Thermal Guard battery, App Freezer, Per-game FPSGO |

Pilihan frekuensi dan renderer mengikuti kemampuan yang dilaporkan perangkat. `Default` bukan sinonim `Off`: ia mewarisi konfigurasi global. Renderer yang dapat dipilih mencakup backend seperti SkiaVK/SkiaGL bila didukung; pilihan ini bukan pengganti pengaturan renderer internal semua game.

`Downscale resolution` mengirim faktor resolusi per aplikasi, sedangkan `Target frame rate` mengirim target FPS. Rentang slider detail saat ini adalah 50–100% dan 30–144 fps. Itu batas kontrol UI, bukan janji bahwa game atau panel bisa mencapai nilainya. Mengubah resolusi atau target tidak menjamin game langsung memuat ulang permukaan render yang sudah aktif.

Kontrol mandiri `Heavy UE4 Preset` sudah dihapus. Gunakan Downscale resolution, Target frame rate, dan Thermal Guard secara terpisah; atur nilainya sesuai game. `App Freezer` perlu diperhatikan karena aplikasi yang dibekukan tidak dapat menjalankan pekerjaan background secara normal.

`Reset overrides` mengembalikan override aplikasi ke `Default`. Ini berbeda dari mematikan layanan profil atau menghapus profil aplikasi. Jangan gunakan reset massal untuk membetulkan satu nilai.

Pilihan `Graphics preset` dan `Texture quality` belum setara dengan override di atas dan hanya memperbarui state/tampilan detail. Jangan mengandalkannya untuk mengubah kualitas tekstur di dalam game. Toggle `Start on boot` telah dihapus karena sebelumnya hanya menyimpan preferensi tanpa receiver boot; game tidak diluncurkan otomatis saat perangkat menyala.

Sumber: [opsi dan handler](../stellarium-rust/src/choices.rs), [pemetaan override ke daemon](../stellarium-rust/src/host.rs), [penerapan slider](../stellarium-rust/src/sync.rs), [detail Apps](../stellarium-rust/index.html).

## Tweaks

Tweaks menampung nilai global yang dapat diikuti aplikasi dengan override `Default`. Bagian dan baris bisa disembunyikan melalui pengaturan tata letak; menyembunyikan kontrol tidak mematikan fiturnya.

| Kelompok | Isi dan batasnya |
| --- | --- |
| Tuning | Governor settings untuk kebijakan CPU, GPU, dan I/O per profil. |
| Performance | Performance Lite, FPSGO (tampil bila probe mendukung), Game Preloading beserta anggaran memori, App Priority, DND. |
| Display & render | Refresh rate panel dan backend render yang tersedia. |
| Power & thermal | Bypass Charging dan ThermalCore Service. |
| Add-ons | Display calibration, Preferences, Advanced kernel. |
| Memory & power | Monitor Swap / ZRAM hasil baca host dan Battery saver. |

Pengaturan launch seperti preload dipakai dalam konteks peluncuran/sesi, sedangkan tombol `Run` adalah operasi langsung. `Clear background apps now` dan toggle Memory Cleaner sudah dihapus; penggantinya `Trim app caches` di `Settings → Maintenance` yang meminta Android menjalankan `pm trim-caches` tanpa force-stop aplikasi. `Trim filesystem now` tetap ada di Maintenance dan menjalankan pemangkasan filesystem, bukan pembersih cache aplikasi atau cara menambah kapasitas fisik penyimpanan.

Kartu `Swap / ZRAM` membaca penggunaan swap dari `/proc/meminfo` dan ukuran `zram0` dari Android bridge. Kartu ini hanya monitor; belum ada konfigurasi ZRAM dari aplikasi dan ZRAM writeback tetap ditunda. Battery saver memanggil kontrol low-power Android. Game Memory Preset di Preferences memiliki pemetaan daemon sendiri.

ThermalCore mengelola kebijakan termal yang didukung. Menyalakan toggle tidak membuktikan sensor dan kontrol frekuensi tertentu tersedia. Hindari menjalankan dua pengendali termal yang saling menimpa; bila modul lain memang mengelolanya, baca opsi External Thermal Controller di Preferences.

Sumber: [kontrol Tweaks](../stellarium-rust/index.html), [aksi UI](../stellarium-rust/src/lib.rs), [sinkronisasi](../stellarium-rust/src/sync.rs), [pemetaan tweak](../stellarium-rust/src/host.rs).

## Governor dan FPSGO

### Governor Settings

Buka `Tweaks → Governor settings`. Tersedia pilihan governor CPU untuk Default/Balanced, Performance, dan Powersave/Eco; scheduler I/O untuk ketiga profil; serta governor GPU sesuai perangkat. Pilih dari daftar yang tersedia, bukan menyalin nama governor dari ponsel lain.

`Frequency offset` berada pada rentang 10–100% dan memengaruhi kebijakan target frekuensi Balanced/Eco. Ini bukan pengaturan voltase. Nilai governor digunakan pada pergantian profil berikutnya; jangan menilai keberhasilan hanya dari label pilihan yang baru berubah. Pengaturan governor tidak mematikan perlindungan termal.

### FPSGO Settings

Buka `Tweaks → FPSGO Settings`. FPSGO adalah pengendali frame-rate MediaTek untuk frame pacing game. Halaman menyediakan `Enable FPSGO in performance mode`, parameter FPSGO/GED, dan status yang dibaca dari host. Kernel non-MediaTek atau kernel tanpa node yang sesuai tidak otomatis mendapat dukungan karena menu ini terlihat.

Sumber: [opsi governor](../stellarium-rust/src/choices.rs), [pemetaan konfigurasi](../stellarium-rust/src/sync.rs), [pemeriksaan Android](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/RootBridge.java).

## Preferences

Buka `Tweaks → Preferences`. Gunakan filter kelompok atau `Only changed` untuk mengurangi daftar. Halaman memiliki 33 kontrol yang didefinisikan dalam `PREF_KEYS`, termasuk 25 toggle. Angka pada ringkasan lain tidak menggantikan daftar ini.

| Kelompok | Pengaturan |
| --- | --- |
| CPU & Scheduler | Scheduler Tuning dan WALT governor tuning (tampil hanya bila probe mendukung), JIT Compilation, UE4 Thread Affinity, CPU big-core cap, CPU little-core cap |
| Display & Touch | SurfaceFlinger Latency, SurfaceFlinger Image Pipeline, High Touch Polling Rate |
| GPU | GPU Mali Scheduling, GPU Power Cap, Dynamic GPU Cap, Disable Anisotropic Filtering |
| Memory & I/O | Kernel Samepage Merging, Game Memory Preset, Game I/O Preset |
| Thermal | Thermal & Battery Guard, Sustained Gaming, Guard temperature, Guard battery level, Disable Thermal Control, External Thermal Controller |
| Launch | Game launch boost, Launch memory & I/O boost, Game session summary, Boost duration |
| Logging & Debug | Diagnostik, Disable Tracing, Disable System Logging, Disable auditd, Disable printk & dmesg, Logcat buffer size, Logcat verbosity, Daemon verbose logging |

Pilihan CPU/GPU cap berasal dari tabel yang ditemukan pada perangkat. `Disabled` berarti tidak meminta cap khusus tersebut. Informasi voltase/daya GPU hanya ditampilkan bila data OPP menyediakannya; tidak ada jaminan semua kernel melaporkannya.

Guard temperature memakai 35–55 °C dengan nilai awal 45 °C; Guard battery level 5–30% dengan nilai awal 15%; Boost duration 10–60 detik dengan nilai awal 25 detik. Guard dan sustained policy membatasi boost ketika syaratnya terpenuhi. Menurunkan angka ambang bukan cara mengukur suhu secara lebih akurat.

`Save preset` menyimpan kombinasi Preferences untuk dipakai kembali; tersedia paling banyak enam preset dengan nama sampai 24 karakter. Menerapkan preset bisa mengubah banyak pengaturan sekaligus. Reset kelompok, reset halaman, dan penerapan preset perlu diperiksa sebelum dikonfirmasi.

Pada host nyata, jalur Preferences memeriksa dukungan, konflik, dan pembacaan balik konfigurasi. Nilai disimpan untuk digunakan kembali saat boot, tetapi efeknya mengikuti jenis tweak: beberapa langsung, beberapa saat profil/game aktif. Ikuti status hasil penerapan, bukan hanya posisi switch.

WALT, Scheduler Tuning, Mali scheduling, KSM, touch polling, dan pengaturan lain bergantung pada probe perangkat; baris yang probe nyatakan tidak didukung disembunyikan. UE4 Thread Affinity dan Disable Thermal Control ditandai Experimental. Mematikan thermal control dapat menyebabkan panas berlebih atau ketidakstabilan; jangan menjadikannya langkah awal untuk mengejar FPS. External Thermal Controller berarti pengendali lain menangani kebijakan termal, bukan pengganti pengendali tersebut.

Logging memiliki kartu status live, pilihan buffer/verbosity, `Recent daemon log`, `Save Log`, dan penghapusan log AZenith. Tombol `Turn off Android logging` kini ada di layar `Diagnostics` dari Preferences; tombol ini mematikan tracing, logd, auditd, dan printk lalu membuat logcat Silent. Itu bukan peningkatan performa dan menghentikan bahan diagnosis sampai dinyalakan lagi.

Sumber: [daftar kontrol, risiko, preset dan verifikasi](../stellarium-rust/src/prefs.rs), [kontrol Preferences](../stellarium-rust/index.html).

## Advanced dan System tweaks

`Tweaks → Advanced kernel` kini memuat CPU boost, GPU driver, Force GPU rendering, dan tautan ke layar `Developer tools`. Baris CPU scheduler, core isolation, WALT, dan slider swappiness sudah dihapus. CPU boost, GPU driver, dan Force GPU rendering masih hanya menyimpan state/preferensi `ui.*` tanpa penerapan kernel/driver; mengganti label driver tidak memasang driver. Ini berbeda dari Game Memory Preset atau pilihan governor yang mempunyai pemetaan daemon.

`Settings → System tweaks` memiliki jalur tulis dan baca balik melalui root:

- Animation scale: Normal 1×, Fast 0.5×, Off 0×.
- Private DNS: mode sistem dan hostname sesuai pilihan dialog. DNS yang tidak bisa dijangkau dapat memutus resolusi nama.
- Charge limit: hanya jika perangkat mengekspos kontrol batas pengisian yang didukung.
- Per-profile refresh rate: target panel untuk Performance, Balanced, dan Eco; `Auto` mengikuti kebijakan yang berlaku.
- TCP congestion control, CPU idle governor, Wi-Fi power save, dan Wi-Fi scan throttling: kontrol experimental yang dikunci bila target tidak tersedia.

Opsi experimental System tweaks dengan pilihan `Default` memakai nilai yang disimpan sebelum perubahan pertama. Jangan menganggap reboot membatalkan setiap pengaturan Android yang persisten. Keterangan reboot pada Advanced juga bukan bukti kontrol yang hanya lokal tadi sudah mengubah kernel.

Kontrol ADB over network dapat dibuka lewat `Advanced → Developer tools`; jalurnya tetap Android dan membutuhkan root. UI menandainya perlu reboot, tetapi handler sudah mencoba mengubah pengaturan dan me-restart layanan debugging saat switch diubah. Jangan menganggap akses jaringan masih tertutup sampai reboot. Aktifkan hanya saat benar-benar dibutuhkan pada jaringan tepercaya, lalu matikan setelah selesai. Panduan ini tidak memerlukan akses tersebut.

Sumber: [System tweaks](../stellarium-rust/src/extras.rs), [Advanced](../stellarium-rust/src/lib.rs), [penerapan Android](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/RootBridge.java).

## Bypass Charging dan baterai

Buka `Tweaks → Bypass Charging`. Bypass mengendalikan jalur charging yang dikenali perangkat; aplikasi tidak dapat menjamin semua ponsel benar-benar memasok seluruh beban langsung dari adaptor. Nilai `Supported` harus dibaca bersama hasil scan/test pada perangkat yang dipakai.

1. Sambungkan charger dan baca kondisi baterai.
2. Gunakan `Scan` pada Charge node untuk memperoleh kandidat dari daemon.
3. Pilih kandidat, baca hasil `Test selected`, lalu gunakan `Apply node` hanya jika hasilnya sesuai. Pengujian node berinteraksi dengan charging nyata.
4. Atur `Enable Bypass Charging`, pemakaian threshold, dan Auto Cut-Off sesuai kebutuhan. Periksa bahwa charging kembali normal setelah sesi berakhir.

Threshold UI berada pada 20–80%; cut-off 50–100%. Aplikasi menjaga jarak sedikitnya lima poin persentase di antara keduanya. `Full compatibility scan` bukan sekadar membaca daftar: jalurnya memulihkan charging yang terputus lalu menjalankan pemeriksaan kompatibilitas. Jangan menjalankan scan berulang tanpa kebutuhan.

`Scheduled charge hold` berbeda dari bypass saat game. Pilih Hold level dan Release time untuk menahan pengisian sampai waktu target; setelah itu charging dilanjutkan untuk sisa sambungan charger tersebut. Ini juga memerlukan kontrol charging yang didukung.

Bagian baterai memuat tegangan, arus, daya, suhu, cycle count/estimasi kesehatan bila ada, statistik Battery Saver, peringatan baterai, kurva sesi charging, dan daftar charge sessions. Sebagian metrik adalah estimasi atau tidak tersedia. Suhu tinggi, adaptor lambat, dan bypass yang tidak aktif perlu ditangani berdasarkan kondisi nyata, bukan diabaikan karena toggle sudah menyala.

Sumber: [halaman dan batas slider](../stellarium-rust/index.html), [telemetri baterai dan charge hold](../stellarium-rust/ui/js/app.js), [charging daemon](../archdaemon/src/bypass.rs), [bridge scan/test](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/RootBridge.java).

## Warna layar

`Settings → Display color` memilih Natural, Vivid, Warm, Cool, atau AMOLED. `Tweaks → Color Scheme` membuka pengaturan saturasi dan keseimbangan RGB untuk panel yang didukung.

Ini pengaturan layar perangkat, bukan tema aplikasi dan bukan filter per game. Mengubah Copper menjadi Mint di Personalization tidak mengubah kalibrasi RGB panel. Catat nilai awal sebelum kalibrasi manual agar bisa kembali ke tampilan yang biasa dipakai.

Sumber: [pilihan warna](../stellarium-rust/src/choices.rs), [penerapan warna](../stellarium-rust/src/sync.rs), [Android bridge](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/RootBridge.java).

## Game Space dan Experimental

Game Space dapat dibuka dari kontrol Home, `Settings → Experimental → Enter Game Space`, atau shortcut Android jika diaktifkan. Shell menampilkan library game, status modul/root, profil, dan pengaturan terkait game. Daftar `Game profiles` di dashboard diurutkan menurut terakhir kali halaman profil dibuka, bukan catatan pasti peluncuran game.

Tab Settings di Game Space terdiri dari:

| Tab | Isi |
| --- | --- |
| General | Profil, refresh rate, DND, Thermal guard, launch boost, session summary |
| Tweaks | Bypass, launch memory boost, tautan All tweaks dan Apps |
| Recorder | Auto-record, Start/Stop, rekaman tersimpan dan ekspor |
| Automation | Pemicu, aturan, prioritas, profile lock, status evaluator |
| Appearance | Wallpaper Game Space, aksen bersama, tautan personalisasi aplikasi |
| About | Status daemon/PID, root, versi, About Stellarium dan Exit |

Wallpaper dan pilihan tampilan disimpan lokal; profil/tweak tetap membutuhkan host. Shortcut Android mengubah alias launcher. Perilaku shortcut bergantung pada launcher dan shell Android.

Halaman Experimental juga memiliki switch Sidepanel. Adanya switch/config `force_sidepanel` tidak cukup untuk menjanjikan overlay in-game pada APK Rust saat ini. Source wrapper Android yang diperiksa tidak menyediakan implementasi lengkap sidepanel, BGM, floating app windows, atau crosshair seperti yang disebut pada sebagian uraian lama. Jangan menganggapnya tersedia hanya karena ada deskripsi di README. Panduan ini membatasi petunjuk pemakaian pada shell dan kontrol yang jalurnya bisa ditelusuri.

Sumber: [Game Space dan Experimental](../stellarium-rust/index.html), [aksi shell](../stellarium-rust/src/extras.rs), [GameSpaceActivity](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/GameSpaceActivity.java), [manifest Android](../stellarium-rust/android/app/src/main/AndroidManifest.xml).

## Automation

Buka `Game Space → Settings → Automation`. Aturan dapat memakai waktu, baterai pada/di bawah ambang, charger tersambung/terlepas, suhu SoC pada/di atas ambang, layar hidup/mati, atau game mulai/berakhir.

1. Pilih pemicu dan isi nilai yang diminta.
2. Pilih aksi: profil, bypass, refresh rate, ThermalCore, DND, start/stop recorder, atau boolean tweak yang diizinkan.
3. Tentukan prioritas dan durasi lock bila memakai aksi profil. Angka prioritas lebih tinggi didahulukan; profile lock menahan aturan lain selama durasinya.
4. Periksa ringkasan, status aktif, dan informasi Rule host. Gunakan tombol test yang berlabel dry run untuk melihat kecocokan tanpa menyamakannya dengan eksekusi aksi.

Preset awal yang ditawarkan adalah Night Eco, Charging Game, dan Thermal Pause. Tinjau aksinya sebelum menambahkan. Preset charging dapat mengubah charging nyata, bukan hanya profil visual.

Aturan disimpan ke `automation.json` pada direktori konfigurasi AZenith bila daemon mendukungnya. Dengan daemon aktif, evaluasi dapat berjalan saat Stellarium ditutup. `Daemon stopped` berarti aturan tersimpan tetapi evaluator background berhenti. `App fallback` hanya memeriksa aturan profil berbasis waktu/baterai/charger/suhu selama aplikasi terbuka; tidak setara dengan semua aksi daemon.

Source membatasi aturan tersimpan sampai 32, prioritas -999 sampai 999, dan lock sampai 720 menit. `Run rules now` ditujukan untuk fallback; tombol dapat terkunci ketika aturan dimiliki atau sedang disinkronkan ke daemon. Matikan aturan yang bertentangan sebelum menyimpulkan pemilihan profil manual gagal.

### Automation dari aplikasi Android lain

APK menyediakan link `stellarium://profile/performance`, `stellarium://profile/balanced`, dan `stellarium://profile/eco`, serta `stellarium://recorder/start` dan `stellarium://recorder/stop`. Membuka link profil meminta perubahan nyata dan mematikan Auto Mode terlebih dahulu. Link recorder mengirim perintah ke daemon; keberhasilan mengirim perintah belum membuktikan sampel sudah direkam.

Untuk integrasi aplikasi automation seperti Tasker/MacroDroid, receiver menyediakan aksi `dev.vzxen.stellarium.action.SET_PROFILE`, `RECORDER`, dan `QUERY_STATUS` pada namespace aksi yang sama. Pengirim broadcast harus memenuhi permission manifest `dev.vzxen.stellarium.permission.AUTOMATION`; ini bukan fitur yang tersedia di browser. Root/modul tetap diperlukan oleh pelaksana di APK. Gunakan pilihan aplikasi automation yang mendukung integrasi tersebut, lalu periksa status profil/recorder, bukan hanya notifikasi tugas selesai.

Sumber: [aturan, validasi dan fallback](../stellarium-rust/src/extras.rs), [mesin automation](../archdaemon/src/automation.rs), [link dan aksi Android](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/AutomationActions.java), [receiver](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/AutomationReceiver.java).

## Recorder dan Session history

`Game Space → Settings → Recorder` mengendalikan perekam frametime daemon. Start memerlukan daemon dan game aktif. Stop menyimpan hasil; `Auto-record while gaming` mengikuti sesi. Daftar rekaman dapat di-refresh dan diekspor, sedangkan statistik yang tidak tersedia memakai strip pengganti angka.

`Settings → Session history` menggabungkan sesi nyata yang dilaporkan daemon:

- Tren per game, sesi terakhir, dan ringkasan setelah game bila diaktifkan.
- Perbandingan A/B: pilih sesi untuk slot A dan B, lalu bandingkan hasilnya.
- Ringkasan mingguan dan rekomendasi berdasarkan riwayat.
- Auto-tune: isi target FPS, suhu, dan baterai, buat rencana, tinjau usulnya, lalu pilih penerapan jika memang diinginkan.
- Soak test berbatas waktu untuk merekam kestabilan selama sesi.
- Recordings & timeline: baca CSV sesi, lihat grafik/analisis, ekspor CSV atau bagikan laporan timeline.

Auto-tune bukan mesin yang membuktikan pengaturan terbaik. Rencana memakai heuristik dari sampai 12 sesi terbaru dan baru mengirim perubahan ketika aksi Apply dipilih. Tinjau setiap item karena ia dapat mengubah cap GPU atau ambang guard. Tidak semua target pada formulir berarti kernel mendukung nilai yang sama.

Analisis timeline seperti penurunan FPS dan low-frame estimate memakai sampel CSV. Estimasi 1% low dari sampel FPS per detik berbeda dari low1/low01 berbasis histogram frametime yang dilaporkan recorder. Penurunan FPS yang disebut dalam analisis bukan bukti langsung thermal throttling tanpa data pendukung. Bandingkan game, durasi, scene, suhu awal, dan kondisi charging yang sebanding.

Sumber FPS bergantung pada perangkat. Dukungan `aya`/uprobe dibatasi build 64-bit dan kondisi kernel/izin, bukan tersedia universal. Daftar kosong tidak membuktikan recorder rusak; mungkin belum ada sesi yang memenuhi syarat.

Sumber: [session history](../stellarium-rust/src/session.rs), [A/B, timeline, soak dan auto-tune](../stellarium-rust/src/benchmark.rs), [recorder UI](../stellarium-rust/src/extras.rs), [dependensi monitor](../sysdaemon/Cargo.toml).

## Backup dan berbagi preset

Tiga mekanisme berikut berbeda tujuan dan isinya.

### Backup yang diekspor pengguna

Di `Settings → Maintenance`, `Back up profiles` membuat backup konfigurasi kompatibel AZenith melalui Android. `Export backup JSON` membuat format `stellarium.backup` untuk preferensi, override aplikasi, preset, dan layout banner. Jangan mengganti ekstensi file satu format untuk mengimpor sebagai format lain.

Untuk JSON:

1. Pilih `Export backup JSON` dan simpan file di tempat yang bisa ditemukan kembali.
2. Pada pemulihan, pilih `Import backup JSON` lalu file yang sesuai.
3. Baca ringkasan hasil, termasuk entri yang ditolak atau dilewati.

Impor bukan pratinjau yang pasti tidak mengubah apa pun. Preferensi yang valid dapat diterapkan dan override untuk aplikasi yang dikenal dapat diganti, termasuk mengembalikan key lama yang tidak ada di backup ke default. Paket aplikasi yang tidak dikenal dilewati. Validasi format bukan jaminan bahwa setelan dari perangkat lain cocok untuk perangkat ini. Batas input JSON adalah 512 KiB; file ini juga bukan salinan penuh APK, media, font, atau seluruh data Android.

### Share preset dan community pack

`Settings → Share preset` mengekspor atau mengimpor satu override aplikasi, aturan automation, atau theme pack. Community pack menggabungkan jenis-jenis tersebut. UI menerima file JSON dan link `stellarium://import`; dukungan membuka link dari aplikasi lain bergantung pada integrasi Android.

Paket berbagi tidak menyertakan log atau data sesi melalui kolektor preset tersebut. Namun nama aplikasi, aturan, dan nilai pilihan tetap dapat mengungkap kebiasaan penggunaan. Baca file sebelum dibagikan. Saat impor, periksa ringkasan paket sebelum menerapkan; `Try sample pack` adalah bahan contoh, bukan rekomendasi tuning untuk ponsel sendiri.

### Scheduled backups dan selective restore

Buka `Settings → Safety & recovery → Scheduled backups → Open backups`. Daemon memiliki backup konfigurasi dan automation berkala, dengan interval 24 jam saat fitur aktif dan layanan berjalan, serta rotasi file. Ini bukan alarm yang pasti berjalan pada jam yang sama jika daemon berhenti.

1. Tekan `Refresh`, atau `Back up now` untuk membuat snapshot baru.
2. Pilih file dan kelompok pemulihan: Charging, Display, Thermal, Tweaks, atau Automation rules.
3. Tekan `Preview restore`, lalu baca daftar perubahan dan key yang dilewati.
4. Hanya bila pilihan sudah benar, gunakan `Apply restore`. Mengubah pilihan kelompok mengharuskan preview ulang.

Preview memakai jalur dry run; Apply menulis perubahan nyata. Backup berkala disimpan di perangkat yang sama, jadi bukan perlindungan terhadap kehilangan seluruh penyimpanan. Salin backup yang diperlukan ke lokasi lain secara terpisah.

Sumber: [backup JSON](../stellarium-rust/src/backup.rs), [preset/pack](../stellarium-rust/src/presets.rs), [UI selective restore](../stellarium-rust/ui/js/app.js), [backup daemon](../archdaemon/src/backup.rs).

## Safety dan recovery

Buka `Settings → Safety & recovery`. Halaman ini memisahkan pemeriksaan, simulasi, dan tindakan pemulihan.

| Kontrol/status | Cara membacanya |
| --- | --- |
| Config Valid | `config.json` berhasil dibaca sebagai konfigurasi valid. |
| Config Unreadable | File ada tetapi tidak bisa diparse; subteks tidak menyatakan parsing berhasil. |
| Config Missing | File tidak ada; default berlaku sampai disimpan. |
| Last-known-good | Snapshot pemulihan setelah daemon sehat selama 60 detik, bukan backup semua data aplikasi. |
| Startup attempts / Watchdog | Informasi upaya start dan pengawasan layanan. |
| Stellarium Doctor / Run check | Pemeriksaan root, daemon, watchdog, config, dan biner modul. Bukan tombol perbaikan otomatis semua masalah. |
| Dry-run preview | Validasi perubahan key/nilai tanpa menyimpan `config.json`. |
| Audit trail | Perubahan konfigurasi, nilai sebelum/sesudah, waktu dan sumber yang tersedia. |
| Undo | Meminta pembatalan perubahan konfigurasi terakhir yang didukung jalur audit. Bukan undo untuk semua aksi Android. |
| Bug report | Menyiapkan bundle diagnosis dengan proses redaksi lalu membuka jalur berbagi. Periksa isinya sebelum dikirim. |

Watchdog mempunyai jalur rollback setelah kegagalan start berulang; ambang saat ini tiga percobaan tanpa satu menit sehat. Ia memulihkan last-known-good yang tersedia atau memakai default aman bila snapshot itu tidak dapat digunakan. Ini bukan jaminan perangkat bisa pulih dari setiap masalah kernel atau modifikasi di luar Stellarium.

`Restore stock` adalah operasi darurat. Setelah dikonfirmasi dalam aplikasi, jalurnya menghentikan tweak engine/watchdog/daemon, melepaskan node bypass ke charging normal, menyimpan default aman dengan tweak dimatikan, dan mengganti last-known-good agar rollback tidak menyalakan ulang tweak lama. Modul dan aplikasi tetap terpasang. Ini tidak sama dengan factory reset, uninstall, atau memulihkan setiap perubahan yang dibuat modul lain.

Tile Android Panic restore menjalankan jalur pemulihan itu setelah perangkat dibuka kuncinya, tanpa dialog konfirmasi aplikasi yang sama. Jangan mengetuk tile ini untuk mencoba-coba. `Dry-run preview` tidak menekan tombol tersebut dan tidak menguji kemampuan recovery perangkat secara langsung.

Sumber: [Safety UI](../stellarium-rust/src/safety.rs), [watchdog](../mainfiles/service.sh), [pemulihan daemon](../archdaemon/src/cli.rs), [konfigurasi dan audit](../archconfig/src/lib.rs), [Panic tile](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/PanicTileService.java).

## Personalisasi dan Banner studio

`Settings → Personalization` hanya mengatur tampilan aplikasi:

- Tema Dark, Light, Auto/System, dan Black.
- Color engine Material You atau Material Expressive. Material You membentuk peran warna permukaan/teks dari aksen; Expressive mempertahankan palet dasar Stellarium dengan aksen sebagai sorotan.
- Copper, Periwinkle, Mint, Peach, Rose, Sky, Gold, serta warna dari foto. Copper adalah default untuk tampilan baru; Periwinkle tetap ungu. Pilihan tersimpan dan theme pack lama tidak otomatis dipindahkan ke Copper.
- Accent intensity, roundness, text size, sudut/jarak/ukuran navbar, Floating atau Docked, visibilitas label tab, dan warna navbar.
- Expressive Blur, Use Scroll Animation, gambar banner, dan kedalaman gradient.
- Theme pack bawaan/tersimpan dan `Save current as preset` untuk menyimpan kombinasi tampilan.

Pilih satu kontrol lalu lihat live preview. Opsi tampilan disimpan lokal; tidak perlu restart daemon. Preferensi reduced motion sistem tetap dihormati. Gambar dan warna pilihan sendiri tidak dijamin memiliki kontras yang sama dengan preset bawaan. Jangan menyamakan blur/animasi UI dengan pengaturan Animation scale Android di System tweaks.

`Settings → Banner studio` mengatur banner Home:

1. Tarik elemen untuk memindahkan; gunakan tombol arah untuk pergeseran kecil atau Shift untuk langkah lebih besar.
2. Tampilkan/sembunyikan elemen bawaan, tambah custom text, lalu atur font, ukuran, opacity, dan urutan layer.
3. Gunakan preset layout atau Align & distribute jika perlu merapikan posisi.
4. Pilih foto, gradient, tema waktu, atau Follow time of day. Undo/Redo tersedia, termasuk `Ctrl+Z` dan `Ctrl+Shift+Z`.

Font tambahan dan foto adalah aset lokal, bukan konten yang otomatis diterbitkan ke GitHub. Safe area preview hanya panduan visual cutout/gesture bar; ia tidak membuktikan layout sudah diuji pada Android fisik dan tidak mengubah layout tersimpan.

Sumber: [preferensi dan peran warna](../stellarium-rust/src/render.rs), [theme pack](../stellarium-rust/src/themes.rs), [foto](../stellarium-rust/src/photo.rs), [Banner studio](../stellarium-rust/src/banner.rs).

## Integrasi Android dan pemeliharaan

APK menyediakan tile Quick Settings untuk profil, bypass, refresh rate, Game Space, Boost now, dan Panic restore, serta widget profil. Tambahkan tile/widget melalui pengaturan launcher atau panel Quick Settings Android. Daftar yang tersedia dapat berbeda antar-launcher. Tuning di tile tetap memerlukan modul/root dan dukungan target; widget bukan pengganti daemon.

Shortcut tekan-lama ikon launcher juga menyediakan pintasan profil dan recorder pada launcher yang mendukungnya. Berbeda dari pintasan membuka halaman, pintasan profil meminta perpindahan ke mode manual. Periksa Auto Mode sebelum kembali memakai pemilihan otomatis.

Notifikasi status profil dan toast dapat diatur dari Settings. Receiver Android memperbarui status dari broadcast daemon ketika WebView tidak berada di depan. Ini berbeda dari data demo atau sekadar halaman yang dibiarkan terbuka.

Pengaturan pemeliharaan lain mencakup nama sapaan Home, visibilitas ikon launcher, Disable Auto Mode, Disable Tweaks, Performance Profile Timeout, Restart Service, cache aplikasi, reset profil, dan uninstall. `Disable Tweaks` bukan tombol mematikan semua pengaturan sistem yang pernah disentuh, melainkan kontrol penerapan tweak profil pada jalur yang dipetakan. Menyembunyikan ikon launcher tidak menghapus aplikasi.

Restart Service menginisialisasi ulang layanan dan dapat mengganggu sesi pemantauan yang sedang berjalan. `Service tools` menawarkan Reboot, Recovery mode, Bootloader, Download mode, dan EDL sesuai dukungan perangkat; setiap aksi membuka dialog konfirmasi sebelum mengirim permintaan root. Simpan pekerjaan sebelum memilih; jangan masuk ke mode servis tanpa mengetahui cara keluar pada perangkat tersebut. Reset dan uninstall juga mengubah keadaan perangkat; simpan backup dahulu dan baca dialognya. Menghapus cache, menghapus log, mereset profil, dan uninstall bukan operasi yang saling menggantikan.

Sumber: [manifest dan integrasi native](../stellarium-rust/android/app/src/main/AndroidManifest.xml), [widget profil](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/ProfileWidgetProvider.java), [notifikasi](../stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/DaemonNotifications.java), [aksi pengelolaan](../stellarium-rust/src/modals.rs).

## About dan Stellar Archive

`Settings → About Stellarium` memuat versi, source, rilis/changelog, setup, pemelihara, lisensi, dan Open-source components. Baris komponen membuka repositori sumber masing-masing, bukan memasang komponen baru. Entri referensi desain tidak berarti framework itu menjalankan keseluruhan UI.

`About → Extras → Stellar Archive` memisahkan Live secrets dari Concept shelf. Live secrets merupakan interaksi kecil pada UI, misalnya ketukan pada Stella atau pencarian tertentu; progres penemuannya disimpan lokal. Concept shelf adalah kumpulan ide dengan pratinjau, bukan daftar kemampuan produksi yang sudah dipasang pada Android. Mode demo konsep tidak mengaktifkan tuning kernel. Archive tools mengelola penemuan/pratinjau, bukan reset konfigurasi performa.

Sumber: [About dan akses Archive](../stellarium-rust/index.html), [perilaku Archive](../stellarium-rust/src/eggs.rs), [katalog live/konsep](../stellarium-rust/src/catalog.json).

## Batas fitur dan masalah umum

| Situasi | Yang diperiksa |
| --- | --- |
| Situs web terlihat aktif tetapi ponsel tidak berubah | Situs memakai demo. Gunakan APK dan host/root untuk tuning nyata. `/phone/` adalah bingkai pratinjau, bukan emulator Android. |
| Menu terkunci atau bertuliskan Needs live host | Periksa root, modul, daemon, lalu dukungan perangkat. Jangan menafsirkan menu sebagai dukungan otomatis. |
| Profil berubah kembali | Periksa Auto Mode, timeout, foreground game, battery saver, dan Automation/profile lock. |
| Override tidak berlaku global | Periksa Profile service aplikasi dan `Default`; override memang dimaksudkan untuk aplikasi terkait. |
| Pembacaan suhu/FPS/OPP kosong | Sensor/sumber/kernel mungkin tidak melaporkan nilai. Jangan mengisi dengan perkiraan sendiri. |
| Recorder atau History kosong | Periksa apakah ada game aktif dan rekaman/sesi nyata. Daftar demo bukan bukti perekaman host. |
| Charging tidak sesuai toggle | Periksa hasil scan/test, node aktif, charger, threshold, cut-off, dan charge hold. Hentikan eksperimen jika perangkat panas atau charging tidak pulih. |
| Import tidak memulihkan semuanya | Cocokkan jenis backup, batas ukuran, paket aplikasi yang dikenal, dan daftar entri ditolak/dilewati. |
| Gambar/font tidak ikut pindah | Backup konfigurasi/layout bukan salinan semua media atau penyimpanan aplikasi. |

Panduan ini diverifikasi lewat pembacaan source, bukan uji semua kombinasi perangkat. Ia tidak membuktikan sentuhan, keyboard, safe area, sensor, charging, atau recovery pada Android fisik tertentu. Nama menu dan jalur host adalah bukti implementasi; hasil tuning tetap perlu diperiksa pada perangkat yang menjalankannya.

## Peta cakupan source

Inventaris berikut mencocokkan 19 screen yang didefinisikan pada `index.html`, sheet tambahan, dan fitur native yang tidak terlihat sebagai screen terpisah. Ini cakupan fitur pengguna pada basis source di awal panduan, bukan janji dukungan semua kernel atau uraian setiap key internal daemon.

| Area source | Bagian panduan |
| --- | --- |
| `screen-home` | Home dan profil |
| `screen-apps`, `screen-app` | Apps dan pengaturan per aplikasi |
| `screen-tweaks` | Tweaks |
| `screen-more` (Settings) | Pengaturan tersebar pada Preferences, Backup, Safety, Personalisasi, dan pemeliharaan |
| `screen-governor`, `screen-fpsgo` | Governor dan FPSGO |
| `screen-preferences` dan `PREF_KEYS` | Preferences |
| `screen-advanced`, `screen-extras` | Advanced dan System tweaks |
| `screen-bypass`, battery/charge hold dalam `ui/js/app.js` | Bypass Charging dan baterai |
| `screen-color` | Display calibration (preset, RGB, saturation) |
| `screen-developer` | Developer tools (ADB over network) |
| `screen-diagnostics` | Diagnostics (logging off switch) |
| `screen-service` | Service tools (power actions dengan konfirmasi) |
| `screen-gamespace`, `screen-experimental` | Game Space dan Experimental; Automation; Recorder |
| `screen-history`, `benchmark.rs`, session/timeline sheet | Recorder dan Session history |
| Backup JSON, Share preset sheet, Scheduled backups sheet | Backup dan berbagi preset |
| Safety sheet, Doctor, audit, dry run, bug report | Safety dan recovery |
| `screen-appearance`, `screen-banner` | Personalisasi dan Banner studio |
| `screen-about`, `screen-archive`, katalog | About dan Stellar Archive |
| Onboarding, pencarian, layout hide/show | Mulai dari mana; Tweaks; Personalisasi |
| Tile/widget/receiver/launcher alias dan aksi maintenance | Integrasi Android dan pemeliharaan |
| `preview.rs` dan `/phone/` | Syarat dan status dukungan; Batas fitur dan masalah umum |

Jika source berubah, perbarui panduan ini bersama perilakunya. Khusus operasi restore, charging, dan experimental, periksa jalur aplikasi serta daemon sebelum memperluas klaim dukungan.
