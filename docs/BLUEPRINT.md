# Portfolio Project in Rust — System Architecture Blueprint

## 1\. วิสัยทัศน์และปรัชญาการออกแบบ (Vision & Core Philosophy)

โปรเจกต์นี้ไม่ได้เป็นเพียงหน้าเว็บแสดงประวัติหรือรวมลิงก์ผลงานทั่วไป แต่ถูกออกแบบภายใต้แนวคิด **"The Website IS the Portfolio"** โดยเปลี่ยนเว็บไซต์ให้เป็นห้องควบคุมและสนามทดสอบระบบหลังบ้านแบบโต้ตอบได้จริง (Interactive Mission Control / TUI-on-Web) เพื่อให้ผู้ชมเห็นความเข้าใจเชิงลึกด้าน Systems Engineering, Concurrency, Memory Layout และ Fault Tolerance ด้วยตาตัวเอง

### หลักการวิศวกรรมหลัก (Core Engineering Pillars)

* **Control vs. Workload Isolation:** แยกส่วนแสดงผลและสตรีมข้อมูลออกจากส่วนที่ใช้ประมวลผลหนักอย่างเด็ดขาด ต่อให้ระบบทดสอบถูกอัดโหลดเต็มเพดาน หน้าเว็บและกราฟของผู้ชมทุกคนต้องยังทำงานลื่นไหล  
* **Tail Latency First:** ไม่ใช้ค่าเฉลี่ย (Average) เป็นตัวชี้วัดหลัก แต่รายงานผลเป็นเปอร์เซ็นไทล์ความหน่วงปลายหาง ได้แก่ p50, p95, p99 และ p99.9 ด้วย HDR Histogram เสมอ  
* **Zero-GC & Memory Predictability:** พิสูจน์จุดแข็งของ Rust ด้วยการวัดค่าการจองและคืนหน่วยความจำระดับไบต์แบบสด ๆ เพื่อให้เห็นพฤติกรรมการคืนแรมทันทีเมื่อจบ Scope โดยไม่มีอาการสะดุดจาก Garbage Collector  
* **Mechanical Sympathy:** ออกแบบโครงสร้างข้อมูลให้สอดคล้องกับธรรมชาติของ CPU Cache, Memory Alignment และระบบ I/O ของระบบปฏิบัติการ  
* **Strict Interface Contracts:** กำหนดโครงสร้างข้อความสื่อสารระหว่าง Backend และ Frontend (รวมถึงระหว่าง Crate ย่อย) ด้วย Schema ที่ชัดเจนตรวจสอบได้ตั้งแต่ตอนคอมไพล์

---

## 2\. สถาปัตยกรรมภาพรวมและการแยก Runtime (High-Level Architecture)

หัวใจสำคัญของระบบคือการรัน **Tokio Runtime แยกเป็น 2 ชุดอิสระ** ภายในโปรเซสเดียวกัน (หรือแยก Thread Pool ชัดเจน) เพื่อป้องกันปัญหา Thread Starvation เมื่อผู้ชมสั่งรันงานหนัก

```
+-------------------------------------------------------------------------+
|                        Browser Clients (Mission Control UI)             |
|   [Runtime HUD]  |  [Interactive Lab Stage]  |  [Hex & Trace Drawer]    |
+------------------------------------+------------------------------------+
                                     | HTTP / WebSocket (Binary or JSON)
                                     v
+-------------------------------------------------------------------------+
|                  Tokio Runtime #1: Control Plane (rt-control)           |
|  - Axum Web Server & Static Assets                                      |
|  - WebSocket / SSE Broadcast Hub (100ms Telemetry Ticker)               |
|  - Per-IP Token Bucket Rate Limiter & Multiplayer Job Queue             |
+-----------------+----------------------------------+--------------------+
                  | Lock-Free Atomic Reads           | Bounded mpsc Command
                  v                                  v
+----------------------------------+  +-----------------------------------+
|   Global Telemetry Allocator     |  | Tokio Runtime #2: Workload Arena  |
|  - Wraps System / Jemalloc       |  |           (rt-workload)           |
|  - AtomicUsize Allocated Bytes   |  |  - Module: Internal Load Generator|
|  - Allocation / Free Counters    |  |  - Module: Mechanical Sympathy    |
|  - Linux /proc/self Telemetry    |  |  - Module: Custom Binary WAL      |
+----------------------------------+  |  - Module: In-Memory Raft Cluster |
                                      +-----------------------------------+
```

