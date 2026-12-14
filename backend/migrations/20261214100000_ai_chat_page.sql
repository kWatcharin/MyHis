-- กลุ่มเมนู "AI" + หน้า "Chat" (/ai/chat) — ตอนนี้เป็นหน้าตัวอย่าง (mockup) ตอบปลอมในหน้าเว็บ ยังไม่ต่อ chatbot
-- สิทธิ์ ai_chat.view (backend/src/domain/mod.rs) ให้ role ระบบ admin — role อื่นติ๊กเองที่หน้าการตั้งค่า role

insert into role_permissions (role_id, permission)
select r.id, 'ai_chat.view'
from roles r
where r.name = 'admin' and r.is_system
on conflict do nothing;

-- หัวข้อกลุ่ม (route null) ต่อท้ายเมนูชั้นบน แล้วหน้า "Chat" ใต้กลุ่ม
-- แตะเฉพาะแถวใหม่: ไม่ขยับลำดับที่เจ้าของจัดไว้ ย้ายกลุ่ม/ลำดับเองได้ที่หน้าการตั้งค่าเพจ
with ai_group as (
    insert into pages (label, icon, route, sort_order)
    select 'AI', 'sparkles', null, coalesce(max(sort_order), 0) + 10
    from pages
    where ref_id is null
    returning id
)
insert into pages (label, icon, route, sort_order, ref_id)
select 'Chat', 'message-square', '/ai/chat', 10, id
from ai_group;

insert into page_permissions (page_id, permission)
select id, 'ai_chat.view' from pages where route = '/ai/chat';
