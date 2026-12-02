// test คณิตจัดขนาดเกลียว DNA (src/components/backdrop/helixFit.ts) — รันด้วย `bun test` ในโฟลเดอร์ frontend
// อยู่นอก src/ เพราะ tsconfig ไม่มี type ของ bun:test (tsc -b / vite build จึงไม่แตะไฟล์นี้)
//
// ตรวจแบบอิสระจากสูตรในโค้ด: ต่อ Group จริงแบบเดียวกับฉาก (tilt ⊃ diag) + PerspectiveCamera แล้วฉายด้วย Vector3.project()
// สุ่มจุดถี่กว่าในโค้ด (โค้ดใช้ 24 จุดต่อวง) และตรวจทุกมุมเอียงตามเมาส์สุดขอบ
import { describe, expect, test } from 'bun:test'
import { Group, PerspectiveCamera, Vector3 } from 'three'

import {
  BACKBONE_RADIUS,
  CAMERA_DISTANCE,
  CAMERA_FOV,
  FIT_MARGIN,
  helixRadius,
  MAX_PAIRS,
  pairOffsets,
  pairSpacing,
  pairsToReachEdges,
  panelAngle,
  THICKNESS_PAIRS,
  TILT_PITCH,
  TILT_YAW,
} from '../src/components/backdrop/helixFit'

// แผงแนวตั้งของจอกว้าง (0.4–0.92) และแถบบนของมือถือ (1.6–4)
const ASPECTS = [0.4, 0.6, 0.92, 1.6, 2.5, 4]
const RING_SAMPLES = 360
const TILTS: Array<[number, number]> = []
for (const pitch of [-TILT_PITCH, 0, TILT_PITCH]) for (const yaw of [-TILT_YAW, 0, TILT_YAW]) TILTS.push([pitch, yaw])

// ฉากจำลอง: กล้อง + tilt ⊃ diag ตามที่ dnaHelixScene.ts ประกอบ คืนฟังก์ชันฉายจุดในพิกัด diag (แกนเกลียว = x) เป็น NDC
function rig(aspect: number) {
  const camera = new PerspectiveCamera(CAMERA_FOV, aspect, 0.1, 100)
  camera.position.set(0, 0, CAMERA_DISTANCE)
  camera.updateMatrixWorld(true)
  const tilt = new Group()
  const diag = new Group()
  tilt.add(diag)
  diag.rotation.z = panelAngle(aspect)
  const world = new Vector3()
  return {
    setTilt(pitch: number, yaw: number) {
      tilt.rotation.set(pitch, yaw, 0)
      tilt.updateMatrixWorld(true)
    },
    project(local: Vector3): Vector3 {
      return diag.localToWorld(world.copy(local)).project(camera)
    },
  }
}

// จุดบนวงปลายทั้งสองของเกลียว (ครอบทุกมุมหมุนรอบแกน)
function* ringPoints(halfLength: number, ringRadius: number) {
  for (const x of [-halfLength, halfLength]) {
    for (let i = 0; i < RING_SAMPLES; i++) {
      const a = (i / RING_SAMPLES) * Math.PI * 2
      yield new Vector3(x, ringRadius * Math.cos(a), ringRadius * Math.sin(a))
    }
  }
}

// ทิศรอบจุดศูนย์กลางท่อ ใช้สุ่มผิวทรงกลมรัศมีเท่าท่อ (ครอบปลายท่อทุกมุม)
const SPHERE_DIRS: Vector3[] = []
for (let i = 0; i < 6; i++) {
  for (let j = 0; j < 12; j++) {
    const theta = ((i + 0.5) / 6) * Math.PI
    const phi = (j / 12) * Math.PI * 2
    SPHERE_DIRS.push(new Vector3(Math.sin(theta) * Math.cos(phi), Math.cos(theta), Math.sin(theta) * Math.sin(phi)))
  }
}
SPHERE_DIRS.push(new Vector3(0, 1, 0), new Vector3(0, -1, 0))

const inFrame = (ndc: Vector3) => Math.abs(ndc.x) < 1 && Math.abs(ndc.y) < 1

// ปลายท่อ (ทรงกลมรัศมีท่อรอบวงปลาย) โผล่ในกรอบที่มุมเอียงใดมุมหนึ่งไหม
function endVisible(aspect: number, radius: number, pairs: number): boolean {
  const { setTilt, project } = rig(aspect)
  const halfLength = (pairs * pairSpacing(radius)) / 2
  const tube = BACKBONE_RADIUS * radius
  const probe = new Vector3()
  for (const [pitch, yaw] of TILTS) {
    setTilt(pitch, yaw)
    for (const center of ringPoints(halfLength, radius)) {
      for (const dir of SPHERE_DIRS) {
        if (inFrame(project(probe.copy(center).addScaledVector(dir, tube)))) return true
      }
    }
  }
  return false
}

