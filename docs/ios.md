# An iOS application

Use the `native` feature and the normal Rust entry point. Call
`fuju::native::run` or `run_windows` on the main thread. The event loop
starts UIKit itself. Use one application scene. The window fills that
scene and follows its orientation and size. The application owns the
bundle identifier, signing, app icons and privacy descriptions.

Include a scene configuration in the app's Info.plist, as in the
[working example](../tools/ios/Info.plist). The system needs to create
a window scene before Fuju can attach the Metal surface. The example
uses the static configuration described in
[Apple's UIKit migration guide](https://developer.apple.com/documentation/technotes/tn3187-migrating-to-the-uikit-scene-based-life-cycle).
It has no storyboard and needs no custom scene delegate.

Layout, touches and child views share the full window in points.
`WindowInfo::safe_area` supplies the margins to avoid obstructions.
Use `visual_viewport()` when the on-screen keyboard matters too.
The [web example](../examples/webview.rs) binds the page and its title
to the safe area. Keep a background outside that container to draw under
the status bar.

To exercise the example on an Apple Silicon Mac, install an iOS simulator
runtime in Xcode and run the following in the checkout.

```sh
rustup target add aarch64-apple-ios-sim
export IPHONEOS_DEPLOYMENT_TARGET=16.0
cargo build --locked --target aarch64-apple-ios-sim --example webview --features webview
python3 tools/ios/check.py target/aarch64-apple-ios-sim/debug/examples/webview
```

The check creates its own simulator, installs the example and waits for
a page title from WebKit. The host creates the page after presenting
the first Metal frame. The check then removes the simulator.

## Accessibility

Fuju installs the accessibility tree before showing the window. Use the
same [roles, labels and actions](ui.md#accessibility-for-an-application-control)
as on desktop. UIKit sends actions through the event loop. A button's
activation handler can change its label and state in the usual way.

## Keyboard

The native host provides a UIKit text input client for the focused
editor. Fuju draws the glyphs, selection and caret. UIKit owns the
keyboard, the current input language and queries for surrounding text.
Use [FieldOptions](ui.md) to request autocorrection or a named return
key. UIKit uses the default Return label for Previous and reports the
requested action to the handler.
An input method receives the most recent caret rectangle in points.

A custom editor supplies a `TextInputState` through `Element::text_input`,
returns its caret and handles `Event::Edit(TextEdit::Buffer { .. })`.
Each buffer includes the selection and any provisional marked text.
Offsets are byte positions in that buffer. The built-in field only
publishes a committed value after the marked range goes away. Use
`View::editing` to observe composition. If validation rejects an edit,
the next snapshot restores the application value. UIKit expresses a
selection as an ordered range and does not preserve which end moved.
## System paste controls

A host that draws an editing toolbar can place a UIKit `UIPasteControl`
in it. In the window event hook, `WindowContext::ios_paste_target()`
returns the borrowed object to assign to the control's weak `target`.
Pass it to the UIKit side on the main thread. It follows the window's
current editor. Do not retain the raw pointer or change the text view.

The control and the system Paste command both reach
[`on_paste`](windows.md#taking-over-a-paste). With no handler consuming
the event, the first provider's plain text goes to the selection. Moving
the selection, typing, changing editors or starting a newer paste before
the provider returns discards the older result.
