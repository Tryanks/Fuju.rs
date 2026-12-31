//! Native child web views. The `webview` feature adds these methods to
//! [Ui] and [View]. A host owns one [WebViews] for the lifetime of its window.
//! Pages are native overlays and need an unclipped, axis-aligned rectangle.
use crate::{Addr, App, Cx, Gone, NodeId, Rect, Role, TextInput, Ui, View};
use std::{collections::HashMap, rc::Rc};
use winit::window::Window;
use wry::{WebView, WebViewBuilder};

/// Native callbacks enter the UI event queue. Treat page messages and
/// reported URLs as untrusted input, including messages from subframes.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WebEvent {
    Started(String),
    Finished(String),
    Title(String),
    Message {
        url: String,
        text: String,
    },
    /// An attempted popup, download or unsupported navigation.
    Blocked(String),
    /// Failure to create, position, or send a command to the engine.
    Error(String),
}

enum Command {
    Back,
    Forward,
    Reload,
    Message { target: String, text: String },
}

/// A weak, thread-safe command address. Commands run after the next UI flush.
/// [Gone] means the original node's scope has closed.
#[derive(Clone)]
pub struct WebViewHandle(Addr<Command>);

impl WebViewHandle {
    fn send(&self, command: Command) -> Result<(), Gone> {
        self.0.send(command).map_err(|_| Gone)
    }
    pub fn back(&self) -> Result<(), Gone> {
        self.send(Command::Back)
    }
    pub fn forward(&self) -> Result<(), Gone> {
        self.send(Command::Forward)
    }
    pub fn reload(&self) -> Result<(), Gone> {
        self.send(Command::Reload)
    }
    /// Sends a string using `window.postMessage`. Supply the destination
    /// origin explicitly. The page receives a standard `message` event.
    pub fn post_message(
        &self,
        target_origin: impl Into<String>,
        text: impl Into<String>,
    ) -> Result<(), Gone> {
        self.send(Command::Message {
            target: target_origin.into(),
            text: text.into(),
        })
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Source {
    Url(Rc<str>),
    Html(Rc<str>),
}

#[derive(Clone, Default)]
struct Listeners(Rc<Vec<Addr<WebEvent>>>);
impl Listeners {
    fn emit(&self, event: WebEvent) {
        for listener in &*self.0 {
            let _ = listener.send(event.clone());
        }
    }
}

pub(crate) struct Mount {
    source: Source,
    listeners: Listeners,
    handle: WebViewHandle,
    commands: Vec<Command>,
}

impl Ui<'_> {
    /// Navigates when the bound HTTP(S) URL changes. Use a size modifier
    /// or [View::grow] to give the page space.
    pub fn webview(&mut self, url: impl TextInput) -> View<'_> {
        self.webview_source(url, Source::Url)
    }

    /// Displays an HTML document. Updating the input replaces the document.
    pub fn webview_html(&mut self, html: impl TextInput) -> View<'_> {
        self.webview_source(html, Source::Html)
    }

    fn webview_source(&mut self, source: impl TextInput, make: fn(Rc<str>) -> Source) -> View<'_> {
        let view = self.add().role(Role::Document);
        let id = view.id;
        let weak = Rc::downgrade(&view.tree);
        let tx = view.rt.inbox(view.scope, move |_, command| {
            let Some(tree) = weak.upgrade() else { return };
            let mut tree = tree.borrow_mut();
            if let Some(mount) = tree.nodes.get_mut(id).and_then(|n| n.webview.as_mut()) {
                mount.commands.push(command);
                tree.change(id, false);
            }
        });
        view.tree.borrow_mut().nodes[id].webview = Some(Mount {
            source: Source::Url("about:blank".into()),
            listeners: Listeners::default(),
            handle: WebViewHandle(tx),
            commands: Vec::new(),
        });
        let tree = view.tree.clone();
        view.rt.bind_text(view.scope, source, move |value| {
            let mut tree = tree.borrow_mut();
            if let Some(mount) = tree.nodes.get_mut(id).and_then(|n| n.webview.as_mut()) {
                let next = make(value.into());
                if next != mount.source {
                    mount.source = next;
                    tree.change(id, false);
                }
            }
        });
        view
    }
}

