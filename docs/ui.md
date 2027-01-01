# Building with the core

## Mounting and layout

Pass a function taking `&mut Ui` to the host. Ordinary helper functions execute during construction. The function can borrow other stack data while it constructs children. A stored event handler, binding or row template owns its captures.

A component can return its root `View<'_>` for the caller to modify.
For named properties the last setter wins, even if an earlier value was
a binding. Setting a full font replaces a previous size override. Setting
only the size keeps the inherited family and weight. The same ordering
applies to text options and field options. Event handlers accumulate in
declaration order until one handles the event.

```rust
use fuju::prelude::*;

fn heading<'a>(ui: &'a mut Ui, title: impl TextInput) -> View<'a> {
    ui.text(title).font_size(22.).line_height(30.)
}

fn section(ui: &mut Ui) {
    heading(ui, "Delivery").font_size(18.).color(Color::hex(0x175044));
}
```

By default each container establishes the local coordinates for
absolutely positioned children. For example, a child with zero insets
on all four sides covers its parent's padding box. This also works
inside a box placed by a custom layout.

Raw `layout` and `layout_with` closures can edit any Taffy field. Give
each field a single writer when using these closures. A later execution
of a raw binding applies its edits directly to the style.

Plain containers and `Presentation::default()` keep their natural size in
a flex layout (`flex_shrink = 0`). A minimum height of zero alone does
not make a panel compress. In a form with a fixed footer and a shrinking
body, use `grow()` on the body or allow it to shrink with
`.layout(|s| s.flex_shrink = 1.)`. For nested columns, let each flexible
parent shrink as well. Put the scroll view inside that bounded space.
This keeps the footer reachable as the keyboard opens.

For conditional structure, `show` mounts a branch while a boolean input is true. `switch` keeps the current branch until its key changes. For example, a side panel can switch on an optional document ID. A new ID disposes the previous branch and its resources before building the next one.

Use `row`, `column`, `grid` and `stack` for layout. A row arranges children horizontally. A stack overlays direct children in the first grid cell. Use `grow` to take free space, `fill` for the full parent size and `wrap` for wrapping text. A scrolling region needs a bounded height. Use `height` for a fixed viewport or `grow` inside a bounded column. Access the underlying Taffy style with `View::layout`. Layout rounding is disabled. Coordinates, offsets, font sizes and padding are logical pixels.

Call `id()` on the built view to keep a node identifier. It identifies one mounted node in its app. Removing a branch invalidates its identifiers. The host exposes bounds, hit testing, scrolling, focus and semantic information through `App`. Only inspect geometry after a flush. Bounds are window-space axis-aligned rectangles enclosing transformed elements. A clipped view uses its transformed box and corner radii for drawing and hit testing. A radius alone leaves overflowing children visible.

A handler can capture a copyable `Target` from a view and request operations without borrowing the tree. The host applies them after layout. Requests to a removed node expire.

```rust
use fuju::prelude::*;

fn search(ui: &mut Ui) {
    let query = ui.state(String::new());
    let field = ui.text_field(query).name("Search").target();
    ui.text("Focus search").on_activate(move |cx| field.focus(cx));
}
```

A target can also request `blur`, `reveal` or `scroll_to`. For a live layout readout call `geometry()` on a mutable view. Its read handle publishes the final transform, local content box, window bounds, clip, visible rectangle, scroll position and maximum offset. `arranged` starts false and returns to false while hidden. `local(point)` converts a point from the window, including during a drag outside the view. `content_to_window(point)` also accounts for padding and scroll.

Use `observe_geometry` or `observe_children` for callbacks that need
the completed placement. Fuju publishes the geometry and list signals
together, lets their bindings and effects run, then sends scroll events
and placement callbacks. This keeps the scroll limit and row heights in
sync when the first visible row changes. Placement callbacks visit each
parent before its children, in the current order of the view tree.
Reordering a keyed list changes this order even when it reuses the views.

Use `child_geometry()` on a container when the number of children changes. Each entry gives a view ID, its unscrolled layout box relative to the parent and its final geometry. Only arranged children appear, in declaration order. An offscreen child still has a layout box. Conditional branches and keyed groups contribute their direct children. Popups have separate placement. Avoid feeding geometry back into the same measurement.

### What stays allocated

Each mounted box owns its layout cache. A hidden box keeps its state and
can become visible again. Use `show` when the closed branch should release
its contents, and `list` to keep only a window of rows in memory.

For a sense of scale, a headless release build on Apple Silicon with
10,000 direct children used about 33 MB after layout for empty columns,
50 MB for five-letter text labels, or 54 MB for labels bound to one
shared string. These are live heap allocations including spare capacity,
measured before painting. Fonts, text length, styling, allocator behavior
and the GPU add their own costs.

