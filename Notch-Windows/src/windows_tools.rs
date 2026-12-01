use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};
use std::cell::RefCell;
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::{Control::*, Ocr::OcrEngine},
    Storage::Streams::DataWriter,
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "camelCase")]
pub enum Request {
    Widgets {
        command: WidgetAction,
    },
    Ocr {
        width: u32,
        height: u32,
        pixels: String,
    },
    Media,
    Control {
        session: u64,
        command: Control,
    },
    ChatWeb,
    Calculate {
        expression: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum WidgetAction {
    Read,
    ToggleTimer,
    ResetTimer {
        phase: notch_demo::widgets::Phase,
        minutes: u8,
    },
    Drink {
        ml: u32,
    },
    ResetWater,
    ToggleReminder,
}

fn widgets(command: WidgetAction) -> Result<Value, String> {
    use chrono::Local;
    use notch_demo::widgets::Widgets;
    let now = Local::now();
    let path =
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Thiếu LOCALAPPDATA")?)
            .join("NotchPreview")
            .join("widgets-v1.json");
    let mut w = Widgets::load(&path, now).map_err(|e| e.to_string())?;
    let tick = w.advance(now);
    let save = tick.changed || !matches!(command, WidgetAction::Read);
    match command {
        WidgetAction::Read => {}
        WidgetAction::ToggleTimer if tick.finished.is_none() => w.toggle_timer(now),
        WidgetAction::ToggleTimer => {}
        WidgetAction::ResetTimer { phase, minutes } => w.reset_timer(phase, minutes),
        WidgetAction::Drink { ml } if [250, 350, 500].contains(&ml) => w.add_water(ml, now),
        WidgetAction::Drink { .. } => return Err("Dung tích không hợp lệ".into()),
        WidgetAction::ResetWater => w.reset_water(),
        WidgetAction::ToggleReminder => w.toggle_reminders(now),
    }
    if save {
        w.save(&path).map_err(|e| e.to_string())?;
    }
    Ok(
        json!({"phase":w.phase(),"minutes":w.minutes(),"cycle":w.cycle(),"running":w.running(),
        "remaining":w.remaining(now),"today":w.today(),"goal":w.goal_ml(),"remind":w.reminders_enabled(),
        "alarm":w.next_alarm().map(|t|t.timestamp_millis()), "finished":tick.finished.map(|p|p.name()),
        "drinkReminder":tick.drink_reminder}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Control {
    Play,
    Pause,
    Next,
    Previous,
    Seek { ticks: i64 },
}

impl Request {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Widgets { .. } => "widgets",
            Self::Ocr { .. } => "ocr",
            Self::Media | Self::Control { .. } => "media",
            Self::ChatWeb => "chatWeb",
            Self::Calculate { .. } => "calculate",
        }
    }
}

type Session = GlobalSystemMediaTransportControlsSession;
pub struct WindowsTools {
    manager: RefCell<Option<GlobalSystemMediaTransportControlsSessionManager>>,
    sessions: RefCell<Vec<(u64, Session)>>,
    generation: std::cell::Cell<u64>,
}

impl WindowsTools {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            RoInitialize(RO_INIT_MULTITHREADED)?;
        }
        Ok(Self {
            manager: RefCell::default(),
            sessions: RefCell::new(Vec::new()),
            generation: 0.into(),
        })
    }
    pub fn handle(&self, request: Request) -> Result<Value, String> {
        match request {
            Request::Widgets { command } => widgets(command),
            Request::Calculate { expression } => {
                use notch_demo::quick_math::{evaluate, MathError};
                let (value, error) = match evaluate(&expression) {
                    Ok(value) => (value, None),
                    Err(error) => (
                        None,
                        Some(match error {
                            MathError::DivideByZero => "Không thể chia cho 0.",
                            MathError::OutOfRange => "Số vượt phạm vi tính toán.",
                            MathError::TooComplex => {
                                "Biểu thức quá dài hoặc có quá nhiều cấp ngoặc."
                            }
                            _ => "Kiểm tra lại số, dấu ngoặc và toán tử.",
                        }),
                    ),
                };
                Ok(json!({"expression":expression, "value":value, "error":error}))
            }
            Request::Ocr {
                width,
                height,
                pixels,
            } => {
                let max = OcrEngine::MaxImageDimension()
                    .map_err(|e| e.to_string())?
                    .min(1800);
                if width == 0 || height == 0 || width > max || height > max {
                    return Err("Kích thước ảnh ngoài giới hạn Windows OCR.".into());
                }
                let buf = STANDARD.decode(pixels).map_err(|e| e.to_string())?;
                if buf.len() != (width * height) as usize {
                    return Err("Ảnh chưa đầy đủ.".into());
                }
                read_image(width, height, &buf)
                    .map(|text| json!(text))
                    .map_err(|e| e.to_string())
            }
            Request::ChatWeb => std::process::Command::new("explorer.exe")
                .arg("https://chatgpt.com/")
                .spawn()
                .map(|_| Value::Null)
                .map_err(|e| e.to_string()),
            Request::Media => self.media().map_err(|e| e.to_string()),
            Request::Control { session, command } => {
                let sessions = self.sessions.borrow();
                let (_, target) = sessions
                    .iter()
                    .find(|(id, _)| *id == session)
                    .ok_or("Danh sách nguồn đã thay đổi. Hãy làm mới.")?;
                let result = match command {
                    Control::Play => target.TryPlayAsync(),
                    Control::Pause => target.TryPauseAsync(),
                    Control::Next => target.TrySkipNextAsync(),
                    Control::Previous => target.TrySkipPreviousAsync(),
                    Control::Seek { ticks } => target.TryChangePlaybackPositionAsync(ticks),
                }
                .and_then(|op| op.join())
                .map_err(|e| e.to_string())?;
                if !result {
                    return Err("Ứng dụng phát nhạc đã từ chối lệnh.".into());
                }
                drop(sessions);
                self.media().map_err(|e| e.to_string())
            }
        }
    }
    fn media(&self) -> windows::core::Result<Value> {
        let mut cached = self.manager.borrow_mut();
        let manager = match cached.as_ref() {
            Some(manager) => manager,
            None => cached
                .insert(GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?),
        };
        let sessions = manager.GetSessions()?;
        let mut handles = Vec::new();
        let mut view = Vec::new();
        for i in 0..sessions.Size()? {
            let session = sessions.GetAt(i)?;
            let Ok(info) = session.GetPlaybackInfo() else {
                continue;
            };
            let Ok(properties) = session
                .TryGetMediaPropertiesAsync()
                .and_then(|op| op.join())
            else {
                continue;
            };
            let controls = info.Controls()?;
            let id = self
                .sessions
                .borrow()
                .iter()
                .find(|(_, prior)| prior == &session)
                .map(|(id, _)| *id)
                .unwrap_or_else(|| {
                    let id = self.generation.get() + 1;
                    self.generation.set(id);
                    id
                });
            let timeline = session.GetTimelineProperties().ok();
            let start = timeline
                .as_ref()
                .and_then(|t| t.StartTime().ok())
                .map_or(0, |t| t.Duration);
            let seconds = |ticks: i64| ticks.saturating_sub(start) as f64 / 10_000_000.0;
            let duration = timeline
                .as_ref()
                .and_then(|t| t.EndTime().ok())
                .map(|t| seconds(t.Duration));
            let position = timeline
                .as_ref()
                .and_then(|t| t.Position().ok())
                .map(|t| seconds(t.Duration));
            let updated = timeline
                .as_ref()
                .and_then(|t| t.LastUpdatedTime().ok())
                .map(|t| t.UniversalTime / 10_000 - 11_644_473_600_000);
            view.push(json!({
                "id":id, "source":session.SourceAppUserModelId()?.to_string(),
                "title":properties.Title()?.to_string(), "artist":properties.Artist()?.to_string(),
                "album":properties.AlbumTitle().unwrap_or_default().to_string(),
                "duration":duration, "position":position, "updated":updated, "startTicks":start,
                "rate":info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0),
                "seek":controls.IsPlaybackPositionEnabled().unwrap_or(false),
                "playing":info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing,
                "play":controls.IsPlayEnabled()?, "pause":controls.IsPauseEnabled()?,
                "next":controls.IsNextEnabled()?, "previous":controls.IsPreviousEnabled()?,
            }));
            handles.push((id, session));
        }
        *self.sessions.borrow_mut() = handles;
        Ok(json!(view))
    }
}

impl Drop for WindowsTools {
    fn drop(&mut self) {
        self.manager.get_mut().take();
        self.sessions.get_mut().clear();
        unsafe {
            RoUninitialize();
        }
    }
}

fn read_image(width: u32, height: u32, pixels: &[u8]) -> windows::core::Result<String> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(pixels)?;
    let image = SoftwareBitmap::CreateCopyFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Gray8,
        width as i32,
        height as i32,
    )?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| {
        windows::core::Error::new(
            windows::core::HRESULT(0x80004005_u32 as i32),
            "Hãy cài gói OCR cho một ngôn ngữ trong cài đặt Windows.",
        )
    })?;
    let lines = engine.RecognizeAsync(&image)?.join()?.Lines()?;
    let mut text = Vec::new();
    for i in 0..lines.Size()? {
        text.push(lines.GetAt(i)?.Text()?.to_string());
    }
    Ok(text.join("\n"))
}
