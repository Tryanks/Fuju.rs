# A browser page served by Rust

Build the [Field notes example](../examples/browser.rs) on the machine that
runs the application.

```sh
cargo run --no-default-features --features remote-web --example browser
```

Open the printed URL, including its query string. Add a note with Enter, check
it off, then open the URL in another tab. The second tab starts with its own
copy of the initial notes. Both pages use the [same UI function](../examples/shared/mod.rs)
as the desktop example. The browser loads HTML and JavaScript from the
executable. The process needs neither a graphics device nor a display server.
There is no WebAssembly build.

## Hosting a page

```rust
use fuju::remote::Server;

fn main() -> std::io::Result<()> {
    let server = Server::start("127.0.0.1:0", "Draft", |ui| {
        let draft = ui.state(String::new());
        ui.text_field(draft).name("Draft").size(300., 36.);
        ui.text(draft);
    })?;
    println!("{}", server.url());
    loop {
        std::thread::park();
    }
}
```

Keep the server handle alive. Dropping it closes the listener and connected
sockets. Each socket has a UI thread. The build callback runs once on that
thread and must be `Send + Sync`. Create UI state inside the callback. To
share application data across tabs, keep it in the application and deliver
updates to each page through its own `ui.inbox`. Reloading or reconnecting
creates a new UI. A UI thread blocked by application code stalls its page.

The host accepts an explicit IP address. Port zero chooses a free port.
The server URL contains a new access token on each start. HTTP and WebSocket
requests must use the advertised host and token. The WebSocket handshake
also checks the page origin. Keep the URL private. This is a plain HTTP host
for local use or a trusted network, with a limit of 32 simultaneous
connections including pending HTTP requests. It provides no TLS, accounts
or per-user authorization.

## What runs where

- Rust performs layout in logical pixels, including line breaking, hit
  testing and scrolling. `PortableFonts` uses the server's installed fonts.
  Install fonts with the required language coverage on the server. The page
  uses its own fonts to draw text spans with server-supplied widths. Fonts
  are not transferred. Fallback, glyph shapes and wrapping inside native
  fields can differ between machines.
- A [paint target](../src/remote/frame.rs) sends rectangles, borders, shadows,
  text, images, paths, clipping, opacity and affine transforms in paint order.
  Paths become SVG. Images arrive as premultiplied RGBA bitmaps. Applications
  can supply decoded pixels with `Image::rgba`.
- The browser schedules frames with `requestAnimationFrame`. A hidden tab can
  suspend that clock. A stable frame can retain the whole scene. On a partial
  update, the client keeps unchanged elements in place. A refused frame
  triggers a full repaint. A page needs a live connection for interaction.
- The page sends pointer, wheel, focus and key events. Buttons and other
  interactive elements have an accessibility mirror with focus and activation
  actions. The server handles scrolling, so a long round trip affects it.
- Standard text fields use native HTML inputs and text areas. The browser
  handles editing, selection, clipboard operations and IME composition
  locally. A composition updates the bound value on commit. The protocol
  tracks edits during a server rewrite, such as clearing a field on Enter,
  and replays edits the application has not yet seen. Server offsets are
  UTF-8 bytes. Wire offsets are UTF-16 code units.
- An editor element that reports a caret can use hidden browser input for
  text and composition. Text clipboard access outside native fields depends
  on browser permissions and the initiating gesture.

## Protocol scope

The [bundled client](../src/remote/client/) comes from
[Tryanks/Fuju.Web at 3c48cbc](https://github.com/Tryanks/Fuju.Web/tree/3c48cbc4f93962f01f99df7ca7e29bebb711ed0d).
The Rust host implements the subset of protocol version 5 described here.
It serves a single window surface per page. In-tree overlays use that same
surface. Native fields receive the same transforms and clips as painted text. The
page can request fullscreen on the browser host. The browser decides
whether to accept. Language, insets and color, contrast and motion preferences
update the window's signals. The bundled client reports preference changes
through the appearance callback. The host does not provide separate popup
surfaces, browser file services, file drops, embedded WebViews or font downloads.

The transport test uses a loopback socket. Run the remote tests with
`cargo test --no-default-features --features remote-web --lib remote::`.

## Embedding the page in an existing host

Use `remote::Session` for an application with its own HTTP router and
WebSocket transport. Serve `remote::client::html(title, token)?` at a URL
ending in a slash. Serve `client::CORE` as `fuju_domweb.core.js` and
`client::REMOTE` as `fuju_remote.js` in the same directory. The client
opens a relative `socket?t=…` URL. The token may be empty if the host
uses its own session mechanism.

The host owns authentication, origin checks, connection limits and
transport encryption. Authorize the upgrade before creating any UI.
The page protocol does not authenticate the peer. Use a separate
session per connected page. Keep it on one thread. Multiple pages may
share that thread if application code returns promptly.

1. Limit incoming messages to `remote::MAX_MESSAGE_BYTES`. Pass the first
   complete binary message to `Session::accept(hello, title, build, wake)`.
   The wake callback posts a notification to the UI thread.
2. After accepting and after every operation, drain `take_messages()`.
   Send each buffer as one binary WebSocket message in order. Bound the
   outgoing queue. A slow connection must wait for writes or disconnect.
   Dropping an arbitrary frame breaks later incremental updates.
3. Call `receive(bytes)` once per subsequent binary message. On a wake
   notification call `wake()`. A host can call `update` to work with the
   mounted `App` between messages.
4. Close and drop the session on any error. If `is_closed()` is true,
   send remaining messages before closing. A reconnect starts with a new
   handshake and new UI. The [built-in host](../src/remote/mod.rs) uses
   the same session API.