Changing a local background invalidates that box's paint. A frame still
walks paint order. Scrolling updates placement across the mounted tree.
The layout engine can reuse measurements, and virtualization bounds the
number of mounted boxes for a long list.

### Adjusting placement

`place` and `place_with` run after layout, before the host computes clipping, hits and drawing. They can move a whole subtree or narrow its window clip. For example, a swipe can reveal a fraction of a panel of unknown width.

```rust
use fuju::prelude::*;

fn panel(ui: &mut Ui, fraction: Read<f32>) {
    ui.column(|ui| {
        ui.text("Inspector");
    }).place_with(fraction, |at, amount: &f32| {
        let bounds = at.bounds();
        at.clip = at.clip.intersection(bounds);
        at.translate(Point::new((amount - 1.) * bounds.width, 0.));
    });
}
```

These functions may run several times in a frame. They use current inputs without advancing time or assigning state. Adjustments run in declaration order. Ancestor clips always apply. Use `Ui::effect` with geometry for notifications and `Ui::after_frame` for work after drawing.

For a drag target inside an animated container, subtract
`at.placement_offset` from `at.bounds().origin()` to get the destination
without the ancestors' temporary translations. The result still includes
scrolling and normal layout. `at.inherited` gives the parent's origin in
window coordinates before this box's own layout offset.

## Input

Register `on_capture` for interception and `on_event` for bubbling. Wheel events only bubble. `cx.event_info()` supplies window coordinates, target and current node IDs, pointer kind, modifiers and click count. Use `cx.capture_pointer()` on a primary press to take the capture, or `cx.prevent_default()` to suppress default handling while allowing other listeners to run. Decorate a subtree with `pointer_events(PointerEvents::None)` to let pointer hits through it. Set a cursor with `View::cursor` or implement `Element::cursor` for a region within an element. A handler returns true to consume its event. Pointer positions arrive in element coordinates. Primary presses capture movement through release or cancellation. An `on_activate` surface is keyboard focusable. Tab and Shift+Tab traverse the current scope. Use `role`, `name`, `selected` and `enabled` to describe the control independently of its drawing. Use `View::interaction()` to read hover, press and focus state for a custom presentation.

On a toolbar button, use `.on_activate(…).focus_on_press(false)` to keep
the current selection and composition while clicking or tapping. The
button still participates in keyboard navigation. A lower-level
`Presentation` with `clickable` set and no focusable target on the path
also leaves focus alone. Pressing an empty area clears focus.

For a decision that depends on the event, call `cx.keep_focus_on_press()`
from a primary `PointerDown` handler during capture or bubbling. This skips
the automatic focus change for this press, including a touch release.
It leaves capture, activation and explicit focus requests intact.

To observe the whole window, use `ui.window().input()`. It reports the most recent device, modifiers and IDs of the focused, hovered and pressed views. Focus identifies the logical target even while the window is inactive. Check `window.info()` for window focus. During event handling use `cx.event_info()` for that event's coordinates. The signals describe the result after dispatch.

The pointer position and the active drag are separate signals. A preview can stay mounted while crossing drop targets or when scrolling removes its source.

```rust
use fuju::prelude::*;

fn preview(ui: &mut Ui) {
    let drag = ui.window().drag();
    let pointer = ui.window().pointer();
    ui.show(drag.select(Option::is_some), move |ui| {
        let label = drag.select(|data| {
            data.as_ref()
                .and_then(|d| d.get::<String>())
                .cloned().unwrap_or_default()
        });
        ui.text(label)
            .pointer_events(PointerEvents::None)
            .visible(pointer.select(Option::is_some))
            .position(pointer.select(|p| p.unwrap_or_default() + Point::new(10., 14.)));
    });
}
```

Inside a container, `ui.parent()` exposes its interaction, geometry and
target. This works inside `show` and `each` too. The handles belong to the
nearest layout box, so a late child can use the current hover state directly.
Add handlers to the container's returned view.

```rust
use fuju::prelude::*;

fn file_row(ui: &mut Ui, name: &str, remove: impl FnMut(&mut Cx) + 'static) {
    ui.row(|ui| {
        let row = ui.parent().interaction();
        ui.text(name).grow();
        ui.text("Delete")
            .visible(row.select(|s| s.hovered || s.focus_within))
            .on_activate(remove);
    }).focusable();
}
```

Positive `tab_index` values precede ordinary tab stops, in ascending order. Negative values keep a surface programmatically focusable and skip it on Tab. `interaction()` also reports focus within the subtree and whether to show a keyboard focus ring.

Use `on_shortcut` for key combinations. Register handlers on `ui.root()` during window construction for events that also apply without a focused child. `Target::action` queues a typed action starting at a particular node without changing keyboard focus. For a menu command, register `on_action::<MyAction>` and send a value through `App::action`. It visits handlers on the focused path until one consumes it. Pointer, keyboard and menu handlers can call the same model methods.

