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

```rust,no_run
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
  Supply extra fonts through `PageAssets` to load them on both ends. The
  browser draws text spans with server-supplied widths. Fallback, glyph
  shapes and wrapping inside native fields can differ between machines.
- A [paint target](../src/remote/frame.rs) sends rectangles, borders, shadows,
  text, images, paths, clipping, opacity and affine transforms in paint order.
  Paths become SVG. Images arrive as premultiplied RGBA bitmaps. Applications
  can supply decoded pixels with `Image::rgba`.
- The browser schedules frames with `requestAnimationFrame`. A hidden tab can
  suspend that clock. The server still handles worker messages, file
  transfers and window requests, including closing the page. A stable
  frame can retain the whole scene. For plain translations in a rectangular
  viewport, the server sends new positions for retained nodes. Rows entering
  the viewport carry their content. A refused frame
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
- Calling `spans` or `inline_children` on an editor keeps its text,
  selection and embedded views in the painted scene. A hidden browser input
  at the caret receives composition and text. Selection and editing go
  through the server even when the current set of spans is empty.
- An editor element that reports a caret can use hidden browser input for
  text and composition. Text clipboard access outside native fields depends
  on browser permissions and the initiating gesture.

## Protocol scope

The [bundled client](../src/remote/client/) comes from
[Tryanks/Fuju.Web at 3c48cbc](https://github.com/Tryanks/Fuju.Web/tree/3c48cbc4f93962f01f99df7ca7e29bebb711ed0d).
The Rust host implements the subset of protocol version 5 described here.
It serves a single window surface per page. In-tree overlays use that same
surface. Native fields receive the same transforms and clips as painted text.
Scrolling a focused field outside its clip keeps the same input and its
composition until blur or unmount. A virtual list retains a focused row
while it scrolls out of view. Removing the row still ends the session.
The page can request fullscreen on the browser host. The browser decides
whether to accept. Language, insets and color, contrast and motion preferences
update the window's signals. The bundled client reports preference changes
through the appearance callback. The host does not provide separate popup
surfaces or embedded WebViews.

The bundled client also accepts field shortcut declarations (message
129). A native field reports its ID and the version of a matching
`capture_shortcut` with the key. Only declared captures and Tab suppress
native field editing. The host ignores an obsolete capture after focus
or enabled bindings change. Use the bundled scripts together with the
server. An unmodified version 5 client does not know these extensions.

Bit 25 of the Hello flags enables a horizontal fade on a clip. Frame
operation 27 has the same rectangle and corner radii as operation 10,
followed by a signed 32-bit float in logical pixels. A positive width
fades to the right and a negative width fades to the left. The browser
uses a CSS mask on the clipping element. Without this flag the server
sends the ordinary clip and preserves the line's position.

The first accessibility message contains the whole tree (34). A client
that sets bit 24 of the Hello flags also accepts updates (130). Each
update carries the same field-focus acknowledgement as a full tree.
Nodes keep their generation as part of their ID. A change can replace
attributes, change the order of children, remove a node or set its bounds.
When every sibling moves by the same exact offset, one translation moves
the group. The page applies geometry changes without replacing focused
elements. A resize, a title change or a refused frame sends a new full
tree. Clients that omit the flag continue to receive complete trees.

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

## Working with the user's browser

Use `Server::start_with` or `Session::accept_with` for a per-page
`Browser`. It is a weak address and can travel to a background executor.
An open file or pending call never keeps a closed page alive. Up to 64
requests can be in flight. A full queue reports `WouldBlock`.

```rust
use fuju::remote::{FileDrop, Server};

