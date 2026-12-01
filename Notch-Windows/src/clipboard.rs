//! Text history only. The Windows listener supplies origin and exclusion metadata.
use crate::{
    shelf::{Shelf, ShelfContent},
    storage,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path, ptr};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

const MAX_ITEMS: usize = 50;
const MAX_TEXT: usize = 1024 * 1024;
const MAX_BYTES: usize = 4 * MAX_TEXT;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    External,
    Notch,
    Excluded,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Clip {
    pub id: u64,
    pub text: String,
    pub copied_at: DateTime<Utc>,
}

#[derive(Default, Serialize, Deserialize)]
struct Items {
    last_id: u64,
    clips: Vec<Clip>,
}

#[derive(Default)]
pub struct ClipboardHistory {
    items: Items,
    pub paused: bool,
    keep_for: Option<Duration>,
}

impl ClipboardHistory {
    pub fn set_retention(
        &mut self,
        keep_for: Option<Duration>,
        now: DateTime<Utc>,
    ) -> Result<(), &'static str> {
        if keep_for.is_some_and(|age| age <= Duration::zero()) {
            return Err("Thời hạn phải dương");
        }
        self.keep_for = keep_for;
        self.prune(now);
        Ok(())
    }
    fn prune(&mut self, now: DateTime<Utc>) {
        if let Some(age) = self.keep_for {
            self.items
                .clips
                .retain(|clip| now.signed_duration_since(clip.copied_at) < age);
        }
        let mut bytes = 0;
        self.items.clips.truncate(MAX_ITEMS);
        self.items.clips.retain(|clip| {
            let len = clip.text.len();
            if len == 0 || len > MAX_TEXT || bytes + len > MAX_BYTES {
                return false;
            }
            bytes += len;
            true
        });
    }
    pub fn entries(&mut self, now: DateTime<Utc>) -> &[Clip] {
        self.prune(now);
        &self.items.clips
    }
    pub fn record(&mut self, source: Source, text: &str, now: DateTime<Utc>) -> Option<u64> {
        self.prune(now);
        if self.paused || source != Source::External || text.is_empty() || text.len() > MAX_TEXT {
            return None;
        }
        let clip = if let Some(pos) = self.items.clips.iter().position(|c| c.text == text) {
            let mut clip = self.items.clips.remove(pos);
            clip.copied_at = now;
            clip
        } else {
            self.items.last_id = self.items.last_id.checked_add(1)?;
            Clip {
                id: self.items.last_id,
                text: text.into(),
                copied_at: now,
            }
        };
        let id = clip.id;
        self.items.clips.insert(0, clip);
        self.prune(now);
        Some(id)
    }
    pub fn text(&mut self, id: u64, now: DateTime<Utc>) -> Option<&str> {
        self.entries(now)
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.text.as_str())
    }
    pub fn add_to_shelf(
        &mut self,
        id: u64,
        now: DateTime<Utc>,
        shelf: &mut Shelf,
    ) -> Result<u64, &'static str> {
        let text = self
            .text(id, now)
            .ok_or("Mục clipboard đã hết hạn hoặc đã xóa")?;
        shelf.add(ShelfContent::Text(text.into()))
    }
    pub fn remove(&mut self, id: u64) {
        self.items.clips.retain(|c| c.id != id);
    }
    pub fn clear(&mut self) {
        self.items.clips.clear();
    }

    /// Only call when the user explicitly enables disk history. Empty history drops the cache.
    pub fn save_encrypted(&mut self, path: &Path, now: DateTime<Utc>) -> io::Result<()> {
        self.prune(now);
        if self.items.clips.is_empty() {
            return Self::forget_saved(path);
        }
        let ciphertext = dpapi(&serde_json::to_vec(&self.items)?, true)?;
        storage::replace(path, &ciphertext)
    }
    pub fn load_encrypted(
        path: &Path,
        keep_for: Option<Duration>,
        now: DateTime<Utc>,
    ) -> io::Result<Self> {
        let mut history = Self::default();
        history
            .set_retention(keep_for, now)
            .map_err(io::Error::other)?;
        match fs::metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(history),
            Err(e) => return Err(e),
            Ok(m) if m.len() > 32 * 1024 * 1024 => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Lịch sử quá lớn",
                ))
            }
            Ok(_) => {}
        }
        let clear = dpapi(&fs::read(path)?, false)?;
        history.items = serde_json::from_slice(&clear)?;
        history.prune(now);
        Ok(history)
    }
    pub fn forget_saved(path: &Path) -> io::Result<()> {
        match fs::remove_file(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }
}

fn dpapi(bytes: &[u8], encrypt: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).map_err(io::Error::other)?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: DPAPI reads the input during this call and allocates the result with LocalAlloc.
    unsafe {
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        let ok = if encrypt {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                flags,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                flags,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = if output.cbData == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
        };
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}
