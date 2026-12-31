# Rendering

Application elements draw in logical pixels. Keep geometry, paths and baseline
positions fractional. The clip rectangle in a `Draw` is in window coordinates.
Its affine transform already includes the element's origin. Applying that
origin again moves the drawing twice.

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
correction applies to glyphs only. On Apple and Windows the renderer caches
shaped runs and packs glyphs into monochrome and color atlas pages. The
glyph key includes the fallback face, glyph, raster scale and a quarter-pixel
offset on each axis. The wgpu renderer caches rasterized text runs.

## Frame lifetime

- Metal attaches a sublayer to the view. A semaphore protects each of three
  submission slots until the GPU finishes. The encoder compares blocks with
  the actual bytes in the chosen slot and copies only changed blocks. Atlas
  uploads go through a blit before drawing. `apple::Renderer::offscreen`
  and `render_pixels` support a synchronous readback without opening a window.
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
