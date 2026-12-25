# Pembaruan Aether

Versi alpha.4 dan alpha.5 membaca `updates/alpha.json` untuk naik langsung ke alpha.6. Pertahankan manifest bersama ini pada alpha.6 agar klien lama selalu mendapat ketiga paket. Mulai rilis resmi alpha.6, aplikasi membaca `updates/windows/{channel}.json` untuk NSIS dan `updates/linux/{channel}.json` untuk AppImage serta pacman. Cache juga dipisahkan per platform. Kanal Stabil tetap kosong sampai rilis stabil pertama.

Versi pratinjau memakai kanal Pratinjau secara default. Pilih Stabil untuk menunggu versi stabil yang lebih baru. Launcher memakai cache pemeriksaan yang berhasil selama 6 jam. Tombol **Cek update** meminta manifest dengan parameter waktu unik. Jika GitHub Raw gagal atau versi pada pemeriksaan manual belum lebih baru, Aether memeriksa GitHub Contents API dan mengambil versi tertinggi dengan tanda tangan valid. Selagi jendela terbuka, pemeriksaan diulang setiap 6 jam. Setelah jendela ditutup, pemeriksaan berikutnya dilakukan saat jendela dibuka kembali.

Launcher memverifikasi tanda tangan Ed25519 pada kanal, versi dan tiga checksum SHA-256 sebelum mengunduh dari GitHub Releases. Unduhan disimpan di cache pengguna dan diverifikasi ulang sebelum instalasi. **Nanti** menunda instalasi. **Pasang dan mulai ulang** menjalankan installer NSIS, mengganti AppImage di direktori yang dapat ditulis, atau meminta otorisasi polkit untuk pacman. Installer pacman memeriksa lagi tanda tangan, checksum, versi dan nama paket di direktori sementara milik root. Tidak ada perubahan pada pacman.conf. Diperlukan agen autentikasi polkit aktif di desktop. Simpan AppImage di folder milik pengguna.

## Rilis pemelihara

1. Pilih versi baru yang belum pernah dirilis di repositori. Setiap tag `aether-v<VERSION>` dipakai sekali, termasuk untuk rilis satu platform. Perbarui Cargo.toml, Cargo.lock, tauri.conf.json dan PKGBUILD. Gunakan format `-alpha.7` dan padanan `_alpha.7` untuk pacman. Pertahankan pkgrel=1.
2. Tambahkan `[linux-only]` atau `[windows-only]` pada pesan commit untuk membangun satu platform. Tanpa penanda, kedua workflow berjalan. Periksa hasil untuk commit yang dimaksud dan ambil checksum file installer dari log. Checksum ZIP artefak GitHub berbeda dari checksum installer.
3. Pilih satu perintah berikut sesuai target. Gunakan OpenSSL 3 di mesin penandatangan. Kunci privat tetap berada di `~/.config/aether-release/ed25519.pem` dan tidak boleh masuk repositori, log atau artefak CI. Untuk rilis stabil, gunakan `stable` dan versi tanpa akhiran prarilis.

```sh
# Linux
python3 updates/sign.py alpha --linux-run "$LINUX_RUN" --hashes "$APPIMAGE_SHA256" "$PACMAN_SHA256"

# Windows
python3 updates/sign.py alpha --windows-run "$WINDOWS_RUN" --hashes "$NSIS_SHA256"

# Kedua platform
python3 updates/sign.py alpha --windows-run "$WINDOWS_RUN" --linux-run "$LINUX_RUN" \
  --hashes "$NSIS_SHA256" "$APPIMAGE_SHA256" "$PACMAN_SHA256"
```

4. Periksa `updates/candidate.json` dan `updates/publish.json`. Slot SHA-256 berisi 64 nol menandai paket yang tidak tersedia dan ditolak updater untuk platform tersebut. Terbitkan kedua file dalam satu commit pada `v2/aether-launcher`. Workflow memverifikasi tanda tangan dan checksum, lalu menguji helper pacman sebelumnya bila ID build sebelumnya tersedia.
5. Setelah rilis berhasil, cocokkan checksum aset dengan manifest bertanda tangan. Salin `updates/candidate.json` ke `updates/<platform>/<channel>.json` hanya untuk platform yang diterbitkan. Aktifkan dalam commit terpisah. Pertahankan feed platform lain dan manifest bersama untuk klien lama. Jangan menimpa aset yang sudah terbit.
6. Uji pembaruan dari versi sebelumnya dan periksa versi setelah restart. Untuk pacman gunakan desktop dengan agen polkit aktif.

Tanda tangan manifest tidak menggantikan Windows Authenticode atau tanda tangan GPG repositori Arch. Paket lokal yang ditolak oleh kebijakan sistem tidak boleh dipasang dengan menonaktifkan kebijakan itu.
