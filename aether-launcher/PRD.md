# PRD Aether Launcher v2

**Platform** — Windows terlebih dahulu

**Status** — Fondasi alpha, 28 November 2026 WITA

Aether Launcher menyatukan pustaka, progres bermain, dan cadangan save dalam satu aplikasi desktop yang dapat berjalan dari tray. Backup dan pemulihan lokal dapat digunakan tanpa autentikasi. Prioritas awal adalah pemulihan yang aman dan penggunaan sumber daya tray yang terukur.

## Layar produk

| Referensi | Penerapan |
| --- | --- |
| [Modern Game Library & Collection](https://www.figma.com/design/x3sZdwRJlsMAk9X16iQdEo/Untitled?node-id=1-684) | Pustaka dengan pencarian, filter koleksi, sorotan game, tombol Mainkan, dan ringkasan status cadangan. |
| [Cloud Save & Playtime Analytics](https://www.figma.com/design/x3sZdwRJlsMAk9X16iQdEo/Untitled?node-id=1-1169) | Cadangan lokal dan OneDrive tampil dalam satu layar, dengan riwayat versi dan status transfer. Analitik waktu bermain memakai sesi yang tercatat. |
| [Achievements & Trophy Showcase](https://www.figma.com/design/x3sZdwRJlsMAk9X16iQdEo/Untitled?node-id=1-1826) | Tampilkan ringkasan pencapaian dan estimasi cerita utama di header detail. Berikan daftar progres dan kategori estimasi tambahan saat data tersedia. |

Terapkan token permukaan obsidian, aksi indigo, dan status cyan dari referensi Aether Gaming OS. Pastikan nama game dan jalur panjang dapat dibaca pada skala Windows 100%, 125%, dan 150%. Semua status dapat dibedakan dari teks.

## Deteksi save dan pemulihan

- Mulai dengan katalog aturan Rust yang menghubungkan game, ID toko, lokasi Windows, pola save, dan struktur profil. Ambil konfigurasi Documents dan Roaming AppData dari Windows. Deteksi berjalan lokal tanpa biner Ludusavi. Perluas cakupan memakai fixture yang dapat diperiksa, dan simpan folder yang dipilih pengguna untuk game tanpa aturan.
- Untuk backup The Witcher 3, petakan jalur relatif `The Witcher 3\gamesaves` ke Documents aktif. Sebanyak 79 file dari folder lama menjadi satu tujuan. Validasi entri arsip dan jalur relatif sebelum menyiapkan file. Laporkan entri kosong secara terpisah.
- Untuk game dengan satu profil valid, isi target secara otomatis. Jika ada beberapa, tampilkan pilihan per ID dengan tombol **Pulihkan di sini**. Minta konfirmasi versi backup, profil dan dampak penggantian sebelum menjadwalkan pemulihan.
- Tampilkan **Menunggu folder save** jika game belum membuat tujuan. Pemantauan dimulai dari induk terdekat yang sudah ada dan berhenti ketika antrean berakhir. Tampilkan **Menunggu game ditutup** jika game masih aktif. Jika tujuan siap dan game tertutup, langsung jalankan permintaan yang sudah dikonfirmasi.
- Pembatalan tersedia ketika menunggu atau menyiapkan file. Buat backup pengaman, validasi target kembali, dan catat penggantian file untuk pemulihan setelah kegagalan. Pastikan akses ke target lama melalui import eksplisit, termasuk backup lokal tanpa metadata pemilik dan arsip OneDrive versi lama.
- Verifikasi kompatibilitas dengan contoh backup v0.3.14 sebelum menawarkan migrasi produksi.

## Pustaka, data dan autentikasi

- SQLite menyimpan game lokal, referensi toko, instalasi manual, sesi, lokasi save, versi backup, antrean, dan cache metadata. Steam App ID dan ID IGDB disimpan sebagai ID eksternal terpisah. Instalasi dan pengelolaan save tetap tersedia saat koneksi terputus.
- Backend berdasarkan permintaan melindungi kredensial API dan menyediakan cache metadata. IGDB menjadi kandidat untuk metadata dan estimasi waktu tamat. Steam menjadi kandidat untuk progres pencapaian. Validasi cakupan, izin, dan batas akses sebelum mengaktifkan integrasi pada build publik.
- Steam dan Microsoft ditautkan secara opsional. Verifikasi SteamID melalui Steam OpenID dan tampilkan status privat atau data tidak tersedia. Gunakan OAuth desktop dengan PKCE untuk OneDrive, scope folder aplikasi, dan penyimpanan token Windows. Uji akses cadangan lama jika registrasi Microsoft berubah. Akun Aether sendiri berada di luar lingkup awal.

## Tahapan dan penerimaan

1. **Fondasi alpha.** Deteksi dua game pertama, tampilkan jalur beserta profil, dan jalankan UI terpisah dari proses tray. Ukur konsumsi RAM dan CPU pada Windows saat jendela terbuka dan setelah ditutup.
2. **Cadangan lokal dan pemulihan.** Tambahkan penyimpanan, backup atomik, pembatalan, antrean dan pemantauan Rust, lalu import backup lama. Uji satu tujuan untuk 79 file, Documents di OneDrive, nol hingga beberapa profil, serta game yang terbuka saat permintaan masuk.
3. **Pustaka.** Tambahkan discovery toko, impor aplikasi manual, peluncuran game, dan sesi bermain. Sambungkan metadata dan pencapaian terverifikasi. Estimasi cerita utama tampil di header jika datanya tersedia.
4. **OneDrive dan installer.** Uji autentikasi opsional, cadangan offline yang diunggah setelah koneksi kembali, serta migrasi. Ukur startup, RAM dan CPU tray, dan puncak memori backup/restore dengan fixture yang sama seperti baseline v0.3.14. Verifikasi installer NSIS pada Windows bersih.
