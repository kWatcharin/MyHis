import type { Patient } from './patientsApi'

// ชื่อเต็มแบบหน้าทะเบียนผู้ป่วย (คำนำหน้าติดชื่อ)
export function patientFullName(patient: Pick<Patient, 'prenameName' | 'firstName' | 'lastName'>): string {
  return `${patient.prenameName}${patient.firstName} ${patient.lastName}`
}

// "HN · ชื่อ สกุล" — ใช้ทั้งในช่องเลือกผู้ป่วยและที่แสดงผู้ป่วยที่ผูกกับใบเบิก
export function patientLabel(patient: Patient): string {
  return `${patient.hn} · ${patientFullName(patient)}`
}