impl View<'_> {
    /// Subscribes to page events. Registering the first listener also enables
    /// the page's `window.ipc.postMessage(string)` bridge.
    pub fn on_web_event(self, receive: impl FnMut(&mut Cx, WebEvent) + 'static) -> Self {
        let tx = self.rt.inbox(self.scope, receive);
        let mut tree = self.tree.borrow_mut();
        let mount = tree.nodes[self.id]
            .webview
            .as_mut()
            .expect("expected a web view");
        Rc::make_mut(&mut mount.listeners.0).push(tx);
        drop(tree);
        self
    }

    pub fn webview_handle(&self) -> WebViewHandle {
        self.tree.borrow().nodes[self.id]
            .webview
            .as_ref()
            .expect("expected a web view")
            .handle
            .clone()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    scale: f32,
}

impl Bounds {
    fn new(bounds: Rect, scale: f32) -> Self {
        // Child surfaces are rasterized by the OS. Snap the edges separately
        // so two adjacent rectangles have exactly one common boundary.
        Self {
            left: (bounds.x * scale).round() as i32,
            top: (bounds.y * scale).round() as i32,
            right: (bounds.right() * scale).round() as i32,
            bottom: (bounds.bottom() * scale).round() as i32,
            scale,
        }
    }

    fn native(self) -> wry::Rect {
        use wry::dpi::{PhysicalPosition, PhysicalSize};
        wry::Rect {
            position: PhysicalPosition::new(self.left, self.top).into(),
            size: PhysicalSize::new(
                self.right.abs_diff(self.left),
                self.bottom.abs_diff(self.top),
            )
            .into(),
        }
    }

    #[cfg(target_vendor = "apple")]
    fn place(self, page: &WebView) -> Result<(), String> {
        // Wry rounds macOS sizes to whole points and its iOS set_bounds
        // is a no-op. Position WKWebView directly in parent coordinates.
        #[cfg(target_os = "ios")]
        use wry::WebViewExtIOS;
        #[cfg(target_os = "macos")]
        use wry::WebViewExtMacOS;
        let view = page.webview();
        let scale = f64::from(self.scale);
        let mut frame = view.frame();
        frame.origin.x = f64::from(self.left) / scale;
        frame.origin.y = f64::from(self.top) / scale;
        frame.size.width = f64::from(self.right - self.left) / scale;
        frame.size.height = f64::from(self.bottom - self.top) / scale;
        #[cfg(target_os = "macos")]
        // SAFETY: sync runs on the AppKit thread with the parent window
        // borrowed and its content view alive until after the child is dropped.
        if let Some(parent) = unsafe { view.superview() }
            && !parent.isFlipped()
        {
            frame.origin.y = parent.bounds().size.height - f64::from(self.bottom) / scale;
        }
        #[cfg(target_os = "ios")]
        {
            let mut mask = view.autoresizingMask();
            mask.0 = 0;
            view.setAutoresizingMask(mask);
        }
        view.setFrame(frame);
        Ok(())
    }

    #[cfg(not(target_vendor = "apple"))]
    fn place(self, page: &WebView) -> Result<(), String> {
        page.set_bounds(self.native()).map_err(|e| e.to_string())
    }
}

struct Request {
    id: NodeId,
    source: Source,
    listeners: Listeners,
    bounds: Option<Bounds>,
    commands: Vec<Command>,
}

