# Menginstal Coding Assistant

Halaman ini mencakup setiap jalur instalasi yang didukung dan penanganan masalah umum saat instalasi gagal, termasuk **Linux ARM64** dan platform lainnya.

Jika Anda hanya menginginkan versi singkat, lihat [README utama](../../README.md#install) atau [README Bahasa Indonesia](../i18n/README.id.md#pemasangan).

Perintah `latest` memilih rilis stabil terbaru yang sudah diterbitkan di
[GitHub Releases](https://github.com/coding-assistant-hq/CodingAssistant/releases/latest),
bukan build kandidat dari kode sumber.

---

## 1. Skrip Instalasi Web (macOS & Linux)

Untuk instalasi baru di macOS dan Linux, gunakan installer resmi GitHub:

```bash
curl -fsSL https://coding-assistant.net/install.sh | sh
```

Skrip ini akan mengunduh biner rilis `coding-assistant` dan `ca` yang cocok, memverifikasinya terhadap `coding-assistant-artifacts-sha256.txt`, dan menginstalnya ke `~/.local/bin` secara bawaan. Nama aset `coding-assistant-tui-*` hanya dipertahankan untuk kompatibilitas updater lama dan bukan perintah ketiga.

Di Windows, pilih installer atau arsip yang sesuai dari
[GitHub Releases](https://github.com/coding-assistant-hq/CodingAssistant/releases/latest).
Untuk instalasi biner langsung yang sudah ada:

```bash
coding-assistant update --check
coding-assistant update
```

Updater menampilkan jalur executable yang diperbarui dan mencoba GitHub lebih
dahulu. Build yang lebih baru tetap dipertahankan; build kandidat tidak diturunkan
ke rilis publik sebelumnya. npm dan Cargo tetap tersedia sebagai pilihan sekunder.

### Direktori sudah terisi atau instalasi dikelola paket

Installer tidak memakai `sudo` otomatis dan menolak berkas berbeda atau symlink
yang sudah ada. Updater juga mempertahankan berkas milik pengelola paket dan
menolak perintah lain di direktori yang sama bila isinya berbeda. Untuk migrasi,
buat direktori pengguna baru tanpa menghapus instalasi lama:

```bash
mkdir -p "$HOME/.local"
coding_assistant_install_dir="$(mktemp -d "$HOME/.local/coding-assistant-release.XXXXXX")"
curl -fsSL https://coding-assistant.net/install.sh | CODING_ASSISTANT_INSTALL_DIR="$coding_assistant_install_dir" sh
"$coding_assistant_install_dir/coding-assistant" --version
export PATH="$coding_assistant_install_dir:$PATH"
hash -r
command -v coding-assistant ca
```

Setelah memverifikasi versi dan jalurnya, simpan direktori tersebut di awal PATH
dalam konfigurasi shell. Pembaruan berikutnya memakai
`"$coding_assistant_install_dir/coding-assistant" update`. Gunakan pengelola paket untuk memperbarui
salinan yang tetap dikelola npm atau Cargo. Lihat
[panduan migrasi dan PATH](../INSTALL.md#migrating-from-npm-cargo-or-another-installation)
untuk rincian, termasuk Windows.

---

## 2. Platform yang Didukung

Rilis GitHub terbaru menyediakan aset berikut. Adanya aset bukan bukti pengujian
pada setiap perangkat; Android/Termux tetap berstatus pratinjau. Jalur npm dan
Cargo bergantung pada paket yang diterbitkan dan dukungan platformnya.

| Platform | Arsitektur | Aset Rilis GitHub | `npm install` | `cargo install` |
| --- | --- | --- | :---: | :---: |
| Linux | x64 (x86_64) | `coding-assistant-linux-x64`, `ca-linux-x64` | ✅ | ✅ |
| Linux | arm64 | `coding-assistant-linux-arm64`, `ca-linux-arm64` | ✅ | ✅ |
| Android / Termux | arm64 (aarch64) | `coding-assistant-android-arm64.tar.gz` (pratinjau) | ⚠️ Pratinjau | ⚠️ Pratinjau |
| macOS | x64 | `coding-assistant-macos-x64`, `ca-macos-x64` | ✅ | ✅ |
| macOS | arm64 (M-series) | `coding-assistant-macos-arm64`, `ca-macos-arm64` | ✅ | ✅ |
| Windows | x64 | `coding-assistant-windows-x64.exe`, `ca-windows-x64.exe` | ✅ | ✅ |
| Windows | arm64 | `coding-assistant-windows-arm64.exe`, `ca-windows-arm64.exe` | ✅ | ✅ |

Untuk platform tanpa prebuilt yang kompatibel, periksa dukungan toolchain dan
dependensinya pada [panduan build dari sumber](../INSTALL.md#7-build-from-source).

---

## 3. Instalasi via npm

npm adalah pilihan instalasi sekunder yang memakai paket yang sudah diterbitkan:

```bash
npm install -g coding-assistant
```

Bagi pengguna Linux/macOS, pastikan direktori biner global npm berada di dalam `$PATH` Anda.

---

## 4. Instalasi via Cargo (Kompilasi dari Sumber Kode)

Jika Anda ingin mengompilasi biner langsung dari sumber kode menggunakan Rust:

```bash
cargo install coding-assistant-cli --locked
```

Persyaratan sistem:
- Rust toolchain (versi stable terbaru)
- Dependensi `libdbus-1-dev` atau `pkg-config` pada Linux untuk integrasi keyring OS.

---

## 5. Android / Termux

Termux berjalan di atas Bionic libc Android dan menggunakan `$PREFIX` sebagai
awalan Unix-nya. Dukungan perangkat tetap **pratinjau**. Gunakan arsip Android
`coding-assistant-android-arm64.tar.gz` dari rilis GitHub yang menyediakannya,
verifikasi dengan `coding-assistant-bundles-sha256.txt` dari rilis yang sama,
lalu jalankan installer arsip dengan `PREFIX="$PREFIX"`.
Ikuti [langkah Android / Termux](../INSTALL.md#android--termux-arm64).
Installer web macOS/Linux dan aset `coding-assistant-linux-arm64` bukan jalur Android.

Jika tidak ada arsip Android yang kompatibel atau Anda sedang memvalidasi build
dari sumber, Cargo tetap menjadi pilihan pratinjau di dalam Termux:

```bash
pkg install -y rust clang pkg-config make git
cargo install coding-assistant-cli --locked
```

---

## 6. Migrasi dari `deepseek-tui`

Jika Anda sebelumnya menggunakan `deepseek-tui` atau menemui
`MISSING_COMPANION_BINARY`, gunakan migrasi GitHub ke direktori baru di atas dan
periksa jalur `coding-assistant` serta `ca`. Runtime saat ini berada dalam satu biner;
tidak perlu mengunduh runtime pendamping lain.

Instalasi baru memakai `~/.coding-assistant/`; konfigurasi dan sesi lama di
`~/.deepseek/` tetap dapat dibaca sebagai fallback dan tidak dihapus otomatis.
Lihat [jalur lama](../LEGACY_PATHS.md) dan [catatan perubahan nama](REBRAND.md).
