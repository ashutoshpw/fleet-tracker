//! Traccar's `CalendarTest`.

use fleet_core::date::Date;
use fleet_processing::model::Calendar;

/// `2016-12-13 22:59:59+05:00`
fn time(text: &str) -> Date {
    Date::parse_iso(&text.replace(' ', "T")).unwrap()
}

fn calendar(event: &str) -> Calendar {
    let data =
        format!("BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:1\n{event}\nSUMMARY:Event\nEND:VEVENT\nEND:VCALENDAR");
    Calendar { data: data.into_bytes(), ..Default::default() }
}

#[track_caller]
fn check(calendar: &Calendar, outside: &[&str], inside: &[&str]) {
    for (times, expected) in [(outside, false), (inside, true)] {
        for text in times {
            assert_eq!(calendar.check_moment(time(text)).unwrap(), expected, "{text}");
        }
    }
}

#[test]
fn every_night_in_its_own_zone() {
    let data = "BEGIN:VCALENDAR\nPRODID:-//Mozilla.org/NONSGML Mozilla Calendar V1.1//EN\nVERSION:2.0\n\
        BEGIN:VTIMEZONE\nTZID:Asia/Yekaterinburg\nBEGIN:STANDARD\nTZOFFSETFROM:+0500\nTZOFFSETTO:+0500\nTZNAME:YEKT\n\
        DTSTART:19700101T000000\nEND:STANDARD\nEND:VTIMEZONE\nBEGIN:VEVENT\nCREATED:20161213T045151Z\n\
        LAST-MODIFIED:20161213T045242Z\nDTSTAMP:20161213T045242Z\nUID:9d000df0-6354-479d-a407-218dac62c7c9\n\
        SUMMARY:Every night\nRRULE:FREQ=DAILY\nDTSTART;TZID=Asia/Yekaterinburg:20161130T230000\n\
        DTEND;TZID=Asia/Yekaterinburg:20161201T070000\nTRANSP:OPAQUE\nEND:VEVENT\nEND:VCALENDAR";
    let calendar = Calendar { data: data.into(), ..Default::default() };
    check(
        &calendar,
        &["2016-12-13 22:59:59+05:00", "2016-12-13 07:00:01+05:00"],
        &["2016-12-13 23:00:01+05:00", "2016-12-13 06:59:59+05:00"],
    );
    assert!(!calendar.schedule().unwrap().find_periods(time("2016-12-13 06:59:59+05:00")).unwrap().is_empty());
}

#[test]
fn overlapping_days() {
    let calendar = calendar(
        "DTSTART;TZID=America/Los_Angeles:20240420T060000\nDTEND;TZID=America/Los_Angeles:20240421T060000\n\
         RRULE:FREQ=DAILY",
    );
    let periods = |text| calendar.schedule().unwrap().find_periods(time(text)).unwrap();
    assert!(periods("2014-05-13 07:00:00-07:00").is_empty());
    let [before, after, later] =
        ["2024-05-13 05:00:00-07:00", "2024-05-13 07:00:00-07:00", "2024-05-13 08:00:00-07:00"].map(periods);
    assert_eq!((before.len(), after.len(), later.len()), (1, 1, 1));
    assert_ne!(before, after);
    assert_eq!(after, later);
}

#[test]
fn single_events() {
    let utc = calendar("DTSTART:20250809T100000Z\nDTEND:20250809T110000Z");
    check(&utc, &["2025-08-09 09:30:00+00:00"], &["2025-08-09 10:30:00+00:00"]);
    let zoned = calendar("DTSTART;TZID=Asia/Dubai:20250809T120000\nDTEND;TZID=Asia/Dubai:20250809T130000");
    check(&zoned, &["2025-08-09 11:30:00+04:00"], &["2025-08-09 12:30:00+04:00"]);
    let floating = calendar("DTSTART:20250809T150000\nDTEND:20250811T150000");
    check(&floating, &["2025-08-01 12:00:00+00:00"], &["2025-08-10 12:00:00+00:00"]);
    let days = calendar("DTSTART;VALUE=DATE:20250809\nDTEND;VALUE=DATE:20250811");
    check(&days, &["2025-08-01 12:00:00+00:00"], &["2025-08-10 12:00:00+00:00"]);
}

#[test]
fn daily_in_tokyo() {
    let calendar =
        calendar("DTSTART;TZID=Asia/Tokyo:20260518T000000\nDTEND;TZID=Asia/Tokyo:20260518T060000\nRRULE:FREQ=DAILY");
    let periods = calendar.schedule().unwrap().find_periods(time("2026-05-18 18:00:00+00:00")).unwrap();
    assert_eq!(periods.len(), 1);
    assert_eq!((periods[0].start, periods[0].end), (time("2026-05-18 15:00:00Z"), time("2026-05-18 21:00:00Z")));
    check(&calendar, &["2026-05-18 14:00:00+00:00", "2026-05-18 22:00:00+00:00"], &["2026-05-18 18:00:00+00:00"]);
}

#[test]
fn weekly_and_monthly() {
    let weekly = calendar("DTSTART:20250809T100000Z\nDTEND:20250809T110000Z\nRRULE:FREQ=WEEKLY;COUNT=4");
    check(&weekly, &["2025-08-16 09:30:00+00:00", "2025-09-06 10:30:00+00:00"], &["2025-08-16 10:30:00+00:00"]);
    let monthly = calendar(
        "DTSTART;TZID=Asia/Dubai:20250809T093000\nDTEND;TZID=Asia/Dubai:20250809T103000\nRRULE:FREQ=MONTHLY;COUNT=6",
    );
    check(&monthly, &["2025-10-09 09:00:00+04:00"], &["2025-10-09 10:00:00+04:00"]);
}

/// Rules that would go on for ages come to an end, one way or the other.
#[test]
fn extreme_rules_do_not_hang() {
    let start = std::time::Instant::now();
    for rule in [
        "FREQ=SECONDLY",
        "FREQ=SECONDLY;BYMONTH=2;BYMONTHDAY=30",
        "FREQ=YEARLY;INTERVAL=2147483647",
        "FREQ=DAILY;INTERVAL=0",
    ] {
        let calendar = calendar(&format!("DTSTART:19000101T000000Z\nDTEND:19000101T000001Z\nRRULE:{rule}"));
        let _ = calendar.check_moment(time("2025-08-09 10:30:00Z"));
    }
    assert!(start.elapsed().as_secs() < 20);
}

/// One server works for all tenants, so a rule must not fill its memory.
#[test]
fn rules_with_very_many_dates_are_refused() {
    let list = |end: u32| (0..end).map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let every_second = format!("BYHOUR={};BYMINUTE={};BYSECOND={}", list(24), list(60), list(60));
    let rule = format!("RRULE:FREQ=YEARLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;{every_second}");
    let many = "RRULE:FREQ=SECONDLY;COUNT=2000000000\n".repeat(500);
    let excluded = "RRULE:FREQ=SECONDLY\nEXRULE:FREQ=SECONDLY".to_owned();
    let start = std::time::Instant::now();
    for (end, rules) in [("20250101T000001", rule), ("20250101T000001", many), ("20250102T000000", excluded)] {
        let calendar = calendar(&format!("DTSTART:20250101T000000\nDTEND:{end}\n{}", rules.trim_end()));
        let error = calendar.check_moment(time("2025-08-09 10:30:00Z")).unwrap_err();
        assert_eq!(error.to_string(), "recurrence rule has too many repetitions");
    }
    assert!(start.elapsed().as_secs() < 10);
}
