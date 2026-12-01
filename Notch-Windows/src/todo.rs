use crate::storage;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::{io, path::Path};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskDetails {
    pub title: String,
    pub color_rgb: Option<u32>,
    pub start: Option<DateTime<Utc>>,
    pub end: Option<DateTime<Utc>>,
}

impl TaskDetails {
    fn validate(&self) -> Result<(), &'static str> {
        if self.title.trim().is_empty() {
            return Err("Tên việc đang trống");
        }
        if self.color_rgb.is_some_and(|rgb| rgb > 0xffffff) {
            return Err("Màu RGB không hợp lệ");
        }
        if self.start.zip(self.end).is_some_and(|(s, e)| s > e) {
            return Err("Giờ kết thúc trước giờ bắt đầu");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub details: TaskDetails,
    pub done: bool,
    start_alarm: Option<DateTime<Utc>>,
    end_alarm: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reminder {
    Start,
    End,
}

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct TodoList {
    last_id: u64,
    tasks: Vec<Task>,
}

impl TodoList {
    pub fn load(path: &Path) -> io::Result<Self> {
        storage::read_json(path)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        storage::save_json(path, self)
    }
    pub fn tasks(&self) -> &[Task] {
        &self.tasks
    }
    /// A sorted view; manual order survives switching views.
    pub fn by_time(&self) -> Vec<&Task> {
        let mut tasks: Vec<_> = self.tasks.iter().collect();
        tasks.sort_by_key(|t| {
            let time = t.details.start.or(t.details.end);
            (time.is_none(), time)
        });
        tasks
    }
    pub fn add(&mut self, details: TaskDetails) -> Result<u64, &'static str> {
        details.validate()?;
        self.last_id = self.last_id.checked_add(1).ok_or("Đã hết mã việc")?;
        self.tasks.push(Task {
            id: self.last_id,
            start_alarm: details.start,
            end_alarm: details.end,
            details,
            done: false,
        });
        Ok(self.last_id)
    }
    fn get_mut(&mut self, id: u64) -> Result<&mut Task, &'static str> {
        self.tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or("Không tìm thấy việc")
    }
    pub fn edit(&mut self, id: u64, details: TaskDetails) -> Result<(), &'static str> {
        details.validate()?;
        let task = self.get_mut(id)?;
        if task.details.start != details.start {
            task.start_alarm = details.start;
        }
        if task.details.end != details.end {
            task.end_alarm = details.end;
        }
        task.details = details;
        Ok(())
    }
    pub fn set_done(&mut self, id: u64, done: bool) -> Result<(), &'static str> {
        self.get_mut(id)?.done = done;
        Ok(())
    }
    pub fn remove(&mut self, id: u64) {
        self.tasks.retain(|t| t.id != id);
    }
    pub fn move_to(&mut self, id: u64, index: usize) -> Result<(), &'static str> {
        let from = self
            .tasks
            .iter()
            .position(|t| t.id == id)
            .ok_or("Không tìm thấy việc")?;
        if index >= self.tasks.len() {
            return Err("Vị trí không hợp lệ");
        }
        let task = self.tasks.remove(from);
        self.tasks.insert(index, task);
        Ok(())
    }
    pub fn next_alarm(&self) -> Option<DateTime<Utc>> {
        self.tasks
            .iter()
            .filter(|t| !t.done)
            .flat_map(|t| [t.start_alarm, t.end_alarm])
            .flatten()
            .min()
    }
    /// Consume due alarms once. If both are overdue after sleep, show only the end.
    pub fn take_due(&mut self, now: DateTime<Utc>) -> Vec<(u64, Reminder)> {
        let mut due = Vec::new();
        for t in self.tasks.iter_mut().filter(|t| !t.done) {
            if t.end_alarm.is_some_and(|when| when <= now) {
                t.end_alarm = None;
                t.start_alarm = None;
                due.push((t.id, Reminder::End));
            } else if t.start_alarm.is_some_and(|when| when <= now) {
                t.start_alarm = None;
                due.push((t.id, Reminder::Start));
            }
        }
        due
    }
    pub fn snooze(
        &mut self,
        id: u64,
        kind: Reminder,
        now: DateTime<Utc>,
        minutes: u8,
    ) -> Result<(), &'static str> {
        if ![5, 10, 15].contains(&minutes) {
            return Err("Chọn 5, 10 hoặc 15 phút");
        }
        let t = self.get_mut(id)?;
        if t.done {
            return Err("Việc đã hoàn tất");
        }
        let when = now
            .checked_add_signed(Duration::minutes(i64::from(minutes)))
            .ok_or("Thời gian quá lớn")?;
        match kind {
            Reminder::Start
                if t.details.start.is_some() && t.details.end.is_none_or(|end| now < end) =>
            {
                t.start_alarm = Some(when)
            }
            Reminder::End if t.details.end.is_some() => t.end_alarm = Some(when),
            _ => return Err("Mốc nhắc không còn áp dụng"),
        };
        Ok(())
    }
}
