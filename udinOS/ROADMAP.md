# Udin OS Roadmap

Dokumen ini mencatat kondisi proyek saat ini, urutan kerja menuju sistem yang
siap digunakan, dan kriteria untuk menyatakan setiap tahap selesai. Ini adalah
roadmap kerja yang berkembang, bukan klaim bahwa fitur yang direncanakan sudah
tersedia.

## Status Saat Ini

- **Boot UEFI dan UBP v1 — selesai dan terverifikasi di QEMU/OVMF.** UdinBoot
  memuat kernel ELF tetap, menyerahkan informasi boot dengan buffer peta UEFI
  yang ukurannya dinamis (batas raw 1 MiB dan batas UBP ternormalisasi 64 KiB),
  dan kernel mencetak diagnostik melalui COM1.
- **Fondasi CPU dan interrupt — gate QEMU terpenuhi.** GDT/TSS/IST, IDT dan
  diagnostik exception, xAPIC/IOAPIC dengan fallback PIC, PIT, timer Local APIC,
  self-IPI xAPIC lokal, PS/2 keyboard/mouse, COM1 RX, dan RTC telah diuji di
  QEMU. Exception masih fatal kecuali #PF yang cocok persis dengan probe
  permission boot. INIT/SIPI dan IPI lintas CPU kini lulus pada profil QEMU
  empat- dan delapan-vCPU; AP juga menjalankan stress alokasi heap/stack 32
  siklus secara serentak. Scheduler/pekerjaan kernel umum pada AP, migrasi
  stack, transisi address space SMP, x2APIC, dan validasi NMI/MCE fisik masih
  terbuka.
- **Manajemen memori — higher-half kernel, kebijakan dasar PMM, dan VMM awal
  terverifikasi di QEMU.** ELF kernel dimuat di higher-half dengan izin
  RX/R/RW per-segmen; PMM mengelola Conventional dan Boot Services non-runtime
  hanya jika descriptor mendukung WB, mengecualikan atribut runtime pada tipe
  apa pun, serta mempertahankan loader/ACPI/MMIO. Kandidat RAM tanpa WB tidak
  dialokasikan dan bagian dalam HHDM dipetakan UC pada alias identity dan
  HHDM.
  VMM memverifikasi
  permission, collision, rollback, dan reservasi guard page. Stack bootstrap
  64 KiB memakai frame PMM dengan guard page bawah, probe fault/akses, dan
  pergantian stack untuk idle loop. TSS RSP0 dan IST1-5 kini memakai enam
  stack PMM ber-guard; probe #PF tambahan memverifikasi IST page-fault aktif
  setelah TSS dipindahkan. Stack UEFI lama dan storage statis fallback tetap
  nonaktif tetapi terpetakan melalui HHDM. UEFI MMIO dan MMIO Port Space serta
  register APIC/IOAPIC diberi UC pada alias identitas/HHDM sebelum transisi;
  akses runtime memakai HHDM.
  GOP framebuffer yang valid sekarang diteruskan via UBP dan dimapping UC pada
  kedua alias sebelum transisi; QEMU/OVMF memverifikasi mode BGR
  1280x800 dan alias UC pada jalur APIC/NX serta PIC/no-NX. Splash statis
  grafis/teks, scrollback, dan TTY kanonis terverifikasi; built-in `help`,
  `clear`, `mem`, dan `uptime` diproses kernel. `uptime` menggunakan counter
  monotonic PIT IRQ0 bersama di jalur APIC/PIC dengan resolusi sekitar 10 ms.
  Ini belum shell umum. PCI memory BAR
  terpasang yang berada di HHDM kini dipindai melalui configuration mechanism
  1 dan diberi UC pada kedua alias sebelum transisi; BAR prefetchable dapat
  dinaikkan ke WC hanya jika descriptor UEFI lengkap mendukung WC dan PAT
  tersedia. Transisi identity map lulus di QEMU. UEFI cache attributes
  diperlakukan sebagai capability; framebuffer juga tetap UC bila overlap
  dengan BAR non-prefetchable. QEMU APIC/NX dan PIC/no-NX memverifikasi fallback
  UC untuk framebuffer dan semua BAR serta boot sampai idle; WC belum terpilih
  pada peta OVMF yang diuji. PCI conventional capability lists kini diinventaris
  dengan pointer aligned, bounds checks, dan cycle detection. Metadata MSI dan
  MSI-X didekode read-only; rentang
  table/PBA MSI-X divalidasi terhadap ukuran BAR tanpa mengakses tabel
  perangkat atau mengaktifkan interrupt. Parser ACPI MCFG memeriksa checksum,
  allocation, alignment, overflow, dan overlap. Untuk PCIe function terdeteksi,
  halaman ECAM segment 0 dipetakan UC hanya bila tercakup descriptor UEFI
  Reserved/MMIO; rantai extended capability dibatasi dan cycle-checked.
  Descriptor ACPI Reclaim/NVS dan seluruh descriptor
  beratribut runtime atau bertipe EFI Runtime Services Code/Data kini memiliki
  cache selector bertipe: WB hanya jika capability WB UEFI mencakup descriptor,
  selain itu UC; alias aktif diverifikasi saat boot. OVMF APIC/NX dan PIC/no-NX
  sama-sama melaporkan
  6 ACPI WB, 0 UC, serta 5 runtime WB, 0 UC selector; Runtime Services sendiri
  belum dipanggil. Host test mencakup Conventional descriptor beratribut
  runtime agar tidak masuk PMM; konfigurasi OVMF ini tidak menyediakan kasus
  tersebut. Boot map OVMF tidak mengandung kasus Conventional/Boot Services
  dengan atribut runtime; klasifikasi gabungan cache hanya teruji pada host
  untuk kasus itu. Accounting runtime kini menghitung atribut runtime maupun
  tipe Runtime Services. UEFI `EfiReservedMemoryType` kini memakai WB hanya
  jika seluruh descriptor mendukung WB, selain itu UC; QEMU memverifikasi
  1 WB dan 1 UC descriptor pada kedua jalur, termasuk fallback UC dan kedua
  alias.
  OVMF memverifikasi 92 selector WB untuk RAM pada jalur
  APIC/NX dan 86 pada PIC/no-NX; kedua jalur mencatat 0 selector UC dan 0
  halaman kandidat tanpa WB. Selector WB/UC RAM kini memakai helper bersama
  yang diuji dengan descriptor sintetis: RAM tanpa WB memilih UC dan tetap
  dikecualikan dari PMM; runtime/ACPI tidak dianggap RAM reclaimable. Ini
  menguji keputusan policy. Probe QEMU terpisah mengubah kedua alias satu
  frame PMM eksklusif WB→UC→WB, memverifikasi data di identity/HHDM, lalu
  memulihkan WB sebelum frame dilepas. Probe ini menguji jalur page-table/
  alias umum, bukan descriptor firmware RAM tanpa WB; fallback itu belum
  dipicu oleh OVMF. UEFI
  `EfiUnusableMemoryType` kini dihapus dari alias identity/HHDM dan diverifikasi
  non-present; `EfiUnacceptedMemoryType` menggunakan perlindungan alias yang
  sama dan belum memiliki acceptance protocol. `EfiPersistentMemory` tetap
  non-PMM dan memakai WB hanya saat capability lengkap mendukung, selain itu
  UC. Peta OVMF tidak berisi descriptor unusable, unaccepted, atau persistent,
  sehingga jalur nyata jenis itu belum dipicu. `EfiMemoryMappedIOPortSpace`
  kini memakai kebijakan UC yang sama dengan MMIO, tetapi descriptor jenis 12
  tidak muncul pada peta OVMF yang diuji. `EfiPalCode` kini tetap dikecualikan
  dari PMM dan memakai WB hanya jika descriptor lengkap mendukung WB, selain
  itu UC; descriptor jenis 13 juga tidak muncul pada peta OVMF. Reserved/device
  type lain tetap belum diklasifikasikan.
  Kernel kini memiliki heap fixed-capacity 4 MiB pada rentang higher-half,
  kelas slab 16 B–2 KiB, alokasi rentang halaman first-fit untuk layout besar,
  `GlobalAlloc`, guard page, serta penggunaan teruji `Box`/`Vec`/`Arc`/
  `BTreeMap`. Heap dan allocator frame memakai `InterruptSpinLock`; perubahan
  PMM/VMM/heap/stack mengikuti rank `KStack -> Heap -> VMM -> PMM`.
  Allocator stack dinamis berkapasitas 64 slot dengan guard page, rollback,
  generation handle, dan pinning permanen ke CPU hanya setelah backing sukses;
  reservasi batal/rollback tuntas tidak menghabiskan kapasitas CPU lain.
  QEMU empat/delapan CPU menjalankan siklus alokasi heap dan stack secara
  serentak di AP. Ini bukan buddy allocator atau allocator virtual yang dapat
  tumbuh; migrasi stack lintas-CPU dan shootdown TLB umum belum tersedia.
  Driver PCI, pemindaian segmen nonzero, serta expansion ROM BAR tetap belum
  tersedia.
