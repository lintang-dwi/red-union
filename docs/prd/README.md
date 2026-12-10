# Red Union — Product Requirements & Feature Gap Analysis (docs/prd/)

| Dokumen | Deskripsi |
|---|---|
| [PRD.md](./PRD.md) | Product Requirements Document utama (visi, prinsip, kebutuhan fungsional FR-*, keamanan SR-*, NFR, dan roadmap Phase 0–5). |
| [hyperion-comparison.md](./hyperion-comparison.md) | Perbandingan struktur, arsitektur, keamanan, dan fitur antara **Red Union** dan **Hyperion** (
echodom/hyperion). |
| [aapanel-comparison.md](./aapanel-comparison.md) | Perbandingan fitur dengan **aaPanel** (aPanel/aaPanel), termasuk PHP manager, Docker, Pure-FTPd, dan security scanner. |
| [1panel-appstore-comparison.md](./1panel-appstore-comparison.md) | Perbandingan konsep katalog aplikasi **1Panel App Store** (1Panel-dev/appstore) dengan manifests/ Red Union. |

---
# Red Union — Open Source Reference & Feature Gap Analysis

**Tanggal Audit:** 2026-12-09  
**Cakupan:** Audit menyeluruh implementasi repository `red-union` (`apps/`, `crates/`, `frontend/`, `manifests/`, `migrations/sqlite/`, `tests/`) dan perbandingan dengan 13 proyek referensi open source.  
**Catatan Keterbatasan:**  
1. Pengujian eksekusi OS (`apt-get`, `systemctl`, `nginx -t`, `php-fpm -t`, `mysql`, `certbot`, `setquota`, `rclone`, `ufw`) baru diverifikasi menggunakan mock `CommandRunner` di Windows, **belum** diuji langsung pada node Ubuntu 22.04/24.04 LTS live.  
2. Analisis proyek referensi eksternal didasarkan pada dokumentasi dan ringkasan repositori publik yang tersedia; tidak semua source code internal dari ke-13 repositori dapat diaudit baris demi baris.

---

## 1. Executive Summary

Secara arsitektural, **Red Union** sudah berada di jalur yang tepat: modular monolith Rust (`apps/control-plane` + `crates/*`), SQLite WAL, Master menjalankan `local_node` tanpa daemon Agent terpisah, remote `apps/agent` otonom dengan jurnal SQLite lokal, protokol **RUAP v1** bertanda tangan Ed25519, closed `TypedOperation` registry tanpa shell bebas, serta frontend Vue 3 static build.

Namun, hasil audit kode menunjukkan **kesenjangan antara kelengkapan struktural dan kematangan operasional**:
- **38 automated tests** lulus di workspace, tetapi sebagian besar operasi sistem baru terverifikasi pada level kontrak/mock.
- **Beberapa kontrol UI sudah ada tetapi belum tersambung penuh ke backend** (contoh paling jelas: tab *Optimization* dan *Session configuration* di `PhpRuntimesView.vue` baru memicu `php.manage_service` `reload`, bukan menulis `php-fpm.conf` atau `session.save_handler`).
- **Fitur keamanan & reliabilitas penting masih belum lengkap**: rotasi sertifikat/kunci Master, TLS mTLS pinning di `apps/agent`, tamper-evident hash-chain pada `audit_events`, serta mekanisme rekonsiliasi otomatis saat Control Plane restart di tengah job.

---

## 2. Kondisi Red Union Saat Ini

- **Workspace Rust**: 19 member aktif di `Cargo.toml` (`apps/{control-plane,agent,cli}` + 16 `crates/*`).
- **Database**: 4 migrasi SQLite (`migrations/sqlite/202612090001` s.d. `0004`) dengan `WAL`, `foreign_keys = ON`, dan `busy_timeout = 5000ms` (`crates/database/src/lib.rs`).
- **Frontend**: Vue 3 + TypeScript + Vite (`frontend/`) dengan 10 modul rute aktif (`/`, `/servers`, `/monitoring`, `/software-center`, `/php`, `/webservers`, `/databases`, `/websites`, `/hosting-ops`, `/jobs`, `/settings`) + `SetupWizardView.vue`.
- **Packaging & Config**: Unit `systemd` (`packaging/systemd/`), konfigurasi Nginx reverse-proxy + SSE (`config/nginx-red-union.conf`), dan 11 manifest TOML (`manifests/`).

