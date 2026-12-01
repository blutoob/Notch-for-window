use crate::storage;
use serde::{Deserialize, Serialize};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShelfContent {
    File(PathBuf),
    Text(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShelfItem {
    pub id: u64,
    pub content: ShelfContent,
}

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Shelf {
    last_id: u64,
    items: Vec<ShelfItem>,
}

impl Shelf {
    pub fn load(path: &Path) -> io::Result<Self> {
        storage::read_json(path)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        storage::save_json(path, self)
    }
    pub fn items(&self) -> &[ShelfItem] {
        &self.items
    }
    pub fn add(&mut self, content: ShelfContent) -> Result<u64, &'static str> {
        match &content {
            ShelfContent::File(path) if !path.is_absolute() => {
                return Err("Cần đường dẫn tuyệt đối")
            }
            ShelfContent::Text(text) if text.is_empty() => return Err("Thẻ chữ trống"),
            _ => {}
        }
        self.last_id = self.last_id.checked_add(1).ok_or("Đã hết mã mục")?;
        self.items.push(ShelfItem {
            id: self.last_id,
            content,
        });
        Ok(self.last_id)
    }
    /// Resolving a drag does not remove anything. A cancelled drop needs no rollback.
    pub fn drag_contents(&self, ids: &[u64]) -> Result<Vec<&ShelfContent>, &'static str> {
        ids.iter()
            .map(|id| {
                self.items
                    .iter()
                    .find(|i| i.id == *id)
                    .map(|i| &i.content)
                    .ok_or("Mục đã được gỡ")
            })
            .collect()
    }
    pub fn remove(&mut self, ids: &[u64]) {
        self.items.retain(|i| !ids.contains(&i.id));
    }
    pub fn clear(&mut self) {
        self.items.clear();
    }
}
