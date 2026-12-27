# Stellarium Doctor

Stellarium Doctor adalah pemeriksaan kesehatan modul AZenith. Tombolnya ada di **Other → Safety & recovery → Run check**. Doctor hanya membaca kondisi HP dan file modul, lalu menampilkan laporan. Doctor tidak mengubah setting.

Dengan Doctor, kamu bisa tahu apakah daemon hidup, pengaturan masih aman, file modul lengkap, dan tidak ada kerusakan, tanpa harus membuka terminal.

## Cara pakai

1. Buka **Stellarium**.
2. Masuk ke **Other → Safety & recovery**.
3. Tekan **Run check**.
4. Baca hasil di setiap baris. Tekan **Refresh** kalau ingin memperbarui status.

## Arti warna

- Centang hijau: aman.
- Segitiga kuning: ada catatan atau hal yang perlu diperhatikan.
- Ikon merah: ada masalah yang perlu diperbaiki.

## Tabel lengkap pemeriksaan

| Pemeriksaan | Yang dicek | Hasil hijau | Hasil kuning atau merah |
| --- | --- | --- | --- |
| `Root access verified` | Akses root lewat `su` | Root tersedia, Doctor bisa memeriksa daemon | `No root access`: Doctor tidak bisa memeriksa daemon tanpa root |
| `Daemon running` | Proses `sys.azenith-service` | Daemon berjalan, ditampilkan PID-nya | `Daemon is not running`: daemon mati, sedang berhenti, atau PID tidak cocok dengan status layanan |
| `Watchdog active` | Proses penjaga `service.sh` | Watchdog hidup, ditampilkan PID supervisor | `Watchdog stopped`: watchdog mati, layanan perlu di-restart agar daemon dijaga lagi |
| `config.json is valid` | File pengaturan bisa dibaca dan formatnya benar | `config.json` valid dan berhasil dibaca | `config.json is missing`: file belum ada, sementara memakai nilai default. `config.json is unreadable`: file rusak, start daemon berikutnya akan memperbaikinya dari last-known-good |
| `Last-known-good saved` | Salinan pengaturan terakhir yang sehat | Snapshot tersedia, ditampilkan umurnya | `No last-known-good yet`: snapshot belum dibuat, daemon perlu sehat selama 60 detik |
| `No startup attempts pending` | Hitungan percobaan start daemon | Hitungan 0, watchdog tidak sedang menahan percobaan start | `Startup grace: attempt X of 3`: daemon baru restart dan sedang dalam masa tenggang. `X startup attempt(s) since healthy`: daemon tidak berjalan dan hitungan belum nol. Kalau mencapai 3 kali gagal, restart berikutnya memicu rollback ke last-known-good atau safe defaults |
| `Module binaries present` | File utama modul, seperti `sys.azenith-service` dan `sys.azenith-profilesettings` | File ada dan bisa dijalankan, ditampilkan versi modul | `Module binaries missing`: ada file yang hilang, detailnya menyebut nama file |
| `Module matches app version` | Versi modul di `module.prop` dan versi aplikasi | Versi modul dan aplikasi cocok, misalnya sama-sama 5.7.1 | `Module version differs from app`: versi modul dan APK berbeda. `Module version unavailable`: `module.prop` tidak punya versi. `Module version ...` tanpa pembanding: versi aplikasi belum dilaporkan |
| `Permissions look correct` | Izin file `config.json`, folder config, dan `module.prop` | Izin benar, misalnya `config.json` mode 644 dan folder bisa ditulis | `Permission problem`: izin tidak aman atau tidak bisa ditulis, misalnya mode 666 karena bisa diubah aplikasi lain, atau `module.prop` tidak bisa dibaca |
| `No config anomalies` | Nilai pengaturan masih dalam batas wajar | Semua nilai yang dicek valid | `Config anomalies`: ada nilai di luar rentang, misalnya `thermal_guard_temp 200 outside 30-90 C` |
| `No recovery events` | Riwayat pemulihan otomatis | Belum pernah ada rollback atau perbaikan | `Recovery recorded`: pernah ada rollback atau restore stock. Detailnya menyebut alasan, waktu, dan sumber pemulihan. Ini riwayat, bukan berarti sistem sedang rusak |

## Catatan

- `Startup grace: attempt 2 of 3` bukan error. Itu tanda daemon baru restart dan sedang menunggu 60 detik sehat. Setelah 60 detik, hitungan kembali 0 dan status berubah menjadi `No startup attempts pending`.
- `Recovery recorded` berwarna kuning tetap bisa muncul setelah masalah selesai. Contohnya setelah auto-rollback atau Restore stock. Selama baris lain hijau, sistem sedang dalam kondisi normal.
- Tombol **Undo last** tidak aktif kalau catatan terbaru adalah Restore stock, karena Restore stock memang satu arah dan tidak bisa dibatalkan.
