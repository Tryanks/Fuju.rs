//! Event-loop host. Use [run] for a single window or [run_windows] for several.
use crate::*;
use accesskit_winit::{Adapter, Event as Access, WindowEvent as AccessEvent};
use std::sync::Arc;
pub use winit;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{Ime, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::Key,
    window::{Window, WindowId},
};
mod images;
pub use images::decode_image;
mod accessibility;
mod clipboard;
#[cfg(target_vendor = "apple")]
use crate::apple::{Fonts, Renderer};
#[cfg(target_os = "windows")]
use crate::win::{Fonts, Renderer};
#[cfg(any(target_os = "android", target_os = "linux"))]
use crate::{PortableFonts as Fonts, gpu::Renderer};
use clipboard::Clipboard;

/// Initial configuration. An application owns its state across surface recreation.
pub struct WindowSpec {
    pub app: App,
    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fonts: Fonts,
    pub title: String,
    pub attributes: winit::window::WindowAttributes,
}
impl WindowSpec {
    pub fn new(title: impl Into<String>, build: impl FnOnce(&mut Ui)) -> Self {
        let mut app = App::new(build);
        #[cfg(target_vendor = "apple")]
        app.set_text_system(Fonts);
        #[cfg(target_os = "windows")]
        app.set_text_system(Fonts::default());
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let fonts = Fonts::default();
        #[cfg(any(target_os = "linux", target_os = "android"))]
        app.set_text_system(fonts.clone());
        Self {
            app,
            #[cfg(any(target_os = "linux", target_os = "android"))]
            fonts,
            title: title.into(),
            attributes: Window::default_attributes().with_inner_size(LogicalSize::new(900., 640.)),
        }
    }
}

#[cfg(not(target_os = "android"))]
pub fn run(title: impl Into<String>, build: impl FnOnce(&mut Ui)) -> Result<(), String> {
    run_windows(vec![WindowSpec::new(title, build)])
}

#[cfg(not(target_os = "android"))]
pub fn run_windows(windows: Vec<WindowSpec>) -> Result<(), String> {
    launch(
        EventLoop::<Message>::with_user_event()
            .build()
            .map_err(|e| e.to_string())?,
        windows,
    )
}
#[cfg(target_os = "android")]
pub fn run_android(
    android: winit::platform::android::activity::AndroidApp,
    window: WindowSpec,
) -> Result<(), String> {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    launch(
        EventLoop::<Message>::with_user_event()
            .with_android_app(android)
            .build()
            .map_err(|e| e.to_string())?,
        vec![window],
    )
}