`Cx::key_input()` reports the physical position (for example `KeyQ`),
logical key, modifiers, repeat state and any prospective text. On desktop
the unmodified key follows the user's keyboard layout. Committed text
arrives separately. Custom hosts can send a `KeyInput` through
`App::key_input` and deliver `Event::Text` for unconsumed input.

Read a shortcut from configuration with `"Primary+Shift+P".parse::<Shortcut>()`.
Primary follows the window's editing convention. Concrete modifiers are
Ctrl, Cmd (Meta), Alt and Shift. Use `Ctrl++` for plus, `Ctrl--` for minus,
`Space` for the space bar and `Alt+[KeyQ]` to match a physical position.
For tests, `app.key_input("Ctrl-Enter".parse()?)` dispatches a concrete
press without typing text. Call `shortcut.press(convention)` to resolve a
relative shortcut first.

Use `bind_key` to send the same action as a menu item. A handler on
the focused control has the first chance to consume the press. If the
key reaches an ancestor with a matching binding, the action follows
the focus path. `capture_action` sees it from the window inward and
`on_action` from the focused control outward. Modals stop both paths.
Use `App::has_action` to query whether the path has a handler.
`WindowHandle::action` sends to the current focus after queued changes.

For heterogeneous command registries, use `view.bind_command` with
`Rc<dyn Any>` and `window.dispatch` with `Box<dyn Any>`. Both dispatch the
underlying concrete value, so a single typed handler serves both sources.

If closing the menu would change where the action goes, call
`window.after_requests(cx, move |cx| …)` after dispatch. It runs in the
same update once the UI requests and the focus and layout changes they
cause have settled. The window owns this callback. Even if the command
unmounts the menu, the callback still runs in the window's root scope.
Use `try_with` or `try_update` for captured state that might have gone
away. This callback does not wait for the OS to answer a clipboard
request or for the next frame.

A menu can use `ui.shortcuts()` to observe the focus path. Its first
snapshot arrives after layout. `map.for_action(&action)` returns the
nearest effective declaration with that action value. For an action that
has no equality implementation, inspect `map.bindings()` in order and
downcast each value with `binding.action::<MyAction>()`. A host can inspect
another target with `app.shortcuts_at(id)` without moving the focus.

Capture reservations, blocks, disabled bindings and the platform primary
modifier all participate in this lookup. A physical key and a logical key
remain distinct. The application decides how to display them. The map
describes declarations. It cannot predict which press a custom event handler,
text editor or input method will consume.

```rust
use fuju::prelude::*;

fn draft(ui: &mut Ui) {
    let value = ui.state(String::new());
    let window = ui.window();
    struct Submit;
    ui.column(|ui| {
        ui.text_field(value).multiline().size(320., 100.);
    })
    .on_action(move |cx, _: &Submit| {
        println!("{}", value.cloned(cx));
        value.set(cx, String::new());
        true
    })
    .capture_shortcut(Shortcut::logical("Enter", Modifiers::default()),
        move |cx| window.action(cx, Submit));
    ui.root().bind_key(Shortcut::primary("Enter"), Submit);
}
```