### กลไกจัดการผู้ชมหลายคนพร้อมกัน (Multiplayer Queue & Broadcast)

1. **Single Active Heavy Job:** สำหรับการทดสอบที่กินซีพียูสูง (เช่น Load Arena หรือ Sympathy Benchmark) ระบบจะอนุญาตให้รันทีละ 1 งานผ่าน Global Bounded Queue (`tokio::sync::mpsc`) เพื่อไม่ให้ผลการวัดค่าเพี้ยนจากการแย่งทรัพยากรกันเอง  
2. **Live Shared Spectating:** เมื่อมีผู้ชมคนหนึ่งกำลังรันการทดสอบ ระบบจะสตรีมผลลัพธ์ผ่าน `tokio::sync::broadcast` ให้ผู้ชมคนอื่นที่เปิดหน้าเดียวกันเห็นกราฟวิ่งแบบสด ๆ พร้อมแสดงป้ายสถานะคิว เช่น *"Queue Position \#2 — Spectating Live Run (4 Viewers)"*

---

## 3\. โครงสร้างหน้าเว็บแบบ Mission Control (UI Layout Zones)

หน้าเว็บเน้นความดิบ คมชัด อ่านตัวเลขง่ายในโทนมืดคล้าย Terminal ผสมหน้าจอ Grafana โดยจัดวางเป็น Single-Page Layout แบ่งออกเป็น 4 โซนหลัก:

1. **โซนบนสุด — Always-On Runtime HUD:**  
   * แถบสถานะติดตรึงด้านบนที่อัปเดตข้อมูลจริงจากโปรเซส Rust ทุก ๆ 100 ms  
   * ตัวชี้วัดหลัก: `Heap In-Use (KB/MB)`, `Alloc Rate (ops/s)`, `Active Worker Tasks`, `Process Uptime` และ `Connected Peers`  
2. **โซนซ้ายมือ — System Tree & Recruiter Fast-Track:**  
   * เมนูสลับเข้าสู่ห้องทดลองแต่ละโมดูลอย่างรวดเร็ว  
   * **แท็บพิเศษ `00_OVERVIEW.md` (Fast-Track Profile):** สรุปประวัติ ทักษะวิศวกรรม โปรเจกต์สำคัญ และแผนผังสถาปัตยกรรมของเว็บนี้แบบกระชับ เพื่อให้ HR หรือผู้สัมภาษณ์ที่มีเวลาน้อยเข้าใจภาพรวมทั้งหมดได้ภายใน 2 นาที  
3. **โซนกลาง — Interactive Lab Stage:**  
   * พื้นที่หลักของแต่ละโมดูล มีแผงควบคุมพารามิเตอร์ ปุ่มกดเริ่มทดสอบ/วางยาระบบ และกราฟแสดงผลความหน่วงหรือสถานะของโหนดแบบเรียลไทม์  
4. **โซนล่างสุด — Live Trace & Binary Hex Drawer:**  
   * ลิ้นชักพับเก็บได้สำหรับแสดง Structured Logs ลำดับเหตุการณ์ระดับไมโครวินาที และหน้าต่าง Hex Inspector สำหรับส่องข้อมูลระดับไบต์

---

## 4\. รายละเอียดเชิงลึกทั้ง 5 โมดูลหลัก (Core System Modules)

### Module 1: Telemetry & Custom Global Allocator (`telemetry-alloc` & `server-control`)

