# Compositing native surfaces

Enable `composition` when an external renderer needs to contribute a native
surface to your window. The `webview` feature is independent. Use
[WebView](webview.md) to manage a browser through Fuju. Use a native layer
when the application owns the engine and wants to bind its rendering target.

A layer occupies the position immediately after a node's background and before
its children. Foreground drawings, later siblings and popups can cover it.
A view with no drawing commands can still host a layer. Multiple layers can
interleave with the rest of the frame. Each nonempty foreground segment
requires another transparent render target.

```rust
use fuju::{native::composition::{LayerClient, LayerTarget}, prelude::*};

fn panel<C: LayerClient>(
    ui: &mut Ui,
    attach: impl Fn(LayerTarget<'_>) -> Result<C, String> + 'static,
) {
    ui.column(|ui| {
        ui.text("Preview").padding(6.).background(Color::WHITE);
    })
    .size(520., 320.)
    .native_layer(attach);
}
```

## Lifetime and input

The factory runs on the window thread when the layer first has a visible
rectangle. Return a client that owns the connection to the native target.
A closure taking `Option<LayerPlacement>` and returning `Result<(), String>`
also implements `LayerClient`. Use a concrete type when you need a destructor.

1. On attachment, configure the client with the supplied target. Keep the
   window and layer alive through the host. The client borrows their handles.
2. In `place(Some(p))`, set the client size and crop, enable input as
   appropriate and synchronize focus. The host reports changes after layout,
   outside a borrow of the tree. `p.bounds` is the document, `p.viewport`
   is the visible rectangle and `p.scale` is the backing scale. Both
   rectangles use logical window coordinates. `p.pixels()` gives the physical
   document rectangle. `p.crop()` gives physical pixels relative to it.
3. In `place(None)`, suspend drawing. The client stays mounted. Scrolling
   back into view or restoring visibility can show the same instance again.
4. On drop, synchronously disconnect the engine and release references to
   the target. This may happen directly from a visible state. The client drops
   before its native surface. Another attachment can follow a device reset.
   Keep session state that must survive this in the application.

Input follows the ordinary hit test, capture, focus and action route. Use
`View::on_event` or an [element](ui.md) to forward events and answer text
input queries. A popup that consumes a press prevents it reaching a covered
node. Send callbacks into the UI through a scope-owned inbox. An error
returned from attachment or placement reaches the native host. Report
recoverable errors inside your client if the window should stay open.

## Platform handles

| Platform | Target | Client responsibility |
| --- | --- | --- |
| macOS and iOS | `layer`, a borrowed `CALayer *` with top-left coordinates | Attach client content at local origin. The host supplies the external viewport mask and draws the foreground in Metal. |
| Windows | `visual`, a borrowed `IDCompositionVisual` | Bind a composition controller or a compatible visual. Render the full document. The host offsets it and clips it in document pixels. The window commits the visual tree. |
| Wayland | `surface`, a borrowed Wayland window handle on the window's display | Submit buffers for the cropped region only. Map the result to the logical viewport, preserving the empty input region. The host owns the subsurface role and stacking. |

The Wayland path uses a premultiplied Vulkan surface for the foreground
when available. With an opaque-only surface, including GLES, wgpu renders
offscreen and the host transfers the premultiplied pixels through shared
memory. Repeated identical content reuses the committed buffer.

The layer API is available on these targets. Check `composition::supported`
on the opened window before mounting a Wayland-only branch. X11 can use
the child-window and offscreen options in [WebView](webview.md). On Android
use the NativeActivity host and its optional [WebView companion](android.md).

Use an axis-aligned, rectangular viewport. A rotation, reflection, reduced
opacity or a rounded clip cutting into the viewport hides the external
surface. Application drawing and all ordinary children still work. Window
captures and remote frames contain only Fuju drawing commands. Obtain any
external pixels from the client separately.