/// Snapshot everything before calling Wry. Native dispatch may pump a
/// platform message loop and must never share a borrow of the mounted tree.
fn requests(app: &App) -> Vec<Request> {
    let mut tree = app.tree.borrow_mut();
    let tree = &mut *tree;
    let mut result = Vec::new();
    // Popups are placed last. The native child sits above everything drawn
    // by the renderer, so restrict it to the topmost popup's subtree.
    let first = tree
        .order
        .iter()
        .rposition(|id| tree.nodes[*id].overlay.is_some())
        .unwrap_or(0);
    for (id, n) in tree.nodes.iter_mut() {
        let Some(mount) = n.webview.as_mut() else {
            continue;
        };
        let b = Bounds::new(n.bounds, app.scale());
        let visible = n.effective_enabled
            && n.effective_opacity == 1.
            && !n.viewport.is_empty()
            && b.right > b.left
            && b.bottom > b.top
            && n.world.b == 0.
            && n.world.c == 0.
            && n.world.a > 0.
            && n.world.d > 0.
            && n.clips.iter().all(|shape| {
                let r = n.bounds;
                let right = r.right().next_down();
                let bottom = r.bottom().next_down();
                [
                    r.origin(),
                    crate::Point::new(right, r.y),
                    crate::Point::new(r.x, bottom),
                    crate::Point::new(right, bottom),
                ]
                .into_iter()
                .all(|p| shape.contains(p))
            })
            && b == Bounds::new(n.viewport, app.scale())
            && tree.order[first..].contains(&id);
        result.push(Request {
            id,
            source: mount.source.clone(),
            listeners: mount.listeners.clone(),
            bounds: visible.then_some(b),
            commands: std::mem::take(&mut mount.commands),
        });
    }
    result
}

fn navigable(url: &str) -> bool {
    if url == "about:blank" {
        return true;
    }
    url.parse::<wry::http::Uri>().is_ok_and(|uri| {
        matches!(uri.scheme_str(), Some("https" | "http"))
            && uri.host().is_some_and(|host| !host.is_empty())
    })
}

struct Page {
    engine: WebView,
    source: Source,
    bounds: Option<Bounds>,
}

impl Page {
    fn open(
        window: &Window,
        bounds: Bounds,
        source: &Source,
        events: &Listeners,
    ) -> Result<Self, String> {
        prepare(window)?;
        let navigation = events.clone();
        let popup = events.clone();
        let download = events.clone();
        let mut builder = WebViewBuilder::new()
            .with_visible(false)
            .with_focused(false)
            .with_devtools(false)
            .with_bounds(bounds.native())
            .with_navigation_handler(move |url| {
                if navigable(&url) {
                    return true;
                }
                navigation.emit(WebEvent::Blocked(url));
                false
            })
            .with_new_window_req_handler(move |url, _| {
                popup.emit(WebEvent::Blocked(url));
                wry::NewWindowResponse::Deny
            })
            .with_download_started_handler(move |url, _| {
                download.emit(WebEvent::Blocked(url));
                false
            });
        if !events.0.is_empty() {
            let title = events.clone();
            let load = events.clone();
            let message = events.clone();
            builder = builder
                .with_document_title_changed_handler(move |s| title.emit(WebEvent::Title(s)))
                .with_on_page_load_handler(move |event, url| {
                    load.emit(match event {
                        wry::PageLoadEvent::Started => WebEvent::Started(url),
                        wry::PageLoadEvent::Finished => WebEvent::Finished(url),
                    })
                })
                .with_ipc_handler(move |request| {
                    message.emit(WebEvent::Message {
                        url: request.uri().to_string(),
                        text: request.into_body(),
                    })
                });
        }
        builder = match source {
            Source::Url(url) => builder.with_url(url.as_ref()),
            Source::Html(html) => builder.with_html(html.as_ref()),
        };
        let engine = builder.build_as_child(window).map_err(|e| e.to_string())?;
        Ok(Self {
            engine,
            source: source.clone(),
            bounds: None,
        })
    }