- **Framebuffer — handoff GOP dan boot splash tersedia.** Bootloader
  memvalidasi mode aktif; kernel memakai UC sebagai default dan hanya memilih
  WC jika seluruh descriptor MMIO framebuffer mengiklankan capability itu serta
  PAT tersedia dan tidak overlap BAR non-prefetchable. Render menggunakan
  shadow framebuffer WB yang dibacking frame PMM; flush dirty-rectangle ke
  MMIO UC/WC memakai write volatile 64-bit aligned tanpa allocator lock, dan
  pemrosesan keyboard/TTY dibatch pada BSP. Heap 4 MiB hanya menampung metadata
  frame, bukan pixel buffer; kegagalan alokasi shadow meninggalkan jalur serial
  tetap tersedia. Host tests memeriksa union/clipping/reset dirty region.
  QEMU screendump memeriksa piksel header/accent/body, clear, dan pemulihan
  tampilan live setelah PageUp/PageDown; startup flush ditandai melalui serial.
  Validasi `make qemu-test` lulus pada profil single-vCPU APIC/NX,
  APIC `-smp 4`, APIC `-smp 8`, dan PIC/no-NX; `make test` meluluskan 138
  host tests serta formatting check.
  `make run`/`run-gui` mendukung `QEMU_SMP`; KVM dan `-cpu host` otomatis
  dipakai bila `/dev/kvm` tersedia, dengan fallback TCG dan override
  `QEMU_ACCEL=`. Diagnosis KVM menemukan AP fault pada far jump long mode:
  descriptor kode 64-bit belum memiliki Accessed bit, sedangkan GDT/trampoline
  dipetakan read-only setelah `CR0.WP` aktif. Bit Accessed kini dipra-set.
  Startup juga menunggu ACK IPI AP→BSP per-AP untuk mencegah koalesensi vector
  LAPIC saat AP KVM menyelesaikan startup berdekatan. INIT dikirim unicast ke
  ID MADT; jeda INIT 10 ms dan antar-SIPI 200 µs memakai polling PIT Channel 2
  berbatas, tanpa ketergantungan IRQ0. KVM 1/4/8 vCPU mencapai idle; profil 4/8
  meluluskan AP startup, IPI lintas CPU, gate mutasi VMM, dan stress alokasi
  32 siklus per AP. KVM 8-vCPU lulus pada host ini dengan peringatan QEMU
  bahwa KVM merekomendasikan maksimum 4 vCPU. `make test` (138 host tests),
  formatting, dan seluruh matriks `make qemu-test` lulus; matriks CI tetap
  memakai TCG agar hasil host-independen.
  Kernel menampilkan splash statis lalu
  console teks jika metadata valid. Console menerima teks PS/2
  Set 1 dan mendukung wrap, backspace, newline, tab, serta scroll baris yang
  terlihat. Hingga 256 baris total disimpan sebagai scrollback dan dapat
  dinavigasi dengan PageUp/PageDown. TTY mengedit baris hingga 128 byte,
  menerima Tab sebagai spasi, dan mengantrekan hingga 8 baris yang dikirim
  melalui Enter; input penuh dilaporkan dan tidak menimpa isi. Mode
  unsupported/unavailable tidak menghalangi boot. ANSI mendukung SGR warna/
  bold/reset, erase line/screen, serta cursor position/movement CSI `H`/`f`,
  `A`-`D`, `G`, dan `d`; extended color belum tersedia. Baris TTY diproses oleh
  built-in command dispatcher kernel
  `help`, `clear`, `mem`, dan `uptime`; parser `no_std` diuji pada host.
  `uptime` menggunakan clock monotonic dari PIT IRQ0 pada mode APIC maupun PIC,
  dengan resolusi kira-kira 10 ms. Ini belum
  merupakan shell umum: belum ada argumen command, program, atau proses.
- Scheduler kooperatif kernel thread tahap 6.1 kini berjalan hanya pada BSP;
  AP tetap parkir. Proses, user-space, syscall, storage/UdinFS, networking,
  shell user-space, dan GUI belum tersedia.
- `make test` menjalankan host unit test bootloader map sizing, UBP, PMM dan
  heap, input, PCI BAR decoding, shell parser, dan terminal. `make qemu-test`
  membangun image lalu menjalankan QMP boot/interaksi untuk single-vCPU APIC,
  empat- dan delapan-vCPU AP startup, serta PIC/no-NX, termasuk keyboard/TTY,
  clear framebuffer, COM1 RX, mouse, scrollback key events, framebuffer pixel
  samples, dan boot probes. Matriks QEMU memakai emulasi software; target
  interaktif memilih KVM hanya bila `/dev/kvm` dapat diakses dan dapat
  dijalankan secara eksplisit dengan `QEMU_ACCEL=`.

**Titik lanjut:** perluas klasifikasi cache ke reserved/device ranges lain
hanya dengan kontrak kepemilikan dan capability yang dapat dibuktikan; jangan
menyimpulkan policy dari tipe reserved saja. Unusable/unaccepted memory
dikecualikan dari alias kernel; protokol penerimaan unaccepted belum tersedia.
Fallback UC teruji untuk `EfiReservedMemoryType`; selector RAM tanpa WB dan
transisi page-table/alias WB→UC→WB pada frame uji PMM terverifikasi secara
sintetis. Integrasi fallback dengan descriptor firmware RAM tanpa WB serta WC
framebuffer dan prefetchable PCI BAR masih menunggu firmware yang memicu
jalurnya.
Kebijakan `EfiPalCode` berbasis WB capability tersedia tetapi belum memiliki
descriptor jenis 13 pada firmware yang diuji; jangan mengklaim penggunaan atau
eksekusi PAL code.
Transisi identity map diverifikasi sebelum AP dimulai; allocator stack ber-guard
dan pengujian allocator lintas-AP kini tersedia, tetapi scheduler, migrasi stack,
dan transisi address space SMP belum tersedia. TTY sudah terhubung ke built-in
command kernel; perluas menjadi shell user-space hanya setelah proses, syscall,
dan eksekusi program tersedia.
Pertahankan baseline boot dan interrupt.
Validasi fisik NMI/MCE dicatat sebagai keterbatasan, bukan penghalang untuk
mengerjakan subsistem yang tidak bergantung padanya. Jangan mengulang
investigasi boot/ELF/exception yang sudah terverifikasi kecuali ada regresi.

## Cara Kerja dan Aturan Gate

Setiap tahap dikerjakan dalam potongan kecil dengan siklus berikut:

1. Tinjau implementasi dan dokumentasi terkait; pastikan batas API, invariants,
   dan dependensi sebelum mengubah kode.
2. Implementasikan satu bagian yang dapat diuji mandiri. Jangan menandai stub,
   mock, atau `todo!()` sebagai fitur selesai.
3. Jalankan build dan tes paling kecil yang relevan; lanjutkan dengan uji
   QEMU/OVMF untuk perilaku kernel dan perangkat.
4. Catat hasil, keterbatasan, serta perangkat/konfigurasi yang benar-benar diuji
   di dokumentasi terkait.
5. Tutup gate hanya jika kriteria terukur terpenuhi. Jika tidak, laporkan
   kegagalan dan lanjutkan perbaikan sebelum bergantung pada fitur tersebut.

Urutan di bawah menunjukkan dependensi utama. Sebagian pekerjaan yang sudah
ada (terutama interrupt dan driver dasar) boleh dipertahankan atau dirapikan
lebih awal, tetapi subsistem baru tidak boleh mengasumsikan fitur yang belum
memenuhi gate.

## Tahapan Pengembangan

### 0. Menjaga Baseline dan Menetapkan Kontrak

- Catat konfigurasi toolchain, target kernel, peta memori, UBP, dan jalur build
  yang benar-benar digunakan.
- Ubah acceptance criteria menjadi tes yang bisa diulang; bedakan uji host,
  QEMU, dan hardware fisik.
