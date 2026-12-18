# my-his

เครื่องมือช่วยงานสำหรับพยาบาล ใช้งานส่วนตัวภายในครอบครัว ไม่ใช่ระบบของโรงพยาบาล
เอกสารนี้เป็นบริบทหลักของโปรเจกต์ อ่านก่อนเริ่มงานทุกครั้ง

## สถานะปัจจุบัน

กำลังทำ **Milestone 1: ระบบ authentication และการจัดการสิทธิ์**
ฟีเจอร์ด้านงานพยาบาลจริง (ตารางเวร, checklist, คำนวณยา) จะเริ่มหลังจาก auth เสร็จ

## Stack

| ส่วน | เลือกใช้ | หมายเหตุ |
|---|---|---|
| Backend | Rust + Axum | async runtime คือ Tokio |
| Database driver | SQLx | เขียน SQL เอง ใช้ compile-time check |
| Database | PostgreSQL 16 | |
| Reverse proxy | Caddy | จัดการ TLS อัตโนมัติ |
| Frontend | ยังไม่ตัดสินใจ | เน้นใช้งานบนมือถือ |
| Chatbot | Python 3.14 + FastAPI | service แยก `chatbot/` (`POST /chat` → Groq ผ่าน openai SDK, โหมด mock เป็นค่าปริยาย): uv, ruff, pyrefly, pytest, pydantic-settings, openai (รุ่น 3) + httpx2, psycopg 3, gunicorn + uvicorn worker — เรียกได้จาก backend เท่านั้น (`backend/src/ai_chat/`) |
| Deploy | Docker Compose บนเซิร์ฟเวอร์เดียว | |

Cache และ message queue **ยังไม่ใช้** อย่าเพิ่มเข้ามาจนกว่าจะมีปัญหาจริงที่แก้ด้วยวิธีอื่นไม่ได้

## โครงสร้างไดเรกทอรี

