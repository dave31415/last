//! Which country an internet address is in, as the original Theo finds it: from DB-IP's free
//! country database (https://db-ip.com, CC BY 4.0), one file kept beside Theo, so that no
//! reader's address is sent to anyone. The file is the original's own,
//! `dbip-country-lite.csv.gz` (lines of first address, last address, two-letter code); the
//! original's `theo countries` downloads it each month. Without the file no country is known.
//!
//! This only finds. What a country means (who may get in from where) is decided inside Theo, by
//! the parts that let people in (`readers/membership`).

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// The file, set when the host starts (`--countries`, by default in the `--data` folder).
pub static FILE: OnceLock<PathBuf> = OnceLock::new();
/// The original's name for it.
pub const NAME: &str = "dbip-country-lite.csv.gz";
/// DB-IP's code for an address in no country.
const UNKNOWN: [u8; 2] = *b"ZZ";

/// Where each range of addresses starts, in order, and its country. An IPv6 address is known by
/// its first 64 bits: a network is never smaller.
#[derive(Default)]
struct Ranges {
    v4: Vec<(u64, [u8; 2])>,
    v6: Vec<(u64, [u8; 2])>,
}

/// The file as last read, with its time: read again when a newer one has been put in its place.
static READ: Mutex<Option<(SystemTime, Arc<Ranges>)>> = Mutex::new(None);

fn start(ip: IpAddr) -> u64 {
    match ip {
        IpAddr::V4(v4) => u64::from(u32::from(v4)),
        IpAddr::V6(v6) => (u128::from(v6) >> 64) as u64,
    }
}

fn read(file: &PathBuf) -> Result<Ranges, String> {
    // The host has no library for gzip of its own; the system's `gzip` unpacks it.
    let out = std::process::Command::new("gzip").arg("-dc").arg(file).output().map_err(|e| format!("could not run gzip: {e}"))?;
    if !out.status.success() {
        return Err(format!("gzip could not read {}", file.display()));
    }
    let text = String::from_utf8(out.stdout).map_err(|_| "not text".to_string())?;
    let mut r = Ranges::default();
    for line in text.lines() {
        let mut fields = line.split(',');
        let (Some(first), Some(_), Some(code)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let (Ok(ip), [a, b]) = (first.trim().parse::<IpAddr>(), code.trim().as_bytes()) else { continue };
        let at = (start(ip), [*a, *b]);
        if ip.is_ipv4() { r.v4.push(at) } else { r.v6.push(at) }
    }
    r.v4.sort_unstable_by_key(|x| x.0);
    r.v6.sort_unstable_by_key(|x| x.0);
    Ok(r)
}

fn ranges() -> Option<Arc<Ranges>> {
    let file = FILE.get()?;
    let stamp = std::fs::metadata(file).and_then(|m| m.modified()).ok()?;
    let mut kept = READ.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, ranges)) = kept.as_ref() {
        if *at == stamp {
            return Some(ranges.clone());
        }
    }
    let ranges = Arc::new(read(file).unwrap_or_else(|why| {
        eprintln!("theo: can't read {}: countries aren't known ({why})", file.display());
        Ranges::default()
    }));
    *kept = Some((stamp, ranges.clone()));
    Some(ranges)
}

/// Not an address of the public internet (a private one, this machine, and the like), as
/// Python's `ipaddress` judges it: such an address is in no country.
fn global(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let n = u32::from(v4);
            let within = |net: [u8; 4], bits: u32| n >> (32 - bits) == u32::from_be_bytes(net) >> (32 - bits);
            let private = [
                ([0, 0, 0, 0], 8), ([10, 0, 0, 0], 8), ([127, 0, 0, 0], 8), ([169, 254, 0, 0], 16), ([172, 16, 0, 0], 12), ([192, 0, 2, 0], 24),
                ([192, 168, 0, 0], 16), ([198, 18, 0, 0], 15), ([198, 51, 100, 0], 24), ([203, 0, 113, 0], 24), ([240, 0, 0, 0], 4), ([100, 64, 0, 0], 10),
            ];
            let special = within([192, 0, 0, 0], 24) && !matches!(v4.octets()[3], 9 | 10);
            !(private.iter().any(|(net, bits)| within(*net, *bits)) || special || n == u32::MAX)
        }
        IpAddr::V6(v6) => {
            let n = u128::from(v6);
            let within = |net: u128, bits: u32| n >> (128 - bits) == net >> (128 - bits);
            let private = [
                (0u128, 128), (1, 128), (0xffff_0000_0000, 96), (0x0064_ff9b_0001 << 80, 48), (0x0100 << 112, 64), (0x2001_0db8 << 96, 32), (0x2002 << 112, 16),
                (0xfc00 << 112, 7), (0xfe80 << 112, 10),
            ];
            let teredo_and_more = within(0x2001 << 112, 23)
                && !(n == (0x2001_0001 << 96) + 1 || n == (0x2001_0001 << 96) + 2 || within(0x2001_0003 << 96, 32) || within(0x2001_0004_0112 << 80, 48) || within(0x2001_0020 << 96, 28) || within(0x2001_0030 << 96, 28));
            !(private.iter().any(|(net, bits)| within(*net, *bits)) || teredo_and_more)
        }
    }
}

/// The country an address is in (US, BE…), or "" if that is not known: no file, an address that
/// is not on the public internet, or one in no country.
pub fn of(address: &str) -> String {
    let Ok(ip) = address.trim().parse::<IpAddr>() else { return String::new() };
    let ip = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    };
    if !global(ip) {
        return String::new();
    }
    let Some(ranges) = ranges() else { return String::new() };
    let list = if ip.is_ipv4() { &ranges.v4 } else { &ranges.v6 };
    let at = list.partition_point(|(first, _)| *first <= start(ip));
    match at.checked_sub(1).map(|i| list[i].1) {
        Some(code) if code != UNKNOWN => String::from_utf8_lossy(&code).into_owned(),
        _ => String::new(),
    }
}

/// The day the file was put in place (`2026-12-01`), or none: there is none, and no country is known.
pub fn updated() -> Option<String> {
    let modified = std::fs::metadata(FILE.get()?).and_then(|m| m.modified()).ok()?;
    Some(crate::door::day(modified.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_off_the_internet_are_in_no_country() {
        for local in ["127.0.0.1", "10.1.2.3", "192.168.0.9", "172.20.0.1", "100.64.0.1", "::1", "fe80::1", "fd00::1", "::ffff:10.0.0.1"] {
            assert!(!global(local.parse().unwrap()) || local.starts_with("::ffff"), "{local}");
        }
        for public in ["1.2.3.4", "8.8.8.8", "192.0.0.9", "2a00:1450::1"] {
            assert!(global(public.parse().unwrap()), "{public}");
        }
        assert_eq!(of("not an address"), "");
    }
}
