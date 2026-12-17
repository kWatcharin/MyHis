//! ใครบ้างที่ backend เชื่อ `X-Forwarded-For` — ช่วง IP (CIDR) ของ proxy หน้าบ้าน จาก `TRUSTED_PROXY_CIDRS`
//! (docs/infrastructure.md ข้อ 2) ใน compose คือ IP ของ `frontend` บนวง `app` เท่านั้น
//!
//! เขียนเองเพราะใช้แค่ "IP นี้อยู่ในช่วงนี้ไหม" ไม่คุ้มเพิ่ม dependency

use std::net::IpAddr;
use std::str::FromStr;

/// ว่าง (ปริยาย) = ไม่เชื่อใคร
#[derive(Debug, Clone, Default)]
pub struct TrustedProxies {
    /// (ที่อยู่ของช่วง, จำนวนบิตนำหน้า) — จำนวนบิตถูกตรวจไม่ให้เกินความกว้างของที่อยู่แล้วตอน parse
    ranges: Vec<(IpAddr, u8)>,
}

#[derive(Debug, thiserror::Error)]
#[error("invalid CIDR: {0}")]
pub struct InvalidCidr(String);

impl TrustedProxies {
    pub fn contains(&self, ip: IpAddr) -> bool {
        let ip = ip.to_canonical();
        self.ranges
            .iter()
            .any(|&(network, prefix)| same_prefix(network, ip, prefix))
    }
}

impl FromStr for TrustedProxies {
    type Err = InvalidCidr;

    /// รายการคั่นด้วยจุลภาค เช่น `10.231.1.10/32,2001:db8::/32` (ช่องว่างและช่องเปล่าข้ามได้)
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let ranges = value
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(parse_cidr)
            .collect::<Result<_, _>>()?;
        Ok(Self { ranges })
    }
}

fn parse_cidr(entry: &str) -> Result<(IpAddr, u8), InvalidCidr> {
    let invalid = || InvalidCidr(entry.to_string());
    let (address, prefix) = entry.split_once('/').ok_or_else(invalid)?;
    let address: IpAddr = address.parse().map_err(|_| invalid())?;
    let prefix: u8 = prefix.parse().map_err(|_| invalid())?;
    let width = if address.is_ipv4() { 32 } else { 128 };
    if prefix > width {
        return Err(invalid());
    }
    Ok((address, prefix))
}

/// `prefix` บิตแรกของสองที่อยู่ตรงกัน — คนละตระกูล (v4/v6) ไม่มีวันตรง
fn same_prefix(network: IpAddr, ip: IpAddr, prefix: u8) -> bool {
    let (network, ip, width) = match (network, ip) {
        (IpAddr::V4(network), IpAddr::V4(ip)) => (
            u128::from(u32::from(network)),
            u128::from(u32::from(ip)),
            32,
        ),
        (IpAddr::V6(network), IpAddr::V6(ip)) => (u128::from(network), u128::from(ip), 128),
        _ => return false,
    };
    // ทิ้งบิตท้ายทั้งคู่ — prefix 0 ของ v6 ต้องเลื่อน 128 บิต ซึ่ง checked_shr คืน None (ถือเป็น 0 ทั้งคู่)
    let host_bits = u32::saturating_sub(width, u32::from(prefix));
    network.checked_shr(host_bits).unwrap_or(0) == ip.checked_shr(host_bits).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proxies(value: &str) -> TrustedProxies {
        value.parse().unwrap()
    }

    fn ip(value: &str) -> IpAddr {
        value.parse().unwrap()
    }

    #[test]
    fn contains_only_the_addresses_inside_a_range() {
        let one = proxies("10.231.1.10/32");
        assert!(one.contains(ip("10.231.1.10")));
        assert!(!one.contains(ip("10.231.1.11")));
        // IPv4 ที่มาในรูป IPv4-mapped (ฟังที่ `[::]`) ต้องถือเป็นตัวเดียวกัน
        assert!(one.contains(ip("::ffff:10.231.1.10")));

        let several = proxies(" 10.231.1.10/24 , 2001:db8::/32,");
        assert!(several.contains(ip("10.231.1.200")));
        assert!(!several.contains(ip("10.231.2.1")));
        assert!(several.contains(ip("2001:db8:1::1")));
        assert!(!several.contains(ip("2001:db9::1")));

        assert!(proxies("0.0.0.0/0").contains(ip("1.1.1.1")));
        assert!(!proxies("0.0.0.0/0").contains(ip("2001:db8::1")));
        assert!(proxies("::/0").contains(ip("2001:db8::1")));
        assert!(!proxies("::/0").contains(ip("1.1.1.1")));

        assert!(!proxies(" , ").contains(ip("10.231.1.10")));
        assert!(!TrustedProxies::default().contains(ip("127.0.0.1")));
    }

    #[test]
    fn a_malformed_entry_rejects_the_whole_list() {
        for bad in [
            "10.231.1.10",
            "10.231.1.10/33",
            "::1/129",
            "10.231.1/24",
            "frontend/32",
            "10.0.0.1/",
            "10.0.0.1/-1",
            "10.0.0.1/8/8",
            "10.0.0.1/32,oops",
        ] {
            assert!(bad.parse::<TrustedProxies>().is_err(), "{bad}");
        }
    }
}
