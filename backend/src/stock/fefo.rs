//! เลือกล็อตตอนเบิกแบบ FEFO (first expired, first out — docs/inventory-design.md ข้อ 5 "การเลือกล็อต")
//! ฟังก์ชันล้วน ไม่แตะ DB: ใช้ทั้งตอนพรีวิว (อ่านคงเหลือแบบไม่ล็อก) และตอนบันทึก (อ่านหลังล็อกแถวคงเหลือแล้ว)
//! ผลสองทางจึงตรงกันเมื่อคงเหลือไม่เปลี่ยนระหว่างนั้น
//!
//! กฎ:
//! - ล็อตใช้ได้ถ้า `qty_on_hand > 0` และไม่มีวันหมดอายุ หรือ `expiry_date >= issued_on` (ใช้ได้ถึงสิ้นวันหมดอายุ
//!   เทียบวันที่เบิกในใบ ไม่ใช่วันที่กดบันทึก)
//! - เรียงวันหมดอายุใกล้ก่อน ล็อตที่ไม่มีวันหมดอายุไว้ท้าย วันเท่ากันเรียงตาม lot id
//! - บรรทัดหักไล่ทีละล็อตตามลำดับบรรทัด — รายการเดียวกันหลายบรรทัด (คนละผู้ป่วย) หักต่อจากยอดที่บรรทัดก่อนเหลือไว้
//! - บรรทัดที่ไม่พอไม่หักอะไรเลย (ไม่หักบางส่วน) และบอกยอดที่ยังเบิกได้ของรายการนั้น ณ จุดนั้น

use chrono::NaiveDate;

use crate::domain::{ItemId, StockLotId};

/// คงเหลือของล็อตหนึ่ง (หน่วยฐาน) — `lot_no` = None คือล็อตไม่ระบุของรายการที่ไม่ติดตามล็อต
#[derive(Debug, Clone)]
pub(super) struct LotStock {
    pub lot_id: StockLotId,
    pub item_id: ItemId,
    pub lot_no: Option<String>,
    pub expiry_date: Option<NaiveDate>,
    pub qty_on_hand: i32,
}

/// คำขอเบิกหนึ่งบรรทัด (หน่วยฐาน) ส่งมาตามลำดับบรรทัดในใบ
#[derive(Debug, Clone)]
pub(super) struct LineRequest {
    pub item_id: ItemId,
    pub base_quantity: i32,
}

/// ตัดล็อตหนึ่งไปเท่าไร (หน่วยฐาน มากกว่า 0)
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Take {
    pub lot_id: StockLotId,
    pub quantity: i32,
}

/// ผลของบรรทัดหนึ่ง: ล็อตที่ถูกตัดตามลำดับ FEFO หรือของไม่พอพร้อมยอดที่เบิกได้ (หน่วยฐาน)
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LineAllocation {
    Taken(Vec<Take>),
    Short { available: i32 },
}

/// ล็อตที่ยังเบิกได้ ณ วันที่เบิก
fn is_usable(lot: &LotStock, issued_on: NaiveDate) -> bool {
    lot.qty_on_hand > 0 && lot.expiry_date.is_none_or(|expiry| expiry >= issued_on)
}

