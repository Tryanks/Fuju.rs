# Fuju.rs

Fuju is a retained UI core for Rust applications. Build each branch once with ordinary Rust functions. Bind a property to state and Fuju updates just that property when its inputs change. Applications supply their own controls, visual design and domain model.

This is an independent Rust implementation informed by [Fuju](https://github.com/eimsound/Fuju/tree/55f6b4e5) and the [Fuju.Web DOM client](https://github.com/Tryanks/Fuju.Web/tree/3c48cbc). It builds with Cargo. The repository contains its own shaders, native platform glue and browser assets.

## Run the examples

Use a current stable Rust toolchain. The desktop and browser examples run the [same notes application](examples/shared/mod.rs).

```sh
cargo run --locked --example desktop
cargo run --locked --no-default-features --features remote-web --example browser
cargo run --locked --features webview --example webview
```

The [request inspector](examples/inspector) is a larger application. It generates sample traffic in memory. Choose **Stream** to append batches to a virtual list of 4,096 requests. The log stops at 16,384 entries. Scroll back to pause automatic following. Click **Jump to latest** to resume it.

```sh
cargo run --locked --example inspector
cargo run --locked --no-default-features --features remote-web --example inspector
```

Open a request, type a note and use Command+Enter or Ctrl+Enter to save it in the current session. Command+F or Ctrl+F focuses the path filter. Try filtering out the selected request or narrowing the window, then reopen the request and undo an edit. The [model](examples/inspector/model.rs) keeps drafts with their records. The [view](examples/inspector/view.rs) builds the controls, timing chart and responsive layout. The [headless tests](examples/inspector/tests.rs) drive the same code during composition and streaming.

Both browser examples print a loopback URL. Open that exact URL, including its temporary token. Each page has independent state. Ctrl+C stops the example.

## Write a view

```rust,no_run
use fuju::prelude::*;

fn details(ui: &mut Ui) {
    let expanded = ui.state(false);
    ui.column(|ui| {
        ui.row(|ui| {
            ui.text(expanded.select(|open| if *open { "Close" } else { "Details" }));
        })
        .name("Toggle details")
        .padding(12.)
        .background(Color::hex(0xe5efeb))
        .hover(Color::hex(0xd1e4dd))
        .radius(8.)
        .on_activate(move |cx| expanded.update(cx, |v| *v = !*v));

        ui.show(expanded, |ui| {
            let draft = ui.state(String::new());
            ui.text_field(draft).name("Draft").placeholder("Write something");
            ui.text(draft.select(|s| format!("{} bytes", s.len())));
        });
    }).gap(10.).padding(20.);
}

fn main() -> Result<(), String> {
    fuju::native::run("Details", details)
}
```

The draft belongs to the open branch. To keep the draft when the branch closes, allocate the state next to `expanded` and capture it in a `move` closure.

Host startup and resource loaders return error messages as `String` so existing
callers can log or display them directly. The `?` operator also works in a
function returning `Result<_, Box<dyn std::error::Error>>`. Applications using
anyhow can convert a message with `.map_err(anyhow::Error::msg)?`.

## Choose a host

| Cargo features | Use |
| --- | --- |
| `--no-default-features` | Headless `App`, reactive runtime, layout, editing, input, semantics and custom drawing targets |
| `native` (default) | Window host, platform rendering, font measurement, image decoding and accessibility adapter |
| `remote-web` | HTTP and WebSocket host with the Fuju.Web v5 JavaScript client. Layout and application code run on the server. |
| `webview` | Native child web content. Includes `native`. |
| `composition` | Application-owned native layers on macOS, iOS, Windows and Wayland. Includes `native`. |
| `svg` | SVG rasterization with `Image::svg` |

macOS and iOS use Metal and Core Text. Windows uses Direct3D 11 and DirectWrite. Linux and Android use wgpu with WGSL. The remote host has no WebAssembly build step. Headless applications can provide their own `TextSystem` and `PaintTarget`.

For Apple builds install the matching Xcode SDK. Windows builds use the MSVC toolchain and Windows SDK. Linux uses Wayland or X11 and a Vulkan or GLES driver. Install system fonts for the languages the application displays. Linux WebView additionally needs WebKitGTK 4.1 and libXext. The mobile entry points need an application shell. Android uses NativeActivity and the API 30 image decoder.

The [portable text helper](support/portable-text) keeps font discovery out of
headless builds and native builds that use the OS text system. Cargo resolves
it from this repository for Git and path dependencies. Keep the directory
with the source. To verify a local package before the helper is in a registry,
run `cargo package --locked --config 'patch.crates-io.fuju-portable-text.path="support/portable-text"'`.

## Build on the core

- [State, scopes, asynchronous work and lists](docs/state.md)
- [Layout, input, custom elements and headless testing](docs/ui.md)
- [Window lifecycle, native integration and custom hosts](docs/windows.md)
- [Rendering, text and image backends](docs/rendering.md)
- [Remote browser sessions](docs/remote.md)
- [Embedded web content](docs/webview.md)
- [Compositing native surfaces inside the UI](docs/composition.md)
- [iOS application and simulator](docs/ios.md)
- [Android activity and input](docs/android.md)
- [Examples](examples) and [regression tests](tests)

Use `cargo doc --all-features --no-deps --open` for the API on your platform. Run `cargo test --locked --all-features` and `cargo test --locked --all-features --examples` to check a development build. Browser transport tests open ephemeral loopback sockets. Native renderer tests on Linux require a GPU or a software Vulkan driver.

The desktop test command also checks the Rust examples in this guide and
the desktop and remote guides. Run `cargo test --locked --doc --all-features`
to check just the examples in the documentation. The Android guide is a
compile-only test for `cargo test --locked --doc --target aarch64-linux-android`.
Register new guides in [src/guides.rs](src/guides.rs) under the features they use.

## Scope

This is an early core with its own API. It does not aim for source compatibility with the C# framework. It provides a text field, focus and activation, scrolling, popups, virtualization, animation and custom elements. Style systems and application controls live in the application. Some host capabilities differ. Native scenes redraw the presentation target in full, remote sessions implement a subset of the v5 protocol, and child WebViews require macOS, iOS, Windows, Linux (X11 and Wayland) or an Android app with the WebView companion. The mobile shells and distribution packaging belong to the host application.

Licensed under [Apache 2.0](LICENSE). See [NOTICE](NOTICE) for attribution.
