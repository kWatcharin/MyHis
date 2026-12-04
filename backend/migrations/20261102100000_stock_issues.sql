-- ใบเบิกจ่าย (docs/inventory-design.md ข้อ 6 "ธุรกรรม — เบิกจ่าย"): ตัดของออกจากคลังแบบ FEFO ผ่าน ledger เดิม
-- รูปแบบเดียวกับใบรับ — บันทึก = ตัดคลังทันที, แก้ได้แค่ destination/ref_no/note, ผิดยกเลิกทั้งใบ (cancelled_* แทน soft delete)
-- ยกเลิก = movement reversal (บวก) คืนเข้าล็อตเดิม อ้าง issue_line_id เดิม
--
-- บรรทัด = คำขอต่อรายการ ไม่ผูกล็อตเดียว: ระบบเลือกล็อต FEFO แล้วลง movement ล็อตละแถว ล็อตที่ถูกตัดดูจาก ledger
-- ผูกผู้ป่วยต่อบรรทัดด้วย patient_id (FK ภายใน) เท่านั้น — ไม่คัดลอกชื่อ/HN ลงตารางคลัง
--
-- ALTER ของ stock_movement ไม่ชน trigger append-only: เพิ่มคอลัมน์ nullable ไม่มี default และเพิ่ม CHECK/index
-- ไม่ได้ UPDATE แถวเดิม (CHECK ใหม่ตรวจแถวเดิมทั้งหมด — แถวของใบรับผ่านอยู่แล้ว)

create table stock_issue (
    id              integer generated always as identity primary key,
    uuid            uuid not null unique default uuid_v7(),
    doc_no          varchar(20) not null unique,
    budget_year_id  integer not null references budget_year (id),
    issued_on       date not null,
    destination     varchar(200) not null,
    ref_no          varchar(50),
    note            varchar(500),
    created_by      integer not null references users (id),
    created_at      timestamptz not null default now(),
    updated_by      integer not null references users (id),
    updated_at      timestamptz not null default now(),
    cancelled_by    integer references users (id),
    cancelled_at    timestamptz,
    cancel_reason   varchar(500),
    constraint stock_issue_destination_not_blank check (btrim(destination) <> ''),
    constraint stock_issue_cancel_complete check (num_nulls(cancelled_by, cancelled_at, cancel_reason) in (0, 3))
);
create index stock_issue_issued_on_idx on stock_issue (issued_on);
create index stock_issue_budget_year_id_idx on stock_issue (budget_year_id);
comment on table stock_issue is 'หัวใบเบิกจ่าย — บันทึกแล้วตัดคลังทันที (FEFO) แก้ได้แค่ destination/ref_no/note, ผิดต้องยกเลิกทั้งใบ (ไม่มี soft delete)';
comment on column stock_issue.doc_no is 'เลขที่ใบเบิก WD<ปีงบ>-<ลำดับ 4 หลัก> เช่น WD2570-0001 รันต่อปีงบจาก stock_doc_counter';
comment on column stock_issue.budget_year_id is 'ปีงบประมาณที่รันเลข budget_year.id (เลือกในฟอร์ม — วันที่เบิกต้องอยู่ในช่วงของปีงบนี้)';
comment on column stock_issue.issued_on is 'วันที่เบิก (วันตามเวลาไทย) ไม่เกินวันนี้ — ล็อตเบิกได้ถ้าวันหมดอายุ >= วันนี้ของใบ';
comment on column stock_issue.destination is 'ปลายทาง/เหตุผลการเบิก (ข้อความอิสระ บังคับ ฟอร์มเสนอค่าที่เคยกรอก) ห้ามใส่ชื่อ/HN ผู้ป่วย';
comment on column stock_issue.ref_no is 'เลขเอกสารอ้างอิง';
comment on column stock_issue.note is 'หมายเหตุ';
comment on column stock_issue.cancelled_by is 'ผู้ยกเลิก users.id (ยกเลิก = ลง movement reversal คืนของเข้าล็อตเดิมทุกแถว)';
comment on column stock_issue.cancelled_at is 'เวลาที่ยกเลิก';
comment on column stock_issue.cancel_reason is 'เหตุผลที่ยกเลิก (บังคับ — cancelled_* ครบทั้ง 3 ช่องหรือว่างทั้ง 3, CHECK)';

create table stock_issue_line (
    id             integer generated always as identity primary key,
    uuid           uuid not null unique default uuid_v7(),
    issue_id       integer not null references stock_issue (id),
    item_id        integer not null references item (id),
    unit_id        integer not null references item_unit (id),
    unit_factor    integer not null,
    quantity       integer not null,
    base_quantity  integer not null generated always as (quantity * unit_factor) stored,
    patient_id     integer references patient (id),
    sort_order     integer not null default 0,
    created_by     integer not null references users (id),
    created_at     timestamptz not null default now(),
    constraint stock_issue_line_factor_check check (unit_factor >= 1),
    constraint stock_issue_line_quantity_check check (quantity > 0)
);
-- รายการเดียวกันซ้ำในใบได้เฉพาะคนละผู้ป่วย (ไม่ผูกผู้ป่วยนับเป็นค่าเดียวกัน) — ครอบการค้นด้วย issue_id ด้วย
create unique index stock_issue_line_issue_item_patient_uq
    on stock_issue_line (issue_id, item_id, patient_id) nulls not distinct;
