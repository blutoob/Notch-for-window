use chrono::{Duration, Local, TimeZone};
use notch_demo::widgets::{Phase, Widgets};

fn morning() -> chrono::DateTime<Local> {
    Local
        .with_ymd_and_hms(2026, 11, 30, 8, 0, 0)
        .single()
        .unwrap()
}

#[test]
fn pause_resume_and_four_sessions_lead_to_long_break() {
    let mut now = morning();
    let mut w = Widgets::new(now);
    for n in 1..=4 {
        w.toggle_timer(now);
        now += Duration::minutes(8);
        w.toggle_timer(now);
        now += Duration::minutes(2);
        assert_eq!(w.remaining(now), 17 * 60);
        w.toggle_timer(now);
        now += Duration::minutes(17);
        assert_eq!(w.advance(now).finished, Some(Phase::Focus));
        assert_eq!(w.advance(now).finished, None);
        assert_eq!(w.today().sessions, n);
        assert_eq!(w.today().focus_minutes, 25 * n);
        assert!(!w.running());
        let (phase, minutes) = if n == 4 {
            (Phase::LongBreak, 15)
        } else {
            (Phase::ShortBreak, 5)
        };
        assert_eq!(w.phase(), phase);
        w.toggle_timer(now);
        now += Duration::minutes(minutes);
        assert_eq!(w.advance(now).finished, Some(phase));
        assert_eq!(w.phase(), Phase::Focus);
    }
}

#[test]
fn reminders_respect_goals_hours_and_date() {
    let now = morning();
    let mut w = Widgets::new(now);
    assert!(w.next_alarm().is_none());
    w.toggle_reminders(now);
    assert!(w.advance(now + Duration::hours(1)).drink_reminder);
    assert!(!w.advance(now + Duration::hours(1)).drink_reminder);
    assert!(!w.set_goal(1));
    assert!(w.set_goal(2000));
    for _ in 0..8 {
        w.drink(now + Duration::hours(1));
    }
    assert_eq!(w.today().water_ml, 2000);
    assert!(!w.advance(now + Duration::hours(2)).drink_reminder);
    assert!(!w.advance(now + Duration::hours(18)).drink_reminder);
    assert_eq!(w.today().water_ml, 0);
    assert!(w.advance(now + Duration::days(1)).drink_reminder);
}

#[test]
fn saved_state_reopens_and_a_missed_session_is_counted_once() {
    let path = std::env::temp_dir().join(format!("notch-widgets-test-{}.json", std::process::id()));
    let now = morning();
    let mut w = Widgets::new(now);
    w.drink(now);
    w.toggle_timer(now);
    w.save(&path).unwrap();
    let mut w = Widgets::load(&path, now).unwrap();
    assert_eq!(w.today().water_ml, 250);
    let later = now + Duration::hours(2);
    assert_eq!(w.advance(later).finished, Some(Phase::Focus));
    w.save(&path).unwrap();
    let mut w = Widgets::load(&path, later).unwrap();
    assert_eq!(w.advance(later).finished, None);
    assert_eq!(w.today().sessions, 1);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn waking_tomorrow_does_not_credit_yesterdays_session_to_today() {
    let now = morning();
    let mut w = Widgets::new(now);
    w.toggle_timer(now);
    w.advance(now + Duration::days(1));
    assert_eq!(w.today().sessions, 0);
    assert_eq!(w.phase(), Phase::ShortBreak);
}