---

## 3. Daftar Modul dan Fitur yang Berhasil Diverifikasi

| Modul / Crate | Bukti File & Simbol | Status Verifikasi |
|---|---|---|
| **Core & DB** | `crates/core/src/lib.rs` (`JobState`, `NodeRole`), `crates/database/src/lib.rs` (`connect_and_migrate`, `ensure_master_node`) | **Implemented** (unit test WAL & transisi state lulus) |
| **Security & RUAP** | `crates/security/src/lib.rs` (`sign_payload`, `ReplayGuard`, `validate_contained_path`), `crates/protocol/src/lib.rs` (`SignedRuapMessage`) | **Implemented** (unit & protocol test lulus) |
| **Auth, RBAC & Audit** | `crates/auth/src/lib.rs` (`Role`, `Permission`, `RateLimiter`, Argon2), `crates/audit/src/lib.rs` (`sanitize_json`, `record_event`) | **Implemented** (unit & integration test lulus) |
| **Operation Registry & Executor** | `crates/operation-registry/src/lib.rs` (`TypedOperation`), `crates/operation-executor/src/lib.rs` (`OsCommandRunner`, `AllowedBinary`) | **Implemented** (unit test argumen & injeksi lulus) |
| **Job Engine & SSE** | `crates/job-engine/src/lib.rs` (`execute_typed_operation`, `enqueue_idempotent_job`, `JobEventBus`), `apps/control-plane/src/api/jobs.rs` (`stream_jobs`) | **Implemented** (idempotency & SSE endpoint ada) |
| **Remote Agent** | `apps/agent/src/{enrollment,heartbeat,runner,main}.rs` (`AgentJournal`, `verify_and_execute_signed_job`) | **Partial** (kompilasi & logika jurnal ada, belum diuji end-to-end terhadap Control Plane live) |
| **CLI Operator** | `apps/cli/src/main.rs` (`red-union [status|nodes|jobs|setup]`) | **Partial** (baru `GET` read-only, belum ada aksi mutasi/progress bar) |
| **Package, PHP, Web, DB, Provisioning** | `crates/{package,php,webserver,database}-manager`, `crates/provisioning` | **Implemented (Mocked)** (teruji via `RecordingRunner`, belum diuji di Ubuntu live) |
| **Monitoring** | `crates/monitoring/src/lib.rs`, `apps/control-plane/src/api/monitoring.rs`, `MonitoringView.vue` | **Partial** (Master tidak mengirim snapshot sendiri; `node_snapshots` hanya terisi dari heartbeat Agent) |

---

## 4. Matriks Komparasi Red Union vs. Proyek Referensi