* **แนวคิด:** สร้าง Wrapper ครอบ `std::alloc::System` (หรือ `tikv-jemallocator`) ด้วยการอิมพลีเมนต์เทรต `GlobalAlloc` เพื่อดักนับทุกไบต์ที่โปรเซสขอจองและคืนกลับสู่ระบบ  
* **กลไกทางเทคนิค:**  
  * ใช้ตัวแปร `AtomicUsize` ร่วมกับ `Ordering::Relaxed` ในฟังก์ชัน `alloc` และ `dealloc` เพื่อให้ Overhead ต่ำที่สุดในระดับไม่กี่คำสั่งซีพียูและไม่เกิดการบล็อกข้ามเธรด  
  * อ่านค่าเพิ่มเติมจาก `/proc/self/stat` และ `/proc/self/status` (เมื่อรันบน Linux) เพื่อเทียบเคียงค่า Resident Set Size (RSS) ของ OS กับค่า Heap จริงในโปรแกรม  
* **สิ่งที่ผู้ชมได้เห็น:** ทันทีที่กดยิงโหลดในโมดูลอื่น ตัวเลขแรมบนแถบ HUD ด้านบนจะขยับขึ้นตามจริง และดีดกลับลงมาเท่าเดิมทันทีที่จบการประมวลผล

### Module 2: Concurrency & Internal Load Arena (`lab-loadtest`)

* **แนวคิด:** สนามประลองอัดโหลดความเร็วสูงโดยไม่ต้องพึ่งแบนด์วิดท์อินเทอร์เน็ตของผู้ชม (ไม่ติดข้อจำกัดของเบราว์เซอร์หรือ CDN/Proxy)  
* **กลไกทางเทคนิค:**  
  * ตัวสร้างโหลดรันอยู่ภายใน `rt-workload` ยิงคำสั่งเข้าหา Target Handler ภายในเครื่องโดยตรงและบันทึกเวลาตอบสนองทุกคำขอเข้าสู่ `hdrhistogram`  
  * **โหมดเปรียบเทียบ A/B Benchmark:**  
    1. *Contention Showdown:* เปรียบเทียบการอัปเดตสถานะร่วมกันภายใต้โหลดหนักระหว่าง `std::sync::Mutex` ปกติ, `RwLock` และโครงสร้างข้อมูลแบบ Lock-Free / Sharded (`DashMap` หรือ Atomic Ring Buffer)  
    2. *Serialization Showdown:* เปรียบเทียบเวลาประมวลผลและจำนวนครั้งการจองแรมระหว่างการแกะข้อมูล `serde_json` มาตรฐาน กับ Zero-Copy Binary Deserialization (`rkyv`)  
* **สิ่งที่ผู้ชมได้เห็น:** กราฟเปรียบเทียบ Throughput (Requests/sec) และเส้นกราฟ Tail Latency (p50, p99, p99.9) ที่เห็นความต่างชัดเจนคาตาภายใน 3–5 วินาที

### Module 3: Mechanical Sympathy Lab (`lab-sympathy`)

* **แนวคิด:** ห้องทดลองพิสูจน์ว่าการจัดวางหน่วยความจำระดับต่ำส่งผลต่อความเร็วของฮาร์ดแวร์จริงอย่างไร  
* **กลไกทางเทคนิค:**  
  * **การทดลองที่ 1 — False Sharing (64 Bytes Cache Line):** สร้างเธรด 4 ตัวอัปเดตตัวนับของตัวเองพร้อมกัน เปรียบเทียบระหว่างโครงสร้าง `PackedCounters` ที่ตัวแปร `AtomicU64` วางติดกันใน Cache Line เดียวกันจนเกิดการแย่งสิทธิ์ระดับ L1/L2 Cache (MESI Protocol Invalidation) กับ `PaddedCounters` ที่บังคับจัดวางด้วย `#[repr(align(64))]`  
  * **การทดลองที่ 2 — Memory Layout (AoS vs. SoA):** ประมวลผลชุดข้อมูลจำลอง 1,000,000 รายการที่จองพื้นที่ล่วงหน้าไว้แล้ว เปรียบเทียบระหว่าง `Vec<Entity>` (Array of Structs) กับ `EntityColumns` (Struct of Arrays) ที่ช่วยให้ CPU Prefetcher และคำสั่งเวกเตอร์ (SIMD) ทำงานได้เต็มประสิทธิภาพ  