```
my-his/
├─ CLAUDE.md                   ไฟล์นี้
├─ docker-compose.yml
├─ docker-compose.override.example.yml  ตัวอย่างสำหรับเครื่อง dev (คัดลอกเป็น docker-compose.override.yml ที่ git-ignore)
├─ .env.example
├─ docs/
│  ├─ rust-guidelines.md       กฎการเขียน Rust ของโปรเจกต์ (อ่านก่อนเขียนโค้ด)
│  ├─ python-guidelines.md     กฎการเขียน Python ของ chatbot/ (เลขข้อตรงกับ rust-guidelines; อ่านก่อนแตะ chatbot/)
│  ├─ auth-design.md           ดีไซน์ระบบ auth ฉบับละเอียด
│  ├─ inventory-design.md      ระบบคลัง: master + ล็อต/ledger/รับเข้า/เบิกจ่าย ทำแล้ว, นับ/ปรับ ยังเป็นร่าง (อ่านก่อนแตะโมดูล item*/stock)
│  ├─ infrastructure.md        การวาง container, backup, ความปลอดภัยของเครื่อง
│  ├─ security-audit.md        สรุปผล security audit (2026-10-21): สิ่งที่แก้แล้ว, ที่เหลือ, สิ่งที่ต้องทำตอน deploy
│  └─ ui-3d-backdrop.md        พื้นหลัง 3D (Three.js DNA helix) ของหน้าทางเข้า: ใช้ที่ไหน/ห้ามใช้, สีตามธีม, งบประสิทธิภาพ, checklist
├─ ops/                        Caddyfile, สคริปต์ backup/restore, patient_decrypt.py (ถอดคอลัมน์ที่เข้ารหัสนอกแอป ให้ผู้ใช้รันเอง)
│                              check-deploy.sh (ตรวจ stack ที่รันอยู่), check-cloudflare-ips.sh (เทียบช่วง IP Cloudflare ใน Caddyfile) — อ่านอย่างเดียว
│                              firewall-docker-user.sh + my-his-firewall.service (80/443 รับเฉพาะ Cloudflare — แก้ iptables ผู้ใช้รันเองบนเซิร์ฟเวอร์)
├─ chatbot/                   Python/FastAPI (src layout): src/my_his_chatbot/{main,config,deps,errors}.py + <ฟีเจอร์>/{router,service,
│                             repository,schemas}.py, db/pool.py (psycopg async — เปิดเมื่อตั้ง CHATBOT_DATABASE_URL),
│                             chat/ = POST /chat (llm_client.py = openai SDK บน httpx2 client ตัวกลาง → Groq เมื่อ
│                             CHATBOT_LLM_MODE=http, mock_llm.py = MockTransport ตอบแบบ OpenAI เมื่อ mock ค่าปริยาย; ไม่เปิด
│                             strict validation ของ SDK เพราะ Groq), errors.py = exception → HTTP ที่เดียว (422 ไม่ echo ข้อความ),
│                             scripts/dev.py (dev server), tests/, docs/reading-guide.md (คู่มืออ่านโค้ด + mermaid)
│                             — ได้ env เฉพาะ CHATBOT_*; อยู่วง `chat` กับ backend เท่านั้น
├─ frontend/src/
│  ├─ App.tsx                 รวม route ทุกหน้า
│  ├─ components/ui/          คอมโพเนนต์ shadcn   components/layout/  ส่วนประกอบหน้าที่ใช้ร่วมกัน
│  ├─ components/backdrop/    หน้าทางเข้า: EntryLayout (แผงเกลียว DNA สองฝั่ง), VitalsBand (หัวการ์ด monitor), MedicalBackdrop +
│  │                          ฉาก Three.js โหลดแยก chunk — ดู docs/ui-3d-backdrop.md
│  ├─ lib/                    api, วันที่, ไอคอน ฯลฯ
│  └─ features/<ฟีเจอร์>/       1 ฟีเจอร์ = 1 โฟลเดอร์; ฟีเจอร์ที่มีหลายหน้าแยกโฟลเดอร์ย่อยต่อหน้า
│                             (หน้า + dialog ของหน้านั้น) ส่วนไฟล์ที่ใช้ร่วมกันหลายหน้า (*Api.ts ฯลฯ) อยู่ที่ราก
│                             ของฟีเจอร์ เช่น admin/{roles,pages,diseases,...}/, admin/master/ (หน้า master
│                             แบบ config), audit/{activity-history,auth-history}/, lab-visits/{groups,group-detail,print}/,
│                             stock/{receipts,issues}/ (หน้ารับเข้า/เบิกจ่าย — stockApi.ts, CancelDocumentDialog.tsx
│                             ที่ราก stock/), patients/PatientCombobox.tsx (ช่องเลือกผู้ป่วยทีละคน ใช้ในฟอร์มเบิก),
│                             ai/chat/ (หน้า AI › Chat /ai/chat สิทธิ์ `ai_chat.view` — แชตที่กด "แชตใหม่" ส่งไป AI จริงทีละ
│                             ข้อความผ่าน aiChatApi.ts → POST /api/ai/chat, session ตัวอย่างยังตอบปลอม (mockChat.ts isLive);
│                             ไม่เก็บแชตลง localStorage, ยังไม่ส่งประวัติบทสนทนา)
└─ backend/
   ├─ Cargo.toml
   ├─ Dockerfile
   ├─ migrations/              ไฟล์ของ sqlx migrate
   ├─ .sqlx/                   query metadata สำหรับ offline build (commit ขึ้น git)
   ├─ tests/                   เทสระดับ API
   └─ src/
      ├─ main.rs               อ่าน config, ต่อ DB, รัน server
      ├─ app.rs                ประกอบ router ของทุกโมดูล + middleware กลาง
      ├─ config.rs             อ่าน environment variable
      ├─ conn_guard.rs         ห่อ listener ของ axum::serve: cap connection พร้อมกัน + ตัด connection ที่ไม่คืบหน้า (ไม่ใช่ rate limit)
      ├─ crypto.rs             เข้ารหัสคอลัมน์ข้อมูลผู้ป่วย (AES-256-GCM) + blind index สำหรับค้นหา
      ├─ trusted_proxy.rs      ช่วง IP ของ proxy ที่เชื่อ X-Forwarded-For (`TRUSTED_PROXY_CIDRS` — compose ตั้งเป็น IP ของ frontend)
      ├─ token.rs              สุ่ม token + SHA-256 (session cookie, ลิงก์ลงทะเบียน) ใช้ร่วมกันหลายโมดูล
      ├─ turnstile.rs          ตรวจ token Cloudflare Turnstile กับ siteverify ตอน login (HTTP ขาออกที่เดียว, reqwest)
      ├─ state.rs              AppState (pool, config)
      ├─ error.rs              AppError และการแปลงเป็น HTTP response
      ├─ db.rs                 สร้าง connection pool, รัน migration ตอนเริ่ม
      ├─ domain/               ชนิดข้อมูลกลาง: UserId, User, Role, Permission
      ├─ auth/                 ดู docs/auth-design.md
      ├─ users/                จัดการบัญชีผู้ใช้/role/เพจ (สิทธิ์ `user.*` / `role.*` / `page.*`) — หน้า "ผู้ใช้งาน" /users กลุ่มเมนูลงทะเบียน
      │                        สร้างบัญชี/รีเซ็ตรหัส = ออกลิงก์ลงทะเบียน (ไม่มีรหัสผ่านชั่วคราว)
      ├─ registration/         ลงทะเบียน/ตั้งรหัสผ่านผ่านลิงก์ (สาธารณะ, หน้า /register#<token>) ผู้ใช้กรอกข้อมูลตัว + ตั้งรหัสเอง
      ├─ budget_year/          ตั้งค่าปีงบประมาณ (หน้า master แรก สิทธิ์ `budget_year.*`)
      ├─ disease/              ตั้งค่าโรค (หน้า master, สิทธิ์ `disease.*`)
      ├─ prename/ nationality/ patient_group/ lab/   master อื่น ๆ โครงเดียวกับ disease/
      ├─ item_category/ item_unit/ item/   master คลัง: หมวด, หน่วยนับ, รายการ + หน่วยแปลง (สิทธิ์ `item_category.*` /
      │                        `item_unit.*` / `item.*`) — กฎคลังและส่วนธุรกรรมที่ยังเป็นร่างอยู่ใน docs/inventory-design.md
      ├─ stock/                ธุรกรรมคลัง: ล็อต, คงเหลือ, ledger `stock_movement` (เพิ่มได้อย่างเดียว — trigger ห้ามแก้/ลบ),
      │                        ใบรับเข้า + ยอดยกมา (สิทธิ์ `stock_receipt.*`, delete = ยกเลิกใบ) และใบเบิก (สิทธิ์ `stock_issue.*`
      │                        เลือกล็อตด้วย `fefo.rs` ฟังก์ชันล้วนที่พรีวิว/บันทึกใช้ร่วม, ผูกผู้ป่วยต่อบรรทัดต้องมี `patient.view`)
      │                        — `repository/ledger.rs` คือแกนที่ทุกเอกสารใช้ร่วม (นับ/ปรับยอดจะมาเสียบ) หน้า "รับเข้า"
      │                        /stock/receipts และ "เบิกจ่าย" /stock/issues กลุ่มเมนูคลัง
      ├─ patient/              ลงทะเบียนผู้ป่วย + โรคประจำตัว (สิทธิ์ `patient.*`, เข้ารหัสด้วย crypto.rs)
      ├─ lab_visit/            นัดหมายแล็ป (lab_visit_group + lab_visit) สิทธิ์ `lab_visit.*` — คืนแค่ uuid คนไข้ ไม่แตะข้อมูลระบุตัว
      ├─ ai_chat/              แชต AI: POST /api/ai/chat (สิทธิ์ `ai_chat.view`) ส่งต่อไป chatbot (`CHATBOT_URL`, client.rs รอ 9 วินาที)
      │                        ไม่แตะ DB ไม่ log ข้อความ ยังไม่คัดกรองข้อมูลผู้ป่วย — ไม่ตั้ง CHATBOT_URL = 503
      ├─ sql_console/          หน้า SQL /data/script (สิทธิ์ `sql.view`): รัน SQL อ่านอย่างเดียวด้วย role DB แยก
      │                        (my_his_sql_reader, grant ระดับคอลัมน์ตาม allowlist ใน setup.rs) ถอดรหัสคอลัมน์ผู้ป่วยในผลลัพธ์
      └─ audit/                บันทึกว่าใครทำอะไร (แต่ละโมดูลเขียน audit_log เอง) + API อ่านประวัติ สิทธิ์ `audit.view`:
                               `GET /audit/auth-events` (login/logout พร้อม IP/User-Agent) และ `GET /audit/activities`
                               (เพิ่ม/แก้ไข/ลบ/ส่งออก ทุกหน้า — แถวผู้ป่วยไม่มีชื่อรายการ)
```

