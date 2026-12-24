# Roblox Account Manager V2

Aplikasi Windows untuk menyimpan akun Roblox dan masuk ke game dengan akun yang kamu pilih. Dibuat ulang dari nol dengan alur sesederhana [Roblox Account Manager lama](https://github.com/ic3w0lf22/Roblox-Account-Manager).

## Fitur

- **Akun**: tambah lewat login di jendela Roblox, tempel cookie (`username:password:cookie`, `username:cookie`, atau `cookie`, satu per baris; password ikut disimpan dan bisa disalin dari menu akun), atau impor `AccountData.json` dari RAM lama. Ada grup, alias, catatan, pencarian, dan urutan dengan seret.
- **Main**: isi Place ID, link game, link private server, atau `@username`, lalu luncurkan satu atau beberapa akun dengan jeda di antaranya. Game yang pernah dimainkan bisa disimpan.
- **Server**: lihat server publik dan masuk ke server tertentu.
- **Browser terpisah**: tombol jendela di tiap akun membuka roblox.com dalam keadaan sudah login, di browser milik aplikasi ini. Cookie dan riwayatnya terpisah dari browser utamamu dan dari akun lain, dan proxy akun itu dipakai kalau ada.
- **Performa**: batas FPS, kualitas grafis, volume, prioritas proses, dan beberapa FastFlag yang diizinkan Roblox. Mati secara default, dan pengaturan asli dikembalikan saat dimatikan.
- **Proxy**: HTTP, HTTPS, dan SOCKS5, untuk semua akun atau per akun.
- Bahasa Indonesia dan Inggris, tema gelap (default) dan terang.

## Yang sengaja tidak ada

Auto clicker, anti-AFK, multi-instance, script, web server, dan remote access.

Aplikasi ini tidak membuka batas satu Roblox. Kalau kamu menjalankan aplikasi multi-instance sendiri, peluncuran beberapa akun tetap berjalan karena aplikasi ini tidak menyentuh Roblox yang sudah terbuka.

## Cookie dan IP kamu

Refresh cookie otomatis dan pengecekan saat aplikasi dibuka **mati secara default**. Tanpa kamu klik sesuatu, tidak ada cookie yang dikirim ke Roblox. Keduanya bisa dinyalakan di Pengaturan, dan refresh manual ada di menu tiap akun.

Cookie dan password akun disimpan terenkripsi di komputermu, terikat ke akun Windows kamu (DPAPI) atau dikunci dengan password. Password yang lupa tidak bisa dipulihkan.

## Batasan proxy

- Proxy dipakai untuk permintaan aplikasi ini dan browser terpisahnya. **Game Roblox sendiri tetap memakai koneksi biasa**, jadi server game melihat IP aslimu.
- Kalau proxy sebuah akun mati, permintaannya gagal. Aplikasi tidak pernah diam-diam beralih ke IP aslimu.
- Browser terpisah mendukung semua jenis proxy itu, dengan atau tanpa password. Tanpa proxy, Roblox tetap melihat IP aslimu, jadi akun-akunmu masih bisa dikaitkan lewat IP. Ciri perangkat (misalnya kartu grafis) tidak disamarkan.

## Membuat installer

Perlu Windows, [Node.js 22](https://nodejs.org), dan [Rust](https://rustup.rs) dengan Visual Studio Build Tools (C++).

```bash
npm ci
```

```bash
npx tauri build
```

Hasilnya ada di `src-tauri/target/release/bundle/nsis/`. GitHub Actions juga membuatnya di setiap push: buka tab **Actions**, pilih run terakhir, unduh artifact `installer`. Installer belum ditandatangani, jadi Windows SmartScreen bisa memberi peringatan.

## Pengembangan

- `npm run dev` lalu buka `http://localhost:1420`: tampilan dengan data contoh, tanpa Roblox.
- `npx tauri dev`: aplikasi lengkap.
- `cargo test` di dalam `src-tauri`: tes, tanpa internet.

Tidak berafiliasi dengan Roblox Corporation. Lihat [NOTICE.md](NOTICE.md) untuk sumber rujukan.
