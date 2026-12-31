# Android

The host builds the application as a Rust `cdylib` and packages it with
an Android SDK and NDK. The crate uses winit's NativeActivity support.
Use one Activity and one event loop for a window. The system can destroy
and replace its native rendering surface while the app remains alive.

```rust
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