| Kategori | Status Red Union | Referensi Terbaik | Catatan Gap |
|---|---|---|---|
| **Dashboard** | **Partial** | aaPanel, Hyperion | `DashboardView.vue` ada, tetapi CPU/RAM/Disk Master bernilai 0% karena Master belum merekam `node_snapshots` lokal. |
| **Multi-server** | **Partial** | Hyperion, DockPanel | Enrollment, heartbeat, pull/report job ada; belum ada mTLS cert rotation, node grouping/tags di UI, atau auto-offline timeout. |
| **Server management** | **Partial** | Cockpit, Netdata | Belum ada hostname/network interface editor atau live process/service list per node. |
| **Software Center** | **Partial** | 1Panel App Store, aaPanel | 11 manifest TOML ada; belum ada form parameter dinamis atau one-click app stacks (WordPress, Laravel). |
| **PHP Manager** | **Partial** | aaPanel | `php.ini` (`php.update_config`) & `php.read_logs` ada di backend, tetapi **Optimization** (`php-fpm.conf`) & **Session** di `PhpRuntimesView.vue` belum tersambung ke backend khusus. |
| **Web Server** | **Implemented (Mocked)** | aaPanel, HestiaCP | Nginx & Apache install, `test_config`, reload + rollback ada; belum ada raw config viewer/editor aman di UI. |
| **Database** | **Partial** | aaPanel, HestiaCP | MySQL, MariaDB, PostgreSQL + create/drop DB & user ada; belum ada backup per-database (`mysqldump`/`pg_dump`) atau web DB explorer. |
| **Website** | **Implemented (Mocked)** | Hyperion, HestiaCP | Isolasi user `ru_<slug>`, docroot, pool FPM terpisah, vhost, transactional rollback ada. |
| **SSL** | **Partial** | aaPanel, HestiaCP | `certbot` issue & renew ada; belum ada jadwal auto-renewal otomatis atau upload sertifikat manual. |
| **File Manager** | **Missing** | aaPanel, 1Panel | Belum ada web file browser; baru `sftp.configure_user` via `usermod`. |
| **Service Manager** | **Partial** | Cockpit | Service control baru terikat ke PHP/Web/DB; belum ada daftar seluruh unit `systemd` + journalctl viewer. |
| **Deployment** | **Partial** | Coolify, Dokploy, CapRover | `git.deploy` + Composer ada; belum ada env var manager per-site, webhook auto-deploy, atau build pipeline. |
| **Backup** | **Partial** | Hyperion, HestiaCP | `backup.create`, `backup.restore`, `backup.offsite_sync` (`rclone`) ada; belum ada retention pruning otomatis atau DB dump terintegrasi. |
| **Monitoring** | **Partial** | Netdata, Cockpit | Snapshot & alert threshold ada; belum ada time-series history (1h/6h/24h/7d di `DashboardView.vue` belum memfilter data). |
| **Security** | **Partial** | Hyperion, Ansible | RBAC, Ed25519, UFW, WAF toggle, kernel quota ada; belum ada tamper-evident hash chain, fail2ban, atau malware/baseline scan. |
| **Job System** | **Implemented** | Hyperion | State machine, idempotency key, SSE stream, timeout, dan `AgentJournal` tersedia. |
| **User Management** | **Partial** | ISPConfig, HestiaCP | RBAC (`Admin`, `Operator`, `Viewer`) & Setup Wizard ada; belum ada UI CRUD user atau pembatasan akses per-server. |
| **Logging** | **Partial** | Hyperion, Cockpit | Audit log & PHP-FPM log reader ada; belum ada Nginx/Apache access/error log viewer di UI. |
| **API** | **Partial** | Hyperion | `/api/v1/*` bersih & rate-limited; belum ada OpenAPI/Swagger spec atau API key management untuk otomasi. |
| **Resource Management** | **Partial** | Hyperion | Kernel `setquota` ada; belum ada cgroup/systemd memory & CPU limit per-site. |

---

## 5. Fitur yang Belum Ada (Penting untuk Hosting Control Panel)

1. **Web File Manager & Permission Repair**: Browse/edit/upload/extract aman di dalam `/var/www/red-union/<site_slug>` + operasi `website.fix_permissions`.
2. **Database Dump & Restore (`mysqldump`, `pg_dump`)**: Saat ini `backup.create` hanya mengarsipkan direktori `/var/www/red-union/<site_slug>`, **tidak** mem-backup database situs tersebut.
3. **DNS Management & Mail Server**: Belum ada (opsional di fase lanjut jika VPS mengelola DNS/mail sendiri).
4. **Notification & Alert Dispatch**: Threshold alert di `crates/monitoring` hanya tampil di UI, belum ada pengiriman ke Webhook/Email/Telegram.
5. **Agent Self-Update & Version Compatibility Check**: Belum ada mekanisme upgrade `apps/agent` atau penolakan versi Agent yang tidak kompatibel.
6. **Configuration Drift Detection**: Belum ada deteksi jika file vhost/FPM di server diubah manual di luar Red Union.

---

## 6. Fitur yang Sudah Ada Tetapi Belum Matang

1. **`PhpRuntimesView.vue` (UI vs Backend Mismatch)**:
   - Tab *Configuration* sudah memiliki input `php.ini`, tetapi tombol `Save & Reload FPM` masih memanggil `php.manage_service` (`reload`) alih-alih `php.update_config` yang baru dibuat di backend.
   - Tab *Optimization* (`pm.max_children`) dan *Session configuration* (`redis`/`memcached`) juga baru memanggil `reload` tanpa menulis file pool/ini.
   - Tab *Logs* baru menampilkan path `/var/log/php{ver}-fpm.log`, belum memanggil `php.read_logs`.
