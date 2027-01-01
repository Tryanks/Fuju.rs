# Windows and application hosts

A mounted `App` owns one UI runtime. Native windows and remote pages each
own an app. Shared application data can live outside them. Keep handles
to UI state within their owning runtime and send events to other windows
through an inbox or a native window proxy.

## Observe the environment

`ui.window()` returns a small copyable handle. Its `info()` and `language()`
are read-only signals. The initial size is a placeholder until the first
layout. Use bindings for anything that depends on the current monitor,
focus or visible viewport.

```rust
use fuju::prelude::*;

fn content(ui: &mut Ui) {
    let window = ui.window();
    let info = window.info();
    ui.column(|ui| {
        ui.text("Full screen").on_activate(move |cx| {
            let current = info.get(cx);
            window.fullscreen(cx, !current.fullscreen);
        });
    })
    .height(info.select(|w| w.visual_viewport().height))
    .background(info.select(|w| match w.preferences.colors {
        ColorScheme::Light => Color::WHITE,
        ColorScheme::Dark => Color::hex(0x181818),
    }));
}
```

The layout root spans the whole surface. `visual_viewport()` excludes
the safe area and the on-screen keyboard. Where these overlap it
subtracts the larger inset on each edge. A host can supply new values
with `App::update_window` and `App::set_language`. Reduced motion makes
`ui.animate` finish immediately, including a transition already running.

A field follows its caret inside the editor and in enclosing scroll views.
When the visual viewport shrinks, Fuju keeps a previously visible caret in
view. If the user has scrolled away, the next edit brings it back. Give the
scroll view room to move the last line above the keyboard by applying the
larger of the safe-area and keyboard insets to its parent. If those insets
animate, Fuju can retry on subsequent layout passes as scroll space becomes
available. With a software keyboard present, enclosing scroll views keep a
short field in view and allow up to a line of context around the caret.
The caret takes priority when space runs out. Waiting for space schedules
no frames. Scrolling the container explicitly or moving focus cancels
the pending adjustment.

The native host follows system language and appearance. Apple platforms
and Windows send accessibility setting changes. Linux subscribes to
the desktop settings portal when available. It reads the language from
`LC_ALL`, `LC_MESSAGES` or `LANG`. Android follows configuration and
animator settings on activation and surface changes. NativeActivity
reports the usable content rectangle as one set of insets, including
any keyboard obstruction reported by the system. The [Android input connection](android.md)
reports `keyboard` separately on Android 11 and later. UIKit reports
the docked keyboard independently from the safe area on iOS 15 and later.
A host that needs additional platform settings can publish them through
its own state and inbox.

## Close and confirm

`ui.on_close_requested` registers a guard with the current mount scope.
Guards run newest first. Return `CloseDecision::KeepOpen` to defer
closing while the application shows a prompt or saves a file. After
confirmation call `window.close(cx)`. A menu item that asks for the
ordinary close behavior calls `window.request_close(cx)`. A destroyed
native window or lost browser connection cannot wait for confirmation.

## Native integration

Use `native::run` for one window, or pass initial `WindowSpec` values to
`native::run_windows`. On Android call `native::run_android` with the
activity. To configure the platform loop, build a winit event loop with
event type `native::HostEvent`, then call `native::launch`. The
`native` module re-exports the matching versions of winit and
raw-window-handle.

```rust
use fuju::{prelude::*, native::WindowSpec};

fn editor(ui: &mut Ui) {
    let w = ui.window();
    ui.text("Move").on_event(move |cx, event| {
        if matches!(event, Event::PointerDown { button: Button::Primary, .. }) {
            w.native(cx, |host| { let _ = host.window.drag_window(); });
            true
        } else {
            false
        }
    });
    ui.text("Another window").on_activate(move |cx| {
        w.open(cx, || WindowSpec::new("New", editor));
    });
}
```

`WindowHandle::native` queues a callback on this surface. Its
`WindowContext` borrows the real window, event loop, app and clipboard.
Use the window for native operations such as resizing, decoration,
monitor queries or embedding. A delegate installed with
`WindowSpec::on_event` also sees raw window events, surface creation,
suspension, resumption, low memory, completed frame submission and
closing. Returning true consumes ordinary input. Changes to size, scale,
focus, modifiers, visibility and lifecycle still reach the window host.

`WindowContext::proxy` returns a thread-safe address. A tray, menu or
notification handler can call `proxy.action(action)` to dispatch through
the focused view, or `proxy.post` to run work on the UI thread. A proxy
expires with the surface. An accepted post can be discarded if that
surface closes first. Android releases the surface on suspension. The
next `Opened` notification supplies a new proxy for the same app.
`WindowContext::quit` checks every window before exiting.

## Keeping an application running

The default host exits after the last window closes. To serve a tray,
a menu or a background connection, use `native::Application` and keep an
`ApplicationProxy` in that service. The proxy can open a window when no
window exists. Application callbacks run on the event loop thread. Build
the new window there so it can own UI-local state.