    fn show(&mut self, bounds: Option<Bounds>) -> Result<(), String> {
        if self.bounds == bounds {
            return Ok(());
        }
        if let Some(b) = bounds {
            b.place(&self.engine)?;
            if self.bounds.is_none() {
                self.engine.set_visible(true).map_err(|e| e.to_string())?
            }
        } else {
            self.engine.set_visible(false).map_err(|e| e.to_string())?;
            let _ = self.engine.focus_parent();
        }
        self.bounds = bounds;
        Ok(())
    }

    fn navigate(&mut self, source: &Source) -> Result<(), String> {
        if self.source != *source {
            match source {
                Source::Url(url) => self.engine.load_url(url),
                Source::Html(html) => self.engine.load_html(html),
            }
            .map_err(|e| e.to_string())?;
            self.source = source.clone();
        }
        Ok(())
    }

    fn command(&self, command: Command) -> Result<(), String> {
        match command {
            Command::Back => self.engine.evaluate_script("history.back()"),
            Command::Forward => self.engine.evaluate_script("history.forward()"),
            Command::Reload => self.engine.reload(),
            Command::Message { target, text } => {
                let js = format!(
                    "window.postMessage({}, {})",
                    serde_json::Value::String(text),
                    serde_json::Value::String(target)
                );
                self.engine.evaluate_script(&js)
            }
        }
        .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "linux")]