2. **`DashboardView.vue`**:
   - Tombol timeframe `1h | 6h | 24h | 7d` (`selectedRange`) hanya mengubah state lokal UI, belum mengambil data historis dari backend.
   - Master node belum memiliki kolektor metrik lokal, sehingga CPU/Memory/Disk Master selalu `0%`.
3. **Heartbeat `apps/agent/src/heartbeat.rs`**:
   - Mengirim nilai statis `0.0` / `0` untuk `cpu_usage_pct`, `memory_used_mb`, dan `disk_used_gb` (belum membaca `/proc/stat`, `/proc/meminfo`, atau `statvfs`).
4. **Database Metadata vs Eksekusi**:
   - Tabel `node_databases` dan `node_database_users` (`migrations/sqlite/202612090002`) sudah dibuat, tetapi `database.create` / `database.user_create` belum mengisi atau menyinkronkan tabel metadata tersebut.

---

## 7. Masalah Arsitektur dan Keamanan

1. **Otentikasi Endpoint Agent Pull/Report (`apps/control-plane/src/api/agent.rs`)**:
   - `GET /api/v1/agent/jobs/{node_id}` hanya mengecek keberadaan `node_id` di `agent_credentials`, **belum** memverifikasi tanda tangan Ed25519 atau mTLS client cert pada request `GET` tersebut—siapa pun yang mengetahui UUID `node_id` bisa menarik payload job ter-sign. **Ini temuan keamanan P0.**
2. **Master Signing Key Ephemeral (`apps/control-plane/src/app.rs`)**:
   - `AppState::new` memanggil `generate_keypair()` setiap kali Control Plane restart! Artinya, setelah Control Plane restart, semua Agent yang sudah enroll memegang `master_verifying_key` lama dan akan **menolak** seluruh job baru dari Master. Kunci Ed25519 Master harus dipersistensikan di file terproteksi (`chmod 0600`, di luar SQLite). **Ini bug operasional P0.**
3. **In-Memory `ReplayGuard` & `RateLimiter`**:
   - Hilang saat restart, meskipun untuk `ReplayGuard` jendela waktu `120s` memitigasi sebagian besar risiko.
