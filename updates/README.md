# Pembaruan Aether

Versi 2.0.0-alpha.4 perlu dipasang sekali secara manual. Versi pratinjau memakai kanal Pratinjau secara default. Pilih Stabil untuk menunggu versi stabil yang lebih baru. Launcher memakai cache pemeriksaan yang berhasil selama 12 jam. Tombol **Cek update** melewati cache. Selagi jendela terbuka, pemeriksaan diulang setiap 12 jam. Setelah jendela ditutup, pemeriksaan berikutnya dilakukan saat jendela dibuka kembali.

Launcher memverifikasi tanda tangan Ed25519 pada kanal, versi dan tiga checksum SHA-256 sebelum mengunduh dari GitHub Releases. Unduhan disimpan di cache pengguna dan diverifikasi ulang sebelum instalasi. **Nanti** menunda instalasi. **Pasang dan mulai ulang** menjalankan installer NSIS, mengganti AppImage di direktori yang dapat ditulis, atau meminta otorisasi polkit untuk pacman. Installer pacman memeriksa lagi tanda tangan, checksum, versi dan nama paket di direktori sementara milik root. Tidak ada perubahan pada pacman.conf. Diperlukan agen autentikasi polkit aktif di desktop. Simpan AppImage di folder milik pengguna.

## Rilis pemelihara

1. Naikkan versi di Cargo.toml, Cargo.lock, tauri.conf.json dan PKGBUILD. Gunakan akhiran semver seperti `-alpha.5` dan padanan `_alpha.5` untuk pacman. Pertahankan pkgrel=1 untuk versi baru.
2. Tunggu kedua workflow installer untuk commit yang sama berhasil. Periksa checksum file instalasi yang tercatat di log. Gunakan SHA-256 binary yang diekstrak, bukan SHA-256 arsip ZIP GitHub.
3. Jalankan perintah berikut dari akar repositori pada mesin penandatangan yang memakai OpenSSL 3. Kunci privat berada di `~/.config/aether-release/ed25519.pem`. Simpan cadangan terenkripsi terpisah. Jangan masukkan kunci privat ke Git, log, artefak CI atau percakapan.

```sh
python3 updates/sign.py alpha --windows-run "$WINDOWS_RUN" --linux-run "$LINUX_RUN" \
  --hashes "$NSIS_SHA256" "$APPIMAGE_SHA256" "$PACMAN_SHA256"
```

4. Untuk rilis stabil, gunakan `stable` dan versi tanpa akhiran prarilis. Tinjau lalu masukkan `updates/candidate.json` dan `updates/publish.json` dalam satu commit pada branch `v2/aether-launcher`. Workflow Aether signed release memverifikasi ulang paket sebelum mengunggah ke tag `aether-v<VERSION>`. Jangan mengubah aset versi yang sudah diterbitkan. Pastikan rilis berhasil sebelum mengumumkan update. Jika tersedia, workflow menguji upgrade dari paket Linux sebelumnya. Setelah memeriksa checksum aset rilis, salin isi `updates/candidate.json` ke `updates/alpha.json` atau `updates/stable.json` sesuai kanal dan terbitkan perubahan itu dalam commit terpisah. Langkah ini mengaktifkan update setelah semua aset siap.
5. Uji versi sebelumnya pada Windows, AppImage, dan CachyOS dengan agen polkit. Konfirmasikan versi setelah aplikasi dibuka ulang. Jika versi bermasalah, terbitkan versi perbaikan yang lebih baru.

Tanda tangan manifest tidak menggantikan Windows Authenticode atau tanda tangan GPG repositori Arch. Paket lokal yang ditolak oleh kebijakan sistem tidak boleh dipasang dengan menonaktifkan kebijakan itu.