fn prepare(window: &Window) -> Result<(), String> {
    use gtk::prelude::DisplayExtManual;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let raw = window.window_handle().map_err(|e| e.to_string())?.as_raw();
    if !matches!(raw, RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_)) {
        return Err("WebKitGTK child views need an X11 window".into());
    }
    if !gtk::is_initialized() {
        gtk::gdk::set_allowed_backends("x11");
        gtk::init().map_err(|e| e.to_string())?;
    }
    if !gtk::is_initialized_main_thread()
        || !gtk::gdk::Display::default().is_some_and(|d| d.backend().is_x11())
    {
        return Err("WebKitGTK needs a GTK X11 display on the UI thread".into());
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn prepare(_: &Window) -> Result<(), String> {
    if cfg!(target_os = "android") {
        return Err("NativeActivity cannot host a Wry child web view".into());
    }
    Ok(())
}

/// Per-window native page owner. Drop this before destroying its window.
/// The built-in host manages these calls automatically.
#[derive(Default)]
pub struct WebViews {
    pages: HashMap<NodeId, Page>,
    failed: HashMap<NodeId, Source>,
}

impl WebViews {
    /// Synchronizes the engines to the last layout, after painting.
    pub fn sync(&mut self, window: &Window, app: &App) -> Result<(), String> {
        let mounts = requests(app);
        self.pages
            .retain(|id, _| mounts.iter().any(|r| r.id == *id));
        self.failed
            .retain(|id, old| mounts.iter().any(|r| r.id == *id && r.source == *old));
        for mut req in mounts {
            if self.failed.contains_key(&req.id) {
                continue;
            }
            if let Err(error) = self.apply(window, &mut req) {
                self.pages.remove(&req.id);
                self.failed.insert(req.id, req.source);
                if req.listeners.0.is_empty() {
                    return Err(error);
                }
                req.listeners.emit(WebEvent::Error(error));
            }
        }
        Ok(())
    }

    fn apply(&mut self, window: &Window, req: &mut Request) -> Result<(), String> {
        if let Source::Url(url) = &req.source
            && !navigable(url)
        {
            self.pages.remove(&req.id);
            self.failed.insert(req.id, req.source.clone());
            req.listeners.emit(WebEvent::Blocked(url.to_string()));
            return Ok(());
        }
        let page = match self.pages.entry(req.id) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let Some(bounds) = req.bounds else {
                    return Ok(());
                };
                entry.insert(Page::open(window, bounds, &req.source, &req.listeners)?)
            }
        };
        if req.bounds.is_none() {
            page.show(None)?
        }
        page.navigate(&req.source)?;
        page.show(req.bounds)?;
        for command in req.commands.drain(..) {
            if let Err(error) = page.command(command) {
                req.listeners.emit(WebEvent::Error(error))
            }
        }
        Ok(())
    }

    /// Closes all pages, e.g. on window teardown.
    pub fn clear(&mut self) {
        self.pages.clear();
        self.failed.clear();
    }

    /// Drives the GTK loop on Linux. When true, arrange another wakeup.
    #[cfg(target_os = "linux")]
    pub fn pump(&mut self) -> bool {
        if self.pages.is_empty() {
            return false;
        }
        for _ in 0..64 {
            if !gtk::events_pending() {
                break;
            }
            gtk::main_iteration_do(false);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Point, Size};
    use std::cell::RefCell;

    #[test]
    fn native_children_follow_rendered_edges_and_ancestor_visibility() {
        let mut visible = None;
        let mut app = App::new(|ui| {
            let shown = ui.state(true);
            visible = Some(shown);
            ui.column(|ui| {
                ui.webview_html("<p>Page</p>").size(99.7, 58.5);
            })
            .position(Point::new(20.31, 6.7))
            .visible(shown);
        });
        app.resize(Size::new(150., 80.), 2.);
        app.flush();
        let b = requests(&app)[0].bounds.unwrap();
        assert_eq!((b.left, b.top, b.right, b.bottom), (41, 13, 240, 130));
        app.update(|cx| {
            visible.unwrap().set(cx, false);
        });
        assert!(requests(&app)[0].bounds.is_none());
        app.update(|cx| {
            visible.unwrap().set(cx, true);
        });
        app.resize(Size::new(100., 80.), 2.);
        app.flush();
        assert!(requests(&app)[0].bounds.is_none());
    }

    #[test]
    fn a_modal_popup_hides_the_page_behind_it_without_hiding_its_own() {
        let mut modal = None;
        let mut app = App::new(|ui| {
            let open = ui.state(false);
            modal = Some(open);
            ui.webview_html("base").grow().test_id("base");
            ui.popup(open, None, |ui| {
                ui.webview_html("popup").size(80., 60.).test_id("popup");
            });
        });
        app.flush();
        let base = app.find("base").unwrap();
        assert!(requests(&app)[0].bounds.is_some());
        app.update(|cx| {
            modal.unwrap().set(cx, true);
        });
        let popup = app.find("popup").unwrap();
        let mounts = requests(&app);
        assert!(mounts.iter().any(|p| p.id == base && p.bounds.is_none()));
        assert!(mounts.iter().any(|p| p.id == popup && p.bounds.is_some()));
        app.update(|cx| {
            modal.unwrap().set(cx, false);
        });
        assert!(requests(&app)[0].bounds.is_some());
    }

    #[test]
    fn late_commands_and_page_callbacks_do_not_reach_a_replacement() {
        let mut shown = None;
        let handle = Rc::new(RefCell::new(None));
        let received = Rc::new(RefCell::new(Vec::new()));
        let mut app = App::new(|ui| {
            let visible = ui.state(true);
            shown = Some(visible);
            let handle = handle.clone();
            let received = received.clone();
            ui.show(visible, move |ui| {
                let received = received.clone();
                let page = ui
                    .webview("https://example.org")
                    .grow()
                    .on_web_event(move |_, event| received.borrow_mut().push(event));
                *handle.borrow_mut() = Some(page.webview_handle());
            });
        });
        app.flush();
        let old = handle.borrow().clone().unwrap();
        let events = requests(&app).remove(0).listeners;
        events.emit(WebEvent::Title("original".into()));
        old.reload().unwrap();
        app.flush();
        assert_eq!(requests(&app)[0].commands.len(), 1);
        app.update(|cx| {
            shown.unwrap().set(cx, false);
        });
        app.update(|cx| {
            shown.unwrap().set(cx, true);
        });
        events.emit(WebEvent::Title("stale".into()));
        assert_eq!(old.reload(), Err(Gone));
        app.flush();
        assert!(requests(&app)[0].commands.is_empty());
        assert_eq!(*received.borrow(), [WebEvent::Title("original".into())]);
    }
}
