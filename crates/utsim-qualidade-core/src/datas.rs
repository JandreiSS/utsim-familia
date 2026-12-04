//! Dates as UTSim Qualidade saves them (`AAAA-MM-DD`, civil calendar), counted in days since
//! 1970-01-01: the deadlines of NCs, actions and instruments.

/// The days since 1970-01-01 of a date `AAAA-MM-DD` (`None` if it is not one).
pub fn dias_de_data(d: &str) -> Option<i64> {
    let mut p = d.trim().splitn(3, '-');
    let y: i64 = p.next()?.parse().ok()?;
    let m: i64 = p.next()?.parse().ok()?;
    let dd: i64 = p.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&dd) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// The date `AAAA-MM-DD` of a count of days since 1970-01-01.
pub fn data_de_dias(dias: i64) -> String {
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The date `dias` after `data` (empty when `data` is not a date).
pub fn somar_dias(data: &str, dias: u32) -> String {
    dias_de_data(data.trim())
        .map(|d| data_de_dias(d + i64::from(dias)))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        assert_eq!(dias_de_data("1970-01-01"), Some(0));
        assert_eq!(data_de_dias(0), "1970-01-01");
        let d = dias_de_data("2024-02-28").unwrap();
        assert_eq!(data_de_dias(d + 1), "2024-02-29");
        assert_eq!(data_de_dias(d + 2), "2024-03-01");
        assert_eq!(somar_dias("2026-12-04", 30), "2027-01-03");
        assert_eq!(somar_dias("", 30), "");
        assert_eq!(dias_de_data("2026-13-01"), None);
        assert_eq!(dias_de_data("hoje"), None);
    }
}
