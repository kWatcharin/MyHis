#!/bin/sh
# จำกัดพอร์ต 80/443 ที่ Docker publish ให้รับเฉพาะ IP ของ Cloudflare โดยใส่กฎใน chain DOCKER-USER ของ iptables
#
# ทำไมไม่ใช้ UFW: พอร์ตที่ Docker publish ถูกส่งต่อ (DNAT + FORWARD) ก่อนถึงกฎของ UFW คำสั่ง ufw allow/deny จึงดูเหมือนตั้งแล้ว
# แต่ไม่มีผล DOCKER-USER คือจุดที่ Docker เตรียมไว้ให้ใส่กฎของเราเอง (docs/infrastructure.md หัวข้อ Cloudflare)
#
# ใช้:
#   sh ops/firewall-docker-user.sh                 แสดงคำสั่งที่จะรัน ไม่แก้อะไร
#   sudo sh ops/firewall-docker-user.sh --apply    ใช้จริง (รันซ้ำได้ กฎไม่ซ้อน)
#   sudo sh ops/firewall-docker-user.sh --remove   ถอนกฎของสคริปต์นี้ทั้งหมด
# ตัวแปร (ไม่บังคับ): EXT_IF = interface ที่ต่ออินเทอร์เน็ต (ไม่ตั้ง = interface ของ default route)
#                     CADDYFILE = ไฟล์ที่อ่านช่วง IP (ไม่ตั้ง = ops/Caddyfile)
# กฎหายเมื่อรีบูต: ติดตั้ง ops/my-his-firewall.service ให้ใส่กลับเอง
#
# ขอบเขต: แตะเฉพาะทราฟฟิกที่ "เข้าจาก EXT_IF" แล้วถูกส่งต่อไป container โดยพอร์ตเดิมเป็น 80/443
#   - SSH และบริการอื่นบนเครื่องไม่ถูกแตะ (อยู่ chain INPUT) จึงล็อกตัวเองออกจากเครื่องด้วยสคริปต์นี้ไม่ได้
#   - ทราฟฟิกขาออกของ container (Turnstile, LLM, ACME) ไม่ถูกแตะ เพราะไม่ได้เข้าจาก EXT_IF
#   - ครอบเฉพาะ IPv4: caddy จึง publish เฉพาะ 0.0.0.0 ใน docker-compose.yml (พอร์ตบน [::] วิ่งผ่าน docker-proxy ไม่ผ่าน chain นี้)
set -eu

CHAIN=MYHIS-CF
PORTS="80 443"

die() {
  echo "$*" >&2
  exit 1
}

mode=dry-run
case "$#:${1:-}" in
  0:) ;;
  1:--apply) mode=apply ;;
  1:--remove) mode=remove ;;
  *) die "ใช้: sh $0 [--apply | --remove]" ;;
esac

require_root() {
  [ "$(id -u)" -eq 0 ] || die "ต้องรันด้วย root (sudo)"
}

# ลบกฎใน DOCKER-USER ที่ชี้มา chain ของเรา (ไม่ต้องรู้ว่าตอนใส่ใช้ interface ไหน)
remove_jumps() {
  iptables -w -S DOCKER-USER 2>/dev/null | grep -- "-j $CHAIN\$" | while read -r _ rule; do
    # shellcheck disable=SC2086
    iptables -w -D $rule
  done
}

if [ "$mode" = remove ]; then
  require_root
  remove_jumps
  if iptables -w -S "$CHAIN" >/dev/null 2>&1; then
    iptables -w -F "$CHAIN"
    iptables -w -X "$CHAIN"
  fi
  echo "ถอนกฎแล้ว: พอร์ต 80/443 กลับมารับจากทุก IP"
  exit 0
fi

# ช่วง IP มาจาก trusted_proxies ใน ops/Caddyfile ที่เดียว (ops/check-cloudflare-ips.sh เทียบกับของ Cloudflare ให้) เอาเฉพาะ IPv4
here=$(cd "$(dirname "$0")" && pwd)
caddyfile=${CADDYFILE:-$here/Caddyfile}
[ -f "$caddyfile" ] || die "ไม่พบไฟล์ $caddyfile"
line=$(grep -E '^[[:space:]]*trusted_proxies[[:space:]]+static[[:space:]]' "$caddyfile" | head -n 1 || true)
ranges=$(printf '%s\n' "$line" | tr -s ' \t\r' '\n\n\n' | grep -E '^([0-9]{1,3}\.){3}[0-9]{1,3}/[0-9]{1,2}$' || true)
[ -n "$ranges" ] || die "ไม่พบช่วง IPv4 ใน trusted_proxies ของ $caddyfile — ไม่ทำอะไร (ตัดทุก IP โดยไม่มีช่วงที่อนุญาตจะปิดเว็บทั้งหมด)"

# กฎต้องผูกกับ interface ขาเข้าเสมอ: ไม่มี -i จะตัดทราฟฟิกขาออกพอร์ต 443 ของ container ไปด้วย
ext_if=${EXT_IF:-}
if [ -z "$ext_if" ] && command -v ip >/dev/null 2>&1; then
  ext_if=$(ip -4 route show default | awk '{ for (i = 1; i < NF; i++) if ($i == "dev") { print $(i + 1); exit } }')
fi
case "$ext_if" in
  '' | *[!A-Za-z0-9_.-]*) die "หา interface ที่ต่ออินเทอร์เน็ตไม่ได้ — ตั้ง EXT_IF=<ชื่อ> (ดูด้วย ip -4 route show default) ไม่ทำอะไร" ;;
esac
if command -v ip >/dev/null 2>&1 && ! ip link show dev "$ext_if" >/dev/null 2>&1; then
  die "ไม่มี interface ชื่อ $ext_if — ไม่ทำอะไร"
fi

run() {
  if [ "$mode" = apply ]; then
    iptables -w "$@"
  else
    echo "iptables -w $*"
  fi
}

if [ "$mode" = apply ]; then
  require_root
  iptables -w -S DOCKER-USER >/dev/null 2>&1 || die "ไม่มี chain DOCKER-USER — Docker รันอยู่ไหม"
  iptables -w -S "$CHAIN" >/dev/null 2>&1 || iptables -w -N "$CHAIN"
else
  echo "# ยังไม่แก้อะไร (ใช้ --apply เพื่อรันจริง) interface ขาเข้า: $ext_if"
  echo "iptables -w -N $CHAIN   # ถ้ายังไม่มี"
fi

# chain ของเรา: IP ของ Cloudflare กลับไปให้ Docker ส่งต่อตามปกติ ที่เหลือตัดทิ้ง
run -F "$CHAIN"
for range in $ranges; do
  run -A "$CHAIN" -s "$range" -j RETURN
done
run -A "$CHAIN" -j DROP

# ของเดิมต้องลบก่อน: รันซ้ำแล้วกฎไม่ซ้อน และ interface อาจเปลี่ยน
if [ "$mode" = apply ]; then
  remove_jumps
fi
for port in $PORTS; do
  run -I DOCKER-USER -i "$ext_if" -p tcp -m conntrack --ctorigdstport "$port" --ctdir ORIGINAL -j "$CHAIN"
done

if [ "$mode" = apply ]; then
  count=$(printf '%s\n' "$ranges" | wc -l | tr -d ' ')
  echo "ใช้กฎแล้ว: พอร์ต $PORTS ที่เข้าทาง $ext_if รับเฉพาะ Cloudflare ($count ช่วง IP) — ถอนด้วย --remove"
fi