/// ผลต่อบรรทัดตามลำดับเดียวกับ `lines` — ผู้เรียกตัดสินเองว่าบรรทัด `Short` แรกทำให้ทั้งใบไม่ผ่าน
pub(super) fn allocate(
    lots: &[LotStock],
    lines: &[LineRequest],
    issued_on: NaiveDate,
) -> Vec<LineAllocation> {
    // (ล็อต, ยอดที่ยังเหลือหลังบรรทัดก่อนหน้า)
    let mut usable: Vec<(&LotStock, i32)> = lots
        .iter()
        .filter(|lot| is_usable(lot, issued_on))
        .map(|lot| (lot, lot.qty_on_hand))
        .collect();
    usable.sort_by_key(|(lot, _)| (lot.expiry_date.is_none(), lot.expiry_date, lot.lot_id.0));

    lines
        .iter()
        .map(|line| {
            // รวมเป็น i64 กันล้น — คงเหลือหลายล็อตรวมกันเกินช่วง i32 ได้ แม้แต่ละล็อตจะไม่เกิน
            let available: i64 = usable
                .iter()
                .filter(|(lot, _)| lot.item_id == line.item_id)
                .map(|(_, remaining)| i64::from(*remaining))
                .sum();
            if available < i64::from(line.base_quantity) {
                return LineAllocation::Short {
                    available: i32::try_from(available).unwrap_or(i32::MAX),
                };
            }

            let mut needed = line.base_quantity;
            let mut takes = Vec::new();
            for (lot, remaining) in usable
                .iter_mut()
                .filter(|(lot, _)| lot.item_id == line.item_id)
            {
                if needed == 0 {
                    break;
                }
                let quantity = needed.min(*remaining);
                if quantity > 0 {
                    *remaining -= quantity;
                    needed -= quantity;
                    takes.push(Take {
                        lot_id: lot.lot_id,
                        quantity,
                    });
                }
            }
            LineAllocation::Taken(takes)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Days;

    const PARA: ItemId = ItemId(1);

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, 15).expect("valid date")
    }

    fn lot(id: i32, expiry: Option<NaiveDate>, qty: i32) -> LotStock {
        LotStock {
            lot_id: StockLotId(id),
            item_id: PARA,
            lot_no: Some(format!("L{id}")),
            expiry_date: expiry,
            qty_on_hand: qty,
        }
    }

    fn in_days(days: u64) -> Option<NaiveDate> {
        Some(today() + Days::new(days))
    }

    fn line(base_quantity: i32) -> LineRequest {
        LineRequest {
            item_id: PARA,
            base_quantity,
        }
    }

    fn take(lot_id: i32, quantity: i32) -> Take {
        Take {
            lot_id: StockLotId(lot_id),
            quantity,
        }
    }

    #[test]
    fn earliest_expiry_goes_first_and_undated_lots_last() {
        let lots = [
            lot(1, in_days(30), 100),
            lot(2, None, 100),
            lot(3, in_days(10), 100),
        ];
        assert_eq!(
            allocate(&lots, &[line(5)], today()),
            [LineAllocation::Taken(vec![take(3, 5)])]
        );
        // ล็อตไม่มีวันหมดอายุใช้หลังสุด
        assert_eq!(
            allocate(&lots, &[line(250)], today()),
            [LineAllocation::Taken(vec![
                take(3, 100),
                take(1, 100),
                take(2, 50)
            ])]
        );
    }

    #[test]
    fn same_expiry_falls_back_to_lot_id() {
        let lots = [lot(7, in_days(10), 100), lot(3, in_days(10), 100)];
        assert_eq!(
            allocate(&lots, &[line(5)], today()),
            [LineAllocation::Taken(vec![take(3, 5)])]
        );
    }

    #[test]
    fn lot_expiring_on_the_issue_date_is_usable_but_not_the_day_before() {
        let on_the_day = [lot(1, Some(today()), 10)];
        assert_eq!(
            allocate(&on_the_day, &[line(10)], today()),
            [LineAllocation::Taken(vec![take(1, 10)])]
        );
        let day_before = [lot(1, today().pred_opt(), 10)];
        assert_eq!(
            allocate(&day_before, &[line(10)], today()),
            [LineAllocation::Short { available: 0 }]
        );
    }

    #[test]
    fn takes_across_lots_and_can_empty_them_exactly() {
        let lots = [lot(1, in_days(10), 30), lot(2, in_days(20), 100)];
        assert_eq!(
            allocate(&lots, &[line(130)], today()),
            [LineAllocation::Taken(vec![take(1, 30), take(2, 100)])]
        );
    }

    #[test]
    fn short_line_takes_nothing_and_reports_what_is_left() {
        let lots = [lot(1, in_days(10), 50)];
        assert_eq!(
            allocate(&lots, &[line(60), line(50)], today()),
            [
                LineAllocation::Short { available: 50 },
                LineAllocation::Taken(vec![take(1, 50)])
            ]
        );
    }

    #[test]
    fn lines_of_the_same_item_take_in_line_order() {
        let lots = [lot(1, in_days(10), 30), lot(2, in_days(20), 100)];
        assert_eq!(
            allocate(&lots, &[line(40), line(40)], today()),
            [
                LineAllocation::Taken(vec![take(1, 30), take(2, 10)]),
                LineAllocation::Taken(vec![take(2, 40)])
            ]
        );
        // บรรทัดที่สองเห็นแค่ยอดที่บรรทัดแรกเหลือไว้
        assert_eq!(
            allocate(&lots, &[line(100), line(50)], today()),
            [
                LineAllocation::Taken(vec![take(1, 30), take(2, 70)]),
                LineAllocation::Short { available: 30 }
            ]
        );
    }

    #[test]
    fn expired_only_stock_reports_zero_available() {
        let lots = [
            lot(1, today().pred_opt(), 50),
            lot(2, Some(today() - Days::new(30)), 20),
        ];
        assert_eq!(
            allocate(&lots, &[line(1)], today()),
            [LineAllocation::Short { available: 0 }]
        );
    }

    #[test]
    fn other_items_and_empty_lots_are_ignored() {
        let mut gloves = lot(9, in_days(1), 500);
        gloves.item_id = ItemId(2);
        let lots = [gloves, lot(1, in_days(5), 0), lot(2, in_days(10), 20)];
        assert_eq!(
            allocate(&lots, &[line(20)], today()),
            [LineAllocation::Taken(vec![take(2, 20)])]
        );
    }
}
