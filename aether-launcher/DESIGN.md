# Aether v2 · Fondasi UI

Acuan visual berasal dari halaman Figma **Aether v2 • Draft 01**. Implementasi desktop memakai HTML, CSS, dan modul JavaScript lokal. Semua aset harus ikut dalam paket Tauri dan berfungsi tanpa jaringan.

## Sistem visual

- Gunakan token di `frontend/style.css`. Latar memakai `--base`, panel memakai `--panel`, dan kartu memakai `--surface`. Indigo untuk aksi utama, sian untuk status positif, merah muda untuk aksi hapus.
- Inter dengan fallback font sistem. Ukuran dasar 14 px, judul bagian 24 px, judul halaman 32 px. Judul kartu maksimal dua baris dengan teks lengkap pada atribut title dan halaman detail.
- Sidebar tetap pada layar lebar, navigasi horizontal pada lebar 740 px atau kurang. Lebar minimum aplikasi 420 px. Gunakan grid otomatis dengan jarak 18 px dan dua kolom pada jendela kecil.
- Ilustrasi lokal summit, orbit, dan city adalah sampul sementara. Saat metadata tersedia, gunakan sampul resmi yang diizinkan dan simpan cache lokal. Pertahankan ilustrasi saat offline atau gambar gagal dimuat.

## Perilaku

- Pustaka berisi game terakhir yang diluncurkan lewat Aether atau entri pertama jika riwayat kosong. Ctrl+K memfokuskan pencarian. Filter dan pengurutan bekerja pada hasil deteksi terakhir.
- Riwayat lokal menyimpan hingga 20 ID peluncuran. Menu baru dimainkan menampilkan empat yang masih terpasang. Jangan simpulkan durasi atau progres dari urutan riwayat.
- Detail memuat kontrol game terpilih. Bedakan kandidat folder, lokasi save yang ditemukan, dan status backup. Koneksi OneDrive tidak membuktikan save sudah tersinkron.
- Achievement dan estimasi tamat menunggu sumber data. Jangan tampilkan persentase atau durasi rekaan.
- Uji alur dengan `bun tests/desktop.mjs` dan Playwright. IPC simulasi tidak mengakses save asli. Verifikasi akhir perlu dilakukan di WebKitGTK pada Linux.