describe('panelAngle', () => {
  test('แผงแนวตั้ง: ตามเส้นทแยงมุมซ้ายบน→ขวาล่าง', () => {
    for (const aspect of [0.4, 0.6, 0.92]) {
      // เส้นทแยงของกรอบ w×h ทำมุม atan(h / w) กับแนวนอน ลงขวา = มุมลบ
      expect(panelAngle(aspect)).toBeCloseTo(-Math.atan2(1, aspect), 10)
    }
  })

  test('แผงแนวนอน: ชันไม่เกิน 0.2 rad และชันน้อยลงเมื่อกรอบกว้างขึ้น', () => {
    let previous = Infinity
    for (const aspect of [1, 1.6, 2.5, 4, 8]) {
      const slope = -panelAngle(aspect)
      expect(slope).toBeGreaterThan(0)
      expect(slope).toBeLessThanOrEqual(0.2)
      expect(slope).toBeLessThanOrEqual(previous)
      previous = slope
    }
  })
})

describe('pairOffsets', () => {
  test('สมมาตรรอบ 0 ห่างเท่ากัน', () => {
    for (const count of [20, 21, 46]) {
      const xs = pairOffsets(count, 0.7)
      expect(xs).toHaveLength(count)
      for (let i = 0; i < count; i++) expect(xs[i] + xs[count - 1 - i]).toBeCloseTo(0, 10)
      for (let i = 1; i < count; i++) expect(xs[i] - xs[i - 1]).toBeCloseTo(0.7, 10)
    }
  })
})

describe('helixRadius', () => {
  // ฟังก์ชันตรวจ 24 จุดต่อวง (รูป 24 เหลี่ยมอยู่ในวงกลม ขาดรัศมีวงไป 1 − cos(π/24) ≈ 0.86%) — ยอมเกิน FIT_MARGIN ได้ 1%
  // ยังเหลือขอบอีก ~7% ของครึ่งกรอบ จึงไม่ชนขอบจริง
  const TOLERANCE = 0.01

  for (const aspect of ASPECTS) {
    test(`aspect ${aspect}: ช่วง ${THICKNESS_PAIRS} คู่เบสอยู่ในกรอบ FIT_MARGIN พอดี`, () => {
      const radius = helixRadius(aspect, panelAngle(aspect))
      expect(Number.isFinite(radius)).toBe(true)
      expect(radius).toBeGreaterThan(0)
      const { setTilt, project } = rig(aspect)
      const halfLength = (THICKNESS_PAIRS * pairSpacing(radius)) / 2 + BACKBONE_RADIUS * radius
      let reach = 0
      for (const [pitch, yaw] of TILTS) {
        setTilt(pitch, yaw)
        for (const point of ringPoints(halfLength, radius * (1 + BACKBONE_RADIUS))) {
          const ndc = project(point)
          reach = Math.max(reach, Math.abs(ndc.x), Math.abs(ndc.y))
        }
      }
      expect(reach).toBeLessThanOrEqual(FIT_MARGIN * (1 + TOLERANCE))
      // แน่นพอดี: มีจุดแตะขอบ FIT_MARGIN (ไม่ได้เล็กเกินจำเป็น)
      expect(reach).toBeGreaterThanOrEqual(FIT_MARGIN * (1 - TOLERANCE))
    })
  }
})

describe('pairsToReachEdges', () => {
  for (const aspect of ASPECTS) {
    test(`aspect ${aspect}: ปลายท่อพ้นกรอบทุกมุมหมุน/เอียง และเป็นจำนวนน้อยสุด`, () => {
      const angle = panelAngle(aspect)
      const radius = helixRadius(aspect, angle)
      const pairs = pairsToReachEdges(aspect, angle, radius)
      expect(pairs % 2).toBe(0)
      // ชนเพดาน = ฟังก์ชันยอมแพ้ ยังไม่ได้ยืนยันว่าพ้นกรอบ
      expect(pairs).toBeLessThan(MAX_PAIRS)
      expect(endVisible(aspect, radius, pairs)).toBe(false)
      if (pairs > THICKNESS_PAIRS) expect(endVisible(aspect, radius, pairs - 2)).toBe(true)
    })
  }
})