* **สิ่งที่ผู้ชมได้เห็น:** เวลาที่ใช้ประมวลผลระดับไมโครวินาที อัตราความเร็วที่ต่างกันหลายเท่าตัว และภาพจำลองผังหน่วยความจำขนาด 64 Bytes ต่อบล็อก

### Module 4: Custom Binary WAL & Storage Inspector (`lab-storage`)

* **แนวคิด:** เปลี่ยนระบบสมุดเยี่ยมชม (Guestbook) ธรรมดาให้เป็น Storage Engine ขนาดย่อมที่เขียนกลไกจัดเก็บข้อมูลระดับไฟล์เองทั้งหมด  
* **กลไกทางเทคนิค:**  
  * ออกแบบรูปแบบเฟรมไบต์แบบ Append-Only Write-Ahead Log (WAL):

```
+------------+---------------+-------------+-------------+-----------------+
| CRC32 (4B) | Timestamp(8B) | KeyLen (2B) | ValLen (4B) | Payload (N B)   |
+------------+---------------+-------------+-------------+-----------------+
```

  * เมื่อผู้ชมบันทึกข้อความ ระบบจะคำนวณค่า CRC32 Checksum เขียนต่อท้ายไฟล์ดิสก์ บันทึกตำแหน่ง Byte Offset ลงดัชนีในแรม (In-Memory Index / MemTable) และอัปเดต **Bloom Filter**  
  * **โหมดจำลองความเสียหาย (Bit-Flip & Crash Recovery Simulator):** มีปุ่มจำลองการกลับบิตข้อมูลใน Buffer ทดสอบ 1 บิต เพื่อให้ระบบอ่านตรวจจับความผิดพลาดจากค่า CRC32 และปฏิเสธข้อมูลที่เสียหายอย่างปลอดภัย พร้อมแสดงขั้นตอนการสแกนไฟล์ฟื้นฟูสถานะ (WAL Replay)  
* **สิ่งที่ผู้ชมได้เห็น:** หน้าต่าง Hex Dump แยกสีตามส่วนประกอบของเฟรม ตำแหน่ง Byte Offset จริง เวลาการซิงก์ลงดิสก์ และผลลัพธ์จาก Bloom Filter เวลาทดลองค้นหาคีย์ที่ไม่มีอยู่จริง (O(1) Reject โดยไม่ต้องแตะดิสก์)

### Module 5: Consensus & Chaos in a Box (`lab-consensus`)

* **แนวคิด:** จำลองระบบกระจายตัว (Distributed Consensus) ด้วยคลัสเตอร์ Raft จำนวน 5 โหนดที่ทำงานอยู่บนเครือข่ายจำลองในหน่วยความจำโปรเซสเดียว  
* **กลไกทางเทคนิค:**  
  * แต่ละโหนดเป็น State Machine อิสระ (`Follower`, `Candidate`, `Leader`) ที่สื่อสารกันผ่าน Virtual Network Router ในหน่วยความจำซึ่งสามารถควบคุมความหน่วง การทำแพ็กเกจหล่น และการตัดแบ่งวงแลนได้  
  * **Deterministic Simulation Mode:** ผูกตัวสุ่มเวลา Election Timeout และลำดับการส่งข้อความเข้ากับค่าตัวเลข `Seed` (64-bit) ทำให้ผู้ชมสามารถคัดลอกรหัส Seed ของสถานการณ์ที่ซับซ้อนมาสั่งรันซ้ำเพื่อดูผลลัพธ์เหมือนเดิมทุกประการได้  
