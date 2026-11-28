# Hydra Personal Cloud Backup — 0.3.14

Implementasi awal modul backup untuk salinan kode **Hydra Launcher 4.3.0 di Windows**. Tersedia installer dan aplikasi portable Windows x64 dengan runtime serta Ludusavi bawaan. Build, pemeriksaan tipe seluruh Hydra, dan uji membuka aplikasi/pengaturan backup di Windows telah berhasil. Pengujian game nyata dan penyedia cloud masih diperlukan.

Draft awal tetap tersedia di [docs/rancangan-auto-backup.md](docs/rancangan-auto-backup.md). Keputusan implementasi awal dan batas verifikasi tercatat di [docs/implementasi.md](docs/implementasi.md). Tahapan berikutnya ada di [roadmap Personal Cloud](docs/roadmap-personal-cloud.md).

Perubahan 0.3.14. Pemulihan profil lama dari backup lokal dapat memakai satu pilihan folder tujuan untuk semua file dalam satu folder sumber. Hydra memakai nama file asli.

Perubahan 0.3.13: pemulihan profil lama melewati entri yang absen pada versi backup dan dapat memakai folder save yang sudah terdeteksi meski nama autosave berbeda. Jika tujuan masih ambigu, Hydra meminta pemilihan lokasi.

Perubahan 0.3.12: pemulihan mendukung backup profil lama dengan lebih dari 100 lokasi save. Daftar tujuan yang panjang dapat dibuka di panel pemulihan.

Perubahan 0.3.11: pemulihan profil lama dapat diantrekan sebelum save pertama tersedia. Hydra memeriksa tujuan saat game ditutup, memakai satu profil yang cocok secara otomatis, atau meminta pilihan jika ada beberapa profil. Pemulihan dapat dibatalkan sebelum save mulai diganti. [Panduan pemulihan profil](docs/pemulihan-profil-lama.md).

Perubahan 0.3.10: pencarian backup di halaman game hanya menampilkan game aktif. Settings menampilkan profil lama terlebih dahulu dan menyediakan pemulihan per game dari detail profil. Restore mempertahankan slot tambahan dan melindungi lokasi save game lain.

Prioritas 0.3.9: [pencocokan akun Hydra dan OneDrive](docs/pencocokan-akun.md). Backup baru mencatat identitas pemilik; profil, sesi dan antrean dipisahkan per akun Hydra. Pemulihan lintas perangkat memerlukan akun yang cocok, sedangkan backup lama tanpa pemilik ditautkan melalui konfirmasi.

Perubahan 0.3.9: [pemulihan dari profil/perangkat lama](docs/pemulihan-profil-lama.md). Backup lokal atau OneDrive dapat dipilih setelah profil Hydra hilang, dipetakan ke lokasi save baru, lalu dipulihkan dengan konfirmasi dan backup pengaman.

Perubahan 0.3.8: unduhan/verifikasi OneDrive mendukung host `my.microsoftpersonalcontent.com` selain domain sebelumnya. Pengalihan ditangani manual maksimal tiga kali, dengan validasi HTTPS/domain pada setiap tujuan dan tanpa bearer token/cookie. Domain yang ditolak ditampilkan hanya sebagai hostname, tanpa path atau tanda tangan URL. 142 tes modul dan pemeriksaan Windows lulus; installer 0.3.8 sudah terbit. Host pada akun pengguna belum diketahui dan pengujian akun nyata belum dilakukan.

Perubahan 0.3.7: pembuatan folder OneDrive memakai ID folder induk yang diperoleh dari AppFolder; parameter konflik `fail` dikirim melalui URL. Ini mengganti POST melalui alias `special/approot` dan atribut konflik di badan JSON. Folder, identitas, izin AppFolder, backup dan antrean lama tetap dipakai. 135 tes modul dan pemeriksaan Windows lulus; installer 0.3.7 sudah terbit. Perbaikan belum diverifikasi pada akun pengguna.

Perubahan 0.3.6: respons gagal OneDrive kini menampilkan tahap operasi dan kode kesalahan Microsoft yang dikenali, tanpa pesan mentah/token/URL privat. Pembacaan metadata dan daftar folder yang ditolak 400 dapat dicoba sekali tanpa parameter proyeksi opsional. Operasi tulis tidak diulang oleh fallback tersebut; antrean tetap dipertahankan. Penyebab error 400 pada akun pengguna belum terkonfirmasi. Installer 0.3.6 sudah terbit; pemeriksaan Windows dan 132 tes modul lulus.