## กฎการเขียนโค้ดที่ต้องยึด

มาตรฐานการเขียน Rust ฉบับเต็มอยู่ใน `docs/rust-guidelines.md` **อ่านก่อนเขียนหรือแก้โค้ดทุกครั้ง**
โค้ด Python ใน `chatbot/` ใช้ `docs/python-guidelines.md` (โครงเดียวกัน เลขข้อตรงกัน) **อ่านก่อนเขียนหรือแก้ทุกครั้ง**
ข้างล่างนี้คือกฎระดับโครงสร้างที่เฉพาะกับโปรเจกต์นี้

**แบ่งโมดูลตามฟีเจอร์ ไม่ใช่ตามชนิดไฟล์** ทุกอย่างของ auth อยู่ใน `auth/` ไม่มีโฟลเดอร์ `handlers/` หรือ `services/` ที่รวมทุกฟีเจอร์

**ทิศทางการพึ่งพาเป็นทางเดียว** routes → handlers → service → repository ห้ามย้อนกลับ
`domain`, `error`, `state` เรียกใช้ได้จากทุกชั้น

**`service.rs` ห้าม import ชนิดข้อมูลของ Axum** ไม่มี `StatusCode`, `Json`, `HeaderMap`
ชั้นนี้คืนค่าเป็นชนิดของโดเมนหรือ `AppError` แล้วให้ handler แปลงเป็น HTTP
เช่นเดียวกัน `repository.rs` ห้ามรู้เรื่อง HTTP

