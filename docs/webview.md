# Embedding a native web page

Enable the optional `webview` Cargo feature. It pulls in the native host and
the system browser bindings. Leave it off for a headless or remote server.

```rust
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
node closes the page. Commands issued before the first mount have no
effect. Keep a page outside a virtual row if it must remain alive when
scrolled away.

## Page events and commands

`on_web_event` delivers `Started`, `Finished`, `Title`, `Blocked`,
`Message` and `Error` events on the UI thread. Calls from the engine are
queued. A command handle can be sent to another thread and returns
`Err(Gone)` when its original scope is gone. It supports `back`, `forward`,
`reload` and `post_message`.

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

The child view sits above the GPU surface. Its edges follow the transformed
bounds and round to the nearest device pixel. Hidden, disabled, rotated,
flipped, translucent or partially clipped pages stay hidden. Native
children have rectangular bounds. Opening a Fuju popup hides pages outside
that popup. Hide the page explicitly while custom overlays cover it.

| Platform | Child view |
| --- | --- |
| macOS and iOS | WKWebView, positioned directly in the parent view |
| Windows | WebView2, requires the WebView2 Runtime |
| Linux X11 | WebKitGTK 4.1 with GTK 3. On Debian or Ubuntu install `libwebkit2gtk-4.1-dev` to build. |
| Linux Wayland | Native child embedding is unavailable. Use an X11 window and X11 GTK display. |
| Android | The NativeActivity host cannot embed a Wry child view. |
| Remote Web | The native overlay is local to the window and is absent from the remote scene. |

A custom native host owns one `WebViews` per window. Call
`sync(&window, &app)` after painting and `clear()` before destroying the
window. On Linux, call `pump()` before the event loop waits. When it
returns true, wake the loop again in about 16 ms to advance GTK.