4. **Symlink Race & Escaping**:
   - `crates/database-manager/src/lib.rs` membangun string SQL untuk `CREATE USER ... IDENTIFIED BY '{password}'` (sudah memblokir `'`, `\`, `\0`, tetapi sebaiknya memakai `mysql` stdin/parameterized query atau escaping yang lebih ketat).

---

## 8. Referensi Terbaik untuk Setiap Kategori

- **Arsitektur Rust Multi-Node & Keamanan**: **Hyperion** (`nechodom/hyperion`) — paling relevan untuk RPC bertanda tangan, CLI `hctl`, dan tamper-evident audit chain.
- **UX Manajemen Runtime & PHP**: **aaPanel** (`aaPanel/aaPanel`) — referensi terbaik untuk alur manajemen per-instance PHP, ekstensi, dan database.
- **Isolasi Hosting Native & Multi-User**: **HestiaCP** (`hestiacp/hestiacp`) — referensi kuat untuk isolasi user, vhost, DNS, dan backup per-user.
- **Katalog Aplikasi Terstruktur**: **1Panel App Store** (`1Panel-dev/appstore`) — referensi metadata & form parameter dinamis.
- **Monitoring Ringan**: **Netdata** / **Cockpit** — inspirasi kolektor `/proc` ringan tanpa overhead berat.

---

## 9. Rekomendasi Pengembangan Berdasarkan Prioritas (P0–P3)

### P0 — Critical (Wajib Sebelum Uji Produksi)
1. **Persistensi Master Ed25519 Keypair**:
   - *Masalah*: Restart Control Plane memutus kepercayaan semua Agent.
   - *Perbaikan*: Simpan/muat `SigningKey` Master dari file di `/etc/red-union/master.key` (`0600`), bukan `generate_keypair()` tiap start.
   - *Kompleksitas*: Low | *Dampak Resource*: Nol.
2. **Autentikasi Request `GET /api/v1/agent/jobs/{node_id}`**:
   - *Masalah*: Endpoint pull job belum memverifikasi identitas pemanggil.
   - *Perbaikan*: Wajibkan header tanda tangan Ed25519 (`X-RUAP-Signature` + timestamp/nonce) atau mTLS client cert.
   - *Kompleksitas*: Low | *Dampak Resource*: Nol.
3. **Uji End-to-End di Ubuntu 22.04/24.04 LTS**:
   - *Masalah*: Semua runtime manager baru teruji dengan mock runner di Windows.
   - *Perbaikan*: Jalankan `phase1`–`phase5` di VM/VPS Ubuntu nyata (`s6` / staging).

### P1 — Core (Melengkapi Fungsi Panel Hosting)
4. **Kolektor Metrik Nyata (`/proc` & `statvfs`) di Master & `apps/agent/src/heartbeat.rs`**:
   - *Perbaikan*: Baca CPU/RAM/Disk aktual tanpa dependensi berat; tampilkan di `DashboardView.vue` & `MonitoringView.vue`.
   - *Kompleksitas*: Low–Medium.
5. **Menyambungkan Penuh Modal `PhpRuntimesView.vue` ke Backend**:
   - *Perbaikan*: Hubungkan tab *Configuration* ke `php.update_config`, tab *Logs* ke `php.read_logs`, dan tambahkan `php.update_fpm_pool` untuk tab *Optimization*.
   - *Kompleksitas*: Medium.
6. **Backup Database Terintegrasi (`mysqldump` / `pg_dump`) & Sinkronisasi Tabel `node_databases`**:
   - *Kompleksitas*: Medium.

### P2 — Advanced
7. **Tamper-Evident Audit Chain** (hash-chaining `prev_hash` di `audit_events`, terinspirasi Hyperion).
8. **User Management UI & Per-Server RBAC Scoping**.
9. **Web File Manager Terbatas** (hanya di bawah `/var/www/red-union/<site_slug>`).
10. **Retention Pruning Otomatis & Notifikasi Alert** (Webhook/Telegram).

### P3 — Optional
11. **One-Click App Installers** (WordPress, Laravel) berbasis manifest tervalidasi.
12. **Migration Importer** (HestiaCP / aaPanel).
13. **OpenAPI / Swagger Documentation** untuk `/api/v1`.

---

## 10. Roadmap Pengembangan Bertahap

1. **Sprint Stabilisasi (P0)**: Persistensi Master key, autentikasi `pull_agent_jobs`, dan uji live di Ubuntu 24.04 (`s6`).
2. **Sprint Sinkronisasi UI-Backend (P1)**: Kolektor metrik `/proc` di Master & Agent, koneksi penuh modal PHP (`php.update_config`, `php.read_logs`), dan sinkronisasi `node_databases`.
3. **Sprint Reliabilitas Hosting (P1–P2)**: Backup DB (`mysqldump`/`pg_dump`), retention pruning, dan UI manajemen user RBAC.

---

## 11. Rekomendasi Perubahan Kode (Tanpa Mengubah Arsitektur Inti)

- `apps/control-plane/src/app.rs`: Tambahkan `load_or_create_master_key(path: &Path)` agar kunci Ed25519 Master persisten.
- `apps/control-plane/src/api/agent.rs`: Tambahkan verifikasi signature/nonce pada `pull_agent_jobs`.
- `apps/agent/src/heartbeat.rs` & `apps/control-plane/src/api/monitoring.rs`: Gunakan helper ringan pembaca `/proc/meminfo` + `/proc/stat` di `crates/system-adapter`.
- `frontend/src/modules/php/PhpRuntimesView.vue`: Ubah handler submit tab *Configuration* agar memanggil `php.update_config` dan tab *Logs* agar memanggil `php.read_logs`.

---

## 12. Kesimpulan

**Red Union** sudah memiliki fondasi arsitektur Rust + Vue 3 yang bersih, aman secara desain, dan konsisten dengan seluruh aturan non-negotiable (Master tanpa Agent daemon, zero arbitrary shell, SQLite WAL, static frontend). Prioritas utama saat ini bukan menambah fitur baru secara membabi buta, melainkan **menutup 2 celah P0** (persistensi Master key & autentikasi `pull_agent_jobs`), **menghubungkan data nyata** (metrik `/proc` & modal PHP), serta **menguji langsung di Ubuntu 22.04/24.04 LTS**.