```rust
use fuju::native::{Application, ApplicationEvent, ApplicationProxy, WindowSpec};

fn start(install: impl FnOnce(ApplicationProxy) -> bool + 'static) -> Result<(), String> {
    let mut install = Some(install);
    Application::new().on_event(move |cx, event| {
        if let ApplicationEvent::Started = event {
            let resident = install.take().unwrap()(cx.proxy());
            cx.set_keep_alive(resident);
        }
    }).run(vec![new_window()])
}

fn new_window() -> WindowSpec {
    WindowSpec::new("Library", |ui| { ui.text("Library"); })
}

fn reopen(proxy: &ApplicationProxy) -> Result<(), fuju::Gone> {
    proxy.post(|cx| {
        let first = cx.windows().next();
        if let Some(id) = first {
            let window = cx.window(id).unwrap();
            window.window.set_visible(true);
            window.window.set_minimized(false);
            window.window.focus_window();
        } else {
            cx.open(new_window());
        }
    })
}
```

For a platform delegate installed before startup, create the address with
`ApplicationProxy::new(&events)` and pass the same event loop to
`Application::launch`. An existing window can use
`WindowContext::application()`. A menu can dispatch to
`cx.focused_window()` through `cx.window(id)` and `WindowContext::action`.
Use a window proxy for work that must expire with the original surface.

`ApplicationEvent::WindowClosed` arrives after the window proxy expires.
Opening a replacement in that callback keeps the application running even
with the default policy. Android suspension releases the native surface
but keeps its application state, with a new opening on resume. A request
to quit checks the live windows' close guards. Finish asynchronous work
before allowing the application to exit. `Exiting` is synchronous.

## A custom host

Flush updates before reading layout. Deliver input through `App::event`
or the more specific pointer, clipboard and input method APIs.
`App::next_wake` returns an optional delay. Arrange for posted work to
wake the loop with `set_waker`. On a frame call `tick`, then `paint`
with a target and present the result. Drain `take_window_requests` after
updates. Run requests in order, calling `allow_close` for a request to
close and honoring a confirmed close directly. Ignore host extensions
you do not implement. Keep all OS callbacks outside tree borrows.

## Clipboard and one-shot requests

`window.copy(cx, text)` writes plain text. Pass a plain fallback, optional
HTML and a completion callback to `write_clipboard` for a rich selection.
For a cut, wait for success and check that the same selection and revision
are still current before deleting anything.

```rust
use fuju::prelude::*;

fn paste(ui: &mut Ui, draft: State<String>) {
    let window = ui.window();
    ui.text("Paste").on_activate(move |cx| {
        window.read_clipboard(cx, ClipboardFormat::Text, move |cx, data| {
            if let Some(text) = data {
                draft.update(cx, |s| s.push_str(&text));
            }
        });
    });
}
```

The callback is associated with the requesting scope. The host consumes
a `Reply<T>` once with `reply.resolve(app, value)`. Disposing the scope
discards late results. This mechanism is also available to custom hosts
through `cx.reply`. It stays on the UI thread. Worker threads can use
`ui.inbox` and `WindowProxy::post`.

The native window context also provides a `Clipboard`. On desktops it
supports file paths, PNG writes, encoded image reads and decoded RGBA.
Apple and Windows use the same system decoders as ordinary images. Linux
adds the primary selection and returns an encoded PNG for an image.
iOS accepts PNG and can read encoded and decoded images. Android plain
text reads never follow another application's content URI.

### Taking over a paste

Attach `on_paste` to a field or its container. A handled shortcut takes
precedence. Otherwise the focused node gets the first chance, followed by
its parents. Return `true` to read clipboard data and handle the result
yourself, or `false` to let the next handler try. The default inserts plain
text into the editor. A menu can send the same intent with
`Event::TextCommand(TextCommand::Paste)` and supply `Event::Paste(text)`
if nobody accepts it. The browser uses this route for a native field with
a paste handler, including pastes made from its context menu.

Use `window.write_clipboard_png(cx, png, done)` to offer encoded PNG
bytes. The callback receives the host's result. Android needs the
[clipboard provider](android.md#images-and-files-on-the-clipboard). A browser may require a secure context and a user
gesture, and accepts at most 16 MiB per image through this interface.

## macOS text input

When an editable client has focus, a private AppKit responder supplies the
selection, marked range and surrounding text to the input method. It applies
replacement ranges in UTF-16 units. Normal keys still follow the focused
Rust event path. The client publishes marked text separately from the
committed model value. It withholds surrounding text for password fields.

For a built-in editor, point and range queries use the last completed
paragraph layout in window coordinates. AppKit receives screen coordinates
for the first line of a range. A custom element can supply the selected
range's rectangles and a caret. Queries for other ranges on a custom
element use the caret as the anchor. Pending native edits keep their local
text and selection available while Rust processes the update.