- Pertahankan `make build`, `make image`, dan boot serial sebagai tes regresi.

**Gate:** build dan boot baseline tetap berhasil, log hasil uji jelas, dan
perubahan arsitektur berikutnya memiliki kontrak terdokumentasi.

### 1. UdinBoot, UBP, dan Boot-to-Serial — selesai

- Boot UEFI mandiri, validasi dan pemuatan ELF kernel, handoff UBP, serta
  diagnostik COM1.
- Jadikan boot GPT/FAT32 dengan QEMU/OVMF sebagai jalur verifikasi regresi.

**Gate terpenuhi:** boot normal mencapai kernel dan UBP tervalidasi. Buka
kembali tahap ini hanya jika tes regresi menemukan masalah.

**Progress buffer peta UEFI dinamis:** buffer raw kini dihitung dari kebutuhan
firmware dengan slack 32 descriptor dan batas 1 MiB; jumlah entry ternormalisasi
tetap dibatasi kapasitas UBP 64 KiB. `cargo fmt --all -- --check`, `make test`
(68 host tests), dan `make image` lulus. QEMU/OVMF Q35 256 MiB APIC/NX dan
`qemu64,-apic,-nx` PIC/no-NX masing-masing memvalidasi UBP v1 dan mencapai idle
dengan 111 dan 105 entry. Jalur resize saat `EFI_BUFFER_TOO_SMALL` serta
penolakan batas map tidak dipicu oleh peta OVMF ini; sizing/overflow/cap
dites di host.

**Progress konsistensi UBP:** kernel kini menolak header jika salinan
`memory_map` tidak cocok dengan entry pertama array eksternal, tanpa mengubah
layout v1. `make test` (69 host tests), `make image`, serta boot QEMU/OVMF
APIC/NX dan PIC/no-NX lulus; keduanya mencapai idle. Data eksternal tetap tidak
tercakup checksum header, sehingga record tetap divalidasi secara struktural.

**Progress retry peta UEFI:** helper yang dipakai bootloader kini diuji dengan
mock firmware untuk stale map key, status buffer terlalu kecil sebelum/sesudah
ExitBootServices, stride/version descriptor, batas jumlah entry, dan siklus
alokasi ulang lengkap. Mock memaksa peta tumbuh, lalu memverifikasi blok lama
dibebaskan, kebutuhan di-query ulang, blok baru dialokasikan, dan handoff
berhasil; batas empat alokasi juga diuji. `make test` (79 host tests),
`make image`, serta boot APIC/NX dan PIC/no-NX lulus. OVMF mencapai idle tetapi
tidak memicu siklus alokasi ulang secara alami; verifikasi siklus tersebut
berasal dari mock firmware, bukan dari firmware nyata.

**Progress validasi file UEFI:** hasil `LocateProtocol`, `OpenVolume`, dan
`Open` kini menolak handle null saat firmware mengembalikan sukses. File read
menggunakan slice berkapasitas eksplisit dan menolak panjang hasil yang melebihi
buffer 16 MiB. Path kosong, embedded NUL, non-ASCII, atau lebih dari 31 code
unit ditolak sebelum operasi file; path valid dikonversi ke UTF-16 dengan
terminator. Handle file dan volume ditutup setelah read, dan buffer staging
16 MiB dilepas setelah ELF dimuat atau ketika read/load gagal, sebelum peta
memori final diambil. Mock tests mencakup handle, ukuran hasil baca, batas
path, dan kedua upaya close pada jalur gagal. `make test` (88 host tests),
`make image`, serta boot QEMU/OVMF APIC/NX dan PIC/no-NX lulus; keduanya
mencapai idle dan menunjukkan 63.737/63.738 frame PMM tersedia.

### 2. CPU, Exception, Interrupt, dan Diagnostik — gate QEMU terpenuhi

- Pertahankan dan uji ulang GDT/TSS/IST, IDT, exception frame, panic path, serta
  routing APIC/IOAPIC dan fallback PIC.
- Tambahkan kebijakan exception recovery hanya jika kontrak return dan
  pemulihan state CPU dapat diuji; selain itu biarkan exception fatal.
- Tinjau batas `unsafe`, masking IRQ saat setup, urutan EOI, dan diagnostik.
- Lanjutkan validasi perangkat fisik untuk NMI/MCE dan konfigurasi interrupt
  yang memang tersedia; dokumentasikan perangkat yang diuji.

**Gate QEMU terpenuhi:** boot dan uji terkontrol exception/IRQ tercatat; jalur
APIC dan fallback berfungsi. Startup AP dasar diuji terpisah pada gate terbatas
di bawah. Validasi fisik NMI/MCE, x2APIC, eksekusi SMP umum, serta exception
recovery tetap menjadi batas dukungan dan pekerjaan lanjutan.

### 3. Manajemen Memori — higher-half dan kebijakan dasar boot-tested; fase masih terbuka

- Rancang tipe alamat/frame dan pemetaan kepemilikan dari informasi memori UBP.
- UdinBoot menyerahkan peta memori UEFI ternormalisasi; kernel memvalidasi
  entri dan melaporkan jumlah memori konvensional.
- PMM mengalokasikan region konvensional dan mereklamasi Boot Services
  Code/Data setelah `ExitBootServices` hanya jika tidak beratribut runtime.
  Atribut runtime mengecualikan descriptor dari allocator tanpa bergantung
  pada tipe memory map-nya; hanya kandidat dengan capability WB yang
  dialokasikan. Kandidat tanpa WB dikeluarkan dan dipetakan UC jika berada di
  HHDM. Loader, ACPI, runtime, MMIO, dan tipe reserved lain tetap dikecualikan.
  Seluruh descriptor divalidasi agar tidak overlap;
  accounting mencatat kategori dan rentang di luar batas mapping, dengan
  kategori runtime meliputi atribut runtime atau tipe Runtime Services. Kernel,
  boot info, GDT, dan page tables tetap reserved melalui tipe UEFI Loader.
- PMM menggabungkan region bersebelahan, menolak overlap/double-free, serta
  mengecualikan frame fisik nol dan alamat di luar batas pemetaan 512 GiB.
  Metadata saat ini memiliki kapasitas tetap. Akses PMM dilindungi
  `InterruptSpinLock` ber-rank PMM; jalurnya tidak meminta alokasi heap.
- VMM awal memetakan/menghapus halaman 4 KiB di address space aktif,
  menolak collision tanpa memutasi mapping, mengalokasikan page-table dari PMM,
  melakukan `invlpg`, membersihkan page-table kosong, dan mengembalikan
  alokasi tabel parsial saat OOM. `CR0.WP` aktif; `EFER.NXE` diaktifkan jika
  CPU mendukung.
- HHDM awal memetakan rentang fisik 512 GiB menggunakan halaman 1 GiB yang
  writable dan NX jika tersedia, lalu memverifikasi akses melalui alias.
  Pemetaan ini broad; bukan kebijakan final per jenis region/perangkat.
- Page-table frame diakses melalui identity map sebelum HHDM siap, lalu melalui
  HHDM. Setelah boot info/ACPI dikonsumsi dan eksekusi berpindah ke stack PMM
  ber-guard, kernel menghapus PML4 entry identity-map dan menginvalidasi TLB
  global/non-global; transisi menolak CR4.PCIDE yang belum didukung. Probe
  menguji fault non-present pada alamat identity PMM dan akses HHDM yang tetap
  valid.
- VMM memecah mapping 1 GiB ke 2 MiB dan 2 MiB ke 4 KiB saat operasi meminta
  satu halaman di dalamnya; smoke test QEMU memverifikasi fault write-protect
  dan NX lalu memulihkan mapping pada alias HHDM. Uji ini kernel-mode; belum
  membuktikan isolasi user-space atau penggabungan kembali huge page.
- Registry guard page VMM menerima hingga 128 halaman virtual canonical yang
  belum dipetakan; mapping ke alamat terdaftar ditolak sebelum alokasi tabel
  atau mutasi page table. Probe QEMU memverifikasi #PF non-present yang tepat
  serta tidak adanya perubahan jumlah frame pada percobaan mapping.
- Lock PMM/VMM/heap/stack memakai `InterruptSpinLock` dengan rank per logical
  CPU dan urutan satu arah `KStack -> Heap -> VMM -> PMM`; pelanggaran urutan
  adalah fatal. PMM/VMM memakai metadata statis dan tidak meminta heap dari
  critical section. Setelah AP online, VMM menolak mutasi mapping/guard di
  luar arena `KernelStack` dan menolak perubahan permission/cache policy;
  arena stack tetap CPU-affine. Gate QEMU memverifikasi penolakan mapping umum
  dan penerimaan alamat arena stack. Shootdown TLB lintas-CPU belum tersedia,
  sehingga operasi address-space umum tetap belum didukung.