* **สิ่งที่ผู้ชมได้เห็น:** แผนผังโหนดทั้ง 5 ตัววิ่งส่งแพ็กเกจ Heartbeat และ AppendEntries กันสด ๆ พร้อมปุ่ม Chaos ให้ผู้ชมกด **Kill Leader**, **Inject 300 ms Delay** หรือ **Split Network (3 vs 2\)** เพื่อเฝ้าดูการโหวตเลือก Leader ใหม่และการสมานข้อมูล Log กลับมาตรงกันเมื่อต่อสายเน็ตคืน

---

## 5\. โครงสร้างโปรเจกต์และแนะนำ Tech Stack (Cargo Workspace)

การจัดโครงสร้างแบบ Multi-Crate Workspace ช่วยแบ่งขอบเขตความรับผิดชอบชัดเจน คอมไพล์แบบขนานได้เร็ว และแสดงความเป็นระเบียบทางสถาปัตยกรรมเมื่อเปิดซอร์สโค้ดบน GitHub

```
portfolio-project-rust/
├── Cargo.toml                  # Workspace root & shared dependency versions
├── Dockerfile                  # Multi-stage build (distroless / scratch binary)
├── crates/
│   ├── protocol-schema/        # Shared types, WS message contracts, rkyv/serde schemas
│   ├── telemetry-alloc/        # Custom GlobalAlloc wrapper & OS metrics collector
│   ├── server-control/         # Axum HTTP/WS server, rate limiter, multiplayer queue
│   ├── lab-loadtest/           # Internal load generator, A/B targets, HDR Histogram
│   ├── lab-sympathy/           # False sharing & AoS vs SoA benchmark runners
│   ├── lab-storage/            # Custom binary WAL, CRC32 verifier, Bloom filter
│   └── lab-consensus/          # 5-node Raft state machine & deterministic virtual net
└── web-ui/                     # Lightweight frontend (Vanilla TypeScript + Canvas charts)
```

### ตารางเลือกใช้เทคโนโลยีและไลบรารีหลัก (Recommended Stack)

| ส่วนประกอบ | ตัวเลือกที่แนะนำ | เหตุผลทางวิศวกรรม |
| :---- | :---- | :---- |
| **Web & Async Framework** | `axum` \+ `tokio` | มาตรฐานหลักของระบบงานประสิทธิภาพสูงใน Rust รองรับ WebSocket และแยก Runtime ง่าย |
| **Serialization & Zero-Copy** | `serde` \+ `rkyv` | ใช้ `serde` สำหรับ API ทั่วไป และใช้ `rkyv` โชว์พลัง Zero-Copy Deserialization |
| **Latency Measurement** | `hdrhistogram` | บันทึกและคำนวณค่า p99 / p99.9 ได้แม่นยำด้วยหน่วยความจำคงที่ |
| **Concurrency Primitives** | `crossbeam` \+ `dashmap` | โครงสร้างข้อมูล Lock-Free, CachePadded utility และ Concurrent HashMap ประสิทธิภาพสูง |
| **Checksums & Hashing** | `crc32fast` \+ `xxhash-rust` | คำนวณ Checksum และ Hash สำหรับ Bloom Filter ด้วยชุดคำสั่ง SIMD ความเร็วสูง |
| **Observability** | `tracing` | เก็บ Structured Event เพื่อสตรีมลงหน้าต่าง Live Trace Drawer บนหน้าเว็บ |
| **Frontend UI** | Vanilla TypeScript \+ Tailwind \+ `uPlot` | เบาและเปิดหน้าเว็บติดทันทีภายในไม่กี่มิลลิวินาที วาดกราฟความถี่สูงระดับ 60 fps ได้โดยไม่กินแรงเครื่องผู้ชม (สามารถฝังไฟล์ทั้งหมดลงใน Rust Binary เดียวด้วย `rust-embed`) |

---

## 6\. มาตรการความปลอดภัยและป้องกันเซิร์ฟเวอร์ล่ม (Safety Guardrails)

เนื่องจากเว็บเปิดโอกาสให้ผู้ชมสาธารณะกดทดสอบโหลดและจำลองความเสียหายได้ จึงต้องมีเพดานควบคุมทรัพยากรอย่างรัดกุมในทุกชั้น:

