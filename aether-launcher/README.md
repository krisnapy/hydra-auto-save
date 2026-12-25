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

CI membuat binary Tauri di Ubuntu 24.04, mengemasnya dengan makepkg di Arch Linux dan menguji instalasi menggunakan pacman. AppImage diuji lewat Xvfb. Launcher memeriksa tanda tangan manifest dan checksum saat memperbarui aplikasi. Lihat [pembaruan](../updates/README.md).

### Library di partisi lain

Pasang partisi di pengelola file, pastikan folder `steamapps` bisa dibaca, lalu pilih **Periksa ulang**. Setiap pemindaian membaca ulang mount lokal Linux, termasuk NTFS, exFAT, ext4, dan Btrfs. Aether memeriksa lokasi umum seperti `SteamLibrary` dan `Program Files (x86)/Steam`, serta folder khusus hingga dua tingkat dari titik mount dengan batas 512 entri per partisi. Untuk lokasi lebih dalam, daftarkan library di Steam. Aether tidak memasang partisi sendiri. Instalasi Steam standar memerlukan manifest `appmanifest_*.acf` dan direktori instalasi di `steamapps/common`.

### Game standalone

Aether mencari kandidat game di partisi lokal Linux yang sudah terpasang, `~/Games`, `~/games`, dan `$XDG_DATA_HOME/games` (default `~/.local/share/games`). Windows memakai drive lokal, drive lepas pasang dan folder Games pengguna. Pencarian berjalan saat jendela dibuka atau **Periksa ulang** dipilih. Tiap akar dibatasi enam tingkat, 1.200 direktori dan 24.000 entri, maksimal 2.048 entri per direktori. Folder sistem, direktori tersembunyi, dan steamapps dilewati oleh pemindai standalone.

Aether mencocokkan executable dengan penanda Steam, GOG, Unity, Unreal dan beberapa format data game. Di direktori koleksi seperti Games, Aether juga mempertimbangkan ukuran executable dan kecocokan nama. Nama produk dari metadata Windows dipakai bila tersedia. Pemindaian tidak menjalankan file yang ditemukan. Kartu kandidat menampilkan folder game secara terpisah dari lokasi save. Kandidat perlu diverifikasi, terutama jika game memakai launcher khusus atau prefix Wine di lokasi lain.

## Menjalankan game di Linux (alpha.6)

Di Pustaka game, periksa **Executable** dan **Runner** sebelum memilih **Mainkan**. Untuk game lokal, menu menampilkan path relatif dan ukuran file. Label **Disarankan** adalah perkiraan dari nama dan struktur folder. Periksa path lengkap di bawah menu, khususnya jika nama file sama.

Pilih **Masukkan path manual…** untuk memasukkan path absolut atau relatif terhadap folder instalasi, tanpa tanda kutip atau argumen. Contoh path relatif adalah `bin/x64_dx12/witcher3.exe`. Pilih runner yang sesuai. Aether memeriksa file saat peluncuran dan menolak symlink, path di luar instalasi, serta file bantu yang dikenali. Pilihan file dan runner tersimpan per instalasi. Deteksi save tidak memblokir peluncuran.

- Game terdaftar di Steam memakai handler `steam://` melalui `xdg-open`. Atur Proton di Steam. Aether hanya mengonfirmasi pengiriman permintaan.
- Game Linux lokal perlu izin eksekusi dan partisi yang mengizinkan eksekusi.
- Untuk game lokal Windows, pasang `umu-launcher` atau Wine lalu pilih **Periksa ulang**. UMU otomatis dapat mengunduh Proton. Versi Proton lokal dari pustaka Steam terdaftar dan compatibilitytools.d juga dapat dipilih. Tanpa UMU, Proton langsung memerlukan instalasi Steam lokal.
- Contoh uji di CachyOS — pasang partisi DATA, periksa perbedaan `steam/PBZ.exe` dan `platform/steam/PBZ.exe`, pilih executable yang sesuai dengan shortcut game dan pilih UMU, lalu pilih **Mainkan**. Periksa apakah menu utama muncul dan status berubah setelah keluar. Proses peluncur perantara dapat berakhir sebelum game ditutup.
- Prefix terpisah per game dan keluarga runner di `$XDG_DATA_HOME/aether-launcher/prefixes`. Berpindah keluarga runner bisa mengubah data lokal yang terlihat. Log stderr terakhir di `$XDG_DATA_HOME/aether-launcher/logs`. Nilai bawaan XDG_DATA_HOME adalah `~/.local/share`.

## Komponen Windows dan deteksi save lokal

Pada kartu game lokal, pilih runner lalu buka **Prefix dan komponen Windows**. Setelah menutup game, pilih **Pasang Visual C++ (vcrun2022)** jika diperlukan. Aether memanggil Winetricks dengan prefix yang ditampilkan. Wine memerlukan paket Winetricks. UMU memerlukan Proton dengan dukungan Winetricks. Proton langsung belum mendukung pemasangan dari panel ini. Aether tidak mengunduh komponen secara otomatis saat memindai.

Setelah membuat save dan keluar dari game, pilih **Periksa ulang**. Aether mencari kandidat di profil Windows dalam prefix UMU, Wine dan Proton milik instalasi tersebut, termasuk folder proyek dengan nama berbeda. Pemindaian dibatasi 4.096 entri per prefix dan enam tingkat di bawah folder profil yang dipilih. File kosong diabaikan. Aether hanya memeriksa nama dan metadata file. Save berformat khusus belum tentu terdeteksi.
