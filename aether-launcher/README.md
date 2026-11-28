# Aether Launcher v2

Aether Launcher adalah aplikasi desktop mandiri untuk pustaka game dan perlindungan save. Build awal `2.0.0-alpha.1` menyediakan tray Tauri dan pemeriksaan lokasi save Windows untuk The Witcher 3 dan Elden Ring. Aplikasi memakai identitas, dependensi, dan direktori proyek sendiri.

## Build pengembangan

Siapkan [prasyarat Tauri 2](https://v2.tauri.app/start/prerequisites/). Dari folder ini, jalankan `cargo run --locked`. Di Windows, aplikasi memeriksa lokasi saat dibuka dan saat pengguna memilih **Periksa ulang**. Di macOS, jendela dapat dibuka untuk menguji UI dan tray. Deteksi lokasi game tersedia di Windows.

Menutup jendela menutup WebView. Menu tray **Buka Aether Launcher** membuat jendela kembali. **Keluar** menghentikan proses. Alpha ini hanya membaca lokasi save dan tidak mengganti file.

Jalankan `cargo test --locked` untuk skenario filesystem. Uji otomatis mensimulasikan Documents yang dialihkan dengan 79 file, serta kondisi nol, satu, dan beberapa folder profil Elden Ring.

NSIS dikonfigurasi sebagai format installer Windows. Bangun dengan `cargo tauri build --bundles nsis` dari folder ini setelah memasang Tauri CLI 2. Installer rilis memerlukan validasi Windows.

Lihat [PRD Aether Launcher v2](PRD.md) untuk cakupan produk dan kriteria rilis.
