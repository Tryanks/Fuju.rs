# Rendering

Application elements draw in logical pixels. Keep geometry, paths and baseline
positions fractional. The clip rectangle in a `Draw` is in window coordinates.
Its affine transform already includes the element's origin. Applying that
origin again moves the drawing twice.

Apply the rectangular clip and every shape in `Draw::clips` together. A
shape has local bounds and corner radii and its own map to the window. In
a native shader the inverse map brings each sample into the shape's space.
The DOM target nests the matching clip and transform operations.

When `ClipShape::fade` is nonzero, multiply the sample coverage by a
linear ramp inside the clip. Its absolute value is a width in local
coordinates. Coverage reaches zero at the right edge for a positive
width and at the left edge for a negative width. A text line with
`TextOptions::fade` uses the trailing edge in its reading direction.
Ellipsis takes precedence. Hit testing still uses the shape's bounds.

Use `Rect::at(origin, size)` for layout boxes. `Rect::from_corners` also
handles a pointer dragged back across its starting point. Two rectangles
that only share an edge return false from `intersects`.

Colors carry straight alpha. `Color::hex` takes RGB and `Color::hex_alpha`
takes RGBA. Use `color.alpha(0.5)` to set half opacity or
`color.opacity(0.5)` to halve the current opacity. `base.blend(ink)`
composites ink over the base in sRGB. `Color::hsla` and `color.hsl()` use
turns for hue and fractions for saturation, lightness and alpha.

## Drawing inside an element

A canvas starts in the element's local coordinates. `with_transform`,
`with_clip`, `with_rounded_clip` and `with_opacity` apply to the enclosed
commands. Opacity multiplies each draw separately. Moving an ancestor
reuses those commands and maps their clips to the new position.

```rust
use fuju::prelude::*;

fn badge(c: &mut Canvas, icon: Image) {
    let area = Rect::from(c.size);
    c.with_rounded_clip(area, Corners::all(8.), |c| {
        c.draw_image(icon, area, Corners::ZERO, ImageOptions {
            fit: ImageFit::Cover,
            align: Point::new(0.5, 0.),
            ..Default::default()
        });
    });
}
```

Use `View::image_options` on image nodes to crop the source in image pixels,
fit the result to the content box, tint it or select nearest sampling.
`ImageOptions::placement` returns the actual source and destination rectangles.
`View::corners` takes radii clockwise from the top left. `View::borders` takes
left, top, right and bottom widths. `View::shadows` draws outer shadows before
the box and inset shadows above the background and image.

## Paths and gradients

A path can contain several contours. Use `Canvas::fill_path` with
`FillRule::NonZero` or `EvenOdd`, or draw a stroke with caps, joins and
dashes. An odd number of dash lengths repeats twice. Coordinates, radii
and dash lengths are in local units. `Path::arc` starts a contour and
sweeps clockwise for positive angles in radians.

```rust
use fuju::prelude::*;

fn meter(c: &mut Canvas) {
    let mut arc = Path::new();
    arc.arc(Point::new(20., 20.), 16., 0., std::f32::consts::PI);
    c.stroke_path(arc, Color::hex(0x387dfa), Stroke {
        width: 3.,
        cap: LineCap::Round,
        ..Stroke::default()
    });
}
```

A brush can provide a solid color, a linear gradient with two endpoints,
or a radial gradient with a center and radius. Supply stops in increasing
order from 0 to 1. For a background that resizes with the view, use
`view.gradient(LinearGradient::new(90., left, right))`. This angle follows
CSS in degrees. A gradient sits above the solid base and behind the border.
Hover and pressed colors replace both background layers while active.

`Canvas::vector` accepts a prebuilt `Arc<Vector>` for repeated draws.
Native renderers cache a raster of the vector at its current scale. A
single path surface is limited to 16,777,216 pixels. The browser receives
path commands and gradient stops.

`Canvas::text` draws a single line at a baseline. A window reuses the
advance of short runs across draws, including draws at another color or
position. Changing the typeface, fallback order, OpenType settings, size,
weight or slope gives the run a different key. Replacing the text system
clears the cache. A custom `TextSystem` can implement `advance` to skip
caret computation. It must return the width from `measure`, including
trailing spaces.

## Where a draw goes

The UI walks its elements in paint order and calls a
[`PaintTarget`](../src/paint.rs). Each target owns its frame history and
resources. The native host fills a `Scene`. The remote server writes DOM
operations and tracks repeated draws by node and occurrence. No GPU texture
handle crosses that boundary. Font metrics belong to the host that lays out
the page, so the same UI can wrap differently in another window.

| Host | Submission | Text | Image decoding |
| --- | --- | --- | --- |
| macOS and iOS | Metal and MSL | Core Text | ImageIO |
| Windows | Direct3D 11 and HLSL | DirectWrite | WIC |
| Linux | wgpu and WGSL, Vulkan or GLES | cosmic-text | PNG, JPEG, GIF and WebP via the image crate |
| Android | wgpu and WGSL, Vulkan or GLES | cosmic-text | NDK image decoder, Android 11 or later |
| Remote page | Fuju.Web browser client | Server layout and browser presentation | Browser presentation of server-supplied images |