Perubahan 0.3.5: batas isi save OneDrive dinaikkan menjadi **128 MiB per versi** (10.000 file), dengan batas paket/pembacaan 192 MiB. Perbaikan mencakup unggahan dan pemulihan. Installer 0.3.5 sudah terbit; 128 tes modul dan pemeriksaan Windows lulus. Setelah memasang 0.3.5, gunakan **Unggah backup terbaru / coba lagi** untuk mengantrekan ulang versi lokal yang sebelumnya terlalu besar. Backup di atas 32 MiB memerlukan pembaca 0.3.5+ untuk pemulihan.

Perubahan 0.3.4: [folder OneDrive per nama game dan perangkat](docs/folder-onedrive.md), kompatibilitas baca lokasi lama, serta pesan kegagalan yang menyebut game dan ukuran save. Installer 0.3.4 sudah terbit. Folder baru muncul setelah unggahan baru berhasil; backup lama tetap dibaca dari lokasi semula. Batas pada 0.3.4 adalah 32 MiB dan 10.000 file per versi.

Perubahan 0.3.3: deduplikasi file antarversi OneDrive, antrean biner, retensi cloud otomatis opsional, perbaikan URL unduhan, dan [efisiensi background](docs/efisiensi-background.md). Indeks `.hpb` baru harus disimpan bersama data `.hpd` dan memerlukan pembaca 0.3.3+. Paket penuh lama tetap dapat dibaca. Installer 0.3.3 sudah terbit; rilis lama tetap tersedia.

Perubahan 0.3.2: [optimisasi alur dan ukuran backup](docs/optimisasi-penyimpanan.md), meliputi kompresi adaptif, penggunaan ulang isi backup terverifikasi dan pencegahan pengemasan unggahan duplikat. Tombol **Optimalkan backup lokal** dan **Optimalkan backup cloud** memeriksa riwayat dan meminta konfirmasi sebelum memproses versi lama. Backup terkompresi baru memerlukan pembaca lokal baru; backup lama dan transport `.hpb` tetap didukung.

## Paket Windows tanpa Node.js