enum Message {
    Wake(WindowId),
    Access(Access),
}
impl From<Access> for Message {
    fn from(v: Access) -> Self {
        Self::Access(v)
    }
}
struct Host {
    proxy: EventLoopProxy<Message>,
    clipboard: Clipboard,
    windows: Vec<Surface>,
    pending: Vec<WindowSpec>,
    error: Option<String>,
}
struct Surface {
    #[cfg(feature = "webview")]
    webviews: webview::WebViews,
    renderer: Renderer,
    scene: Scene,
    adapter: Adapter,
    window: Arc<Window>,
    pointer: Point,
    mods: Modifiers,
    ime: bool,
    spec: WindowSpec,
}
fn launch(events: EventLoop<Message>, windows: Vec<WindowSpec>) -> Result<(), String> {
    if windows.is_empty() {
        return Ok(());
    }
    let mut host = Host {
        proxy: events.create_proxy(),
        clipboard: Clipboard::default(),
        windows: vec![],
        pending: windows,
        error: None,
    };
    events.run_app(&mut host).map_err(|e| e.to_string())?;
    if let Some(error) = host.error {
        Err(error)
    } else {
        Ok(())
    }
}
impl Surface {
    fn open(
        events: &ActiveEventLoop,
        proxy: EventLoopProxy<Message>,
        mut spec: WindowSpec,
    ) -> Result<Self, String> {
        let attrs = spec
            .attributes
            .clone()
            .with_title(&spec.title)
            .with_visible(false);
        let window = Arc::new(events.create_window(attrs).map_err(|e| e.to_string())?);
        let adapter = Adapter::with_event_loop_proxy(events, &window, proxy.clone());
        let id = window.id();
        spec.app.set_waker(move || {
            let _ = proxy.send_event(Message::Wake(id));
        });
        #[cfg(any(target_vendor = "apple", target_os = "windows"))]
        let renderer = {
            use raw_window_handle::HasWindowHandle;
            let handle = window.window_handle().map_err(|e| e.to_string())?.as_raw();
            // The renderer is dropped before the associated window on its UI thread.
            unsafe { Renderer::new(handle) }?
        };
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let renderer = Renderer::with_fonts(window.clone(), spec.fonts.clone())?;
        let mut surface = Self {
            #[cfg(feature = "webview")]
            webviews: Default::default(),
            window,
            renderer,
            scene: Scene::default(),
            adapter,
            pointer: Point::ZERO,
            mods: Modifiers::default(),
            spec,
            ime: false,
        };
        surface.resize();
        surface.window.set_visible(true);
        surface.window.request_redraw();
        Ok(surface)
    }
    fn resize(&mut self) {
        let scale = self.window.scale_factor();
        let logical = self.window.inner_size().to_logical::<f32>(scale);
        self.spec
            .app
            .resize(Size::new(logical.width, logical.height), scale as f32);
    }
    fn update_access(&mut self) {
        self.adapter
            .update_if_active(|| accessibility::update(&self.spec.app, &self.spec.title));
    }
    fn input(&mut self, event: WindowEvent, clipboard: &mut Clipboard) -> Result<(), String> {
        let app = &mut self.spec.app;
        let scale = self.window.scale_factor();
        let pos = |p: winit::dpi::PhysicalPosition<f64>| {
            Point::new((p.x / scale) as f32, (p.y / scale) as f32)
        };
        let modifiers = self.mods;
        let position = self.pointer;
        let event = match event {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.resize();
                self.window.request_redraw();
                return Ok(());
            }
            WindowEvent::RedrawRequested => {
                let size = app.size();
                if size.width <= 0. || size.height <= 0. {
                    return Ok(());
                }
                app.tick();
                app.paint(&mut self.scene);
                self.renderer.render(&self.scene, size, app.scale())?;
                #[cfg(feature = "webview")]
                self.webviews.sync(&self.window, app)?;
                let caret = app.caret();
                if self.ime != caret.is_some() {
                    self.ime = caret.is_some();
                    self.window.set_ime_allowed(self.ime);
                }
                if let Some(c) = caret {
                    self.window.set_ime_cursor_area(
                        LogicalPosition::new(c.x, c.y),
                        LogicalSize::new(c.width, c.height),
                    );
                }
                self.update_access();
                if self.spec.app.needs_frame() {
                    self.window.request_redraw()
                }
                return Ok(());
            }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.mods = Modifiers {
                    ctrl: s.control_key(),
                    meta: s.super_key(),
                    alt: s.alt_key(),
                    shift: s.shift_key(),
                };
                return Ok(());
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer = pos(position);
                Event::PointerMove(self.pointer)
            }
            WindowEvent::CursorLeft { .. } => Event::PointerLeave,
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => Button::Primary,
                    MouseButton::Right => Button::Secondary,
                    MouseButton::Middle => Button::Middle,
                    MouseButton::Back => Button::Other(4),
                    MouseButton::Forward => Button::Other(5),
                    MouseButton::Other(i) => Button::Other(i),
                };
                if state.is_pressed() {
                    Event::PointerDown {
                        position,
                        button,
                        modifiers,
                    }
                } else {
                    Event::PointerUp {
                        position,
                        button,
                        modifiers,
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let delta = match delta {
                    MouseScrollDelta::LineDelta(x, y) => Point::new(-x * 32., -y * 32.),
                    MouseScrollDelta::PixelDelta(p) => Point::ZERO - pos(p),
                };
                Event::Scroll { position, delta }
            }
            WindowEvent::Touch(t) => {
                let phase = match t.phase {
                    TouchPhase::Started => Touch::Start,
                    TouchPhase::Moved => Touch::Move,
                    TouchPhase::Ended => Touch::End,
                    TouchPhase::Cancelled => Touch::Cancel,
                };
                app.touch(t.id, phase, pos(t.location));
                self.after_input();
                return Ok(());
            }
            WindowEvent::Ime(Ime::Preedit(text, range)) => Event::Preedit {
                text,
                selection: range.map(|(a, b)| a..b),
            },
            WindowEvent::Ime(Ime::Commit(text)) => Event::Text(text),
            WindowEvent::Ime(Ime::Disabled) => Event::Preedit {
                text: String::new(),
                selection: None,
            },
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let key = match event.logical_key {
                    Key::Character(s) => s.to_string(),
                    Key::Named(k) => format!("{k:?}"),
                    _ => String::new(),
                };
                let down = event.state.is_pressed();
                let paste =
                    down && (modifiers.meta || modifiers.ctrl) && key.eq_ignore_ascii_case("v");
                let handled = app.event_with_clipboard(
                    Event::Key {
                        key,
                        modifiers,
                        down,
                        repeat: event.repeat,
                    },
                    |text| clipboard.write(text),
                );
                if !handled && paste {
                    if let Some(s) = clipboard.read() {
                        app.event(Event::Paste(s));
                    }
                } else if !handled
                    && down
                    && !modifiers.meta
                    && !modifiers.ctrl
                    && let Some(text) = event.text
                    && text.chars().all(|c| !c.is_control())
                {
                    app.event(Event::Text(text.to_string()));
                }
                self.after_input();
                return Ok(());
            }
            WindowEvent::DroppedFile(file) => Event::Files(vec![file]),
            WindowEvent::Focused(value) => Event::WindowFocus(value),
            _ => return Ok(()),
        };
        app.event(event);
        self.after_input();
        Ok(())
    }
    fn after_input(&mut self) {
        if self.spec.app.needs_frame() {
            self.window.request_redraw()
        }
    }
}

