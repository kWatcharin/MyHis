// คณิตจัดขนาด/วางเกลียว DNA ให้พอดีแผง (ไม่แตะ DOM/WebGL) — แยกจาก dnaHelixScene.ts เพื่อให้ test ได้ (frontend/tests/helixFit.test.ts)
// import ได้จาก dnaHelixScene.ts เท่านั้น: ห้าม import แบบ static จากโค้ดอื่น (ลาก three เข้า bundle หลัก) ดู docs/ui-3d-backdrop.md

import { Euler, Vector3 } from 'three'

// สัดส่วนทั้งหมดเทียบกับรัศมีเกลียว R (ตามภาพอ้างอิง: ระยะเกลียวต่อรอบ ≈ 1.7 เท่าของเส้นผ่านศูนย์กลาง เหมือน B-DNA จริง)
export const PITCH = 3.4
export const PAIRS_PER_TURN = 10
export const THICKNESS_PAIRS = 20 // ความหนา: ช่วง 2 รอบกินพื้นที่ในกรอบพอดี (helixRadius)
export const MAX_PAIRS = 120 // เพดานกันกรอบสัดส่วนผิดปกติ
export const BACKBONE_RADIUS = 0.2

export const CAMERA_DISTANCE = 30
export const CAMERA_FOV = 35
export const TILT_YAW = 0.25 // rad เอียงตามเมาส์สุดขอบแผง (ซ้าย-ขวา / บน-ล่าง)
export const TILT_PITCH = 0.18
export const FIT_MARGIN = 0.92 // สัดส่วนของครึ่งกรอบที่ช่วง THICKNESS_PAIRS ใช้ใน helixRadius
const END_SAMPLES = 24 // จุดตรวจต่อวงปลายใน forEachEndPoint
const HALF_FOV_TAN = Math.tan(((CAMERA_FOV / 2) * Math.PI) / 180)
const Z_AXIS = new Vector3(0, 0, 1)

// มุมเอียงของเกลียวในกรอบ (หมุนรอบแกน z ของกลุ่ม diag)
// - แผงแนวตั้ง (ซ้ายของจอกว้าง): ตามเส้นทแยงมุมซ้ายบน→ขวาล่าง มุมซ้ายล่างจึงว่างให้ชื่อ MyHis
// - แผงแนวนอน (แถบบนของมือถือ): เกือบนอน ยิ่งกรอบกว้างยิ่งชันน้อยลง ให้ออกทางขอบซ้าย-ขวาเป็นหลัก
//   (ขอบล่างของ canvas บนมือถืออยู่เหนือชื่อ ไม่ใช่ขอบแผง)
export function panelAngle(aspect: number): number {
  return aspect < 1 ? -Math.atan(1 / aspect) : -Math.min(0.2, 0.3 / aspect)
}

// ระยะห่างคู่เบสตามแกนเกลียว
export function pairSpacing(radius: number): number {
  return (PITCH * radius) / PAIRS_PER_TURN
}

// ตำแหน่งคู่เบสตามแกนเกลียว สมมาตรรอบ 0 (เกลียวยาว count * spacing กึ่งกลางอยู่ที่จุดศูนย์กลางกรอบ)
export function pairOffsets(count: number, spacing: number): number[] {
  return Array.from({ length: count }, (_, i) => (i - (count - 1) / 2) * spacing)
}

// จุดบนวงปลายทั้งสองของเกลียว (ครึ่งยาว halfLength, รัศมีวง ringRadius) หลังเอียงตามแผง (angle) และเอียงตามเมาส์สุดมุมทุกแบบ
// วงปลายครอบทุกมุมหมุนรอบแกน จึงใช้ตรวจได้ว่าช่วงเกลียวนั้นอยู่ในกรอบหรือพ้นกรอบ
function forEachEndPoint(angle: number, halfLength: number, ringRadius: number, visit: (point: Vector3) => void) {
  const tilt = new Euler()
  const point = new Vector3()
  for (const pitch of [-TILT_PITCH, 0, TILT_PITCH]) {
    for (const yaw of [-TILT_YAW, 0, TILT_YAW]) {
      tilt.set(pitch, yaw, 0)
      for (let i = 0; i < END_SAMPLES * 2; i++) {
        const a = (Math.floor(i / 2) / END_SAMPLES) * Math.PI * 2
        const x = i % 2 === 0 ? -halfLength : halfLength
        point.set(x, ringRadius * Math.cos(a), ringRadius * Math.sin(a))
        visit(point.applyAxisAngle(Z_AXIS, angle).applyEuler(tilt))
      }
    }
  }
}

// ความหนาของเกลียว: รัศมี R ที่ใหญ่สุดที่ช่วง THICKNESS_PAIRS คู่เบสยังอยู่ในกรอบ (เหลือขอบ FIT_MARGIN) คิด perspective:
// จุด R·p ฉายอยู่ในกรอบเมื่อ R·|p.x| ≤ limit·(D − R·p.z) หรือ R ≤ limit·D / (|p.x| + limit·p.z) (แกน y เหมือนกัน)
export function helixRadius(aspect: number, angle: number): number {
  const limitY = HALF_FOV_TAN * FIT_MARGIN
  const limitX = limitY * aspect
  // หน่วยต่อ R = 1: ครึ่งความยาวช่วงรวมความหนาท่อ และรัศมีนอกสุดรวมความหนาท่อ
  const halfLength = (THICKNESS_PAIRS * PITCH) / PAIRS_PER_TURN / 2 + BACKBONE_RADIUS
  let radius = Infinity
  forEachEndPoint(angle, halfLength, 1 + BACKBONE_RADIUS, (p) => {
    const reachX = Math.abs(p.x) + limitX * p.z
    const reachY = Math.abs(p.y) + limitY * p.z
    if (reachX > 0) radius = Math.min(radius, (limitX * CAMERA_DISTANCE) / reachX)
    if (reachY > 0) radius = Math.min(radius, (limitY * CAMERA_DISTANCE) / reachY)
  })
  return radius
}

// จำนวนคู่เบสน้อยสุดที่ปลายเกลียวทั้งสองพ้นกรอบทุกมุมหมุนและมุมเอียง: เส้นจึงชนขอบแผงเสมอ ไม่เห็นปลายท่อ
export function pairsToReachEdges(aspect: number, angle: number, radius: number): number {
  const spacing = pairSpacing(radius)
  const tube = BACKBONE_RADIUS * radius
  for (let pairs = THICKNESS_PAIRS; pairs < MAX_PAIRS; pairs += 2) {
    let hidden = true
    forEachEndPoint(angle, (pairs * spacing) / 2, radius, (p) => {
      const halfH = HALF_FOV_TAN * (CAMERA_DISTANCE - p.z)
      if (Math.abs(p.x) - tube < halfH * aspect && Math.abs(p.y) - tube < halfH) hidden = false
    })
    if (hidden) return pairs
  }
  return MAX_PAIRS
}