- Stack bootstrap kernel 64 KiB dialokasikan dari PMM pada rentang virtual
  khusus, dengan guard page 4 KiB di bawahnya. Setiap halaman stack dipetakan
  writable dan NX saat CPU mendukungnya; boot menguji guard #PF dan akses
  baca/tulis stack, lalu berpindah ke stack itu sebelum idle. Stack UEFI lama
  tetap tidak aktif dan dipetakan melalui HHDM.
- Setelah PMM/VMM siap, TSS RSP0 serta IST1-5 dialihkan ke enam stack 16 KiB
  dari frame PMM, masing-masing dengan guard 4 KiB. Setup menguji tiap guard
  dan mapping, memverifikasi ulang pointer TSS, lalu menguji guard IST page
  fault sekali lagi untuk memastikan handler aktif memakai stack baru. Storage
  statis tetap menjadi fallback; ini belum menyediakan stack task/thread.
- Allocator `KernelStack` kini menyediakan 64 slot virtual tetap dengan stride
  128 KiB. Tiap slot menjaga halaman terbawah 4 KiB tetap unmapped dan
memetakan hingga 16 halaman stack writable/NX bila didukung. Top stack
16-byte aligned; token 64-bit checked dan backing opaque menolak mutasi
metadata dari caller, double-free/stale handle, serta wrap generation.
Slot yang generation-nya habis tidak kembali dipakai.
  Kegagalan PMM/VMM mengembalikan mapping/frame yang sudah dibuat dan guard.
  Slot dinamis diikat ke logical CPU dan tidak boleh dimigrasikan; ini menjaga
  reuse slot tetap pada TLB lokal karena shootdown TLB umum belum ada.
- Cache policy MMIO mengatur PAT index 3 ke UC dan index 4 ke WC sambil
  mempertahankan index 0 WB. Descriptor UEFI tipe MMIO dan register LAPIC/IOAPIC
  diberi UC; PCI BAR prefetchable hanya dinaikkan ke WC jika seluruh rentang
  page-rounded ditutupi descriptor `EfiMemoryMappedIO` yang mengiklankan WC dan
  PAT tersedia. GOP framebuffer memakai aturan sama serta tetap UC bila
  overlap BAR non-prefetchable. UEFI cache attributes adalah capability, bukan
  status cache aktif. Kedua alias diperbarui sebelum identity map dilepas;
  setelah transisi, operasi cache policy memakai alias HHDM. Descriptor ACPI
  Reclaim/NVS serta descriptor bertipe EFI Runtime Services Code/Data atau
  beratribut runtime memakai selector PTE WB hanya jika descriptor lengkap
  mengiklankan capability WB, selain itu UC.
  Reclaimable RAM dengan capability WB mempertahankan selector WB awal dan
  diverifikasi di kedua alias; kandidat tanpa WB dikeluarkan dari PMM dan
  dikonfigurasi UC pada alias yang aktif.
  UEFI `EfiReservedMemoryType` kini memilih WB hanya jika descriptor lengkap
  mendukung WB; selain itu dipetakan UC dengan verifikasi kedua alias dan
  guard overlap PMM. `EfiUnusableMemoryType` tidak diberi cache type karena
  rentangnya dikeluarkan dari kedua alias; helper membelah huge page partial
  dan menghapus leaf yang tercakup penuh. `EfiUnacceptedMemoryType` memakai
  exclusion alias yang sama, tetapi halaman belum di-accept; platform
  acceptance belum didukung. `EfiPersistentMemory` tetap tidak masuk PMM,
  memilih WB hanya dengan capability WB lengkap, selain itu UC.
  OVMF QEMU kedua jalur memverifikasi 6 ACPI dan 5 Runtime Services range dengan
  selector WB, tanpa range UC; kedua UC fallback firmware belum terpicu.
  `EfiReservedMemoryType` menunjukkan 1 WB dan 1 UC range pada kedua jalur,
  sehingga fallback UC-nya teruji. MTRR tidak dibaca balik untuk memverifikasi
  effective cache type; kernel juga belum memanggil Runtime Services. RAM
  menunjukkan 92/86 selector WB, 0 UC, dan 0 kandidat tanpa WB pada jalur
  APIC/NX dan PIC/no-NX; fallback UC RAM belum terpicu. Reserved/device
  regions lain belum diklasifikasikan. PMM host test menolak alokasi unusable,
  persistent, dan unaccepted memory. Probe QEMU memverifikasi unmap/fault/
  restore alias pada frame uji; firmware OVMF tidak menyediakan descriptor
  unusable/unaccepted/persistent.
- Kernel kini dipautkan pada `0xffff_ffff_8000_0000`; UdinBoot memetakan
  `.text` RX, `.rodata` R, dan `.data`/`.bss` RW/NX (NX jika didukung), serta
  menyesuaikan alias identity kernel pada handoff. Kernel menghapus PML4 entry
  identity-map setelah seluruh pointer boot dan ACPI dikonsumsi, tabel halaman
  memakai HHDM, dan eksekusi berpindah ke stack PMM ber-guard. Transisi
  menolak CR4.PCIDE yang belum didukung, menginvalidasi TLB global/non-global,
  lalu menguji fault identity non-present dan akses HHDM yang tetap hidup.
  Probe tambahan melakukan VMM map/write/read/unmap setelah transisi dan
  memeriksa alias HHDM. Probe QEMU juga menguji RO, RW, dan NX; HHDM tetap
  broad writable dan bukan isolasi user-space.
- Lanjutkan kebijakan MMIO/cache per-region untuk reserved/device range selain
  UEFI `EfiReservedMemoryType` yang belum terklasifikasi. Identity-map
  transition telah selesai untuk jalur single-core QEMU; PCID dan menjalankan
  transisi setelah AP dimulai belum didukung.
- **Heap bounded kini tersedia:** `alloc` di-build untuk target kernel
  dan `GlobalAlloc` memakai rentang 4 MiB yang dipetakan saat boot, kelas slab
  hingga 2 KiB, serta first-fit halaman kontigu untuk alokasi lebih besar.
  Seluruh rentang diback permanen PMM. Akses paralel kini memakai heap-ranked
  `InterruptSpinLock`; heap allocator sendiri tidak masuk ke VMM/PMM.
- Tambahkan tes host untuk algoritma murni serta tes QEMU untuk alokasi,
  pembebasan, permission, dan kegagalan alokasi.

**Gate:** tidak ada frame reserved yang dialokasikan sebagai bebas; mapping dan
permission diuji; alokasi/pembebasan berulang tidak merusak kernel.

**Progress heap/slab (`alloc`):** shared `no_std` allocator menggunakan kelas
slab 16/32/64/128/256/512/1024/2048 byte dan pencarian first-fit untuk alokasi
halaman besar yang mematuhi alignment. Heap virtual 4 MiB dimapping writable
dan NX bila tersedia setelah AP resources disiapkan; halaman guard di ujung
diuji dengan #PF non-present. `GlobalAlloc` mengembalikan null saat kapasitas
habis, sementara `alloc_error_handler` melaporkan ukuran lalu menghentikan
kernel secara eksplisit; deallocation invalid/double-free menghasilkan
diagnostik fatal. Host tests memeriksa alignment, reuse, campuran layout,
overlap rentang live, fragmentasi, out-of-memory, dan double-free. QEMU menguji
hal tersebut bersama alokasi nyata
`Box`, `Vec`, `Arc`, dan `BTreeMap`. `alloc` ditambahkan ke build-std untuk
target custom. Gate heap bounded lulus pada APIC/NX, APIC empat/delapan CPU,
dan PIC/no-NX. Ini bukan buddy allocator; rentang backing 4 MiB dipetakan
permanen.