1. **Hard Execution Timeouts:** การกดรัน Load Test หรือ Benchmark ทุกรอบต้องถูกครอบด้วย `tokio::time::timeout` ไม่เกิน 5 วินาทีต่อรอบเสมอ  
2. **Pre-Allocated Fixed Arenas:** ข้อมูลที่ใช้ทดสอบในโมดูล Mechanical Sympathy และ Load Arena จะถูกจองขนาดคงที่ไว้ตั้งแต่วินาทีที่เปิดเซิร์ฟเวอร์ ห้ามรับพารามิเตอร์จากผู้ใช้มาสั่งจอง `Vec` ขนาดไม่จำกัดตามใจชอบเด็ดขาด  
3. **Storage Quota & Ring Rotation:** ในโมดูล Custom WAL จำกัดความยาวข้อความสูงสุด (เช่น ไม่เกิน 256 Bytes ต่อรายการ) และจำกัดขนาดไฟล์ WAL สูงสุดไม่เกิน 10 MB โดยใช้ระบบ Segment Rotation ลบไฟล์เก่าสุดทิ้งอัตโนมัติ  
4. **Per-IP Rate Limiting & Connection Caps:** จำกัดจำนวนการเชื่อมต่อ WebSocket สูงสุดต่อ IP และใช้ Token Bucket กรองคำสั่งยิงงานเข้าคิวเพื่อกันบอทสแปม  
5. **Container Resource Limits:** กำหนดเพดาน `cpus` และ `mem_limit` ในระดับ Docker / Linux `cgroups` พร้อมตั้งค่า `--restart=unless-stopped` เป็นปราการด่านสุดท้าย

---

## 7\. แผนการพัฒนาแบ่งตามเฟส (Phased Implementation Roadmap)

เพื่อให้โปรเจกต์เห็นผลลัพธ์จริงและออนไลน์ได้ไวโดยไม่ติดกับดักงานสเกลใหญ่เกินไป แนะนำให้แบ่งการพัฒนาเป็น 3 เฟสดังนี้:

### Phase 1: Foundation & The "Wow" MVP (สัปดาห์ที่ 1–2)

* ตั้งโครงสร้าง Cargo Workspace และสร้าง `protocol-schema`  
* เขียน `telemetry-alloc` ดักจับการใช้งานแรมสดและขึ้นโครง `server-control` แยก 2 Tokio Runtimes  
* พัฒนาหน้าเว็บโครง Mission Control HUD, แท็บ Fast-Track Profile และเปิดใช้งาน **Module 2: Concurrency & Load Arena** พร้อมระบบคิวผู้ชมหลายคนเป็นฟีเจอร์ชูโรงตัวแรก  
* นำขึ้นรันจริงบน Linux VPS ขนาดกะทัดรัดในรูปแบบ Single Static Binary

### Phase 2: Hardware & Storage Internals (สัปดาห์ที่ 3–4)

* พัฒนา **Module 3: Mechanical Sympathy Lab** (False Sharing และ AoS vs. SoA) ซึ่งโค้ดส่วนคำนวณมีขนาดเล็กแต่ให้ผลลัพธ์ชัดเจนมาก  
* พัฒนา **Module 4: Custom Binary WAL & Storage Inspector** เชื่อมเข้ากับหน้าต่าง Hex Drawer ด้านล่างของหน้าเว็บ พร้อมระบบจำลอง Bit-Flip ตรวจสอบ CRC32

### Phase 3: Distributed Systems Mastery & Polish (สัปดาห์ที่ 5–6)

* พัฒนา **Module 5: Consensus & Chaos in a Box** (5-Node In-Memory Raft พร้อมระบบ Seed เล่นซ้ำแบบ Deterministic)  
* เพิ่มปุ่มดาวน์โหลดหรือเปิดดูคำอธิบายสถาปัตยกรรมเบื้องหลังในแต่ละโมดูล (Architecture Deep-Dive Notes) เพื่อเชื่อมโยงผลการทดลองบนหน้าจอเข้ากับโค้ดจริงบน GitHub