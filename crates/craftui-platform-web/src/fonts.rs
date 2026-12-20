//! Lazy web font registry & asynchronous fetch loader (`GAP-REND-06`).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// Tracks registered fallback font URLs (Devanagari, Arabic, CJK, Emoji) and loaded font state
/// on WebAssembly without bloating the initial WASM bundle.
#[derive(Clone, Debug, Default)]
pub struct WebFontLoader {
    urls: Arc<Mutex<HashMap<String, String>>>,
    loaded: Arc<Mutex<HashSet<String>>>,
    in_flight: Arc<Mutex<HashSet<String>>>,
}

impl WebFontLoader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a lazy font URL keyed by script/family name (e.g. `"devanagari"`, `"emoji"`).
    pub fn register_font_url(&self, key: impl Into<String>, url: impl Into<String>) {
        if let Ok(mut g) = self.urls.lock() {
            g.insert(key.into(), url.into());
        }
    }

    pub fn url_for(&self, key: &str) -> Option<String> {
        self.urls.lock().ok().and_then(|g| g.get(key).cloned())
    }

    pub fn is_loaded(&self, key: &str) -> bool {
        self.loaded.lock().ok().is_some_and(|g| g.contains(key))
    }

    pub fn mark_loaded(&self, key: &str) {
        if let Ok(mut f) = self.in_flight.lock() {
            f.remove(key);
        }
        if let Ok(mut l) = self.loaded.lock() {
            l.insert(key.to_string());
        }
    }

    /// Begin fetching a registered font asynchronously on `wasm32`, calling `on_bytes` once ready.
    #[cfg(target_arch = "wasm32")]
    pub fn fetch_font_async(&self, key: &str, on_bytes: impl FnOnce(Vec<u8>) + 'static) {
        let Some(url) = self.url_for(key) else {
            return;
        };
        if self.is_loaded(key) {
            return;
        }
        {
            let Ok(mut inflight) = self.in_flight.lock() else {
                return;
            };
            if !inflight.insert(key.to_string()) {
                return;
            }
        }
        let loader = self.clone();
        let key_owned = key.to_string();
        wasm_bindgen_futures::spawn_local(async move {
            use wasm_bindgen::JsCast;
            let Some(window) = web_sys::window() else {
                return;
            };
            let Ok(resp_val) =
                wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(&url)).await
            else {
                return;
            };
            let Ok(resp) = resp_val.dyn_into::<web_sys::Response>() else {
                return;
            };
            if !resp.ok() {
                return;
            }
            if let Ok(buf_prom) = resp.array_buffer()
                && let Ok(buf_val) = wasm_bindgen_futures::JsFuture::from(buf_prom).await
            {
                let bytes = js_sys::Uint8Array::new(&buf_val).to_vec();
                loader.mark_loaded(&key_owned);
                on_bytes(bytes);
                crate::runner::wasm_runner::request_all_frames();
            }
        });
    }
}
