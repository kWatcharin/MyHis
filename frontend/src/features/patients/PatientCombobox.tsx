import { useMemo } from 'react'

import {
  Combobox,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxInput,
  ComboboxItem,
  ComboboxList,
} from '@/components/ui/combobox'
import { allTokensIncluded, textIncludes } from '@/lib/search'

import { patientFullName, patientLabel } from './patientName'
import type { Patient } from './patientsApi'

// แสดงในรายการได้ทีละไม่เกินเท่านี้ — พิมพ์ชื่อ/HN เพื่อแคบลง (ทะเบียนทั้งหมดถอดรหัสมาจาก GET /patients อยู่แล้ว)
const MAX_SHOWN = 50

function matchesQuery(patient: Patient, query: string): boolean {
  return (
    allTokensIncluded(patientFullName(patient), query) ||
    textIncludes(patient.hn, query) ||
    textIncludes(patient.napNo, query)
  )
}

interface PatientComboboxProps {
  id: string
  // ทะเบียนจาก GET /patients (ผู้เรียกต้องมี patient.view) — เลือกได้เฉพาะผู้ที่ใช้งานอยู่
  patients: Patient[]
  // uuid ของผู้ป่วยที่เลือก (null = ไม่ผูก)
  value: string | null
  onChange: (id: string | null) => void
  disabled?: boolean
  invalid?: boolean
}

// ช่องเลือกผู้ป่วยทีละคน ค้นด้วยชื่อ-สกุล/HN/NAP NO — ล้างช่อง = ไม่ผูก
// (PatientPickerDialog ของนัดหมายแล็ปเป็นแบบเลือกหลายคนสำหรับทั้งกลุ่ม)
export function PatientCombobox({ id, patients, value, onChange, disabled, invalid }: PatientComboboxProps) {
  const candidates = useMemo(() => patients.filter((patient) => patient.isActive), [patients])
  const selected = value === null ? null : (candidates.find((patient) => patient.id === value) ?? null)

  return (
    <Combobox
      items={candidates}
      value={selected}
      onValueChange={(next) => onChange(next?.id ?? null)}
      itemToStringLabel={patientLabel}
      isItemEqualToValue={(a, b) => a.id === b.id}
      filter={matchesQuery}
      limit={MAX_SHOWN}
      disabled={disabled}
    >
      <ComboboxInput
        id={id}
        placeholder="ไม่ผูก (พิมพ์ชื่อ, HN หรือ NAP NO เพื่อค้นหา)"
        aria-invalid={invalid}
        showClear={selected !== null}
        disabled={disabled}
      />
      <ComboboxContent>
        <ComboboxEmpty>ไม่พบผู้ป่วยที่ค้นหา (เฉพาะผู้ที่ใช้งานอยู่)</ComboboxEmpty>
        <ComboboxList>
          {(patient: Patient) => (
            <ComboboxItem key={patient.id} value={patient}>
              <span className="tabular-nums">{patient.hn}</span>
              <span>· {patientFullName(patient)}</span>
            </ComboboxItem>
          )}
        </ComboboxList>
      </ComboboxContent>
    </Combobox>
  )
}
