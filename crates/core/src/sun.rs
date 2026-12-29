//! When the sun rises and sets, to the minute or so. No network needed.
use crate::date::Date;

/// Minutes after midnight UTC, or `None` where it does not rise or set that day. May lie outside the day.
pub fn rise_and_set(day: Date, lat: f64, lon: f64) -> Option<(f64, f64)> {
    // Days since the start of 2000, at noon where we are.
    let n = (day.days() - 10_957) as f64 - lon / 360.0;
    let anomaly = (357.5291 + 0.985_600_28 * n).to_radians();
    let centre = 1.9148 * anomaly.sin() + 0.02 * (2.0 * anomaly).sin() + 0.0003 * (3.0 * anomaly).sin();
    let along = (anomaly.to_degrees() + centre + 180.0 + 102.9372).to_radians();
    let transit = 0.0053 * anomaly.sin() - 0.0069 * (2.0 * along).sin();
    let tilt = (along.sin() * 23.4397f64.to_radians().sin()).asin();
    let lat = lat.to_radians();
    // The upper edge of the sun, seen through the air.
    let angle = ((-0.833f64).to_radians().sin() - lat.sin() * tilt.sin()) / (lat.cos() * tilt.cos());
    if !(-1.0..=1.0).contains(&angle) {
        return None;
    }
    let half = angle.acos().to_degrees() * 4.0;
    let noon = 720.0 - lon * 4.0 + transit * 1440.0;
    Some((noon - half, noon + half))
}

/// Where the light of the sky stands: whether it is day, and how far through it, or through the night, 0 to 1.
pub fn progress(minute: f64, rise: f64, set: f64) -> (bool, f64) {
    let day = (set - rise).rem_euclid(1440.0);
    let since = (minute - rise).rem_euclid(1440.0);
    if since < day {
        (true, since / day)
    } else {
        (false, (since - day) / (1440.0 - day))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 4.0 && (a.1 - b.1).abs() < 4.0
    }
    #[test]
    fn known_days() {
        // Greenwich at midsummer: 3:43 and 20:21 UTC. Quito at an equinox: 11:18 and 23:24 UTC.
        assert!(close(rise_and_set(Date::new(2026, 6, 21), 51.48, 0.0).unwrap(), (223.0, 1221.0)));
        assert!(close(rise_and_set(Date::new(2026, 3, 20), -0.18, -78.47).unwrap(), (678.0, 1404.0)));
        assert_eq!(rise_and_set(Date::new(2026, 6, 21), 78.0, 15.0), None);
    }
    #[test]
    fn noon_is_the_middle_of_the_day_and_midnight_of_the_night() {
        assert_eq!(progress(720.0, 360.0, 1080.0), (true, 0.5));
        assert_eq!(progress(0.0, 360.0, 1080.0), (false, 0.5));
        // Written in UTC, a day may go past midnight.
        assert_eq!(progress(60.0, 700.0, 1420.0).0, false);
        assert_eq!(progress(10.0, 1100.0, 380.0), (true, 350.0 / 720.0));
    }
}