**แยก DTO ออกจาก struct ของตาราง** แม้ช่วงแรกจะหน้าตาเหมือนกัน เพื่อไม่ให้คอลัมน์ใหม่รั่วออก API โดยไม่ตั้งใจ โดยเฉพาะ `password_hash`

**โมดูลฟีเจอร์ไม่เรียกกันเองข้ามโมดูล** ยกเว้น `auth::CurrentUser` ที่ถือเป็นโครงสร้างพื้นฐาน
ถ้าพบว่าโมดูลหนึ่งต้องเรียก service ของอีกโมดูล ให้ย้ายตรรกะนั้นลง `domain/` แทน

**แต่ละโมดูลเปิดฟังก์ชันเดียวที่คืน `Router` ของตัวเอง** และ `app.rs` เป็นที่เดียวที่รู้จัก router ทั้งหมด

**เวลาเก็บเป็น UTC เสมอ** ใช้ `timestamptz` ในฐานข้อมูล แปลงเป็นเวลาไทยตอนแสดงผลเท่านั้น
เรื่องนี้สำคัญเพราะเวรดึกคร่อมเที่ยงคืน

**ลบข้อมูลแบบ soft delete** ใช้คอลัมน์สถานะ ไม่ลบแถวจริง

## ข้อห้าม

- อย่าแยกเป็น microservice ระบบนี้เป็น backend เดียวโดยตั้งใจ
- อย่าเปลี่ยนไปใช้ JWT เหตุผลอยู่ใน `docs/auth-design.md`
- อย่า publish พอร์ตของ postgres ออกนอกเครื่อง
- อย่า log รหัสผ่าน, session token, หรือค่า cookie ไม่ว่ากรณีใด รวมถึงตอนเกิด error
- อย่าเรียก argon2 ตรง ๆ ใน async context ต้องห่อด้วย `tokio::task::spawn_blocking`
- อย่าเพิ่ม dependency ใหม่โดยไม่ถามก่อน
- อย่าเก็บข้อมูลที่ระบุตัวผู้ป่วยได้ **นอกคอลัมน์ที่ data dict กำหนดและเข้ารหัสไว้** และห้ามเก็บเลขบัตร
  ประชาชน ดูหัวข้อถัดไป
