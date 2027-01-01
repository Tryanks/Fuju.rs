# Embedding a native web page

Enable the optional `webview` Cargo feature. It pulls in the native host and
the system browser bindings. Leave it off for a headless or remote server.

```rust,no_run
use fuju::{native, webview::WebEvent};

fn main() -> Result<(), String> {
    native::run("Preview", |ui| {
        let title = ui.state(String::from("Loading"));
        let url = ui.state(String::from("https://example.org"));
        ui.text(title);
        let page = ui.webview(url)
            .grow()
            .name("Preview")
            .on_web_event(move |cx, event| {
                match event {
                    WebEvent::Title(s) | WebEvent::Error(s) => {
                        title.set(cx, s);
                    }
                    _ => {}
                }
            });
        let handle = page.webview_handle();
        ui.text("Reload").on_activate(move |_| {
            let _ = handle.reload();
        });
    })
}
```

The URL is an input. A different value navigates the existing page, while
a page-initiated navigation leaves the input unchanged. Use
`ui.webview_html(html)` to supply an entire HTML document. A different
HTML value replaces it. Give the node a size or use `.grow()`.

The first time a visible rectangle is available, the host creates the child
view. Hiding the node or its parent keeps the engine alive. Removing the
node detaches the page and releases the host's reference. Keep a page outside a virtual row if it must remain
alive when scrolled away. To preload an offscreen page set
`WebOptions::hidden_size` to a positive size in logical pixels using
`.web_options(options)`. A request sent before the engine has opened
returns an error through the event listener.

## Page events and commands

`on_web_event` delivers `Started`, `Finished`, `Title`, `Blocked`,
`Message` and `Error` events on the UI thread. Calls from the engine are
queued. A command handle can be sent to another thread and returns
`Err(Gone)` when its original scope is gone. It supports `back`, `forward`,
`reload`, `stop`, `focus`, `zoom`, `post_message`, `run`, `evaluate` and `capture`.

Wait for `Finished` before requesting a result. For example,
`handle.evaluate(1, "document.title")` delivers `Evaluated` with request
number 1 and a JSON value or error. `handle.capture(2)` delivers
`Captured` with request number 2 and PNG bytes or an error. Requests
can finish in any order. Use unique numbers for outstanding requests and
discard them when closing the view. Expressions are synchronous. Use the
message bridge for promises. Use only application-controlled source with
`run`, `evaluate` and the initialization script.

Set `WebOptions::user_agent` and `initialization_script` before mounting
a document. On platforms using Wry, `configure_webview` can adjust the
engine builder. Replacing a handler takes over its behavior, including
any navigation restrictions or page callbacks. From a native window
callback, `host.webviews.engine(id)` borrows the live Wry web view.
Use the extension traits re-exported under `fuju::webview::wry` for
platform-specific operations.

Use `try_configure_webview` if configuration can fail. It runs before
creation. Returning an error skips that engine. The host retries when
the source changes or the node is mounted again. On desktop and iOS,
`on_webview_opened` receives a `Result<Rc<wry::WebView>, String>` on
the window thread for each creation attempt. The callback can run
before the first navigation completes. Use a weak reference if the
application only needs to look up the live engine, or release the
shared reference when the node leaves the tree. Keeping a strong
reference can keep the page alive after the host detaches it.

With a listener installed, the page can send a string with
`window.ipc.postMessage("ready")`. The application receives
`WebEvent::Message { url, text }`. Treat both fields as untrusted. A frame
may share the URL reported for its parent. Validate message contents and
keep privileged application actions separate from page input.

To send a string back after the document is ready, call
`handle.post_message("https://example.org", "refresh")`. The page can
listen with `window.addEventListener("message", event => use(event.data))`.
The destination argument goes to the browser's `window.postMessage`.
Messages are independent of navigation. Wait for the intended document
before sending one.

The URL input accepts HTTP, HTTPS and `about:blank`. The host declines
popup and download requests when the engine calls its handlers.
`Finished` marks the end of a page load and carries no HTTP status.
A failure to create or position the engine raises `Error` and closes the
page. Change the source or remount to retry. With no listener, the host
returns the error from `native::run`.

## Placement and platforms

A native overlay sits above the GPU surface. Its edges follow the transformed
bounds and round to the nearest device pixel. Scrolling or clipping
a rectangular region changes the visible area and its hit target without
resizing the document. Hidden, disabled, rotated, flipped, translucent
or fully clipped pages stay hidden. If a rounded clip cuts into the page,
hide it or use a composited page on Linux. Opening a Fuju popup hides pages outside
that popup. Hide the page explicitly while custom overlays cover it.

| Platform | Child view |
| --- | --- |
| macOS and iOS | WKWebView inside a clipping view |
| Windows | WebView2, requires the WebView2 Runtime |
| Linux X11 | WebKitGTK 4.1 with GTK 3. On Debian or Ubuntu install `libwebkit2gtk-4.1-dev` and `libxext-dev` to build. |
| Linux Wayland | WebKitGTK 4.1, composited inside the scene. Uses the same build packages as X11. |
| Android | System WebView in a child window. Add the [Android companion](android.md) to the host. |
| Remote Web | The native overlay is local to the window and is absent from the remote scene. |

On Wayland, or on X11 with `WebOptions::composited`, the host draws
WebKit frames as images. The ordinary scene handles clipping, partial
visibility, transforms, transparency and overlay order. This mode copies
frames through CPU memory. Use modest viewport sizes. GTK keeps one
snapshot in flight and forwards pointer, scroll and keyboard events to
the web view. The input method uses the parent window and the browser's
caret position. The native overlay restrictions above apply to X11's
default mode. X11 uses the Shape extension for partial rectangles. Without it,
the host hides partially clipped child windows.

On Android the panel supports rectangular clipping. The document keeps
its size and scroll position as the visible portion changes. Hiding it
releases keyboard focus. An Activity with a replacement rendering surface
keeps its pages. A new Activity starts with new engines.

A custom native host owns one `WebViews` per window. Call
`sync(&window, &app)` after painting and `clear()` before destroying the
window. On Linux, call `pump()` before the event loop waits. When it
returns true, wake the loop again in about 16 ms to advance GTK.
