//! Shared local state for the Pomodoro and water pages and their Today widgets.
use chrono::{DateTime, Local, NaiveDate, Timelike};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Focus,
    ShortBreak,
    LongBreak,
}

impl Phase {
    pub fn name(self) -> &'static str {
        match self {
            Self::Focus => "Tập trung",
            Self::ShortBreak => "Nghỉ ngắn",
            Self::LongBreak => "Nghỉ dài",
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Focus => 0,
            Self::ShortBreak => 1,
            Self::LongBreak => 2,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
enum Timer {
    Ready,
    Running { until: DateTime<Local> },
    Paused { seconds: i64 },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Today {
    pub sessions: u32,
    pub focus_minutes: u32,
    pub water_ml: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Widgets {
    phase: Phase,
    #[serde(default = "default_minutes")]
    minutes: [u8; 3],
    timer: Timer,
    completed_in_cycle: u8,
    date: NaiveDate,
    today: Today,
    goal_ml: u32,
    remind_at: Option<DateTime<Local>>,
}
fn default_minutes() -> [u8; 3] {
    [25, 5, 15]
}

#[derive(Default)]
pub struct Update {
    pub changed: bool,
    pub finished: Option<Phase>,
    pub drink_reminder: bool,
}

impl Widgets {
    pub fn new(now: DateTime<Local>) -> Self {
        Self {
            phase: Phase::Focus,
            minutes: default_minutes(),
            timer: Timer::Ready,
            completed_in_cycle: 0,
            date: now.date_naive(),
            today: Today::default(),
            goal_ml: 1500,
            remind_at: None,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn today(&self) -> &Today {
        &self.today
    }
    pub fn goal_ml(&self) -> u32 {
        self.goal_ml
    }
    pub fn reminders_enabled(&self) -> bool {
        self.remind_at.is_some()
    }
    pub fn running(&self) -> bool {
        matches!(self.timer, Timer::Running { .. })
    }
    pub fn paused(&self) -> bool {
        matches!(self.timer, Timer::Paused { .. })
    }
    pub fn minutes(&self) -> [u8; 3] {
        self.minutes
    }
    pub fn cycle(&self) -> u8 {
        self.completed_in_cycle + 1
    }
    pub fn reset_timer(&mut self, phase: Phase, minutes: u8) {
        self.phase = phase;
        self.minutes[phase.index()] = minutes.clamp(1, 90);
        self.timer = Timer::Ready;
    }

    pub fn remaining(&self, now: DateTime<Local>) -> i64 {
        match self.timer {
            Timer::Ready => i64::from(self.minutes[self.phase.index()]) * 60,
            Timer::Paused { seconds } => seconds,
            Timer::Running { until } => ((until - now).num_milliseconds().max(0) + 999) / 1000,
        }
    }

    /// Reconcile the clock on wake, startup and before handling a command.
    pub fn advance(&mut self, now: DateTime<Local>) -> Update {
        let mut update = Update::default();
        if self.date != now.date_naive() {
            self.date = now.date_naive();
            self.today = Today::default();
            update.changed = true;
        }
        if let Timer::Running { until } = self.timer {
            if now >= until {
                update.finished = Some(self.phase);
                update.changed = true;
                self.timer = Timer::Ready;
                self.phase = match self.phase {
                    Phase::Focus => {
                        if until.date_naive() == self.date {
                            self.today.sessions = self.today.sessions.saturating_add(1);
                            self.today.focus_minutes = self
                                .today
                                .focus_minutes
                                .saturating_add(self.minutes[0].into());
                        }
                        self.completed_in_cycle = (self.completed_in_cycle % 4 + 1) % 4;
                        if self.completed_in_cycle == 0 {
                            Phase::LongBreak
                        } else {
                            Phase::ShortBreak
                        }
                    }
                    _ => Phase::Focus,
                };
            }
        }
        if self.remind_at.is_some_and(|due| now >= due) {
            update.drink_reminder =
                (8..21).contains(&now.hour()) && self.today.water_ml < self.goal_ml;
            self.remind_at = Some(now + chrono::Duration::hours(1));
            update.changed = true;
        }
        update
    }

    pub fn toggle_timer(&mut self, now: DateTime<Local>) {
        self.advance(now);
        let seconds = self.remaining(now);
        self.timer = if self.running() {
            Timer::Paused { seconds }
        } else {
            Timer::Running {
                until: now + chrono::Duration::seconds(seconds),
            }
        };
    }

    pub fn drink(&mut self, now: DateTime<Local>) {
        self.add_water(250, now);
    }
    pub fn reset_water(&mut self) {
        self.today.water_ml = 0;
    }
    pub fn add_water(&mut self, ml: u32, now: DateTime<Local>) {
        self.advance(now);
        self.today.water_ml = self.today.water_ml.saturating_add(ml);
        if self.reminders_enabled() {
            self.remind_at = Some(now + chrono::Duration::hours(1));
        }
    }

    pub fn set_goal(&mut self, ml: u32) -> bool {
        if ![1500, 2000, 2500, 3000].contains(&ml) {
            return false;
        }
        self.goal_ml = ml;
        true
    }

    pub fn toggle_reminders(&mut self, now: DateTime<Local>) {
        self.remind_at = if self.reminders_enabled() {
            None
        } else {
            Some(now + chrono::Duration::hours(1))
        };
    }

    pub fn next_alarm(&self) -> Option<DateTime<Local>> {
        let timer = match self.timer {
            Timer::Running { until } => Some(until),
            _ => None,
        };
        timer.into_iter().chain(self.remind_at).min()
    }

    pub fn load(path: &Path, now: DateTime<Local>) -> io::Result<Self> {
        match fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::new(now)),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temp, serde_json::to_vec(self)?)?;
        fs::rename(temp, path)
    }
}