`capture_shortcut` takes the key before a child editor inserts a newline.
Shift+Enter remains available for line breaks. `capture_shortcut_when`
can turn this on or off from state. While composing, the input method
keeps its keys. The remote client [reserves these keys](remote.md#protocol-scope)
before the browser can change a field. To allow local event handlers to
run but block an ancestor binding or focus traversal, use `block_shortcut`.

The software keyboard has a separate return-key hint. A multiline field
can offer Send on a phone and keep hardware Enter for line breaks.

```rust
use fuju::prelude::*;

fn message(ui: &mut Ui) {
    let draft = ui.state(String::new());
    ui.text_field(draft).multiline()
        .field_options(FieldOptions {
            return_key: ReturnKey::Send,
            autocorrect: true,
            ..Default::default()
        })
        .on_event(move |cx, e| {
            if matches!(e, Event::Key { down: true, .. })
                && cx.key_input().and_then(|k| k.ime_action) == Some(ReturnKey::Send)
            {
                println!("{}", draft.cloned(cx));
                return true;
            }
            false
        });
}
```

By default a multiline keyboard inserts a newline. A single-line
keyboard offers Search for search fields and Done otherwise. On Android
and iOS explicit actions use the Enter route after committed text arrives.
A Return used to accept marked text stays with the input method.
The application decides whether to send, change focus or dismiss the
keyboard. Password and terminal fields ignore autocorrection. On the
web, the browser controls the software keyboard and receives the
`enterkeyhint` attribute. Use a capture shortcut to reserve Enter.

Use `on_pointer_down_outside` to close a panel on an outside press.
Returning `true` consumes the whole press, including its matching release
or long press, even if closing the panel removes it before the next frame.

### Drag and drop

Use `drag_source` to turn a press into a typed drag after movement, or after a touch and hold. The callback returns the value to carry, or `None` to decline. A drag owns that value until release or cancellation, even when the source row scrolls out of a lazy list. A target's `on_drop` receives a borrowed value and the drop point in local coordinates. Return false to pass the drop to an ancestor. Observe `Event::Drag` to draw feedback during enter, over and leave. A mounted source receives `DragFinished` with the result. Escape cancels a drag before it can dismiss a dialog.

A host can use `App::drag_external`, `drop_external` and `cancel_drag` for payloads supplied by the platform. File paths on desktop use `Vec<PathBuf>`. The window receives each group reported by its host. The winit adapter reports one path at a time.

### System Back

Use `view.on_back(enabled, handler)` when a screen owns a navigation
stack. A handler on `ui.root()` is available throughout the window except
across a modal focus boundary. Pass a binding for `enabled`, for example
`history.select(|items| !items.is_empty())`. The host uses
`app.can_go_back()` after flushing to decide whether to intercept system
Back. `app.go_back()` returns false at the root destination.

A Back request first goes to the top interactive popup. It follows
`dismiss_on_escape`. A protected popup prevents navigation underneath it.
With no popup, Back leaves full screen, then on a subsequent request it
walks the focus path from the focused element up to the root. The first
enabled handler wins. A plain BrowserBack key follows the same rule if
the key was left unhandled. `view.on_action_when` supplies conditional
handling for an application's own action types too.

### Popups

A popup owns an independent focus scope. Call `ui.popup(open, Some(anchor), build)` to align it to the anchor or pass `None` for a centered dialog. The popup keeps its logical parent's font and color and is arranged against the window. It flips above the anchor if needed. The first focusable descendant receives focus. Escape or an outside press closes the popup. Closing restores the previous focus if that element still exists.

Use `popup_with` for finer control. `PopupOptions` can be a constant or a binding. Use `Placement::At` for a window-space point, or choose a side of a node, an alignment, a gap and a margin. A popup follows the anchor as it moves and stays hidden when that anchor has no visible area. A modal can supply a backdrop and refuse dismissal by Escape or an outside press. Enable `dismiss_on_blur` for a menu that should disappear when its window loses focus.

For an anchor inside a custom element, use
`Placement::Relative { bounds: Some(rect), side: Side::Top }`. Supply a
window-space rectangle from the selection or caret. Binding the bounds
to `None` hides the popup without dropping its scope. In the same binding,
set `work_area` to `Some(info.get(rx).visual_viewport())` to keep the popup
above a soft keyboard and clear of safe-area insets. The default work area
is the whole window. Hosts drawing their own floating surfaces can use
`PopupOptions::position` for the same placement calculation.

Use `Placement::Parent(Side::Bottom)` to declare a popover inside its
trigger, before the trigger's builder has returned an ID. The anchor is
the nearest enclosing layout box. Structural helpers such as `show` do
not change it. The popover follows scrolling and transforms, and hides
when the anchor leaves the viewport. In a custom host,
`PopupOptions::position_in` accepts its full bounds when visible and `None` when hidden.

A `NonModal` popup stays in its enclosing focus scope. Pressing a menu item with no focus target in the popup preserves the current field and its selection. An outside press can both dismiss it and activate the target. A `Passive` popup lets input through, including when it contains a focusable element. The top interactive popup in the active scope handles dismissal. An ordinary surface, such as a row being renamed in place, can also register `on_pointer_down_outside`. Return true to consume that press.

## Text

Bind a `State<String>` to `text_field`. The editor owns selection and marked text. Preedit affects the displayed value and caret without changing the model. A commit writes through the state. Selection and composition offsets in the Rust API count UTF-8 bytes. The browser adapter translates the DOM's UTF-16 offsets.

Use `multiline` to wrap lines and insert line breaks with Enter. The built-in editor covers selection, clipboard text, grapheme movement and deletion, undo and redo. Long documents with specialized editing or highlighting can use `TextLayout`, `Editor` and an application element. Hit testing uses grapheme carets.

A native window blinks the caret in a focused editable field. Windows and the
GNOME settings portal supply the interval and the on/off setting. The fallback
is 500 ms between changes. Call `spec.app.set_caret_blink(None)` on a
`WindowSpec` for a steady caret, or pass `Some(duration)` to override the
interval. Typing and moving the caret restart the visible phase. A selection
or composition keeps it steady. Leaving the viewport, losing window focus,
occlusion and suspension stop the timer. The IME always gets the same geometry.

`App::new` and `App::with_text_system` start with a steady caret so a headless
test controls its own clock. Remote pages keep blinking local to browser
inputs. Server-painted fields stay steady to avoid sending idle frames.
Custom elements draw their own caret.

Undo keeps the changed UTF-8 ranges and both directed selections. Continuous
typing groups a word with its trailing spaces. Backspace and forward delete
each group in their own direction. Moving the caret, leaving the field,
pasting, replacing a selection or committing a composition separates steps.
Preedit and rejected input never enter history. Whole-buffer input hosts
infer single-grapheme edits from the text and caret on both sides of a change.
Each document keeps at most 500 steps and 8 MiB of edit payload, including
redo. A single edit larger than the budget clears history. A new edit
discards redo, and replacing the document with a different external value
discards both stacks.

### Keeping a draft when a field goes away

Use `ui.edit_buffer` for a draft that needs to keep its selection and undo
history across view changes. Mount it with `ui.editor`. The draft belongs
to the scope where you create it. A virtual list can create one inside
`Keyed::or_insert_with` using `EntryScope::edit_buffer`.

```rust
use fuju::prelude::*;

fn notes(ui: &mut Ui, expanded: Read<bool>) {
    let draft = ui.edit_buffer(Editor::default());
    ui.show(expanded, move |ui| {
        ui.editor(draft).multiline().height(100.).name("Notes");
    });
    ui.text(draft.select(|e| format!("{} bytes", e.text().len())));
    ui.text("Undo")
        .enabled(draft.select(Editor::can_undo))
        .on_activate(move |cx| draft.update(cx, Editor::undo));
}
```

Only one field can present a draft at a time. A single batch may swap
two conditional fields. Detaching cancels any input method composition
and releases the field's viewport, filter and input options. Committed
text and the directed selection stay with the draft. Use `with` to read
the editor, `select` for bindings and `update` for application edits.
`Editor::replace` participates in history. `Editor::sync` loads a new
value and clears history if the text changes. A late callback referring
to a particular draft can use `try_update` to detect its removal even
after a new entry has taken the same key.

### Application fonts

Supply TTF or OTF files to each native window that uses them. Each window
keeps its own set of faces. They stay available if the OS recreates the
surface. No system installation is needed.

```rust
use fuju::{native::WindowSpec, prelude::*};

fn window(body: Typeface, alternate: Typeface) -> Result<WindowSpec, String> {
    let label = body.at(16.)
        .with_fallbacks([alternate.family()])
        .with_features([FontFeature::TABULAR_NUMBERS]);
    WindowSpec::new_with_fonts("Clock", &[body, alternate], |ui| {
        let fonts = ui.window().text_system();
        let digits = label.clone();
        ui.text("10:28")
            .font(label)
            .width(fonts.select(move |s| s.measure("00:00", &digits).width));
    })
}
```

Use `new_with_fonts` when the initial build needs to measure text. The
chainable `with_fonts` installs the faces after the build. In bindings and
event handlers, `ui.window().text_system()` gives a read handle to the
same text system as layout. Use `select` for a single measurement or
`cloned(rx)` for a series of measurements. Bindings update when the
host replaces the inventory. A snapshot taken by `ui.peek` stays fixed.

Use `WindowContext::set_fonts` to replace the set on a running window.
Layout and painting change together. An empty slice returns to the system
inventory. If you run your own host, pass clones of the same inventory
to `App::with_text_system` and the renderer. On replacement, update both
`App::set_text_system` and the renderer's `set_fonts`.

`Typeface::at` starts with the face's embedded family, weight and style.
Set `weight` to request another weight. `FontFeature::new(*b"liga", 0)`
disables standard ligatures. Available weights, styles and features
depend on the font and platform. For the browser, [register the same
faces on both sides](remote.md#application-fonts).

### Editing from a host or an application

`View::editing` publishes the displayed text, directed selection and marked range. A mark is the temporary text under composition. Use `Target::edit` to send a `TextEdit` from an event handler or a menu. A host can use `App::text_input` to obtain the current snapshot, `text_position` and `text_rects` to answer platform queries and `apply_edit` to receive the result of an edit synchronously. Release borrows before calling a platform API that may call back into the application.

Offsets are UTF-8 byte positions in the displayed buffer, including any marked text. The selection in a new mark is relative to the insertion. `Unmark` commits it. `Cancel` restores the original selection. The snapshot converts ranges with `byte_range` and `utf16_range`. The methods reject offsets inside a surrogate pair or a UTF-8 scalar.

A custom input element implements `Element::text_input`, `caret`, `text_rects` and `text_position` in local coordinates. Handle `Event::Edit` for exact edits, `Text` for commits and `Preedit` for composition. For shortcuts use `EditingConvention::command`. Hosts can also send `Event::TextCommand` directly. The Apple convention uses Command for menu shortcuts and Option for words. The standard convention uses Control for both. A built-in field handles an editing command before it bubbles to a form. Multiline fields preserve the desired column across unequal lines.

Set a field's input purpose, length limit, caret and selection colors using `FieldOptions`. The length limit counts UTF-16 code units. `filter_edit` receives the proposed committed value, including edits from the remote page. Model assignments bypass these checks. A password field displays one bullet per grapheme and suppresses copy and cut. Application state and native browser fields still require the actual value. Keep sensitive input out of logs.

### Sampling a document

Use `view.layout_ref()` to collect a document's mounted fragments in a
selection controller. A `LayoutRef` is weak and reads the latest placement
without subscribing to changes. Call `geometry()` for its box and `text()`
for a paragraph. Both return `None` before placement and when hidden.
Discard entries for which `attached()` is false. A newly mounted row with
the same key has a new reference. In a `Branch::node` configuration,
collect the reference on every pass. A refresh retires the previous
reference while keeping the box, focus and editing session.

For a pointer in window coordinates, `paragraph.character_at(p)` returns
the starting UTF-8 offset of the grapheme under the pointer. It respects
clips and leaves the area beyond the text empty. Use `paragraph.hit(p)`
when dragging the end of a selection. This finds the nearest insertion
position even past the edge of a line. To reposition a floating handle
automatically when a fragment moves, observe `view.text_geometry()`.

### Styled text and selection

`TextOptions` controls alignment, direction, wrapping, line height, the number of lines and ellipsis. `line_clamp(2)` wraps and fits an ellipsis when text needs more than two lines. Pass a vector to `spans` to set fonts, colors, baseline offsets, underlines and strikethroughs. Ranges count UTF-8 bytes. An attribute inside a grapheme starts at the next grapheme. Later overlapping spans override the individual attributes they supply.

Use `TextSpan::object(offset, InlineObject::new(size))` to measure a custom
drawing at one U+FFFC. The offset is the UTF-8 start of the character.
A plain U+FFFC without the span remains text. The object contributes its
own width and can make a line taller. Set its first baseline or align it
to the letters, top or bottom using `InlineAlign`. Draw at
`layout.object_rect(offset)`. A hidden or elided box has no rectangle.
`TextGeometry::object_rect` returns the corresponding window coordinates.

Use `TextSpan::replacement(range, object)` for a token backed by ordinary
text, such as a mention or a link. Supply disjoint UTF-8 byte ranges
within paragraphs and update them with the text. Layout, hit testing and
keyboard navigation treat each token as one box. Selection and clipboard
offsets still refer to the original text. Use the start of the range to
look up the box and draw it.

An application can mount children at U+FFFC markers with
`inline_children`. Fuju measures each child, inserts the corresponding
span and places the view in the paragraph. For example, this application
uses the first replacement character for an attachment.

```rust
use fuju::prelude::*;

fn draft(ui: &mut Ui) {
    let body = ui.state(String::from("Read \u{fffc} before Friday."));
    let mut editor = ui.text_field(body).multiline().width(240.);
    let input = editor.editing();
    editor.inline_children(|ui| {
        let offset = input.select(|state| {
            state.as_ref().and_then(|s| s.text.find('\u{fffc}')).unwrap_or(usize::MAX)
        });
        ui.text("Notes.pdf")
            .padding_xy(5., 2.)
            .background(Color::hex(0xe2edf7))
            .radius(4.)
            .inline_at(offset, InlineAlign::Center);
    });
}
```

Use displayed offsets during composition. A missing or elided marker
leaves the child unplaced and outside the hit path. To release a deleted
attachment and its resources, remove the child with a structural builder.
The application owns attachment identities and the representation used
for copying and saving them. The editor itself stores a single U+FFFC.

For streaming text, bind the complete value. A multiline view keeps measured
paragraphs on either side of an edit when the width, fonts and styles allow
it. A change within a paragraph can affect all its wraps. For a growing log,
put independently changing entries in a virtual list so offscreen entries
need no text layout. Long text views submit only the lines around the
viewport. A custom element can use `TextLayout::line_range` and
`paint_lines` with a margin for glyphs that stick out beyond their line.
Full geometry remains available for selection and hit testing.

`TextLayout::styled` accepts the same options and spans for a custom element. Each line has visual runs with logical byte ranges. The platform shapes each styled directional run separately. A font or style boundary can therefore change ligatures or contextual forms. Use `layout.paint` when drawing text with the same geometry you measured. A logical selection can cover several disjoint rectangles on one line.

At a line wrap or a change in direction a caret has two possible positions. `hit_caret` and `caret_rect` preserve that distinction with `Affinity`. Use upstream for the end of the preceding run, downstream for the beginning of the next. For link handling, `cx.event_info()` includes the nearest text hit at the current node. `View::text_geometry` gives the application a read handle to the latest arranged text layout, its transform into the window and its clip. This includes padding, transforms and scrolling within a field. The handle reads `None` before arrangement or while the node is hidden.

## A custom element

```rust
use fuju::prelude::*;

struct Level {
    source: Read<f32>,
    value: f32,
}

impl Element for Level {
    fn update(&mut self, rx: &Rx, inv: &mut Invalidate) {
        self.value = self.source.get(rx).clamp(0., 1.);
        inv.paint();
    }

    fn measure(&mut self, limits: Limits, _: &dyn TextSystem) -> Size {
        limits.constrain(Size::new(180., 6.))
    }

    fn paint(&self, canvas: &mut Canvas<'_>) {
        let width = canvas.size.width * self.value;
        canvas.fill(Rect::new(0., 0., width, canvas.size.height), Color::hex(0x25644d), 3.);
    }
}

fn meter(ui: &mut Ui, source: Read<f32>) {
    ui.element(Level { source, value: 0. }).name("Level");
}
```

Reads in `update` register dependencies. Call `inv.layout()` instead of `inv.paint()` when the intrinsic size changes. The host can reuse local drawing commands across frames. Keep painting free of state changes. For simple static drawing use `ui.canvas`. For animated values use `ui.animate(source, duration, easing)` and bind the returned read handle. A transition can change target while in motion.

For custom curves, pass an ordinary Rust function to `ui.animate_with`.
It receives a fraction of the duration. A new destination starts at the last
shown value. Repeating a destination leaves the original deadline intact.
Numbers, points, sizes, rectangles, edge widths, corner radii and colors
implement `Interpolate`. Color fades use premultiplied sRGB. For rotation,
animate the angle and build the transform from that angle.

```rust
use fuju::prelude::*;
use std::time::Duration;

fn activity(ui: &mut Ui, busy: Read<bool>) {
    let phase = ui.cycle_while(Duration::from_secs(1), 0.25, move |rx| busy.get(rx));
    ui.row(|_| {})
        .size(30., 3.)
        .background(Color::hex(0x24878c))
        .opacity(phase.select(|v| 0.6 - 0.4 * (v * std::f32::consts::TAU).cos()))
        .visible(busy);
}
```

`cycle(period, rest)` repeats a phase from zero to one. `cycle_while`
also checks the supplied condition, which can track visibility. Inactive
cycles use the resting value and stop requesting frames. This includes
occluded and suspended windows and the system preference for reduced motion.
A new active interval starts at zero. The caller controls visibility within
the window, including a branch left mounted with `.visible(false)`.

### Containers with their own layout

Use `ui.element_with_children(element, |ui| { … })` to lay out ordinary children yourself. This works for an inline flow with links and embedded controls, for example. Implement `Element::layout`. Its `LayoutChildren` contains direct, visible children in source order, including the current contents of structural branches. Call `measure` or `measure_with_baseline` as often as necessary. Use `Limits::UNBOUNDED` for natural sizes, `Limits::loose` for an upper bound or `Limits::tight` for a fixed size. Return the desired size of the content area, excluding the container's padding and border.

The final pass supplies tight limits. Place each child at most once with `place` or `place_clipped`. Positions and optional clip rectangles are in the content area's coordinates. Placement order determines drawing order, with the last child on top for hit testing. An unplaced child keeps its state but leaves the interaction and accessibility trees. An element can implement `arrange` to save a final text layout or other geometry. This method receives the final content size, inherited font and text system after layout. Explicitly sized leaves can skip measurement altogether. The container draws its background and `paint` first, then children, then `paint_after`. Both paint callbacks use the outer box. A custom `hit_test` can narrow an element's own hit area.

Placements during trial passes have no effect. Use `is_final` when saving geometry for painting. Leave application state, selection and scrolling alone during all layout passes. Read reactive inputs in `update` and request a new layout with `inv.layout()`. For changes that only affect style, `layout_with(input, |style, value| …)` binds individual Taffy properties.

## Headless hosts

Give views stable `test_id` values. If a row template repeats an ID,
`App::find` prefers the frontmost match in the viewport, in hit-test
order. Use a unique ID when the test needs a specific instance.

Use `App::mount` to add content or register services on an existing
window. The function runs once in the window's root scope and can
return state handles. Call `app.flush()` before querying bounds.
To remove the content later, mount a `show`, `switch` or `compose`
and update its input.

Build `App::new`, install a text system, call `resize` and flush. The default `TestFonts` supplies deterministic metrics for tests. Supply the event loop's wake callback with `set_waker`. Deliver input via `event`, background changes via an inbox and synchronous model changes via `update`. If `next_wake()` returns a nonzero delay, wake the host again after that delay. When `needs_frame()` is true, call `tick()` and then `paint` or `scene`. In deterministic tests, use `advance(duration)` in place of `tick()`. The scene carries drawing commands and can be inspected without a device. See [the window tests](../tests/window.rs).

## Touch and clipboard

A primary touch starts a press. Movement past the touch slop (eight logical pixels by default) cancels the press in a scrollable region. The chosen scroller keeps the pan through release and momentum. The long-press delay and touch slop are available through `App::gesture_settings`. Consuming a raw `Touch` or a `LongPress` takes the contact away from tap recognition. `Pinch` reports the moving center, cumulative scale and clockwise rotation in radians. A host can supply touch IDs and timestamps through `App::contact`.

For a swipe inside a scrolling list, listen for `Event::Pan` in `on_event` or
`on_capture`. The first event has phase `Touch::Start` and already carries
the displacement that crossed the threshold. Return true for a direction
the view handles, for example `travel.x.abs() > travel.y.abs()`. Returning
false lets another handler or the list take it. The owner receives moves
and an end or cancellation in the same listener phase. Both the initial
position and the cumulative displacement are in window coordinates, so
moving the view with the finger does not feed back into the gesture.
A second contact cancels a pan before the pinch. A raw touch listener
also receives cancellation when ownership changes.

`scroll`, `scroll_x` and `scroll_both` choose the axes. For a fixed inner viewport inside a flex scroller, set `layout(|s| s.flex_shrink = 0.)` to keep the parent from shrinking that viewport. A trackpad gesture with reported phases stays with the same viewport, while a new scroll at the edge can reach an outer viewport. Control or Meta with the wheel is left to the application's zoom handler. Use `Event::Scrolled` to observe actual changes and `ScrollSource::is_user` to distinguish user input from focus, layout and programmatic scrolling.

Move focus into the viewport or one of its children to scroll by keyboard.
After application handlers, shortcuts and editors have had a chance to
handle the key, arrows move by 40 logical pixels. Page Up, Page Down,
Shift+Space and Space move by seven eighths of a page. Home and End go
to the start and end. Space activates a focused button or types a space
in an editable field first. A key can reach an outer scroller at an edge.
Keyboard motion reports `ScrollSource::Keyboard` and respects
`user_scroll(false)`. Horizontal offsets count from the left. A right-to-left
strip starts at the right edge, so Page Down moves toward smaller offsets.

A viewport can opt into middle-button scrolling with `.middle_scroll(true)`.
Hold the button and move away from the press to scroll. The innermost
participating viewport with overflow keeps the gesture, even at its edge.
An editor or a handler that consumes the press takes priority. Release the
button or press Escape to stop. To draw a marker, read
`ui.window().middle_scroll()` and place a non-interactive overlay at the
reported window position. Movement reports `ScrollSource::MiddleButton`.

The native host writes selected text before it removes a cut selection. If the system refuses the write, the selection and the undo history remain unchanged. Desktop hosts keep the clipboard connection open across events. On Linux the Wayland data control protocol requires compositor support. X11 is the fallback. Mobile clipboard shortcuts use UIPasteboard or Android ClipboardManager. The host has no built-in mobile touch editing menu.

Custom hosts can use `event_with_clipboard` with a writer returning a success flag. The plain `event` method accepts copied text into the application's local buffer. Retrieve it with `take_clipboard`.
## Accessibility for an application control

Use `role` and `name` on the element that owns the behavior. A control made
of several elements should have one clear accessible name. Use
`accessibility` to bind state that otherwise appears only in the drawing.

```rust
use fuju::prelude::*;

fn zoom(ui: &mut Ui, percent: State<f64>) {
    ui.text(percent.select(|v| format!("{v:.0}%")))
        .role(Role::Slider)
        .name("Zoom")
        .focusable()
        .accessibility(bind(move |rx| Accessibility {
            range: Some(ValueRange::new(25., 400., percent.get(rx), 5.)),
            orientation: Some(Orientation::Horizontal),
            ..Default::default()
        }))
        .on_access(move |cx, action| {
            if let AccessAction::SetNumber(value) = *action {
                percent.set(cx, value);
                return true;
            }
            false
        });
}
```

`App::access` handles focus, activation, scrolling and standard field changes.
It converts increment and decrement requests into a clamped number. The
application handles that number, expansion and context menus with
`on_access` or `Element::event`. A control also needs handlers for ordinary
pointer and keyboard input. The framework checks the current node lifetime,
modal scope and enabled state before dispatch.

Screen readers can send page and item requests as well as absolute offsets.
A page moves by the viewport's content size. Each viewport advertises
directions that have room to scroll. These actions report
`ScrollSource::Accessibility` and respect `user_scroll(false)`.

`selected` reports selection on tabs, options, rows and tree items. It also
supplies the default checked state of a check box, switch or radio button.
For a third state supply `checked: Some(Toggle::Mixed)`. Set `expanded` to
distinguish a collapsed branch from a leaf. A virtual list reports each
mounted row's one-based position and the full item count. A node whose
accessibility metadata sets `hidden` omits its entire subtree from the
semantic tree. Keep interactive content outside such subtrees.

Use `Role::Main` for the primary document and `Role::Complementary` for
supporting content such as an inspector beside it. Give each sidebar a
distinct name.

The native host maps this information to AccessKit. The browser host
maintains an ARIA mirror, including native range inputs for leaf sliders.
