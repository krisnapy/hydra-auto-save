# Aether Launcher v2

Aether Launcher adalah aplikasi desktop mandiri untuk pustaka game dan perlindungan save. Deteksi berjalan secara lokal di Windows dan Linux tanpa Ludusavi, akun online, atau pemindaian semua drive.

## Deteksi otomatis

- Steam memakai manifest instalasi di semua pustaka yang terdaftar, termasuk pustaka di drive lain. Lokasi data Steam Cloud dibaca dari cache lokal per akun, lalu diperiksa terhadap file yang masih ada.
- Epic Games memakai manifest instalasi lokal. GOG memakai registry Windows dan metadata game di folder instalasi.
- Untuk game tanpa lokasi yang dikenal, Aether memeriksa folder dengan nama game atau nama folder instalasi di lokasi save Windows yang umum. Folder dengan file yang menyerupai save ditandai sebagai **kandidat**. Game tetap tercantum jika lokasi save belum ditemukan.
- The Witcher 3 tetap mengelompokkan file ke satu folder `gamesaves` di Documents aktif, termasuk Documents di OneDrive. Elden Ring tetap menampilkan satu lokasi per profil yang memiliki file save.

## Build pengembangan

Siapkan [prasyarat Tauri 2](https://v2.tauri.app/start/prerequisites/). Dari folder ini, jalankan `cargo run --locked`. Di Windows dan Linux, aplikasi memeriksa lokasi saat dibuka dan saat pengguna memilih **Periksa ulang**. Di macOS, jendela dapat dibuka untuk menguji UI dan tray.

Menutup jendela menutup WebView. Menu tray **Buka Aether Launcher** membuat jendela kembali. **Keluar** menghentikan proses. Alpha ini hanya membaca lokasi save dan tidak mengganti file.

Jalankan `cargo test --locked` untuk fixture filesystem, manifest toko, profil Steam Cloud, dan lokasi save.

NSIS dikonfigurasi sebagai format installer Windows. Bangun dengan `cargo tauri build --bundles nsis` dari folder ini setelah memasang Tauri CLI 2. Installer rilis memerlukan validasi Windows.

Lihat [PRD Aether Launcher v2](PRD.md) untuk cakupan produk dan kriteria rilis.

## CachyOS dan Arch Linux x86_64

Steam dibaca dari direktori data XDG, lokasi standar di home, dan lokasi bawaan Steam Flatpak. Aether membaca libraryfolders.vdf, appmanifest dan cache lokal Steam Cloud. Untuk Proton, Aether memeriksa steamapps/compatdata/<AppID>/pfx/drive_c/users/steamuser di semua library. Untuk game native, Aether memeriksa home, data XDG dan konfigurasi XDG. Deteksi berdasarkan nama folder hanya menghasilkan kandidat. Game yang belum membuat save tetap muncul. Setelah membuat save, pilih **Periksa ulang**.

Unduh salah satu artefak workflow Aether Launcher Linux packages dan ekstrak ZIP ke folder kosong. Jalankan `sha256sum -c SHA256SUMS` di folder tersebut.

- CachyOS atau Arch Linux — `sudo pacman -U ./aether-launcher-*.pkg.tar.zst`. Jalankan dari menu aplikasi. Hapus dengan `sudo pacman -R aether-launcher`.
- AppImage — `chmod +x ./*.AppImage` lalu `./*.AppImage`. Jika FUSE 2 tidak tersedia, gunakan `./*.AppImage --appimage-extract-and-run`.

CI membuat binary Tauri di Ubuntu 24.04, mengemasnya dengan makepkg di Arch Linux dan menguji instalasi menggunakan pacman. AppImage diuji lewat Xvfb. Paket alpha belum ditandatangani.

### Library di partisi lain

Pasang partisi di pengelola file, pastikan folder `steamapps` bisa dibaca, lalu pilih **Periksa ulang**. Setiap pemindaian membaca ulang mount lokal Linux, termasuk NTFS, exFAT, ext4, dan Btrfs. Aether memeriksa lokasi umum seperti `SteamLibrary` dan `Program Files (x86)/Steam`, serta folder khusus hingga dua tingkat dari titik mount dengan batas 512 entri per partisi. Untuk lokasi lebih dalam, daftarkan library di Steam. Aether tidak memasang partisi sendiri. Instalasi Steam standar memerlukan manifest `appmanifest_*.acf` dan direktori instalasi di `steamapps/common`.

Untuk game di luar library, Aether juga mengenali folder `<Nama Game>/platform/steam/` yang berisi file atau subfolder. Jika tidak ada manifest atau `steam_appid.txt`, nama folder game muncul sebagai kandidat lokal. Pengenalan folder saja tidak membuktikan bahwa game sudah terpasang atau save tersedia.
