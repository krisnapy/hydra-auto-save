# Aether Launcher v2

Aether Launcher adalah aplikasi desktop mandiri untuk pustaka game dan perlindungan save. Deteksi berjalan secara lokal di Windows dan Linux tanpa binary Ludusavi, akun online, atau pemindaian semua drive.

## Deteksi otomatis

- Steam memakai manifest instalasi di semua pustaka yang terdaftar, termasuk pustaka di drive lain. Lokasi data Steam Cloud dibaca dari cache lokal per akun, lalu diperiksa terhadap file yang masih ada.
- Epic Games memakai manifest instalasi lokal. GOG memakai registry Windows dan metadata game di folder instalasi.
- Untuk game tanpa lokasi yang dikenal, Aether memeriksa folder dengan nama game atau nama folder instalasi di lokasi save Windows yang umum. Folder dengan file yang menyerupai save ditandai sebagai **kandidat**. Game tetap tercantum jika lokasi save belum ditemukan.
- The Witcher 3 tetap mengelompokkan file ke satu folder `gamesaves` di Documents aktif, termasuk Documents di OneDrive. Elden Ring tetap menampilkan satu lokasi per profil yang memiliki file save.

## Build pengembangan

Siapkan [prasyarat Tauri 2](https://v2.tauri.app/start/prerequisites/). Dari folder ini, jalankan `cargo run --locked`. Di Windows dan Linux, aplikasi memeriksa lokasi saat dibuka dan saat pengguna memilih **Periksa ulang**. Di macOS, jendela dapat dibuka untuk menguji UI dan tray.

Menutup jendela menutup WebView. Menu tray **Buka Aether Launcher** membuat jendela kembali. **Keluar** menghentikan proses. Di Linux, tutup game dan tunggu backup selesai sebelum memilih Keluar.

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

## Pengaturan save Linux

Pilih **Pengaturan save · Lokal dan OneDrive** lalu **Pilih folder**. Pemilih folder memakai KDialog atau Zenity. Aether menaruh riwayat di `AetherBackups/<identitas game>`. Mengganti direktori menonaktifkan jadwal lokal dan mengosongkan antrean di pengaturan. Arsip lama tetap tersimpan. Pengaturan berada di `$XDG_CONFIG_HOME/aether-launcher/backups.json`, secara default di `~/.config`.

Buka **Backup dan pemulihan** di kartu game. Satu lokasi dipilih otomatis. Untuk beberapa profil, pilih satu folder aktif. Periksa kandidat sebelum mencadangkan karena isi subfolder ikut disalin. File tersembunyi, symlink, aplikasi dan beberapa jenis skrip dilewati. Batas per versi 128 MiB data dan 10.000 file. Riwayat tidak dipangkas otomatis. Identitas memakai Steam App ID jika tersedia atau hash judul. Game lokal dengan judul sama dapat berbagi riwayat.

Pilih **Backup sekarang** saat game ditutup, atau aktifkan backup otomatis untuk folder pilihan. Backup otomatis memerlukan peluncuran melalui Aether dan proses launcher tetap aktif di tray. Steam dipantau melalui executable dan direktori kerja Wine di /proc. Jika proses tidak terdeteksi dalam 45 detik, lakukan backup manual. Launcher perantara dan sandbox dapat mengganggu deteksi. Tutup game sebelum restore, termasuk jika dijalankan di luar Aether.

Pilih versi lokal dan **Pulihkan**. Aether memeriksa checksum, identitas game dan jalur, menyiapkan file, membuat versi pengaman lokal kemudian mengganti file bernama sama. File lain tetap ada. Jika belum ada lokasi tujuan, buat save pertama dan periksa ulang. Format gzip Aether (.aev) terpisah dari arsip .hpb dan .hpd Hydra. Belum ada migrasi format lama.

### OneDrive pribadi

Di CachyOS, pasang `libsecret` dan aktifkan penyedia Secret Service desktop. Pilih **Hubungkan OneDrive**, buka login Microsoft, masukkan kode dan setujui akses folder aplikasi. Ikuti langkah [pendaftaran aplikasi OneDrive](../docs/onedrive.md). Simpan Application (client) ID untuk Aether v2 di GitHub Actions Secret `AETHER_V2_ONEDRIVE_CLIENT_ID` atau sediakan sebagai variabel environment saat build Linux lokal. Jangan sertakan client secret. Aether tidak memerlukan akun Hydra. Token refresh hanya disimpan dengan secret-tool.

Backup normal baru diunggah otomatis saat terhubung. Unggahan gagal dicoba kembali untuk akun yang sama setelah 10 detik dengan jeda bertahap hingga 5 menit dan saat launcher dibuka lagi. Versi pengaman tetap lokal. Untuk backup yang sudah ada, pilih versi lokal lalu **Unggah**. Pilih **Lihat versi OneDrive** lalu **Unduh ke lokal** sebelum memulihkan. Paket di folder aplikasi bernama `Aether-<game>-<versi>.aev` dan tidak dienkripsi ujung ke ujung. Putuskan koneksi untuk menghapus sesi lokal tanpa menghapus arsip di OneDrive.

### Persiapan game Windows

Saat **Mainkan** dipilih, Aether memeriksa impor PE executable, DLL di sebelah executable, folder sistem prefix dan catatan Winetricks. Dukungan otomatis mencakup Visual C++ 2010, 2012, 2013, 2015–2022 dan beberapa komponen DirectX (d3dx9_43, d3dcompiler_43, xinput). Installer bawaan game tidak dijalankan. Petunjuk Visual C++ dari Unreal, folder redistributable atau installscript.vdf memerlukan konfirmasi. DLL dinamis, versi DLL yang tidak cocok, dan .NET belum dideteksi lengkap. Bila pemasangan gagal, perbaiki runner lalu ulangi atau nonaktifkan instalasi otomatis di **Prefix dan komponen Windows**.

Uji desktop simulasi menggunakan `bun tests/desktop.mjs` dari direktori ini dengan Playwright dan Chromium terpasang.

## Overlay performa Linux

Pasang `mangohud` di CachyOS dan tambahkan `lib32-mangohud` untuk aplikasi 32-bit. Pilih **Periksa ulang**. Di kartu game, buka **Overlay performa**, pilih mode Ringkas atau Lengkap dan posisi. Preferensi tersimpan per instalasi dan berlaku pada peluncuran berikutnya. Shift kanan + F12 menampilkan atau menyembunyikan overlay. Mode Ringkas menampilkan FPS, ambang FPS yang dicapai 99% frame (1% low), waktu frame serta penggunaan CPU dan GPU. Mode Lengkap menambahkan grafik waktu frame, suhu, RAM dan VRAM sesuai dukungan perangkat.

Aether membungkus proses game native dan Wine dengan MangoHud. UMU dan Proton langsung memakai layer Vulkan. Untuk Steam, salin opsi yang ditampilkan ke Properties, Launch Options. Steam yang sudah berjalan mengatur sendiri lingkungan proses anaknya. Untuk mematikan, hapus opsi terkait di Steam.

## Save Unreal di folder instalasi

Aether juga memeriksa `Saved/SaveGames` di folder utama dan satu tingkat folder proyek seperti `ProjectPBZ/Saved/SaveGames/Steam/<ID>`. Setiap profil dengan file save yang dikenali dan tidak kosong muncul sebagai kandidat terpisah. Buka rincian lokasi untuk melihat jalur yang diperiksa. Jika belum ada save, buat progres hingga game menyimpan dan tutup game. Gunakan **Cari ulang save** bila perlu.

### Database save Linux mulai alpha.9

Paket Linux menyertakan indeks SQLite terkompresi dari [Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest), bersumber dari PCGamingWiki dan Steam. Aether memakai data YAML tanpa menjalankan Ludusavi. Pemeriksaan HTTPS dengan ETag berjalan saat aplikasi aktif, sekali sehari setelah berhasil, dan mencoba lagi tiap jam jika gagal. Pembaruan mengganti indeks secara atomik setelah validasi. Indeks berada di `$XDG_DATA_HOME/aether-launcher/manifest-v1.sqlite` (default `~/.local/share/aether-launcher/`). Build lokal tanpa seed mengunduh data saat pertama online.

Klik **Periksa ulang** untuk menerapkan data baru. AppID Steam diprioritaskan sebelum judul. Hasil digabung dengan Steam Cloud lokal, aturan Aether dan kandidat dari prefix atau instalasi. Dukungan terbatas pada pola folder/file Linux dan Windows dalam prefix yang dikenali. Registry, konfigurasi saja, pola rekursif dan jalur yang tidak aman dilewati. Periksa lokasi sebelum mengaktifkan backup karena Aether menyalin isi folder. Lisensi MIT manifest tersedia di bawah daftar game.

### Pustaka manual dan lokasi OneDrive di Linux (alpha.10)

Buka **Kelola pustaka**. Pilih executable ELF atau .exe dan beri judul, atau pilih folder koleksi (untuk Steam pilih induk steamapps). Jalur bisa diketik atau dipilih lewat KDialog atau Zenity. **Hapus dari pustaka** menyembunyikan entri lintas pemindaian. **Tampilkan kembali** membatalkannya. **Lupakan sumber** menghapus rujukan manual saja. Konfigurasi ada di `$XDG_DATA_HOME/aether-launcher/library.json`.

Di **Pengaturan save**, hubungkan OneDrive dan pilih **Lihat lokasi OneDrive**. Folder aplikasi Microsoft Graph `/me/drive/special/approot` menyimpan file langsung sebagai `Aether-<ID game>-<versi>.aev`. Nama tepat muncul di **Backup dan pemulihan** setelah memilih versi OneDrive. ID game memakai steam-<AppID> atau local-<hash judul>. Mengubah judul game lokal bisa mengubah riwayat yang ditampilkan.

### Mode bermain Linux mulai alpha.11

**Saat bermain · Daya dan tray** menyediakan dua opsi aktif secara default. Aether meminta pencegahan idle dan suspend otomatis melalui D-Bus selama sesi game. Kunci manual tetap tersedia. Status permintaan tampil di kartu game. Steam perlu terdeteksi dari proses game di folder instalasi. Jika game memakai launcher eksternal yang tidak terdeteksi, periksa status daya desktop.

Setelah tiga detik Aether melepas jendela WebKit jika tray terdeteksi. Jalankan Aether lagi atau pilih **Buka Aether Launcher** di tray untuk kembali ke proses yang sama. **Keluar** menghentikan pemantauan, backup setelah bermain dan pencegahan idle. Perubahan berlaku untuk sesi game berikutnya.

### Metadata game di Linux

Aether memuat poster dan hero dari CDN Steam untuk App ID yang terdeteksi. Untuk game standalone tanpa ID, Aether mencari judul di Steam dan hanya memilih kecocokan yang unik. Artwork IGDB atau ilustrasi bawaan tampil jika aset Steam tidak tersedia.

Nama, deskripsi, dan ikon achievement berasal dari katalog publik Steam. Aether membaca progres dari cache lokal Steam untuk profil terakhir atau dari `AppData/Roaming/GSE Saves/<AppID>/achievements.json` pada satu prefix game standalone yang cocok. Progres ditandai belum tersedia jika sumber lokal belum ada, formatnya berbeda, atau beberapa profil bertentangan. Aether tidak mengubah file progres atau menyinkronkannya ke Steam. Waktu bermain berasal dari sesi yang diluncurkan melalui Aether dan disimpan saat sesi selesai di `$XDG_DATA_HOME/aether-launcher/playtime.json` (atau `~/.local/share/aether-launcher/playtime.json`).

Detail game menampilkan estimasi cerita utama, cerita + konten sampingan, dan 100%. Build Linux dengan proxy Aether mengambil estimasi HowLongToBeat melalui API.SH saat detail dibuka. IGDB yang dikonfigurasi secara terpisah dapat menjadi sumber cadangan.

Sumber data [Steam Web API](https://partner.steamgames.com/doc/webapi/ISteamUserStats), [API.SH untuk HowLongToBeat](https://api.sh/docs/howlongtobeat-search) dan [IGDB API](https://api-docs.igdb.com/#game-time-to-beat).

#### Deploy proxy estimasi API.SH

1. Buat key di dashboard [API.SH](https://app.api.sh/). API.SH mengenakan satu kredit per pencarian yang diproses. Atur batas pemakaian yang sesuai untuk key ini.
2. Dari `aether-launcher/services/igdb`, login ke Wrangler, deploy Worker, lalu masukkan API key pada prompt secret.

   ```sh
   npx wrangler login
   npx wrangler deploy
   npx wrangler secret put APISH_KEY
   ```

3. Isi variabel repository GitHub Actions `AETHER_ESTIMATES_PROXY_URL` dengan URL dasar HTTPS Worker tanpa path. Pengguna Aether tidak perlu mengisi API key.
4. Jalankan workflow **Aether Launcher Linux packages**. Langkah **Check live API.SH estimates** menguji ketiga durasi The Witcher 3: Wild Hunt. Gunakan paket untuk rilis estimasi otomatis setelah langkah tersebut mencatat `API.SH estimates: verified for The Witcher 3: Wild Hunt`.

Worker hanya mengembalikan judul dan durasi dalam detik dari kecocokan judul yang unik. Respons disimpan di cache Cloudflare, dan batas laju Worker berlaku per lokasi Cloudflare.

Untuk memakai IGDB sebagai cadangan, simpan `IGDB_CLIENT_ID` dan `IGDB_CLIENT_SECRET` sebagai secret Worker dan isi variabel `AETHER_IGDB_PROXY_URL`. Kredensial IGDB pribadi tetap bisa dikonfigurasi melalui Pengaturan dan keyring Secret Service (`libsecret`).