**[Unduh installer Windows x64 terbaru](https://github.com/krisnapy/hydra-auto-save/releases/latest)**. Halaman rilis menyediakan setup, portable, panduan, dan checksum. Unduhan publik tidak memerlukan login GitHub.

0.3.1 memperbaiki alamat login OneDrive dengan mengikuti respons Microsoft, menyusun Personal Cloud menjadi satu kolom, serta menyembunyikan input Client ID. Tombol Hubungkan OneDrive memakai konfigurasi bawaan/tersimpan.

Paket sebelumnya **0.2.3 terverifikasi**: [Installer](https://github.com/krisnapy/hydra-auto-save/actions/runs/41245568250/artifacts/13059023197) · [Portable](https://github.com/krisnapy/hydra-auto-save/actions/runs/41245568250/artifacts/13059352420) · [Galeri tampilan](https://github.com/krisnapy/hydra-auto-save/actions/runs/41245568264/artifacts/13059601320).

Node.js dan Ludusavi tidak perlu dipasang terpisah. Paket menyertakan runtime dan Ludusavi. Artifact berlaku 30 hari. Publikasi rilis publik dilewati selama repository privat; checksum dan pengujian Windows tetap berjalan.

0.3.0 menambahkan OneDrive pribadi langsung: login Microsoft berkode, antrean unggahan yang tersimpan, serta unduhan versi ke riwayat lokal sebelum pemulihan manual. Client ID proyek sudah disediakan; pengguna cukup memilih Hubungkan OneDrive. [Panduan OneDrive dan batas tahap awal](docs/onedrive.md). Pengujian akun Microsoft nyata belum dilakukan; jangan menganggap hasil tes simulasi sebagai bukti unggahan nyata.

0.2.3 memperbarui bagian backup di halaman game: lokasi save di kiri, kartu status/tindakan di kanan, riwayat dibuka melalui Pulihkan, dan pilihan lanjutan masuk menu ⋯. Pada jendela sempit tampilan menjadi satu kolom. Proses backup, konfirmasi pemulihan dan backup pengaman tetap menggunakan layanan yang sama. Navigasi serta tampilan halaman lain Hydra tetap mengikuti launcher.

Workflow **Windows quick check** memeriksa perubahan kode dan menguji aplikasi/tray tanpa membuat installer. **Windows installer** dijalankan manual ketika paket akan dibagikan, serta otomatis saat versi paket atau konfigurasi pengemasan berubah. Keduanya memakai sumber Hydra 4.3.0 dan cache yang dipatok; pemeriksaan tipe berjalan bersamaan dengan kompilasi. **Verify Windows package** memeriksa checksum, startup dan menyediakan unduhan terpisah setelah build installer. **Game page visual tests** menguji komponen terbaru saat push, lalu membuka paket Windows dari build installer yang memicunya. [Panduan build dan pengukuran](docs/build-windows.md). Ini versi uji awal; aplikasi belum ditandatangani secara digital dan game/cloud nyata tetap perlu diuji.

Panduan pengguna: [panduan Windows](docs/panduan-windows.md). Tutup Hydra resmi sebelum memakai build ini; keduanya memakai profil lokal yang sama. Pilih folder instalasi berbeda. Build khusus ini memakai renderer lokal dan menonaktifkan pembaruan resmi otomatis agar integrasi backup tidak terganti. Keberhasilan build belum membuktikan pengujian semua game atau penyedia cloud.

## Yang sudah dibuat

- Isi save yang sama dengan backup normal terakhir dilewati setelah satu pembacaan sumber tanpa jeda kestabilan. Isi baru tetap melewati pemeriksaan kestabilan dan pemeriksaan setelah penyalinan. Sumber yang terus berubah mendapat jeda percobaan otomatis 5–60 detik per game.
- Pemantauan folder save selama Hydra berjalan, dengan debounce 1,5 detik dan pemeriksaan kestabilan isi 1,2 detik. Pemeriksaan cadangan tiap 60 detik ketika pemantauan sehat, atau 5 detik saat aktif/30 detik saat tray idle jika pemantauan tidak tersedia. Backup manual dan pemicu game ditutup tetap langsung masuk antrean.
- Jendela utama dilepaskan saat ditutup; menu tray dibuka langsung dari cache, dengan akses pengaturan dan status saat diperbarui. Polling antarmuka berhenti ketika tersembunyi; pengaturan identik tidak ditulis ulang. Layanan Hydra/backup tetap berjalan di tray, jadi CPU/RAM tidak menjadi nol.
- Deteksi file save melalui perintah preview Ludusavi. Game Steam dicocokkan dengan Steam ID; game kustom memakai judul persis. Kecocokan tidak pasti memerlukan pengaturan manual.
- Pemilihan file atau folder save manual melalui dialog Windows.
- Buka folder save membuka folder penyimpanan. Beberapa file dalam folder yang sama dikelompokkan menjadi satu lokasi; folder terpisah tetap tersedia masing-masing.
- Backup ke folder sinkronisasi lokal, dengan identitas perangkat tersendiri.
- Folder tujuan dilengkapi `DAFTAR GAME - <perangkat>.txt` yang memetakan nama game ke folder backup. Setiap folder game memiliki `_INFO GAME.txt` berisi nama game, ID, dan lokasi save. Keterangan diperbarui saat aplikasi dibuka, backup baru berhasil, atau **Buka folder backup** dipilih; backup lama yang masih terdaftar di profil ikut diberi keterangan. Nama folder internal tetap dipertahankan agar riwayat dan pemulihan kompatibel. Ini keterangan backup lokal, bukan perubahan nama paket `.hpb` di OneDrive.
- SHA-256 untuk membandingkan isi dan memeriksa integritas. Isi yang sama tidak membuat versi normal baru.
- Riwayat awal 10 versi normal per game **per perangkat**. Backup pengaman sebelum pemulihan tidak dihapus otomatis.
- Penanda selesai dan pemeriksaan kelengkapan sebelum versi ditampilkan untuk pemulihan.
- Backup manual, pemicu setelah game ditutup, pemulihan dengan konfirmasi, dan catatan aktivitas lokal.
- Antrean operasi yang memberi giliran pada permintaan pengguna setelah game aktif selesai diproses.
- Indikator proses diperbarui setiap 250 ms selama operasi berjalan melalui jalur khusus di memori, atau tiap detik saat idle: tahap operasi, jumlah file/lokasi pada tahap yang diketahui, serta hasil selesai/gagal terakhir per game. Bar memakai animasi transisi, tahap tanpa jumlah menampilkan aktivitas tanpa persentase perkiraan, dan status identik tidak menggambar ulang panel. Riwayat tetap diperbarui terpisah setiap 10 detik agar pemantauan progres tidak berulang kali membaca semua isi backup.
- Backup pengaman sebelum mengganti save, persiapan file sebelum pemulihan, serta rollback apabila penggantian lintas lokasi gagal.
- Penguncian peluncuran melalui Hydra selama pemulihan serta pemeriksaan proses sebelum mengganti save.

Tahap awal mencakup game PC **Steam dan custom** dengan executable diketahui. Game Epic yang dikelola Hydra, emulasi, dan Hydra Nexus tidak diintegrasikan ke modul ini.

## Coba mesin backup tanpa Hydra

Memerlukan Node.js 20.12 atau lebih baru. Mesin backup dan pengujiannya tidak memerlukan paket tambahan.

```sh
npm test
npm run demo
```

Demo membuat folder `.demo-…` tersendiri dalam proyek ini, berisi save contoh dan tujuan cloud contoh. Demo membuat dua versi, memulihkan versi pertama, lalu mempertahankan versi pengaman dari kondisi sebelum pemulihan. Demo tidak mengakses save game asli atau akun cloud.

## Pasang pada sumber Hydra

Gunakan salinan sumber yang bersih dari [Hydra v4.3.0](https://github.com/hydralauncher/hydra/tree/v4.3.0), commit `5845549311a20d485d027da875307fc70897bfdc`. Jangan arahkan ke folder aplikasi Hydra yang sudah terpasang: pemasang ini mengubah **kode sumber**.

Dari folder proyek ini, jalankan:

```sh
node scripts/apply-hydra.mjs "C:\Projects\hydra-4.3.0"
```

Pemasang memeriksa hash seluruh file yang akan dihubungkan sebelum menulis. Jika sumber berbeda, versi tidak cocok, atau file modul sudah ada, pemasang berhenti. Sumber asli disimpan di `.personal-backup-originals` dalam salinan Hydra. Pemasang tidak mengunduh Hydra, menjalankan Git, memasang dependensi Hydra, atau membangun executable.

Setelah itu, siapkan dependensi dan komponen native menggunakan prosedur build sumber Hydra pada Windows. Script upstream menyediakan `yarn typecheck` dan `yarn build:win`; build Windows terintegrasi telah berhasil melalui GitHub Actions. Simpan perubahan modul sebelum memperbarui Hydra; pembaruan resmi dapat mengganti salinan aplikasi yang dibangun sendiri.

## Pengaturan di Hydra hasil build

1. Buka **Settings → Personal Cloud Backup**.
2. Pilih folder backup lokal. Untuk OneDrive langsung, folder ini tidak perlu disinkronkan aplikasi lain; alternatifnya gunakan folder sinkronisasi seperti `Dropbox\Hydra Backups`.
3. Aktifkan **Auto Backup**. Modul mencoba menemukan Ludusavi bawaan Hydra. Jika tidak ditemukan, pilih `ludusavi.exe` secara manual.
4. Deteksi pertama mengunduh database Ludusavi ke pengaturan modul yang terpisah. Setelah database tersedia, deteksi memakai cache lokal. Tombol **Perbarui database lokasi save** tersedia untuk pembaruan berikutnya.
5. Buka halaman game untuk melihat lokasi, status, riwayat, **Backup sekarang**, dan **Pulihkan**. Untuk game yang belum dikenali, pilih file atau folder save manual.

Mematikan Auto Backup menghentikan penjadwalan berikutnya. Operasi yang sudah berjalan diselesaikan dengan aman. Tombol backup manual tetap dapat digunakan.

**Backup lokal selesai** berarti file lokal selesai dibuat. Untuk OneDrive langsung, periksa status unggahan terpisah pada panel OneDrive. Untuk folder sinkronisasi penyedia lain, periksa aplikasi cloud.

## Batas versi ini

Pengujian tampilan halaman game tersedia dalam [galeri dan laporan visual](docs/pengujian-tampilan.md): 36 pemeriksaan panel/interaksi pada dua ukuran jendela serta screenshot halaman game di aplikasi Windows telah lulus. Skenario backup/pemulihan visual memakai data contoh; belum menggantikan uji save game nyata.

- Installer dan portable `.exe` berhasil dibuat. Aplikasi portable berhasil dibuka di Windows CI; layanan backup, renderer lokal, pengaturan backup, dan Ludusavi bawaan terverifikasi. Instalasi interaktif di PC pengguna, game nyata, dan sinkronisasi OneDrive/Google Drive/Dropbox/pCloud belum diuji.
- Sebanyak 142 pengujian modul lulus di Windows dan lokal. Pemeriksaan tipe seluruh Hydra terintegrasi serta build Windows lulus. Ini belum membuktikan konsistensi save semua game.
- Ludusavi 0.29.0 asli telah diuji untuk pencarian Steam ID, judul persis, preview file save contoh, penanganan ID tidak dikenal, dan unduhan database. ID `1245620`, `292030`, dan `3751260` dikenali database; lokasi save nyata pada PC pengguna tetap perlu diuji. Database diunduh pada penggunaan pertama.
- Lokasi save relatif terhadap folder instalasi bergantung pada root instalasi yang dapat dikenali Ludusavi; lokasi instalasi Hydra belum diteruskan sebagai root pemindaian. Gunakan lokasi manual jika file tersebut belum ditemukan.
- Backup/riwayat yang ditawarkan untuk pemulihan hanya milik perangkat saat ini. Backup perangkat lain tetap terpisah; pemindahan/pemulihan lintas perangkat belum tersedia.
- Pemulihan memerlukan executable `.exe` langsung. Pemulihan diblokir jika ada proses dalam folder executable yang diketahui, peluncuran masih berlangsung, atau pemindaian proses gagal. Sesudah peluncuran melalui Hydra, ada jeda perlindungan 30 detik sebelum pemulihan diizinkan.
- Penulisan oleh game yang dibuka dari luar Hydra saat pemulihan berlangsung tetap memiliki celah waktu antara pemeriksaan proses dan penggantian file. Deteksi proses dan perilaku game dengan launcher/proses turunan perlu diuji di Windows.
- File yang stabil belum membuktikan konsistensi logis suatu game yang menulis banyak file. Versi setelah game ditutup perlu menjadi bagian dari pengujian tiap game.
- Symlink/junction dan folder yang saling bertumpuk ditolak. File Registry, save terlindungi/terenkripsi, dan file cloud yang belum tersedia secara lokal dapat memerlukan penanganan lain.
- Pemantauan file otomatis disegarkan setiap 60 detik. Penambahan slot save dapat terlambat ditemukan hingga pemindaian berikutnya. Jika semua lokasi save hilang, backup normal ditolak untuk menjaga riwayat lama.
- Mengubah lokasi save manual dapat membuat versi dari lokasi lama tidak dapat dipulihkan sampai pengaturan yang cocok dipilih kembali.
- Backup lokal belum dibatasi kuota total dan riwayat pengaman dapat terus memakai ruang disk. Versi OneDrive baru memakai indeks .hpb dan data bersama .hpd dengan kompresi adaptif, batas 128 MiB save per versi, serta batas antrean 512 MiB/1.000 pekerjaan. Retensi cloud otomatis tersedia sebagai pilihan dengan konfirmasi; backup pengaman tetap dipertahankan.
- Jika pemulihan terputus dan catatan pemulihan masih ada, pemulihan berikutnya diblokir. Pertahankan catatan, backup pengaman, serta folder `.hydra-previous-…` untuk pemeriksaan; jangan menghapusnya tanpa memastikan progres yang akan dipertahankan.

## Pemeriksaan integrasi tambahan

```sh
npm ci --ignore-scripts
npm run check:integration
```

Pemeriksaan ini menggunakan file sumber asli Hydra yang disertakan sebagai fixture uji. Dependensi pengembangan hanya dipakai untuk pemeriksaan TypeScript dan bundle; mesin backup memakai modul standar Node.js.

## Struktur proyek

| Lokasi | Isi |
| --- | --- |
| `module/` | Mesin backup, pengaturan/pemantauan, detektor Ludusavi, penguncian peluncuran |
| `integration/overlay/` | Penghubung Electron, IPC, komponen React, dan gaya tampilan |
| `integration/upstream.json` | Identitas tag/commit dan hash file Hydra yang diharapkan |
| `scripts/apply-hydra.mjs` | Pemasang integrasi dengan pemeriksaan sumber |
| `tests/` | Pengujian data, kegagalan, deteksi, dan pemasang integrasi |

Lihat [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) untuk sumber dan lisensi fixture Hydra.