**Progress lock SMP dan `KernelStack`:** urutan lock ber-rank
`KStack -> Heap -> VMM -> PMM` dan nilai rank aktif saat lock/drop diverifikasi
saat boot; AP stress membuat
`Box`/`Vec` dan mengalokasikan, menyentuh, lalu melepas stack ber-guard sebanyak
32 siklus per AP. Host test mencakup rollback saat PMM OOM/VMM gagal,
kapasitas 64 slot, reuse, serta double-free/stale token. Probe QEMU BSP
memverifikasi #PF non-present guard, akses halaman stack terbawah dan puncak,
serta alignment top 16-byte. Kapasitas registry guard page dinaikkan menjadi
128 agar heap guard dan seluruh 64 slot stack
memiliki reservasi bersamaan. Slot dynamic dipin permanen ke CPU setelah
backing berhasil dibuat; reservasi batal atau kegagalan PMM/VMM dengan rollback
lengkap tidak mengunci kapasitas arena untuk CPU tersebut. Slot aktif yang gagal
rollback tetap disimpan untuk mencegah reuse berbahaya. Pinning menghindari
reuse lintas-core tanpa TLB shootdown. Batas ini tidak mendukung
migrasi stack atau VMM address-space mutation umum ketika core lain dapat
memegang terjemahan terkait.
VMM kini menegakkan batas tersebut saat runtime dengan
`PagingError::SmpMutationUnsupported`: setelah AP online, operasi map/unmap
dan guard reserve/release di luar arena stack ditolak. Mutasi di dalam arena
juga ditolak kecuali CPU pemanggil memegang lock `KStack`; perubahan permission
dan cache policy tetap ditolak. Probe QEMU memverifikasi penolakan API langsung
tanpa lock, lalu AP stress menguji jalur allocator yang memegang lock.
`make test` (127 host tests),
format-check, `make build`, dan seluruh `make qemu-test` lulus setelah
perubahan ini.
Setelah SMP online, lock rank tidak lagi memakai slot BSP sebagai fallback
ketika identitas CPU invalid; kondisi tersebut sekarang fail-stop agar dua CPU
tidak merusak tracking rank per-CPU.

Gate implementasi lulus: `make test` (127 host tests),
`cargo fmt --all -- --check`, `make build`, dan `make qemu-test`. Matriks
QEMU/OVMF Q35 256 MiB
meloloskan APIC/NX satu CPU, `-smp 4` (3 AP), `-smp 8` (7 AP), dan PIC/no-NX;
dua profil SMP mengonfirmasi 32 siklus concurrent heap/stack per AP. Ini
memvalidasi implementasi dan konfigurasi QEMU tersebut, bukan dukungan SMP
umum atau hardware fisik. `make build` tidak menghasilkan warning compiler
workspace; Cargo tetap menampilkan future-incompatibility notice dari build
`core` toolchain karena target kernel menonaktifkan SSE.

**Progress guarded boot stacks:** `make test` (52 host tests),
`cargo fmt --all -- --check`, `make build`, dan `make image` lulus.
QEMU/OVMF APIC/NX dan
`-cpu qemu64,-apic,-nx` PIC/no-NX masing-masing memverifikasi guard fault,
stack TSS yang terpasang, probe IST page-fault aktif, dan marker idle setelah
pergantian stack. QMP mengirim `a` dan Enter; TTY melaporkan baris dari PS/2
IRQ pada stack baru di kedua jalur. Keduanya mencapai idle.

**Progress identity-map transition:** `cargo fmt --all -- --check`, `make test`
(52 host tests), `make build`, dan `make image` lulus. QEMU/OVMF Q35 256 MiB
APIC/NX dan `-cpu qemu64,-apic,-nx` PIC/no-NX mencapai idle setelah melaporkan
PML4 identity entry dihapus, fault non-present terverifikasi pada frame PMM,
akses HHDM tetap benar, dan VMM map/write/read/unmap lulus. QMP `a`+Enter
sesudah transisi menghasilkan baris TTY pada kedua jalur; APIC juga
menyelesaikan 100 tick timer setelah transisi. PCID-enabled boot dan validasi
perangkat fisik tidak tercakup.

**Progress 2026-12-08:** `make test` meloloskan 25 host tests (16 PMM, 9 UBP);
`make build`, `make image`, dan `cargo fmt --all -- --check` berhasil.
QEMU/OVMF boot mencapai idle dengan APIC dan PIC fallback, termasuk CPU tanpa
NX. Probe boot memverifikasi higher-half `.text`/`.rodata` read-only, `.data`
writable, NX saat tersedia, VMM collision rejection, rollback alokasi tabel
parsial, guard-page write fault, penolakan mapping ke guard tanpa alokasi
tambahan, serta alias MMIO UC pada jalur APIC. QEMU/OVMF APIC/NX dan
`-cpu qemu64,-apic,-nx` PIC/no-NX mencapai idle; keduanya melaporkan GOP
1280x800 BGR, base `0x80000000`, size 4,096,000 byte, dan alias UC
terverifikasi serta merender splash. QEMU screendump pixel checks mengonfirmasi
warna aksen, latar, judul, dan subjudul. Jalur unsupported tetap non-fatal
sesuai kontrak UBP. Hasil dan batas verifikasi ada di
`docs/MEMORY_MANAGEMENT.md`.

### 4. Sinkronisasi, Timer, dan SMP

- PIT IRQ0 kini menyediakan counter monotonic bersama untuk jalur APIC dan
  fallback PIC; built-in `uptime` melaporkan waktu millisecond dengan resolusi
  nominal sekitar 10 ms. Milestone 6.2 memakai counter ini untuk sleep deadline
  dan time-slice BSP; ini tetap bukan high-resolution clock atau clock berbasis
  TSC.
- Progress 2026-12-09: `make qemu-test` mengonfirmasi sekurangnya 100 PIT ticks
  pada APIC/NX dan PIC/no-NX, menguji konversi waktu terhadap divisor PIT, dan
  memastikan dua pembacaan command `uptime` meningkat di tiap profil.
- `time::monotonic_snapshot()` mengambil counter sekali lalu mengembalikan
  pasangan tick PIT dan millisecond yang dihitung dari sampel yang sama. Probe
  boot dan built-in `uptime` memakai API ini agar dua field tidak berasal dari
  pembacaan waktu yang berbeda.
- Progress snapshot: QEMU memvalidasi konversi pasangan tick/waktu pada marker
  boot dan output `uptime`, serta memastikan pembacaan berikutnya meningkat
  pada APIC/NX dan PIC/no-NX.
- Sumber waktu masih PIT; deadline sleep dan kuantum scheduler dasar tersedia
  pada BSP, tetapi belum ada abstraksi beberapa clock source, high-resolution
  timer, timer per-thread yang independen, atau sleep AP/SMP.
- `kernel/src/sync.rs` menyediakan `InterruptSpinLock<T>` dengan akuisisi
  atomik, guard RAII yang tidak dapat dipindah CPU, dan pemulihan status IF
  sebelumnya. Guard menonaktifkan interrupt maskable lokal sampai lock dilepas.
- Progress IRQ-safe lock: smoke test boot mengulang 32 akuisisi dengan IF awal
  mati dan 32 dengan IF awal hidup, memeriksa nilai terlindungi serta status IF
  saat guard aktif/setelah drop. `try_lock` kini juga mengembalikan None tanpa
  mengubah status IF ketika lock sedang dipegang.
- Progress kontensi SMP lock: pada profil APIC `-smp 4` dan `-smp 8`, BSP
  menahan lock ranked bersama sampai setiap AP melaporkan kegagalan `try_lock`,
  lalu AP masuk ke akuisisi `lock()` blocking sebelum BSP melepas lock. Counter
  akhir harus sama dengan jumlah CPU. `make qemu-test` meloloskan matriks penuh,
  termasuk kedua profil itu. Ini menguji jalur lock blocking dan pemulihan IF
  ketika `try_lock` gagal, tetapi belum menguji penggunaan lock dari ISR; lock
  non-reentrant dan tidak boleh dipakai dari NMI/MCE handler.
- Vector xAPIC 70 kini mengirim self-IPI fixed-delivery dengan polling ICR
  berbatas, lalu handler menghitung dan meng-EOI interrupt tersebut.
- Progress self-IPI: `make qemu-test` memverifikasi tepat satu delivery pada
  APIC/NX dalam dua matriks berurutan; PIC/no-NX secara eksplisit melewati probe
  karena tidak memakai APIC. Ini hanya membuktikan local delivery pada satu CPU,
  bukan komunikasi antar-CPU.
- Persiapan AP mengalokasikan enam stack berjaga per AP, GDT/TSS khusus per
  logical CPU, record CPU-local GS, dan trampoline SIPI executable di bawah
  1 MiB. Trampoline mengaktifkan long mode memakai root page table hasil salinan
  di bawah 4 GiB; frame low-memory direservasi sebelum alokasi stack agar
  persiapan tujuh AP tidak menghabiskan area trampoline. AP hanya dimulai setelah
  transisi identity-map BSP selesai. Implementasi dibatasi delapan CPU total dan
  xAPIC ID yang dapat diarahkan.
