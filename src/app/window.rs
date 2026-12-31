//! Environment supplied by a window, including a browser window or a custom host.
use super::*;
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ColorScheme {
    #[default]
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub colors: ColorScheme,
    pub high_contrast: bool,
    pub reduce_motion: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowInfo {
    pub size: Size,
    pub scale: f32,
    /// Safe area and on-screen keyboard insets both start at the window edges.
    pub safe_area: Edges,
    pub keyboard: Edges,
    pub preferences: Preferences,
    pub focused: bool,
    pub fullscreen: bool,
    pub maximized: bool,
    pub occluded: bool,
    pub suspended: bool,
}
impl Default for WindowInfo {
    fn default() -> Self {
        Self {
            size: Size::new(800., 600.),
            scale: 1.,
            safe_area: Edges::ZERO,
            keyboard: Edges::ZERO,
            preferences: Preferences::default(),
            focused: true,
            fullscreen: false,
            maximized: false,
            occluded: false,
            suspended: false,
        }
    }
}
impl WindowInfo {
    pub fn visual_viewport(self) -> Rect {
        let a = self.safe_area;
        let b = self.keyboard;
        let left = a.left.max(b.left).max(0.).min(self.size.width);
        let top = a.top.max(b.top).max(0.).min(self.size.height);
        Rect::new(
            left,
            top,
            (self.size.width - left - a.right.max(b.right).max(0.)).max(0.),
            (self.size.height - top - a.bottom.max(b.bottom).max(0.)).max(0.),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseDecision {
    Allow,
    KeepOpen,
}

type Check = Box<dyn FnMut(&mut Cx) -> CloseDecision>;
type Guards = Vec<(ScopeId, Rc<RefCell<Check>>)>;

/// Requests are executed after UI borrows end. A custom host drains them
/// with App::take_window_requests.
pub enum WindowRequest {
    Title(String),
    Fullscreen(bool),
    Focus,
    Redraw,
    /// Ask each live guard. Kept distinct from an already confirmed close.
    RequestClose,
    Close,
    /// A host-specific operation with owned arguments.
    Host(Box<dyn std::any::Any>),
}

/// A weak, UI-thread-local address for the containing window.
#[derive(Clone, Copy)]
pub struct WindowHandle {
    info: State<WindowInfo>,
    language: State<String>,
    requests: State<Vec<ui::Request>>,
}
impl WindowHandle {
    pub(crate) fn new(rt: &mut Runtime, requests: State<Vec<ui::Request>>) -> Self {
        let root = rt.root();
        Self {
            info: rt.state(root, WindowInfo::default()),
            language: rt.state(root, String::new()),
            requests,
        }
    }
    pub fn info(self) -> Read<WindowInfo> {
        self.info.read()
    }
    pub fn language(self) -> Read<String> {
        self.language.read()
    }
    pub fn request(self, cx: &mut Cx, request: WindowRequest) {
        self.requests
            .update(cx, |q| q.push(ui::Request::Window(request)));
    }
    pub fn title(self, cx: &mut Cx, title: impl Into<String>) {
        self.request(cx, WindowRequest::Title(title.into()));
    }
    pub fn fullscreen(self, cx: &mut Cx, enabled: bool) {
        self.request(cx, WindowRequest::Fullscreen(enabled));
    }
    pub fn request_close(self, cx: &mut Cx) {
        self.request(cx, WindowRequest::RequestClose);
    }
    /// Close after confirmation without asking the same guards again.
    pub fn close(self, cx: &mut Cx) {
        self.request(cx, WindowRequest::Close);
    }
}

#[derive(Default)]
pub(crate) struct WindowHost {
    requests: Vec<WindowRequest>,
    guards: Rc<RefCell<Guards>>,
}

impl Ui<'_> {
    pub fn window(&self) -> WindowHandle {
        self.tree.borrow().window
    }

    /// Ask newest first. A guard leaves with its mount scope. To confirm
    /// asynchronously, keep the window open and call WindowHandle::close
    /// once the user has decided.
    pub fn on_close_requested(&mut self, guard: impl FnMut(&mut Cx) -> CloseDecision + 'static) {
        let guards = self.tree.borrow().host.guards.clone();
        let handle: Rc<RefCell<Check>> = Rc::new(RefCell::new(Box::new(guard)));
        guards.borrow_mut().push((self.scope, handle.clone()));
        let guards = Rc::downgrade(&guards);
        self.on_dispose(move || {
            if let Some(guards) = guards.upgrade() {
                guards.borrow_mut().retain(|(_, g)| !Rc::ptr_eq(g, &handle));
            }
        });
    }
}

impl App {
    pub fn window(&self) -> WindowHandle {
        self.tree.borrow().window
    }
    pub fn window_info(&self) -> WindowInfo {
        let info = self.window().info();
        self.peek(|rx| info.get(rx))
    }
    /// Publish host changes together. Use resize for a size-only update.
    /// Changes are visible to bindings on the next flush.
    pub fn update_window(&mut self, update: impl FnOnce(&mut WindowInfo)) {
        let old = self.window_info();
        let mut next = old;
        update(&mut next);
        let size = next.size;
        if size.width < 0.
            || size.height < 0.
            || !size.width.is_finite()
            || !size.height.is_finite()
            || next.scale <= 0.
            || !next.scale.is_finite()
        {
            return;
        }
        if next == old {
            return;
        }
        if next.size != old.size || next.scale != old.scale {
            self.size = next.size;
            self.scale = next.scale;
            let mut tree = self.tree.borrow_mut();
            tree.layout_dirty |= next.size != old.size;
            tree.changed = true;
        }
        self.publish_info(next);
        if next.focused != old.focused {
            self.event(Event::WindowFocus(next.focused));
        }
    }
    pub(super) fn publish_info(&mut self, next: WindowInfo) {
        let info = self.window().info;
        self.rt.run(self.rt.root(), |cx| info.set(cx, next));
    }
    pub fn set_language(&mut self, language: impl Into<String>) {
        let value = self.window().language;
        self.rt
            .run(self.rt.root(), |cx| value.set(cx, language.into()));
    }
    pub fn allow_close(&mut self) -> bool {
        self.flush();
        let guards = self.tree.borrow().host.guards.clone();
        let allowed = guards.borrow().iter().rev().all(|(scope, guard)| {
            self.rt.run(*scope, |cx| guard.borrow_mut()(cx)) == CloseDecision::Allow
        });
        self.flush();
        allowed
    }
    pub fn take_window_requests(&mut self) -> Vec<WindowRequest> {
        let mut t = self.tree.borrow_mut();
        std::mem::take(&mut t.host.requests)
    }
    pub(super) fn queue_window_request(&mut self, request: WindowRequest) {
        self.tree.borrow_mut().host.requests.push(request);
    }
    pub fn has_window_requests(&self) -> bool {
        !self.tree.borrow().host.requests.is_empty()
    }
}