create index stock_issue_line_item_id_idx on stock_issue_line (item_id);
-- ประวัติการเบิกรายผู้ป่วย (ยังไม่มีหน้า — เพิ่มได้โดยไม่แก้ตาราง)
create index stock_issue_line_patient_id_idx on stock_issue_line (patient_id);
comment on table stock_issue_line is 'บรรทัดของใบเบิก = คำขอต่อรายการ (FEFO แตกเป็นหลาย movement ล็อตละแถว จึงเก็บ item_id เอง) แก้ไม่ได้หลังบันทึก';
comment on column stock_issue_line.issue_id is 'stock_issue.id';
comment on column stock_issue_line.item_id is 'รายการที่เบิก item.id (ล็อตที่ถูกตัดดูจาก stock_movement.issue_line_id)';
comment on column stock_issue_line.unit_id is 'หน่วยที่กรอก item_unit.id (หน่วยฐาน หรือหน่วยแปลงของรายการ ณ วันเบิก)';
comment on column stock_issue_line.unit_factor is 'จำนวนหน่วยฐานต่อ 1 หน่วยที่กรอก ณ วันเบิก (หน่วยฐาน = 1) — แก้ factor ของรายการภายหลังไม่กระทบใบเดิม';
comment on column stock_issue_line.quantity is 'จำนวนในหน่วยที่กรอก (มากกว่า 0)';
comment on column stock_issue_line.base_quantity is 'จำนวนหน่วยฐาน = quantity × unit_factor (generated) เท่ากับผลรวม −qty_delta ของ movement เบิกของบรรทัด';
comment on column stock_issue_line.patient_id is 'ผู้ป่วยที่ผูก patient.id (null = ไม่ผูก) เฉพาะรายการ patient_linkable — API ส่งแค่ uuid ของผู้ป่วย';
comment on column stock_issue_line.sort_order is 'ลำดับบรรทัดในใบ (FEFO หักต่อกันตามลำดับนี้)';

-- ledger: เอกสารต้นทางชนิดที่สอง
alter table stock_movement add column issue_line_id integer references stock_issue_line (id);
comment on column stock_movement.issue_line_id is 'เอกสารต้นทาง stock_issue_line.id (reversal ของใบเบิกอ้างบรรทัดเดิม)';
comment on column stock_movement.movement_type is 'opening = ยอดยกมา, receive = รับเข้า, issue = เบิกจ่าย, reversal = กลับรายการ (ยกเลิกเอกสาร)';

alter table stock_movement drop constraint stock_movement_type_check;
alter table stock_movement add constraint stock_movement_type_check
    check (movement_type in ('opening', 'receive', 'issue', 'reversal'));

alter table stock_movement drop constraint stock_movement_one_source;
alter table stock_movement add constraint stock_movement_one_source
    check (num_nonnulls(receipt_line_id, issue_line_id) = 1);

-- เบิกต้องติดลบ (ฝั่งเข้าต้องบวกอยู่แล้วจาก stock_movement_inbound_positive)
alter table stock_movement add constraint stock_movement_outbound_negative
    check (movement_type <> 'issue' or qty_delta < 0);

-- ชนิดที่ไม่ใช่ reversal ต้องอ้างเอกสารชนิดของตัวเอง (reversal อ้างเอกสารเดียวกับแถวที่กลับ — service ตรวจ)
alter table stock_movement add constraint stock_movement_source_matches_type
    check (case movement_type
               when 'opening' then receipt_line_id is not null
               when 'receive' then receipt_line_id is not null
               when 'issue' then issue_line_id is not null
               else true
           end);

-- บรรทัดหนึ่งตัดแต่ละล็อตได้ครั้งเดียว (FEFO รวมยอดต่อล็อตแล้ว) — reversal ไม่นับ
create unique index stock_movement_issue_line_lot_uq
    on stock_movement (issue_line_id, lot_id) where movement_type = 'issue';
create index stock_movement_issue_line_id_idx on stock_movement (issue_line_id);

alter table stock_doc_counter drop constraint stock_doc_counter_type_check;
alter table stock_doc_counter add constraint stock_doc_counter_type_check check (doc_type in ('receipt', 'issue'));
comment on column stock_doc_counter.doc_type is 'ชนิดเอกสาร: receipt = ใบรับเข้า, issue = ใบเบิก';

-- สิทธิ์ใหม่ 4 ตัว (backend/src/domain/mod.rs) ให้ role ระบบ admin — แบบ migration ใบรับ (role อื่นติ๊กเอง)
-- stock_issue.delete = ยกเลิกใบเบิก (หน้าเว็บแสดงป้าย "ยกเลิก")
insert into role_permissions (role_id, permission)
select r.id, p.permission
from roles r
cross join unnest(array[
    'stock_issue.view', 'stock_issue.create', 'stock_issue.update', 'stock_issue.delete'
]) as p(permission)
where r.name = 'admin' and r.is_system
on conflict do nothing;

-- หน้า "เบิกจ่าย" ต่อจากหน้ารับเข้าในกลุ่มเดียวกัน — หากลุ่มจาก route ของหน้ารับเข้า (ถ้าเจ้าของย้ายกลุ่มไว้ก็ตามไปด้วย)
-- แตะเฉพาะแถวใหม่ ไม่ขยับลำดับที่เจ้าของจัดไว้
insert into pages (label, icon, route, sort_order, ref_id)
select 'เบิกจ่าย', 'package-minus', '/stock/issues', sort_order + 10, ref_id
from pages
where route = '/stock/receipts';

insert into page_permissions (page_id, permission)
select id, 'stock_issue.view' from pages where route = '/stock/issues';