- `arch/percpu.rs` menyediakan 256 slot CPU-local terpisah per cache line.
  Bootstrap CPU mengisi logical ID 0, APIC ID bila tersedia, online state, dan
  `IA32_GS_BASE`; accessor memvalidasi rentang, alignment, self-pointer, dan
  status online.
- Progress CPU-local: dua matriks QEMU berurutan pada APIC/NX dan PIC/no-NX
  memverifikasi record BSP melalui GS, lalu menguji penolakan self-pointer
  unaligned dan one-past-end sebelum memulihkan pointer valid. AP sekarang
  menginisialisasi slot sendiri sebelum dipublikasikan online.
- Parser MADT kini menolak processor UID/APIC ID yang duplikat, flags reserved,
  dan APIC BSP yang tidak tercantum enabled. QEMU stability matrix memeriksa
  inventori 1, 4, dan 8 CPU serta memverifikasi AP startup pada profil multi-CPU.
  Probe boot menguji validator untuk UID/APIC ID duplikat dan flags
  enabled/online-capable/reserved.
- Progress topology/startup: profil single-vCPU mencocokkan inventaris satu
  CPU dan melaporkan skip AP; `-smp 4` menyalakan tiga AP dan `-smp 8`
  menyalakan tujuh AP secara berurutan. Kedua profil memverifikasi logical/APIC
  identity, acknowledgement IPI AP→BSP, dan satu IPI terarah BSP→setiap AP.
  Profil PIC/no-NX tetap melaporkan skip APIC secara eksplisit.
- Progress KVM AP: pada QEMU 11.1.3/KVM, AP sebelumnya berhenti di far jump
  protected-to-long-mode karena CPU perlu mengubah Accessed bit descriptor
  kode, tetapi trampoline/GDT bersifat read-only dengan `CR0.WP=1`. Descriptor
  64-bit kini dipra-set Accessed. ACK AP→BSP juga ditunggu per-AP agar vector
  yang sama tidak terkoalesi pada LAPIC ketika AP berjalan cepat. KVM 4/8
  mencapai seluruh AP online dan menyelesaikan cross-CPU IPI serta stress
  allocator/stack 32 iterasi per AP.

**Gate terbatas terpenuhi:** startup AP dan IPI xAPIC dasar telah diverifikasi
berulang di QEMU sampai batas delapan CPU. AP menjalankan stress heap dan stack
ber-guard sebelum kembali parkir pada `sti; hlt`. Ini belum menyatakan dukungan
SMP umum: scheduler/driver dan interrupt handler belum menjalankan beban kernel
umum pada AP, stack tidak boleh bermigrasi, dan perubahan address-space umum
belum memiliki TLB shootdown. x2APIC dan validasi perangkat fisik juga belum
tercakup.

### 5. Arsitektur Driver dan Enumerasi Perangkat

- Tetapkan kontrak driver bus, device, block, character, dan network; pisahkan
  probing perangkat dari penggunaan driver.
- Implementasikan enumerasi PCI/PCIe, BAR, interrupt MSI/MSI-X yang aman, dan
  fondasi DMA.
- Progress inventaris PCI: parser `no_std` memvalidasi ACPI MCFG (checksum,
  rentang bus, alignment, batas kapasitas, overflow, dan overlap) dan
  menghitung alamat ECAM. Kernel memakai ECAM hanya untuk PCIe functions pada
  segment 0 yang terdeteksi lewat configuration mechanism 1; tiap halaman
  harus tercakup UEFI Reserved/MMIO dan dipetakan UC sebelum akses. Parser
  extended capability menerima rentang 4 KiB, alignment, header/version, dan
  siklus secara bounded, lalu melaporkan ID/version/offset setiap header valid.
  QEMU menambahkan PCIe root port khusus pada profil APIC untuk menguji
  MCFG/ECAM dan menemukan dua extended capabilities tanpa malformed chain.
  PIC/no-NX tidak menambahkan root port karena model QEMU
  memerlukan MSI-X yang tidak didukung PIC; jalur PIC tetap memvalidasi boot
  dan MCFG tetapi tidak mengakses ECAM function.
- Progress inventaris capability PCI: parser `no_std` menelusuri conventional
  capability list secara bounded, memvalidasi layout MSI/MME dan MSI-X, lalu
  mencatat control fields serta lokasi table/PBA tanpa mengubah register
  capability/interrupt. Ukuran/rentang MSI-X diverifikasi terhadap BAR yang
  telah diukur. QEMU memvalidasi format metadata dan menolak data malformed.
  Profil APIC menguji MSI dan MSI-X metadata dari root port virtual; MSI/MSI-X
  tidak diaktifkan. Routing/enabling MSI/MSI-X dan DMA belum diimplementasikan.
- Pertahankan serial, PS/2, timer, dan RTC sebagai driver awal; tambahkan
  framebuffer/GOP dan Virtio sesuai kebutuhan QEMU.
- Uji kegagalan inisialisasi: perangkat tidak dikenal atau konfigurasi tidak
  didukung tidak boleh menyebabkan IRQ liar.

**Gate:** perangkat QEMU yang didukung terdeteksi dengan resource tervalidasi;
driver yang gagal tidak merusak perangkat lain; HCL hanya berisi hasil nyata.

### 6. Proses, Thread, dan Scheduler

- **Milestone 6.1 — scheduler kooperatif BSP: implementasi dan gate awal lulus.**
  TCB memiliki ID bergenerasi, lifecycle, stack dinamis ber-guard, saved context
  x86-64, FIFO runqueue, trampoline entry/exit, pembaruan TSS.RSP0, serta
  reaping setelah stack tidak aktif. Context switch menyimpan RFLAGS dan
  register callee-saved SysV. Idle thread terdaftar per BSP; AP tetap memakai
  `sti; hlt` dan tidak masuk scheduler. Lock scheduler dilepas sebelum
  context-switch atau Drop stack agar jalur `KStack -> Heap -> VMM -> PMM`
  tetap terjaga.
- Pool TCB memiliki 64 slot; kapasitas kernel thread efektif juga dibatasi slot
  stack global yang digunakan stack bootstrap/TSS/IST/AP. Stack thread baru
  memakai 16 halaman dengan guard. Host tests memeriksa lifecycle, FIFO/
  round-robin, reuse ID tanpa menerima stale handle, serta accounting alokasi.
- Probe QEMU menjalankan tiga thread yang masing-masing yield delapan putaran,
  dengan lima yield per putaran, memeriksa register callee-saved dan IF di
  seberang context switch, lalu
  memeriksa reaping serta kembalinya jumlah stack dan heap aktif ke baseline.
- **Milestone 6.2 — timer preemption dan sleep/wakeup BSP: gate lulus.** PIT
  IRQ0 menjadi tick scheduler 100 Hz pada PIC maupun APIC. Kuantum lima tick
  (sekitar 50 ms) memberi preemption round-robin; handler mengirim EOI sebelum
  callback scheduler. Callback memeriksa IF dan lock-depth/rank aktif, memakai
  `need_resched` untuk defer bila tidak aman, dan melepas scheduler lock sebelum
  context switch. LAPIC timer vector 66 tidak dihitung sebagai tick kedua.
- `sleep_ms()` memakai deadline monotonic dan deadline queue terurut; sleeper
  yang jatuh tempo masuk ke depan runqueue. `WaitQueue` menyediakan wait,
  wake-one, dan wake-all dengan lock order wait queue -> scheduler; AP tetap
  parkir dan tidak memakai API tersebut.
- Probe QEMU menjalankan dua thread CPU-bound tanpa yield selama 30 PIT ticks,
  satu sleeper 120 ms (batas bangun 150 ms), serta dua waiter yang menguji
  wake-one/wake-all. Semua thread harus selesai dan jumlah TCB, stack, serta
  heap aktif kembali ke baseline.
- `make test` (143 host tests), formatting, `make kernel`, dan matriks penuh
  `make qemu-test` lulus: APIC/NX satu CPU, APIC `-smp 4`, APIC `-smp 8`, dan
  PIC/no-NX. Rincian desain, batas dukungan, serta hasil verifikasi ada di
  [`docs/SCHEDULER.md`](docs/SCHEDULER.md).