- อย่า log หรือใส่ใน `audit_log.metadata`/error message ซึ่ง plaintext หรือ ciphertext ของข้อมูลผู้ป่วย
  และ key เข้ารหัส (`DATA_ENCRYPTION_KEY`, `BLIND_INDEX_KEY`)
- **chatbot: ต้องผ่าน `pyrefly check` ก่อนรันโค้ดทุกครั้ง** รันได้เฉพาะ `uv run python scripts/dev.py`, `uv run pytest`
  (ทั้งคู่ตรวจ pyrefly ก่อนเอง) และ image จาก `chatbot/Dockerfile` (builder ตรวจ ruff + pyrefly) — ห้าม `uv run uvicorn`/`python -m`
  ตรง ๆ และห้ามแก้ด่านให้ข้ามได้; dependency Python เพิ่มด้วย `uv add` หลังถามก่อนเท่านั้น
- **อย่า `git commit` จนกว่าผู้ใช้จะบอกให้ commit** แก้ไฟล์/`git add` ได้ตามปกติ แต่ห้ามสั่ง commit เองจนกว่าจะได้รับคำสั่งชัดเจน
- **ตารางใหม่หรือคอลัมน์ลับใหม่** (hash, token, รหัส): ตัดสินใจทุกครั้งว่าหน้า SQL เห็นไหม — ตารางใหม่มองไม่เห็นจนกว่าจะเพิ่มใน
  `READABLE_TABLES`, คอลัมน์ลับในตารางที่อ่านได้ต้องเพิ่มใน `HIDDEN_COLUMNS` (`backend/src/sql_console/setup.rs`) ไม่งั้นถูก grant
  ให้อัตโนมัติ — คอลัมน์เข้ารหัสใหม่ต้องเพิ่มใน `domain/patient_crypto.rs` ด้วย
- **REA** (MCP `rea`, skill reverse-engineer-anything): อ่าน `docs/rea.md` ก่อนเรียก tool ของ REA ทุกครั้ง —
  ใช้กับเป้าหมายนอก repo ที่ผู้ใช้สั่งเท่านั้น ห้ามชี้ไปที่ `.env`, ข้อมูลผู้ป่วย หรือระบบที่รันอยู่จริง

## ขอบเขตข้อมูล

ระบบนี้เป็นเครื่องมือช่วยงานส่วนตัว ไม่ใช่เวชระเบียนทางการ แต่ตาราง `patient` ใน
`docs/my-his-data-dict.xlsx` เก็บข้อมูลที่ระบุตัวผู้ป่วยได้ (HN, เลขประจำตัวคนไข้, ชื่อ, สกุล) —
เจ้าของโปรเจกต์ตัดสินใจเก็บแบบนี้ (2026-10-04) โดยมีเงื่อนไขที่ต้องรักษาเสมอ:

- คอลัมน์ที่ data dict ระบุ `encrypt = yes` ต้องเข้ารหัสที่ชั้น app ผ่าน `crypto.rs` **ก่อนลง DB เสมอ**
  (เก็บเป็น `bytea`) — ห้ามเขียน plaintext ลง DB, ห้ามใช้ argon2 กับคอลัมน์เหล่านี้ (ค้นหาไม่ได้/ถอดกลับไม่ได้)
- ค้นหาด้วย HN/เลขประจำตัวคนไข้ใช้ blind index (`*_idx`) เท่านั้น ห้ามถอดรหัสทั้งตารางมา filter ใน Rust
- ห้ามเก็บ **เลขบัตรประชาชน** (national ID) — คอลัมน์สัญชาติคือ `nationality_id` ซึ่งเป็น FK ไป `nationality`
  ไม่ใช่เลขบัตร ถ้ามีคำขอเก็บข้อมูลระบุตัวตนเพิ่มจาก data dict ให้ทักท้วงก่อนลงมือทำ
