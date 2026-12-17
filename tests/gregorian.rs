use occura::{days_in_month, is_leap_year, is_valid_date, CalendarError};

#[test]
fn leap_year_boundaries() {
    for year in [i32::MIN, -400, -4, 0, 4, 1600, 2000, 2024] {
        assert!(is_leap_year(year));
        assert!(is_valid_date(year, 2, 29));
    }
    for year in [-100, -1, 1, 1500, 1900, 2100, i32::MAX] {
        assert!(!is_leap_year(year));
        assert!(!is_valid_date(year, 2, 29));
    }
    assert!(is_valid_date(1582, 10, 10));
}

#[test]
fn all_invalid_months_preserve_input() {
    for month in (0..=u8::MAX).filter(|m| !(1..=12).contains(m)) {
        assert_eq!(
            days_in_month(0, month),
            Err(CalendarError::InvalidMonth(month))
        );
        for day in 0..=u8::MAX {
            assert!(!is_valid_date(0, month, day));
        }
    }
}

#[test]
fn complete_cycle_matches_cumulative_leap_day_count() {
    fn cumulative(y: i32) -> i32 {
        y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400)
    }
    let mut total = 0u32;
    for year in -200..200 {
        let leap = cumulative(year) - cumulative(year - 1);
        assert_eq!(is_leap_year(year), leap == 1);
        let lengths = [31, 28 + leap as u8, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        for (month, length) in (1..=12).zip(lengths) {
            assert_eq!(days_in_month(year, month), Ok(length));
            assert_eq!(days_in_month(year + 400, month), Ok(length));
            for day in 0..=u8::MAX {
                assert_eq!(is_valid_date(year, month, day), (1..=length).contains(&day));
            }
            total += u32::from(length);
        }
    }
    assert_eq!(total, 146_097);
}