- **Milestone 6.3 — process ownership dan cleanup: gate lulus.** `ProcessId`
  bergenerasi dan process table bounded (16 slot) menghubungkan setiap TCB ke
  pemiliknya; slot/PID 0 menjadi kernel process permanen untuk idle dan seluruh
  kernel thread. Setiap process memiliki daftar thread; PID 0 dan process
  kernel memakai root kernel bersama, sedangkan process user Tahap 7.1 memiliki
  root PML4 privat dan frame halaman user sendiri. AP tetap parkir pada root
  kernel; penjadwalan dan mutasi root user tetap BSP-only.
- Lifecycle process adalah `Alive -> Exiting -> Zombie -> Terminated`.
  Reaper melepas keanggotaan TCB, slot TCB, dan stack ber-guard hanya setelah
  stack tidak aktif; setelah anggota terakhir dilepas, process menjadi Zombie.
  `join_process()` mendukung satu joiner, mengembalikan exit code, lalu mereap
  slot process. Exit normal memakai code 0; exit code non-zero pertama dari
  anggota process dipertahankan.
- Panic handler mengubah panic thread BSP menjadi controlled abort hanya saat
  IF aktif dan lock-depth/rank nol. Karena build memakai `panic=abort`, tidak
  ada unwinding. Panic dalam lock/critical section, interrupt context, idle,
  atau sebelum scheduler aktif tetap fail-stop. AP tetap parkir `sti; hlt`;
  scheduler/process table saat ini BSP-only.
- Probe boot menjalankan empat siklus, tiap siklus membuat dua process dengan
  beberapa thread yang menjalani preemption, sleep, panic abort, join, dan reap.
  Probe memeriksa exit code serta pengembalian slot TCB/process, stack dan heap
  tepat ke baseline.
- **Gate Tahap 6 terpenuhi.** `make test` (146 host tests), formatting,
  `make kernel`, serta matriks `make qemu-test` lulus pada APIC/NX satu CPU,
  APIC `-smp 4`, APIC `-smp 8`, PIC/no-NX, dan KVM `-smp 4` pada host yang
  memiliki `/dev/kvm`. Rincian kontrak serta batas migrasi ke Tahap 7 ada di
  [`docs/SCHEDULER.md`](docs/SCHEDULER.md).

**Gate:** banyak thread berjalan dan berhenti berulang tanpa korupsi state atau
resource yang tertinggal; kebijakan scheduler dan process ownership
terdokumentasi. **Status: terpenuhi untuk scope BSP saat ini.**

### 7. Isolasi User-space, ELF64, dan UdinSys

- **Milestone 7.1 — UdinSys ABI v1 dan fondasi Ring 3: gate lulus.** ABI
  memakai nomor di RAX, argumen RDI/RSI/RDX/R10/R8/R9, hasil RAX, dan errno
  negatif (`EINVAL`, `EFAULT`, `ENOMEM`, `ENOSYS`). Nomor awal: `SYS_EXIT`,
  `SYS_WRITE`, `SYS_YIELD`, `SYS_SLEEP_MS`, dan `SYS_GETPID`.
- GDT user selectors `0x1b`/`0x23` dan MSR EFER.SCE/STAR/LSTAR/FMASK
  dikonfigurasi. Entry SYSCALL memakai SWAPGS dan stack per-CPU; return
  sementara memakai IRETQ. Stub IRQ/exception menjalankan CLD sebelum handler
  Rust agar DF dari Ring 3 tidak melanggar ABI; IRETQ memulihkan flags user.
  Process user mendapat PML4 privat: entri
  higher-half 256–511 diwarisi supervisor-only, lower-half dimulai kosong,
  dan mapping user memasang PTE_USER di semua level. Reaper berpindah CR3,
  melepas lock scheduler, lalu membebaskan frame data/tabel/root.
- Scheduler dan mutasi user-root tetap BSP-only. AP parkir pada root kernel,
  sehingga milestone ini tidak mengklaim TLB shootdown atau keamanan SMP.
  NX stack berlaku jika CPU mendukung; profil PIC/no-NX melewati perlindungan
  eksekusi hardware tetapi tetap menguji transisi Ring 3.
- Probe QEMU masuk Ring 3 dengan IRETQ, menjalankan GETPID/YIELD/SLEEP_MS/
  WRITE/EXIT, dan memverifikasi exit status serta hitungan stack, heap, slot
  proses/thread, dan frame PMM kembali tepat ke baseline.
- **Milestone 7.2 — validasi pointer, fault isolation, dan ELF64 loader: gate lulus.**
  `validate_user_range` memeriksa null, overflow, batas lower-half, serta
  `PTE_USER`/`PTE_WRITABLE` per halaman. `SYS_WRITE` menolak pointer kernel
  dengan `-EFAULT` sebelum dereference. Exception dari CPL 3 (`#PF`, `#GP`,
  `#UD`, `#DE`) kini mengakhiri proses dengan exit code `-EFAULT`, `-EINVAL`,
  atau `-EDOM`; exception Ring 0 tetap fatal.
- Loader ELF64 `ET_EXEC` x86-64 memvalidasi header, program-header table,
  ukuran/alignment, batas user, overlap, W+X, dan entry executable. Segmen
  `R/RX/RW+NX` dipetakan, file bytes disalin, `.bss` dinolkan, dan stack
  RW+NX tiga halaman memiliki guard page. Gagal pemetaan atau inisialisasi
  menjalankan rollback lengkap frame/tabel/root.
- Probe valid menjalankan `GETPID`, `WRITE` pesan `.rodata`, memverifikasi
  `.bss` nol, dan `EXIT(0)`. Probe negatif memastikan pointer kernel
  `SYS_WRITE` menghasilkan `-EFAULT`, lalu memicu `#PF` Ring 3 dan exit
  `-EFAULT` tanpa menghentikan kernel.
- **Milestone 7.3 — SYSRET, mmap/munmap, dan pipe IPC: gate lulus.**
  Return syscall murni memakai `SYSRETQ` dengan validasi `RCX` canonical,
  sementara entry awal dan context interrupt/preemption tetap memakai
  `IRETQ`. `SYS_MMAP`/`SYS_MUNMAP` melacak VMA anon, menegakkan W^X,
  overlap/alignment/overflow, dan melepaskan frame/tabel pada teardown.
- Descriptor per-process berkapasitas 16 menyediakan fd 0/1/2 serta pipe
  reader/writer. Pipe 4096-byte memakai WaitQueue untuk blocking, EOF/EPIPE,
  dan lifecycle close. `SYS_WAITPID` memvalidasi status pointer dan memakai
  join/reap generation-safe.
- Probe QEMU memverifikasi mmap RW, read/write, munmap, fault post-unmap,
  komunikasi dua process melalui pipe, serta sinkronisasi waitpid; semua
  resource kembali ke baseline.
- **Verifikasi 7.3:** `make test` lulus 162 host tests; `make kernel` lulus;
  `make qemu-test` lulus pada APIC/NX 1-vCPU, APIC `-smp 4`, APIC `-smp 8`,
  PIC/no-NX, dan KVM `-smp 4` pada host yang memiliki `/dev/kvm`.
  Detail ABI ada di [`docs/UDINSYS_ABI.md`](docs/UDINSYS_ABI.md), lifecycle di
  [`docs/SCHEDULER.md`](docs/SCHEDULER.md), dan mapping di
  [`docs/MEMORY_MANAGEMENT.md`](docs/MEMORY_MANAGEMENT.md).
- **Milestone berikutnya 8.1:** driver block Virtio dan API block/cache
  sebelum UdinFS.
- Tambahkan IPC dasar jika diperlukan oleh init dan layanan.

**Gate Tahap 7:** program uji ELF64 berjalan di Ring 3, tidak dapat mengakses
memori kernel, syscall memvalidasi argumen, dan program dapat exit tanpa
merusak proses lain. **Gate Tahap 7 terpenuhi** oleh Milestone 7.1-7.3;
layanan user-space, VFS, dan storage masuk tahap berikutnya.

### 8. Block Storage dan UdinFS

- Mulai dari driver block Virtio untuk QEMU dan API block/cache.
- Validasi GPT dan batas partisi sebelum membaca/menulis.
- Spesifikasikan format UdinFS sebelum implementasi: layout, metadata,
  konsistensi, dan perilaku saat mati mendadak.
- Implementasikan operasi file/direktori, formatter, pemeriksa filesystem,
  lalu journaling/recovery setelah format dasar teruji.

**Gate:** format, mount, operasi baca/tulis, remount, dan pemeriksaan konsistensi
berhasil pada disk image; tes kerusakan/crash tidak menghasilkan klaim recovery
yang belum dibuktikan.