- key เข้ารหัสอยู่ใน `.env` เท่านั้น และต้องสำรองแยกจาก DB dump (docs/infrastructure.md ข้อ 5)
- API ส่งข้อมูลที่ถอดรหัสแล้วเฉพาะ endpoint ที่จำเป็น และไม่ส่ง id int ภายในออกนอก backend (ใช้ `uuid`)

ส่วนที่เกี่ยวกับการคำนวณทางคลินิก ต้องแสดงสูตรและหน่วยที่ใช้ควบคู่กับผลลัพธ์เสมอ
เพื่อให้ผู้ใช้ตรวจซ้ำได้ด้วยตาก่อนนำไปใช้

## คำสั่งที่ใช้บ่อย

```bash
# ยกฐานข้อมูลสำหรับพัฒนา
docker compose up -d db

# migration
cargo sqlx migrate add <ชื่อ>
cargo sqlx migrate run
cargo sqlx prepare          # อัปเดต .sqlx ก่อน commit ทุกครั้งที่แก้ query

# พัฒนาและทดสอบ
cargo run
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt

# frontend (ใน frontend/)
node_modules/.bin/tsc -b && bun run lint && bun run build
bun test                       # unit test (tests/ — คณิตจัดขนาดเกลียว DNA ของหน้า login, ตรรกะแชต mockup, ค่า CSP)

# chatbot (ใน chatbot/) — pyrefly ต้องผ่านก่อนรันทุกครั้ง
uv sync
uv run ruff format && uv run ruff check
uv run pyrefly check
uv run pytest                  # ตรวจ pyrefly ก่อนรันเทสเอง
uv run python scripts/dev.py   # dev server 127.0.0.1:8082 (ตรวจ pyrefly ก่อน start)
```

## การทดสอบ

เทสที่สำคัญที่สุดของ Milestone นี้คือเทสระดับ API ใน `backend/tests/` ที่ยิงผ่าน router จริง
ใช้ `#[sqlx::test]` เพื่อให้แต่ละเทสได้ฐานข้อมูลสะอาดของตัวเอง
กรณีที่ต้องมีเทสครอบคลุม: login สำเร็จ, รหัสผ่านผิดกับผู้ใช้ไม่มีอยู่ต้องได้ผลลัพธ์เหมือนกัน,
session หมดอายุ, logout แล้วใช้ cookie เดิมไม่ได้, ผู้ใช้ที่ไม่มีสิทธิ์ถูกปฏิเสธ

## เอกสารอื่น

- `docs/rust-guidelines.md` — กฎการเขียน Rust: error, async, SQLx, log, เทส, สิ่งที่ยังไม่ต้องทำ
- `docs/python-guidelines.md` — กฎการเขียน Python ของ chatbot (เลขข้อตรงกับฉบับ Rust) + ด่านบังคับ pyrefly
- `chatbot/README.md` — วิธีรัน/เช็ก chatbot และงานถัดไป (proxy ใน backend, role DB, ผู้ให้บริการ LLM, เปลี่ยน mock เป็น LLM จริง)
- `chatbot/docs/reading-guide.md` — คู่มืออ่านโค้ด chatbot สำหรับคนมาใหม่: ลำดับการอ่านไฟล์, แผนภาพ mermaid (ใครเรียกใคร,
  ชีวิตของ request, ทาง error, lifespan, เทส), แนวคิด FastAPI → ไฟล์
- `docs/auth-design.md` — โมเดล session, ตารางฐานข้อมูล, API, flow, การจัดการสิทธิ์
- `docs/infrastructure.md` — การวาง container, network, backup, การตั้งค่าเครื่อง
- `docs/security-audit.md` — ผล security audit 2 รอบ (รอบสองแก้แล้ว 2026-10-24), ข้อที่ยังเหลือ (Turnstile key จริง, Cloudflare + firewall origin, ยืนยัน IP จริงบนเครื่องจริง) และรายการตอน deploy
- `docs/ui-3d-backdrop.md` — พื้นหลัง 3D หน้า login (และหน้าทางเข้าอื่นในอนาคต): แนวคิด, สี/ธีม, API, งบประสิทธิภาพ, checklist
- `docs/rea.md` — กฎการใช้ REA (reverse engineering MCP): เป้าหมายที่ใช้ได้/ห้าม, ติดตั้ง/ถอน
