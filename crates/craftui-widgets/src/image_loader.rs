//! Bounded LRU texture cache & async URI image loader state (`GAP-REND-04`).

use craftui_render::TextureHandle;
use std::collections::{HashMap, VecDeque};

/// Load state for an URI-backed `Image` widget.
#[derive(Debug, Clone)]
pub enum ImageLoadState {
    Loading,
    Ready(TextureHandle),
    Error(String),
}

/// Bounded LRU memory cache of decoded [`TextureHandle`]s keyed by image URI.
#[derive(Debug)]
pub struct ImageCache {
    capacity: usize,
    entries: HashMap<String, ImageLoadState>,
    order: VecDeque<String>,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(64)
    }
}

impl ImageCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(4),
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub fn get(&mut self, uri: &str) -> Option<&ImageLoadState> {
        if self.entries.contains_key(uri) {
            self.order.retain(|k| k != uri);
            self.order.push_back(uri.to_string());
        }
        self.entries.get(uri)
    }

    pub fn insert(&mut self, uri: impl Into<String>, state: ImageLoadState) {
        let key = uri.into();
        self.order.retain(|k| k != &key);
        self.order.push_back(key.clone());
        self.entries.insert(key, state);
        while self.entries.len() > self.capacity {
            if let Some(evicted) = self.order.pop_front() {
                self.entries.remove(&evicted);
            } else {
                break;
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