fn start() -> std::io::Result<Server> {
    Server::start_with("127.0.0.1:0", "Import", |ui, page| {
        page.enable_file_drop().unwrap();
        let status = ui.state("Drop a file here".to_owned());
        let results = ui.inbox(move |cx, message| { status.set(cx, message); });
        ui.text(status).padding(30.).on_drop(move |cx, data: &FileDrop, _| {
            let files = data.clone();
            let results = results.clone();
            cx.task(async move {
                let result = async {
                    let items = files.files().await?;
                    let Some(first) = items.first() else { return Ok(String::new()) };
                    let reader = first.open().await?;
                    let bytes = reader.read(4 * 1024 * 1024).await?;
                    Ok::<_, std::io::Error>(format!("{} ({} bytes)", first.name(), bytes.len()))
                }.await;
                let _ = results.send(result.unwrap_or_else(|e| e.to_string()));
            });
            true
        });
    })
}
```

- Drop events advertise files during hover. The page supplies the list
  on release. `FileDrop::files`, `Browser::pick_files`, `pasted_files`
  and `clipboard_image` give references. Treat all names and bytes as
  untrusted. Never join a supplied name directly to a server path.
- Use `on_paste` and start clipboard reads during the gesture. The browser
  retains that paste until another key, click, write or a five-second
  timeout. The image call supplies a PNG when possible. Reading outside
  a paste can require permission.
- Open a file for a snapshot. `read_at` fetches at most 60 KiB per call.
  `read(limit)` checks size before requesting any data. Listing a directory
  or opening a file does not send its contents. The page releases handles
  when the last reference drops. Entry lists share a four-million-unit
  UTF-16 limit while they are being assembled.
- `pickers()` reports available File System Access APIs after connection.
  Request a picker or call `open_url` during a click or key gesture.
  Browsers without those pickers can open files through a file input and
  receive downloads. A directory selected by the user provides `entries`
  and `create_file`.
- File handles with write access provide `create_writer`. Each
  `write_all` waits for acknowledgements. Drop the writer to abort or
  call `finish` to commit. An interrupted write cannot be committed.
  `download(name)` uses the same API and buffers data in the browser
  until `finish`. Completion means the browser has offered the download.

## Application scripts

The built-in server can serve a trusted application script next to its
client. Use `PageAssets::default().script(include_str!("application.js"))`
and `Server::with_assets(addr, title, assets, build)`. A custom HTTP host
can use `client::html_with_script` and serve `application.js` under the
same authorization as its other resources. The script runs once before
the connection starts. It can listen for browser events, interact with
storage or request capabilities using the browser's normal APIs.

```js
document.addEventListener("fuju:connected", ({ detail: { send } }) => {
  send(new TextEncoder().encode(navigator.language))
})
document.addEventListener("fuju:message", ({ detail }) => {
  const message = new TextDecoder().decode(detail)
  document.title = message
})
```

Install a receiver in the root scope of the page. Use a narrower scope
to stop delivery when a branch disappears. A subsequent call replaces
the receiver.

```rust
use fuju::{Ui, remote::Browser};

fn build(ui: &mut Ui, browser: Browser) {
    let label = ui.state(String::new());
    let page = browser.clone();
    let listener = ui.inbox(move |cx, message: Vec<u8>| {
        if let Ok(language) = String::from_utf8(message) {
            label.set(cx, language);
            let _ = page.post(b"Language received");
        }
    });
    browser.set_receiver(listener).unwrap();
    ui.text(label);
}
```

This optional extension uses binary message tag 128 in the bundled client.
Use `Uint8Array` on the page. Payloads are at most 131,071 bytes. JavaScript
`send` returns false when the socket is closed, the message is too large,
or the queue is full. Rust `post` returns an I/O error. Both sides limit
queued application bytes. Process all incoming data as untrusted input.
Applications own message formats, permissions and recovery after reconnecting.

## Application fonts

Parse a TTF or OTF file with `Typeface::parse(bytes)?` and keep the face
for styling, for example `ui.text("Status").font(face.at(15.))`.
Add the face with `PageAssets::default().font(face.clone())`. Call
`font` again for additional styles, then pass those assets to
`Server::with_assets`. The built-in host loads the bytes into the server
font database and serves the same files under the page's access token.
Only add fonts you have permission to distribute.

A custom host can call `Session::accept_with_fonts` and provide pairs of
faces and browser URLs. Serve each file with the same access policy as
the page. The client waits for the face requests before the first frame.
It warns in the console and uses fallback fonts if a request fails.

The page receives the requested fallback families and OpenType features
for text and editable fields. On a server with no installed or application
fonts, the host estimates advances by grapheme. This keeps the page usable,
but wrapping and caret positions can be inaccurate. Supply fonts for the
languages in the page when deploying to a minimal container.