### 9. VFS dan Layanan Sistem

- Integrasikan pipe dan descriptor per proses yang sudah ada ke VFS.
- Tambahkan mount table, `/dev`, dan `/sys` secara
bertahap.
- Implementasikan layanan dasar untuk logging, waktu, perangkat, storage, dan
supervisi proses sesuai kebutuhan nyata.

**Gate:** aplikasi memakai API file yang konsisten; mount dan descriptor
memiliki aturan lifecycle dan error yang teruji.

### 10. Input, Terminal, dan Konsol

- Input PS/2 Set 1 kini dibuffer pada SPSC ring dari ISR, lalu diterjemahkan
  di idle loop menjadi event/keycode, modifier, dan byte ASCII keymap US
  (Shift, Caps Lock, dan Num Lock).
- Console teks framebuffer kini menggambar ASCII, menggemakan input keyboard,
  mendukung backspace/tab/newline, membungkus baris, dan menggulir baris tampak.
  Render menuju shadow buffer WB berbasis frame PMM, bukan menulis piksel
  langsung ke MMIO; flush dirty rectangle mengirim rentang berubah dengan
  transfer 64-bit aligned dan `u32` hanya pada tepi alignment. Startup splash,
  console awal, burst input, clear, dan scrollback melakukan flush setelah
  batch, tanpa menahan lock allocator selama transfer MMIO.
  Buffer fixed-capacity menyimpan hingga 256 baris total; PageUp/PageDown
  menavigasi riwayat, dan output baru mengembalikan tampilan ke baris aktif.
  TTY kanonis mengedit baris hingga 128 byte, mengubah Tab menjadi satu spasi,
  dan menaruh hingga 8 baris selesai ke antrean; Enter menyerahkan baris dan
  menampilkan prompt baru. Kernel menjalankan built-in `help`, `clear`, `mem`,
  dan `uptime`; perintah tak dikenal dan argumen yang tidak didukung dilaporkan.
  `clear` hanya menghapus konsol framebuffer. Host tests memeriksa parser dan
  QEMU APIC/NX menguji dispatch lewat input keyboard; QEMU PIC/no-NX mencapai
  idle. Ini bukan shell umum: proses, argumen, dan program user-space belum
  tersedia. Parser ANSI mendukung SGR 8 warna/bright, bold/reset, CSI erase
  line/screen, serta cursor position/movement `H`/`f`, `A`-`D`, `G`, dan `d`;
  sequence malformed dibuang. Extended color belum didukung. QEMU screendump
  sebelumnya mengonfirmasi teks berwarna.
- Shell user-space tetap bergantung pada proses, syscall, dan eksekusi program;
  virtual console tetap opsional.
- USB xHCI/HID menjadi target kompatibilitas lanjutan, bukan prasyarat klaim
  input PS/2.

**Gate input/terminal terpenuhi sebagian:** keyboard menghasilkan input teks
untuk built-in command kernel; tampilan framebuffer dan jalur serial tersedia
untuk diagnosis. Shell user-space tetap menunggu tahap proses dan syscall.

### 11. Runtime User-space dan `udin-init`

- Buat target user-space, entry runtime, allocator, dan pustaka `libudin`
  minimal di atas UdinSys.
- Jalankan `udin-init` sebagai PID 1; mount filesystem dan mulai layanan
  minimum.
- Definisikan perilaku jika init atau layanan penting gagal.

**Gate:** boot berakhir pada init user-space yang berjalan stabil, melaporkan
error, dan dapat memulai proses pengguna.

### 12. `udsh` dan Utilitas

- Implementasikan shell dengan tokenizer/parser, perintah, argumen, cwd,
  environment, exit status, dan eksekusi program.
- Built-in command kernel `help`/`clear`/`mem`/`uptime` sudah tersedia sebagai
  tahap awal dan bukan pengganti shell user-space.
- Tambahkan redirection/pipeline/background hanya setelah proses, file, dan IPC
  terkait siap.
- Bangun utilitas file/sistem yang diperlukan penggunaan harian.

**Gate:** pengguna dapat masuk ke shell, menjalankan program, memeriksa dan
memanipulasi file, serta melihat error/exit status secara konsisten.

### 13. Networking

- Implementasikan driver Virtio-Net dan buffer paket setelah model driver dan
  DMA siap.
- Bangun Ethernet/ARP, IPv4/ICMP, UDP, lalu TCP; tambahkan DHCP/DNS dan socket
  UdinSys sesuai urutan dependensi.
- Uji packet parser dengan host tests dan konektivitas end-to-end menggunakan
  jaringan virtual QEMU.

**Gate:** tes terukur untuk ARP/IP/ICMP dan koneksi transport yang didukung
berhasil; fitur protokol yang belum ada tidak diklaim.

### 14. Keamanan dan Hardening

- Terapkan NX/WP dan, jika CPU serta desain mendukung, SMEP/SMAP.
- Audit validasi syscall, arithmetic/bounds, permission file, dan batas
  privilege.
- Tinjau setiap area `unsafe` serta invariants memori, DMA, interrupt, dan
  concurrency.
- Pertimbangkan capability, ASLR/KASLR, integritas binary, dan Secure Boot
  setelah fondasi dan sumber entropi dapat diverifikasi.

**Gate:** threat model dan batas fitur tercatat; tes negatif membuktikan
isolasi/permission; klaim hardening dibatasi pada mitigasi yang benar-benar
aktif dan teruji.

### 15. Power Management

- Implementasikan idle yang sesuai scheduler dan konfigurasi CPU.
- Tambahkan reboot/shutdown melalui ACPI setelah tabel dan register terkait
  divalidasi.
- Dokumentasikan fitur suspend, baterai, dan thermal sebagai lanjutan kecuali
  telah diuji pada perangkat yang didukung.

**Gate:** reboot dan shutdown teruji pada konfigurasi yang didukung tanpa
mengganggu filesystem; fitur yang belum diuji tidak dianggap tersedia.

### 16. UdinDisplay / GUI

- Bangun graphics abstraction dan render dasar di atas framebuffer.
- Tambahkan input routing, window/compositor, IPC, dan toolkit secara bertahap.
- Pertimbangkan Virtio-GPU setelah mode framebuffer stabil.

**Gate:** sesi grafis dapat dimulai dari user-space, menerima input, dan tetap
memiliki jalur pemulihan/diagnostik yang jelas. GUI bukan prasyarat untuk
menyebut sistem siap digunakan lewat terminal.

### 17. Packaging, Reproducibility, dan Release

- Perluas build menjadi clean build yang deterministik; sediakan target build,
  test, lint, image, run, dan debug yang terdokumentasi.
- Otomatiskan tes boot QEMU dan pemeriksaan log/exit status; sediakan simbol dan
  alur GDB.
- Buat image GPT dengan ESP dan partisi UdinFS; tambahkan ISO UEFI jika
  kebutuhan distribusi menuntutnya.
- Dokumentasikan konfigurasi QEMU, toolchain, hardware yang diuji, batasan,
  known issues, dan prosedur instalasi/boot.

**Gate:** checkout bersih dapat dibangun ulang dan diuji dari instruksi
dokumentasi; image boot pada target yang tercantum; tidak ada klaim fitur yang
melampaui hasil pengujian.

## Definisi “Siap Dipakai”

Udin OS dapat disebut **siap dipakai untuk penggunaan dasar** setelah clean
build dapat menghasilkan image bootable, boot stabil, kernel mengelola memori,
input dan output terminal berfungsi, user-space terisolasi dapat menjalankan
init/shell/program, dan penyimpanan UdinFS dapat digunakan secara andal.
Proses build dan tes harus dapat diulang serta keterbatasan perangkat keras
didokumentasikan.

Networking, SMP, GUI, Secure Boot, dan dukungan perangkat fisik yang lebih luas
merupakan kemampuan lanjutan: jangan menyatakan semuanya tersedia sebagai
syarat siap pakai dasar kecuali memang telah selesai dan diverifikasi.

## Catatan Progres

Perbarui bagian **Status Saat Ini**, status fase, dan gate terkait setiap kali
ada milestone yang benar-benar diuji. Cantumkan perintah, konfigurasi, dan hasil
lanjutkan lagi apa yang belum dirasa stabil/butuh pengstabilan fitur, dan jangan lupa di catat dokumentasinyapenting di dokumen teknis terkait, bukan hanya menandai kotak selesai.