Use `native::decode_image` to obtain one frame. The system format set can vary.
Apple and Windows accept images up to 16,384 on each axis and 64 Mi pixels
overall. A particular device can impose a smaller texture limit. The wgpu
backend reduces oversized textures to the device limit. The other native
backends report a texture allocation error.

## Native data and ordering

[`Instances`](../src/instances.rs) stores one array per primitive type and
a list of draw batches. A batch combines adjacent draws of the same kind
that use the same texture. For example, a translucent rectangle between
two text runs keeps them in separate batches, even if all glyphs are on
the same atlas page.

The clip table carries the logical-to-device transform and window clip. A
conservative whole-pixel box bounds work while a separate fractional rectangle
controls edge coverage. The identity entry is at index zero. Each shader
reads these records at the following byte strides.

| Record | Bytes | Purpose |
| --- | ---: | --- |
| Clip | 128 | Window clip and affine map |
| Quad | 96 | Fill, border and corner radii |
| Mask | 64 | Single-channel glyph or path coverage and tint |
| Shadow | 112 | Blurred rounded rectangle |
| Sprite | 96 | Color image or text |

`Image` stores straight-alpha RGBA. Image uploads multiply RGB by alpha
**before** bilinear filtering, so a fully transparent colored texel cannot
tint its neighbour. Core Text already returns premultiplied color glyphs.
The fragment stages multiply by the draw opacity and output premultiplied
color. Native pipelines blend in the sRGB transfer curve with source factor
one and destination factor one minus source alpha.

Paths are rasterized to coverage on the CPU. DirectWrite's text gamma
correction applies to glyphs only. All native renderers cache shaped
runs and pack glyphs into monochrome and color atlas pages. They discard
the least recently used runs as a long document scrolls. Glyphs already
in the atlas remain available to newly shaped lines. The glyph key
includes the fallback face, glyph, raster scale and a quarter-pixel offset
on each axis. Long lines keep their full shaping context. Each frame only
needs glyphs near the clip, so horizontal scrolling can reveal text far
beyond the device's maximum texture width.

## Capture and offscreen drawing

In a native event hook or a `WindowHandle::native` callback, call
`WindowContext::capture()` for the full client area or
`capture_region(rect)` for the intersection with a logical window rectangle.
The result is an `Image` at the window's current scale. Decorations, keyboards
and native child surfaces are separate. To include the contents of a WebView,
request its own [capture](webview.md).

A headless export uses the same fonts, shaders and device selection as a window.
No event loop or display surface is necessary. The host still needs a compatible
graphics driver.

```rust
use fuju::{native::WindowSpec, prelude::*};

fn export() -> Result<Image, String> {
    let mut page = WindowSpec::new("Export", |ui| {
        ui.text("Dispatch note").padding(12.);
    });
    let size = Size::new(320., 180.);
    page.app.resize(size, 2.);
    let mut renderer = page.offscreen_renderer()?;
    renderer.render_pixels(&page.app.snapshot(), size, 2.)
}
```

`App::snapshot` flushes pending layout and returns a scene without consuming
a window's redraw. Use `scene.crop(rect)` with `rect.size()` to render a
region. `paint_snapshot` visits a custom target with the same scheduling
rules. Reserve `scene` and `paint` for the primary host.

Readback blocks until the GPU finishes the copy. Reuse the renderer for
several captures. Use tiles for large exports. Each image must fit the
device's texture and transfer limits, 16,384 pixels on either axis and
67,108,864 pixels in total. An empty output is an error.

## Frame lifetime

- Metal attaches a sublayer to the view. A semaphore protects each of three
  submission slots until the GPU finishes. The encoder compares blocks with
  the actual bytes in the chosen slot and copies only changed blocks. Atlas
  uploads go through a blit before drawing.
- Direct3D uses a two-buffer flip-discard swap chain. It keeps a CPU copy
  of each structured buffer and uploads the range between the first and last
  changed records. A per-instance index stream accounts for the batch's
  starting offset. If hardware initialization fails, the renderer tries WARP.
- wgpu selects storage buffers or texture-backed records according to adapter
  capabilities. It rebuilds the surface and device state after device loss.

These optimizations save transfers and repeated rasterization. Native hosts
still redraw the target on presentation. A fresh drawable can have undefined
contents. Any future partial redraw needs a record of what that particular
target still contains. The remote DOM target independently retains content
between frames.

## Changing a shader

The shader sources and native data layouts derive from Fuju 0.1.0-preview.39
(`55f6b4e5`, Apache-2.0). The [notice](../NOTICE) records attribution.
This crate embeds the source and compiles it at device initialization.

1. Update the record in [instances.rs](../src/instances.rs), its size and
   offset assertions, and any hard-coded strides in
   [metal.m](../src/apple/metal.m).
2. Keep [MSL](../src/apple/scene.metal), [HLSL](../src/win/scene.hlsl) and
   [WGSL](../src/gpu/scene.wgsl) in sync. For WGSL, check both the
   [storage](../src/gpu/storage.wgsl) and [texel](../src/gpu/texels.wgsl)
   readers.
3. Run the native tests on the affected hosts. Windows has a headless WARP
   test that compiles the shader entry points and draws a repeated text run.
   Rust cross-checks alone cannot exercise the system shader compilers.