impl Host {
    fn with_boundary(
        &mut self,
        events: &ActiveEventLoop,
        f: impl FnOnce(&mut Self) -> Result<(), String>,
    ) {
        if self.error.is_some() {
            return;
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(self)));
        if let Err(e) = result.unwrap_or_else(|_| Err("Application callback panicked".to_owned())) {
            for surface in &mut self.windows {
                surface.spec.app.mark_failed()
            }
            self.error = Some(e);
            events.exit();
        }
    }
}
impl ApplicationHandler<Message> for Host {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.with_boundary(events, |host| {
            for spec in host.pending.drain(..) {
                host.windows
                    .push(Surface::open(events, host.proxy.clone(), spec)?)
            }
            Ok(())
        });
    }
    fn suspended(&mut self, _: &ActiveEventLoop) {
        #[cfg(target_os = "android")]
        for s in self.windows.drain(..) {
            #[cfg(feature = "webview")]
            let mut s = s;
            #[cfg(feature = "webview")]
            s.webviews.clear();
            self.pending.push(s.spec);
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.with_boundary(events, |host| {
            let Some(i) = host.windows.iter().position(|s| s.window.id() == id) else {
                return Ok(());
            };
            let s = &mut host.windows[i];
            s.adapter.process_event(&s.window, &event);
            if matches!(event, WindowEvent::CloseRequested | WindowEvent::Destroyed) {
                #[cfg(feature = "webview")]
                s.webviews.clear();
                host.windows.remove(i);
                if host.windows.is_empty() {
                    events.exit()
                }
                return Ok(());
            }
            s.input(event, &mut host.clipboard)
        })
    }
    fn user_event(&mut self, events: &ActiveEventLoop, event: Message) {
        self.with_boundary(events, |host| {
            let (id, access) = match event {
                Message::Wake(id) => (id, None),
                Message::Access(e) => (e.window_id, Some(e.window_event)),
            };
            let Some(s) = host.windows.iter_mut().find(|s| s.window.id() == id) else {
                return Ok(());
            };
            let app = &mut s.spec.app;
            app.flush();
            match access {
                Some(AccessEvent::InitialTreeRequested) => s.update_access(),
                Some(AccessEvent::ActionRequested(req)) => accessibility::act(app, req),
                _ => (),
            }
            s.after_input();
            Ok(())
        })
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        self.with_boundary(events, |host| {
            use std::time::Instant;
            use winit::event_loop::ControlFlow;
            let mut deadline = None;
            for surface in &mut host.windows {
                let size = surface.spec.app.size();
                if size.width <= 0. || size.height <= 0. {
                    continue;
                }
                let next = surface.spec.app.next_wake();
                #[cfg(all(target_os = "linux", feature = "webview"))]
                let next = if surface.webviews.pump() {
                    let interval = std::time::Duration::from_millis(16);
                    Some(next.map_or(interval, |t| t.min(interval)))
                } else {
                    next
                };
                if let Some(remaining) = next {
                    if remaining.is_zero() {
                        surface.window.request_redraw();
                    } else if let Some(at) = Instant::now().checked_add(remaining) {
                        deadline = Some(deadline.map_or(at, |old: Instant| old.min(at)))
                    }
                }
            }
            events.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
            Ok(())
        })
    }
}
