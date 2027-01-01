# Android

The host builds the application as a Rust `cdylib` and packages it with
an Android SDK and NDK. Use API level 30 or later in the NDK linker
and manifest for the system image decoder. The crate uses winit's
NativeActivity support.
Use one Activity and one event loop for a window. The system can destroy
and replace its native rendering surface while the app remains alive.

```rust,no_run
use fuju::native::{WindowSpec, run_android, winit::platform::android::activity::AndroidApp};

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    let window = WindowSpec::new("Notes", |ui| {
        let note = ui.state(String::new());
        ui.text_field(note).grow();
    });
    run_android(app, window).expect("Android event loop");
}
```

Declare the entry point in the application's manifest. Set the library
name to the Cargo library name without `lib` and `.so`. A second instance
in the same process would try to start another event loop.

```xml
<activity android:name="android.app.NativeActivity"
    android:launchMode="singleTask" android:exported="true"
    android:configChanges="orientation|screenSize|screenLayout|keyboardHidden|density">
    <meta-data android:name="android.app.lib_name" android:value="notes" />
    <intent-filter>
        <action android:name="android.intent.action.MAIN" />
        <category android:name="android.intent.category.LAUNCHER" />
    </intent-filter>
</activity>
```

Android and Linux use wgpu. `WindowSpec::backend` defaults to
`fuju::gpu::GpuBackend::Auto`. It tries Vulkan then GL. On Android's
gfxstream SwiftShader emulator it uses GLES because the Vulkan compiler
can stall at the first draw pipeline. `Vulkan` and `Gl` select a single
backend. The selection is kept through device and surface recreation.

## Accessibility

The native host exposes the [accessible controls](ui.md#accessibility-for-an-application-control)
through the Activity window's decor view. This works with NativeActivity
alone. The adapter stays attached while Android replaces the rendering
surface. An Activity that installs its own accessibility delegate on the
decor view takes responsibility for the hierarchy.

## Text input

Add the [input connection](../android/core/src/main/java/rs/fuju/FujuInput.java)
to the Android app. It has no AndroidX dependencies. With an app module
next to a checkout named `fuju`, add the following Gradle Kotlin setting.

```kotlin
android {
    sourceSets["main"].java.srcDir("../fuju/android/core/src/main/java")
}
```

Keep the JNI entry points in optimized builds.

```text
-keep class rs.fuju.FujuInput { *; }
```

Fuju publishes the focused editor's selection, surrounding text, marked
range and insertion point on Android's main thread. A custom element
supplies `Element::text_input` and consumes `Event::Edit(TextEdit::Buffer { .. })`.
The connection sends one edit per Android input batch. Positions in that
event are UTF-8 byte offsets. A rejected edit, external change or focus
switch retires the previous connection and its queued edits. Custom
editors should answer synchronous queries with the new state after each
edit. Keep the Java source and Rust library at the same revision. The
input connection publishes a batch before delivering its [keyboard
action](ui.md). An element with only a caret uses the window's basic keyboard path.

With the input connection installed, Android 11 and later publish
`WindowInfo::keyboard` separately. Without the Java source the window
still receives hardware keys, but has no surrounding text or composition
support through an Android input connection.

## System Back

Include the core Java sources described above and leave the
[platform Back callback](https://developer.android.com/guide/navigation/custom-back/predictive-back-gesture)
enabled in the manifest. The input host registers a callback only while a
popup, full screen or an enabled [Back handler](ui.md#system-back) needs it.
The keyboard can close first. When the application has reached its root,
Android handles the next Back gesture. A custom host can also dispatch
`App::go_back` on its UI thread.

## Full screen

With the Java input host installed, `window.fullscreen(cx, true)` hides
the status and navigation bars using
[Android immersive mode](https://developer.android.com/develop/ui/views/layout/immersive).
Swiping can reveal them temporarily. `WindowInfo::fullscreen` follows the
application's request through suspension and surface replacement.
Exiting restores the system bars that were visible on entry. To start
in full screen set the window's initial fullscreen attribute.

## Images and files on the clipboard

Include [FujuClipboard.java](../android/core/src/main/java/rs/fuju/FujuClipboard.java)
from the same core source directory. Preserve its name and methods when
shrinking the application.

```text
-keep class rs.fuju.FujuClipboard { *; }
```

To offer images or files, register the provider in the application's
manifest, inside `<application>`.

```xml
<provider
    android:name="rs.fuju.FujuClipboard"
    android:authorities="${applicationId}.fuju.clipboard"
    android:exported="false"
    android:grantUriPermissions="true" />
```

`Clipboard::write_files` stages regular files in the private cache.
`write_png` validates the image with the system decoder. A successful
copy gives each item a fresh content URI and removes the previous
staged files. Both methods return false if registration is missing.
Plain text and HTML work without this provider.

The input connection routes the system Paste command to
[`on_paste`](windows.md#taking-over-a-paste) after ending the active
edit batch. During a paste, `Clipboard::read_documents` enumerates content URIs
with their MIME types and suggested names. Treat names as display
labels. To avoid blocking the event loop, move a `ClipboardDocument`
to a worker and call `read(max_bytes)` there. Read promptly because the
clipboard grant can expire. `read_encoded_image` is a synchronous
shortcut for an image up to 32 MiB. See the [Android clipboard
guide](https://developer.android.com/develop/ui/views/touch-and-input/copy-paste)
for URI clipboard items.

## Optional web pages

Enable the `webview` Cargo feature. Add the Java source directory in
[`android/webview`](../android/webview/src/main/java/rs/fuju/FujuWebView.java)
to the Android app. The app supplies AndroidX WebKit. For example, with
an app module next to a checkout named `fuju`, use Gradle Kotlin DSL.

```kotlin
android {
    sourceSets["main"].java.srcDir("../fuju/android/webview/src/main/java")
}
dependencies {
    implementation("androidx.webkit:webkit:1.17.1")
}
```

For optimized builds keep the JNI entry points with the following R8 rule.

```text
-keep class rs.fuju.FujuWebView { *; }
```

Add the INTERNET permission for network content. The WebView provider
must support web message listeners for event subscriptions and document
start scripts for initialization scripts. Unsupported requests report an
error. `Message.url` is the origin reported by AndroidX for the main
frame. It may be `null` for a local document. Treat messages as untrusted.

An Activity may implement `FujuWebView.Host` to configure each WebView on
the main thread at creation. Replacing the installed clients takes over
their callbacks. An external event loop must call `WebViews::set_activity`
before syncing. Call `pause(true)` before releasing the rendering surface
and `pause(false)` when returning. The built-in host handles both.

A snapshot uses Android's bitmap drawing path. Only one capture per page
can run at once, up to 16 megapixels. The bitmap may omit content drawn
on a separate hardware surface.
