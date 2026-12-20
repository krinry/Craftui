//! Embedded OS WebView (`wry`) runtime host for `WidgetKind::HtmlView` on desktop.
//!
//! Gated behind the `webview` feature (`Apache-2.0 OR MIT`). Syncs positioned `HtmlView`
//! [`PlatformViewPlacement`] bounds, loads URL/HTML sources, injects [`CRAFTUI_TAURI_IPC_SCRIPT`],
//! and routes `window.craftui.invoke` / `window.__TAURI__.core.invoke` calls through [`IpcRouter`].

use craftui_core::{
    CRAFTUI_TAURI_IPC_SCRIPT, CraftError, IpcRouter, PlatformViewId, PlatformViewKind,
    PlatformViewPlacement, Result,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use winit::window::Window;

/// Tracks active child `wry::WebView` instances attached to a single desktop `winit::Window`.
pub struct DesktopWebViewHost {
    views: HashMap<PlatformViewId, ManagedWebView>,
    router: Arc<Mutex<IpcRouter>>,
    pending_responses: Arc<Mutex<Vec<(PlatformViewId, String)>>>,
}

struct ManagedWebView {
    webview: wry::WebView,
    last_src: Option<String>,
    last_html: Option<String>,
}

impl DesktopWebViewHost {
    pub fn new(router: Arc<Mutex<IpcRouter>>) -> Self {
        Self {
            views: HashMap::new(),
            router,
            pending_responses: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn len(&self) -> usize {
        self.views.len()
    }

    pub fn is_empty(&self) -> bool {
        self.views.is_empty()
    }

    /// Synchronize native child WebViews with the per-frame placements collected by [`WidgetTree::paint`].
    pub fn sync_placements(
        &mut self,
        window: &Window,
        placements: &[PlatformViewPlacement],
    ) -> Result<()> {
        let mut seen = HashSet::new();
        for p in placements {
            if p.kind != PlatformViewKind::WebView {
                continue;
            }
            seen.insert(p.id);
            let bounds = wry::Rect {
                position: wry::dpi::Position::Logical(wry::dpi::LogicalPosition::new(
                    p.rect.x as f64,
                    p.rect.y as f64,
                )),
                size: wry::dpi::Size::Logical(wry::dpi::LogicalSize::new(
                    p.rect.width.max(1.0) as f64,
                    p.rect.height.max(1.0) as f64,
                )),
            };

            if let Some(entry) = self.views.get_mut(&p.id) {
                let _ = entry.webview.set_bounds(bounds);
                let _ = entry.webview.set_visible(p.visible);
                if p.src != entry.last_src {
                    if let Some(ref url) = p.src {
                        let _ = entry.webview.load_url(url);
                    }
                    entry.last_src = p.src.clone();
                } else if p.html != entry.last_html {
                    if let Some(ref html) = p.html {
                        let _ = entry.webview.load_html(html);
                    }
                    entry.last_html = p.html.clone();
                }
            } else {
                let router_clone = self.router.clone();
                let resp_queue = self.pending_responses.clone();
                let view_id = p.id;
                let mut builder = wry::WebViewBuilder::new()
                    .with_bounds(bounds)
                    .with_visible(p.visible)
                    .with_initialization_script(CRAFTUI_TAURI_IPC_SCRIPT)
                    .with_ipc_handler(move |req| {
                        let body = req.body();
                        if let Ok(router) = router_clone.lock() {
                            let res = router.handle_invoke_json(body);
                            if let Ok(mut q) = resp_queue.lock() {
                                q.push((view_id, res));
                            }
                        }
                    });
                if let Some(ref url) = p.src {
                    builder = builder.with_url(url);
                } else if let Some(ref html) = p.html {
                    builder = builder.with_html(html);
                }
                let webview = builder.build_as_child(window).map_err(|e| {
                    CraftError::Platform(format!("failed creating child wry WebView: {e}"))
                })?;
                self.views.insert(
                    p.id,
                    ManagedWebView {
                        webview,
                        last_src: p.src.clone(),
                        last_html: p.html.clone(),
                    },
                );
            }
        }
        self.views.retain(|id, _| seen.contains(id));
        Ok(())
    }

    /// Flush queued IPC JSON responses into their owning WebViews via `window.craftui.__on_response`.
    pub fn flush_responses(&self) {
        let items: Vec<(PlatformViewId, String)> = self
            .pending_responses
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        for (id, res_json) in items {
            let escaped = serde_json::to_string(&res_json).unwrap_or_else(|_| "\"{}\"".into());
            let _ = self.evaluate_script(id, &format!("window.craftui.__on_response({escaped});"));
        }
    }

    /// Evaluate JavaScript in a live child WebView (e.g. `window.craftui.__on_response(...)`).
    pub fn evaluate_script(&self, id: PlatformViewId, js: &str) -> Result<()> {
        let Some(entry) = self.views.get(&id) else {
            return Err(CraftError::Platform(format!(
                "no live WebView for PlatformViewId {:?}",
                id
            )));
        };
        entry
            .webview
            .evaluate_script(js)
            .map_err(|e| CraftError::Platform(format!("WebView evaluate_script failed: {e}")))
    }
}
