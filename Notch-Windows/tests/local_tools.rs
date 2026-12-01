use chrono::{DateTime, Duration, Utc};
use notch_demo::{
    clipboard::{ClipboardHistory, Source},
    quick_math::{evaluate, MathError},
    shelf::{Shelf, ShelfContent},
    todo::{Reminder, TaskDetails, TodoList},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

fn now() -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000, 0).unwrap()
}
fn details(title: &str) -> TaskDetails {
    TaskDetails {
        title: title.into(),
        color_rgb: Some(0x336699),
        start: None,
        end: None,
    }
}
struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        loop {
            let path = std::env::temp_dir().join(format!(
                "notch-local-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn todo_manual_order_survives_sorted_view_and_restart() {
    let dir = TestDir::new();
    let path = dir.0.join("todo.json");
    let mut list = TodoList::load(&path).unwrap();
    let mut task = details("Học Hóa");
    task.start = Some(now());
    let a = list.add(task).unwrap();
    let b = list.add(details("In đề")).unwrap();
    list.move_to(b, 0).unwrap();
    assert_eq!(list.by_time()[0].id, a);
    assert_eq!(list.tasks()[0].id, b);
    list.set_done(a, true).unwrap();
    assert!(list.next_alarm().is_none());
    list.remove(a);
    list.save(&path).unwrap();
    let mut list = TodoList::load(&path).unwrap();
    assert_eq!(list.tasks()[0].id, b);
    assert!(list.add(details("Việc mới")).unwrap() > b);
}

#[test]
fn todo_reminders_snooze_and_edit_are_repeat_safe() {
    let t = now();
    let mut list = TodoList::default();
    let mut d = details("Luyện đề");
    d.start = Some(t);
    d.end = Some(t + Duration::minutes(12));
    let id = list.add(d.clone()).unwrap();
    assert_eq!(list.take_due(t), [(id, Reminder::Start)]);
    list.snooze(id, Reminder::Start, t, 5).unwrap();
    d.title = "Luyện đề nhóm".into();
    list.edit(id, d.clone()).unwrap();
    assert_eq!(list.next_alarm(), Some(t + Duration::minutes(5)));
    d.end = Some(t - Duration::seconds(1));
    assert!(list.edit(id, d).is_err());
    assert_eq!(list.tasks()[0].details.title, "Luyện đề nhóm");
    assert_eq!(list.take_due(t + Duration::hours(8)), [(id, Reminder::End)]);
    assert!(list.take_due(t + Duration::hours(8)).is_empty());
    list.set_done(id, true).unwrap();
    assert!(list.snooze(id, Reminder::End, t, 10).is_err());
    assert!(list.add(details("  ")).is_err());
}

#[test]
fn shelf_multiselect_cancel_and_remove_preserve_file() {
    let dir = TestDir::new();
    let file = dir.0.join("bai.txt");
    fs::write(&file, "bài tập").unwrap();
    let store = dir.0.join("shelf.json");
    let mut shelf = Shelf::default();
    let a = shelf.add(ShelfContent::File(file.clone())).unwrap();
    let b = shelf.add(ShelfContent::Text("Tư liệu".into())).unwrap();
    assert!(shelf
        .add(ShelfContent::File("relative.txt".into()))
        .is_err());
    assert_eq!(
        shelf.drag_contents(&[b, a]).unwrap(),
        [
            &ShelfContent::Text("Tư liệu".into()),
            &ShelfContent::File(file.clone())
        ]
    );
    assert!(shelf.drag_contents(&[b, 999]).is_err());
    assert_eq!(shelf.items().len(), 2);
    shelf.save(&store).unwrap();
    let mut shelf = Shelf::load(&store).unwrap();
    shelf.remove(&[a, b]);
    shelf.save(&store).unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "bài tập");
    assert!(Shelf::load(&store).unwrap().items().is_empty());
}

#[test]
fn clipboard_limit_exclusion_recopies_and_independent_shelf() {
    let mut history = ClipboardHistory::default();
    let mut shelf = Shelf::default();
    let t = now();
    assert!(history.record(Source::Excluded, "excluded", t).is_none());
    assert!(history.record(Source::Notch, "own copy", t).is_none());
    history.paused = true;
    assert!(history.record(Source::External, "paused", t).is_none());
    history.paused = false;
    for i in 0..51 {
        history.record(Source::External, &i.to_string(), t);
    }
    assert_eq!(history.entries(t).len(), 50);
    assert!(history.entries(t).iter().all(|c| c.text != "0"));
    let id = history.entries(t)[49].id;
    assert_eq!(history.record(Source::External, "1", t), Some(id));
    assert_eq!(history.entries(t)[0].id, id);
    let card = history.add_to_shelf(id, t, &mut shelf).unwrap();
    history.clear();
    assert_eq!(
        shelf.drag_contents(&[card]).unwrap(),
        [&ShelfContent::Text("1".into())]
    );
}

#[test]
fn timed_retention_survives_pause_and_limits_bytes() {
    let t = now();
    let mut history = ClipboardHistory::default();
    history
        .set_retention(Some(Duration::minutes(15)), t)
        .unwrap();
    let id = history.record(Source::External, "A", t).unwrap();
    history.paused = true;
    assert!(history.text(id, t + Duration::minutes(15)).is_none());
    history.paused = false;
    for c in ['a', 'b', 'c', 'd', 'e'] {
        history.record(Source::External, &c.to_string().repeat(1024 * 1024), t);
    }
    assert_eq!(history.entries(t).len(), 4);
    assert!(history
        .record(Source::External, &"x".repeat(1024 * 1024 + 1), t)
        .is_none());
}

#[test]
fn encrypted_cache_round_trips_expires_and_can_be_forgotten() {
    let dir = TestDir::new();
    let path = dir.0.join("clips.dat");
    let mut history = ClipboardHistory::default();
    let t = now();
    let marker = "private-test-marker-8d2e";
    let id = history.record(Source::External, marker, t).unwrap();
    assert!(!path.exists());
    history.save_encrypted(&path, t).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert!(!bytes.windows(marker.len()).any(|b| b == marker.as_bytes()));
    let mut history = ClipboardHistory::load_encrypted(&path, Some(Duration::hours(1)), t).unwrap();
    assert_eq!(history.text(id, t), Some(marker));
    history
        .save_encrypted(&path, t + Duration::hours(1))
        .unwrap();
    assert!(!path.exists());
    fs::write(&path, b"broken").unwrap();
    assert!(ClipboardHistory::load_encrypted(&path, None, t).is_err());
    ClipboardHistory::forget_saved(&path).unwrap();
    assert!(!path.exists());
}

#[test]
fn quick_math_handles_precedence_locale_signs_and_trigger() {
    assert_eq!(evaluate("1+2*3="), Ok(Some(7.0)));
    assert_eq!(evaluate("−(2,5 + .5) × -4 ÷ 2 ="), Ok(Some(6.0)));
    assert_eq!(evaluate("1e2 - 6E+1 / 2="), Ok(Some(70.0)));
    assert_eq!(evaluate("1,5 +"), Ok(None));
    assert_eq!(evaluate("1 2 ="), Err(MathError::UnexpectedToken));
    assert_eq!(evaluate("1+ ="), Err(MathError::ExpectedOperand));
    assert_eq!(evaluate("1e + 5="), Err(MathError::InvalidNumber));
    assert_eq!(evaluate("(1 + 2="), Err(MathError::MissingParenthesis));
}

#[test]
fn quick_math_rejects_overflow_underflow_zero_divisor_and_depth() {
    assert_eq!(evaluate("4÷(3-3)="), Err(MathError::DivideByZero));
    for e in ["1e300*1e300=", "1e9999=", "1e-9999=", "1e-300 * 1e-300="] {
        assert_eq!(evaluate(e), Err(MathError::OutOfRange));
    }
    let expr = format!("{}1{}=", "(".repeat(33), ")".repeat(33));
    assert_eq!(evaluate(&expr), Err(MathError::TooComplex));
    assert_eq!(
        evaluate(&format!("{}1=", "+".repeat(4096))),
        Err(MathError::TooComplex)
    );
}
