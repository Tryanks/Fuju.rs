# State and UI lifetimes

A component can be an ordinary function taking `&mut Ui`. It runs once
per mount. Fuju remembers the nodes and reruns just the bindings whose
inputs changed. The examples below each run headlessly with
`default-features = false`.

## Inputs and callbacks

A property such as `.enabled(...)` accepts a constant, a state handle, a
read handle or a calculation made with `bind`. Forward such properties as
`impl Input<bool>`. Use `impl TextInput` for text, including borrowed labels.
Handlers own their captures and may be `FnMut`.

```rust
use fuju::prelude::*;

fn action(
    ui: &mut Ui,
    label: impl TextInput,
    enabled: impl Input<bool>,
    press: impl FnMut(&mut Cx) + 'static,
) {
    ui.text(label).enabled(enabled).on_activate(press).test_id("next");
}

fn main() {
    let mut app = App::new(|ui| {
        let page = ui.state(1_u32);
        let last = ui.memo(move |rx| page.get(rx) == 3);

        ui.row(|ui| {
            ui.text(bind(move |rx| format!("Page {}", page.get(rx))));
            action(ui, "Next", bind(move |rx| !last.get(rx)), move |cx| {
                page.update(cx, |v| *v += 1);
            });
        }).gap(8.0);
    });

    app.flush();
    let next = app.find("next").unwrap();
    assert!(app.activate(next));
    assert!(app.semantics().iter().any(|n| n.name == "Page 2"));
}
```

Pass a read-only handle down with `state.read()` and a callback up for
actions. Pass the writable `State<T>` itself when a child owns the edit,
as with `ui.text_field(draft)` and a `State<String>`.

### When updates happen

| Context | Operations |
| --- | --- |
| `&mut Ui` | Build children, create state, register bindings. Use `ui.peek(...)` for a one-time snapshot. |
| `&Rx` | Read dependencies for a binding, effect calculation or memo. |
| `&mut Cx` | Handle an event or inbox delivery. Read and write values, schedule tasks. |
| `&mut Tx` | Read and write model data inside `cx.batch(...)`. |

Use `.get(rx)` for a `Copy` value, `.cloned(rx)` to own a copy, or
`.with(rx, |value| ...)` to borrow one for the duration of a callback.
A calculation follows the values it read on its **latest** run, including
when it takes a different branch. A projection such as
`row.select(|r| r.title.clone())` is a calculation for one property.
`ui.memo(...)` caches a result for multiple consumers and stops propagation
when the new result compares equal.

The writer sees a change immediately. Reading a dirty memo recomputes it
on demand, even within the same batch. `set` compares the new value with
the old one. `update` marks it changed before handing out a mutable
reference. Returning an error keeps any writes already made.

Bindings apply their initial values when registered. Later changes settle
during a flush. Structural observers run first, then properties, then
effects. Within a phase Fuju uses registration order. This lets a parent
remove a row before its old child bindings run. `ui.effect(compute, apply)`
tracks reads in `compute` only. Writes by `apply` join the same flush.
The runtime stops a feedback loop after 100 runs of one observer in a flush.

### Models with their own storage

Prefer `State` or `Keyed` for data the UI owns. An existing model can
expose a `Dependency` alongside its value. Call `dependency.track(rx)`
inside the model's getter. Once a write is complete, call
`dependency.invalidate(tx)`, including when the value is removed. The
runtime coalesces notifications and refreshes a memo read in the same batch.
An unreported write leaves the previous result on screen. Give each window
its own subscription point when sharing a model between runtimes.

### One model, two windows

Keep the model in its owning window. Send the other window just the value it
displays. Both windows may run on the same thread, but a handle from one
runtime cannot be read through the other. Dropping the preview closes the
address without keeping the owner alive.

```rust
use fuju::prelude::*;

fn main() {
    let mut preview = App::new(|_| {});
    let (displayed, send) = preview.mount(|ui| {
        let label = ui.state(String::new());
        ui.text(label);
        let address = ui.inbox(move |cx, text| { label.set(cx, text); });
        (label.read(), address)
    });

    let mut editor = App::new(|_| {});
    let title = editor.mount(|ui| {
        let title = ui.state(String::from("Draft"));
        ui.text_field(title);
        ui.effect(move |rx| title.cloned(rx), move |_, value| {
            let _ = send.send(value);
        });
        title
    });
    editor.update(|cx| title.set(cx, String::from("Ready")));
    preview.flush();
    assert_eq!(preview.peek(|rx| displayed.cloned(rx)), "Ready");
}
```

## Keys and row state

Use `ui.each_by(snapshot, key, build)` for small collections supplied as
`Vec<T>` snapshots. Keys must be unique. Values compare with `PartialEq`
or a predicate supplied to `each_by_with`. A retained row receives the
current value through `Read<T>`.

For edits to a large ordered collection, use `Keyed<K, T>`. Subscribe to a
particular entry with `rows.item(rx, &key)`, even when the key is currently
absent. Read the returned handle to observe changes to its value. Reading
`rows.keys(rx)` or `rows.len(rx)` follows structural changes.

```rust
use fuju::prelude::*;

struct Thread {
    title: String,
}

fn main() {
    let mut model = None;
    let mut app = App::new(|ui| {
        let threads = ui.keyed::<String, Thread>();
        model = Some(threads);
        let selected = ui.state(None::<String>);

        ui.list(threads, move |ui, key, item| {
            let id = key.clone();
            ui.text(item.select(|t| t.title.clone()))
                .test_id(key)
                .height(24.0)
                .on_activate(move |cx| {
                    selected.set(cx, Some(id.clone()));
                });
        }).estimated_row_height(24.0).overscan(72.0).grow();
    });

    let threads = model.unwrap();
    let key = String::from("session-1");
    app.update(|cx| {
        threads.insert(cx, key.clone(), Thread { title: "Draft".into() });
    });
    let original = app.find(&key).unwrap();
    app.update(|cx| {
        cx.batch(|tx| {
            threads.update(tx, &key, |t| t.title.push_str(" saved"));
        });
    });
    assert_eq!(app.find(&key), Some(original));
    assert!(app.semantics().iter().any(|n| n.name == "Draft saved"));
}
```

- `ui.each` mounts all entries. `ui.list` mounts the viewport and an
  overscan margin. Give a list a bounded height. It measures mounted rows,
  estimates the rest and keeps the first visible key in place across
  edits. With `.follow_tail(true)` it starts at the end and follows new
  rows until the user scrolls away.
- Replacing or moving a key preserves the mounted row. Removing and then
  reinserting the same key creates a new entry, even within a batch.
- A row with keyboard focus stays mounted outside the virtual range. This
  preserves composition, selection and undo history during a long scroll.
  A row outside the range is released when it loses focus. Removing its
  key always releases it. Keep durable data in the model. For a hot entry, `rows.or_insert_with(cx, key,
  |owner| ...)` can create independently tracked fields with
  `owner.state(value)`. These fields live until the entry is removed.
- For a selection that should follow a replacement, save the key. To refer
  to one exact instance, save its handle and use `try_with` or
  `try_update`. Either returns `Err(Gone)` after the instance is removed.
  Disposing the collection's entire scope also wakes readers. A longer-lived
  observer must use `try_with` to handle that case. A strong read will panic.

A model that receives full snapshots can use `Keyed::reconcile` with an iterator of unique key/value pairs. It keeps each surviving entry, updates only changed values and removes entries missing from the snapshot. `reconcile_by` takes an equality function, such as `Arc::ptr_eq`. A changed key order resets the structural cursor. For individual updates, `insert`, `update`, `move_to` and `remove` avoid scanning a new snapshot.

### Controlling a virtual list

Keep the list view's `target()` to drive it from events. `scroll_to_row` accepts an index and a `ListAlign` value. The list estimates the position, mounts the row and corrects the offset using its measured height. `Nearest` only moves the viewport when needed. `follow_tail(cx, true)` jumps to the end and enables following. Pass false to keep the current place while more rows arrive.

`list_info()` returns a read handle. Its value includes the logical top row and fractional offset, the follow state, the total count and the mounted rows. Each mounted row gives its index, node ID, bounds and visible rectangle. A row in the overscan margin may have an empty visible rectangle. For a saved place in an unchanged order, use `restore_position`. To save across a reorder, store the row key with the offset and resolve its current index with `Keyed::index_of`. A mounted list maintains its own anchor during edits.

Mounted rows are in index order. A focused row outside the range can
leave a gap in those indices. Use `row(index)` to look up a specific row
and `visible()` for rows inside the viewport.

A new key creates a new row node, even when the replacement has the same
size. Prefer stable keys when reconciling data. If a layout effect itself
can replace rows, comparing entire snapshots can cause a feedback loop.
Use `previous.same_layout(&current)` to check the scroll state and row
rectangles independently of node identity. Save the latest snapshot before
using its row IDs for focus or hit testing.

`ListInfo::offset` and `max_offset` use double precision. The list subtracts the scroll distance before converting mounted positions to local `f32` coordinates. This keeps short wheel movements and fractional row gaps intact even in a long document. Use `scroll_by` for relative movement and `scroll_to_row` or `restore_position` for distant jumps. The generic window geometry and absolute `scroll_to` use `f32` and can lose precision at large offsets.

For scrollbars and location markers, take a `ListMetrics` handle with
`view.list_metrics()` or `app.list_metrics(id)`. It reads the same index
used for scroll jumps without copying it. `extent()` includes gaps,
`row(index)` excludes the following gap, and `measured(index)` distinguishes
actual heights from estimates. `position(y)` and `offset(position)` convert
between logical positions and distances in the document. The origin excludes
padding. The handle is weak and queries outside a settled layout may return
`None`. These queries do not subscribe to changes. Use `list_info()` to
observe the viewport and query the index in response.

Use `remeasure` when an external source such as a font service changes the
intrinsic sizes of a range of rows. It invalidates cached heights without
mounting offscreen rows.

If a particular row will hold a large image or a page of history, call
`target.remeasure_with_estimate(cx, index..index + 1, height)` to reserve its expected
height in logical pixels, excluding the gap. A longer range applies the same
estimate to each row. The list resolves the range after pending model edits.
The estimate follows the row on a move and `metrics.measured(index)` stays
false until layout measures the row.

Estimates belong to a particular content width. When that width changes,
supply a new estimate even if the estimated height stays the same. A list
can change width when a sidebar opens while the window stays the same size.
Read `geometry.get(rx).content.width` from the list's geometry handle in
a memo so that scrolling alone does not trigger another measurement.
In a headless test, call `app.flush()` after `app.resize(...)` before
querying the updated metrics.

A collection reset or `remeasure` also discards estimates. When refreshing a
range and supplying new estimates together, call `remeasure` first.

### Mixing different views

Use `ui.compose` when the application receives a description of a region
whose members have different types. The first closure reads state. The
second emits sibling keys in the desired order, using ordinary control
flow. A builder passed to `once`, `bind` or `group` runs once for a
member, including when that member moves.

```rust
use fuju::prelude::*;

fn panel(ui: &mut Ui, status: Read<Option<String>>, compact: Read<bool>) {
    ui.compose(
        move |rx| (status.cloned(rx), compact.get(rx)),
        |out, (notice, compact)| {
            out.group(
                "body", compact,
                |ui, small| ui.column(|_| {}).gap(small.select(|s| if *s { 4. } else { 12. })),
                |rows| {
                    if let Some(message) = notice {
                        rows.bind("notice", message, |ui, text| { ui.text(text); });
                    }
                    rows.once("editor", |ui| {
                        let draft = ui.state(String::new());
                        ui.text_field(draft).name("Draft");
                    });
                },
            );
        },
    );
}
```

The input keeps its selection and marked text while the notice appears,
changes or disappears. A group's children follow any fixed children created
by its builder. Keys are unique within a parent. Moving to another parent,
removing the key, or changing the member kind or its value type creates a
new lifetime. Change the key when switching builders for the same type.

Use `once` for stable captures. For changing arguments, use the read handle
passed to `bind` or `group` inside bindings and event callbacks. The
`bind_by` and `group_by` variants accept a comparison for data that cannot
derive `PartialEq`. A true comparison retains the old value, including its
callbacks. Values may be owned and non-cloneable.

### Hosting a tree described by the application

An application that already produces boxes with resolved properties
can emit each box with `Branch::node`. Use it when both properties and
listeners come from a description that may change together. The key
identifies the box among its siblings. A match preserves its identity,
focus, scroll position and mounting scope.

```rust
use fuju::{App, Presentation};

fn main() {
    let mut app = App::new(|_| {});
    let count = app.mount(|ui| {
        let count = ui.state(0_u32);
        ui.compose(move |rx| count.get(rx), move |branch, n| {
            let label = Presentation {
                test_id: "total".into(),
                text: Some(format!("Total {n}").into()),
                ..Default::default()
            };
            branch.node("total", label, |view, _| {
                view.on_activate(move |cx| count.update(cx, |n| *n += 1));
            }, |_| {});
        });
        count
    });
    app.flush();
    let id = app.find("total").unwrap();
    app.update(|cx| count.set(cx, 12));
    assert_eq!(app.find("total"), Some(id));
}
```

The configuration closure runs for **each emission**. Bindings, effects,
event handlers and custom elements from the previous description expire.
Use the second argument (`fresh`) to install an inbox or a disposal hook
once. Emit the children in the last closure. To delegate measurement and
placement, call `view.set_element(element, true)`. With `false`, ordinary
layout places children and the element can supply custom painting.

Use `view.observe_geometry` for the final position and scroll offset, or
`view.observe_children` for the children's window rectangles in order.
Replacing the listener on an unchanged box does not report the same
measurement again. Update a model in the callback only if the result
changes what should be displayed.

For an application-owned editor, supply one `Rc<RefCell<Editor>>` to
one box at a time. Reuse it across emissions to preserve selection, undo
history and composition. An `on_edit` handler can borrow the editor after
the edit, including changes to the selection. After changing the editor
in the application, invalidate the source of the description. Use
`editor.geometry()` to query the last mounted text layout.

### Attaching behavior to an existing view

A helper can accept a view, subscribe to its geometry and return the
view for further configuration. The parent `Ui` remains borrowed for
the lifetime of that view. The subscriptions, inbox and cleanup below
all belong to the scope that built the view.

```rust
use fuju::{Addr, prelude::*};

fn link_scroller(
    mut view: View<'_>,
    report: impl Fn(Option<Point>) + 'static,
    connect: impl FnOnce(Addr<Point>),
) -> View<'_> {
    let target = view.target();
    let offset = view.geometry();
    let report = std::rc::Rc::new(report);
    let notify = report.clone();
    view.effect(
        move |rx| offset.get(rx),
        move |_, g| {
            if g.arranged {
                notify(Some(g.scroll));
            }
        },
    );
    connect(view.inbox(move |cx, p| target.scroll_to(cx, p)));
    view.on_dispose(move || report(None));
    view
}
```

A `Branch::group` builder can return this decorated view. Moving the
group keeps its address. Removing the group closes the address, even
if another group later appears under the same key. Both `ui.element`
and `ui.element_with_children` accept a concrete element or a
`Box<dyn Element>` selected by an application factory.

## Tasks and lifetimes

Calling a helper function leaves the current scope unchanged. `ui.scope`
creates a child lifetime. A branch built with `ui.show` owns its children
until the condition becomes false. `.visible(false)` keeps
the node and its state mounted.

State handles are cheap to copy, stay on their UI thread and never keep
an owner alive. To deliver a result from a worker, use the weak,
thread-safe address returned by `ui.inbox` or `cx.inbox`.

```rust
use fuju::prelude::*;

fn main() {
    let mut output = None;
    let mut app = App::new(|ui| {
        let log = ui.state(String::new());
        ui.text(log);
        output = Some(ui.inbox(move |cx, chunk: String| {
            log.update(cx, |s| s.push_str(&chunk));
        }));
    });

    let tx = output.unwrap();
    std::thread::spawn(move || {
        tx.send("Hello".into()).unwrap();
        tx.send(" world".into()).unwrap();
    }).join().unwrap();
    app.flush();
    assert!(app.semantics().iter().any(|n| n.name == "Hello world"));
}
```

The join above makes the example deterministic. In an interactive host,
let the worker run independently. The address wakes the UI loop.
Messages are delivered in queue order at the start of a flush.
`App::flush` takes the batch already waiting. It settles the visible rows,
geometry and bindings for that batch before taking any messages posted
during delivery. A producer can keep a stream going without extending a
layout pass. For bulk work, batch records before posting. The inbox has
no capacity limit.

Dropping the last address schedules the callback and its captures for
release on the UI thread, after messages already in the queue. Disposing
the receiver's scope closes the address immediately and discards any
undelivered messages. A send to a closed address returns the message.
If a callback captures a clone of its own address, that clone keeps it
alive. Put such a receiver in a child scope to release it independently.

`ui.task(future)` and `cx.task(future)` poll a local future on the UI
thread. Use an inbox to apply results. Keep blocking work off that
thread. Removing a scope drops its pending futures, which can interrupt
them at any await point. Put work that must survive a row in a longer-lived
owner, such as the application model.

### Time and geometry

Use `ui.after(delay, callback)` during construction or `cx.after` from a
handler. A delayed action asks the host to wake once at its deadline. An
animation can use `cx.on_frame(|cx, dt| …)`, which repeats while the callback
returns true. Each returns a `Timer` that follows its scope. Use
`timer.cancel(cx)` to stop it early.

- `next_frame` runs on a tick, before layout.
- `cx.next_window_frame` runs at the same time but belongs to the root.
  Use it for shared animation or repaint queues that outlive the initiating
  control. Capture a weak handle to anything that might disappear.
- `after_frame` queues work for the UI turn after a primary paint. This is
  useful when a new branch first needs its arranged geometry. Capturing a
  secondary scene leaves these waiters alone. Completion means that the host
  produced the drawing commands. A display or network acknowledgement can
  arrive later.

Use the same clock from a local async task. Waiting starts when the future
is polled. Every successful wait returns the elapsed time on the UI clock.

```rust
use fuju::prelude::*;
use std::time::Duration;

fn measure(ui: &mut Ui) {
    let mut panel = ui.column(|_| {}).size(160., 48.);
    let bounds = panel.geometry();
    let summary = ui.state(String::new());
    let measured = ui.inbox(move |cx, elapsed: Duration| {
        let size = bounds.get(cx).bounds.size();
        summary.set(cx, format!("{} × {} at {elapsed:?}", size.width, size.height));
    });
    let clock = ui.clock();
    ui.task(async move {
        if let Ok(at) = clock.after_frame().await {
            let _ = measured.send(at);
        }
    });
    ui.text(summary);
}
```

A clock is weak and local. `clock.sleep(duration)` and `clock.next_frame()`
share the timer scheduler. Dropping a wait removes its deadline. A task in a
longer-lived scope awaiting a shorter-lived clock receives `Err(Gone)` if
the clock's owner disappears. For a deterministic test call
`app.advance(duration)`, then `app.scene()` and `app.flush()`. Manual time
continues until `app.tick()` resumes wall time. A custom host using the
runtime directly calls `Runtime::frame_finished` after its primary paint.

Normal removal cancels tasks, closes inboxes and disposes child scopes.
Registered `on_dispose` callbacks run after child cleanup, in reverse
registration order within each scope. Dropping the app closes the root.

## Errors

A strong read or write through a disposed handle panics in all builds.
A handle from a different runtime is always a programming error, including
when used with a weak operation.

A panic escaping a runtime callback marks the runtime as failed and
continues unwinding to the host. Outstanding addresses close and further
flushes do no work. Pending input and paint events do not restart the app.
The host can close the window without running the application's close guards.
Drop the affected runtime immediately. Calls such as `update` and `peek`
that require an application result cannot run after failure.
Rust destructors run but
application cleanup callbacks are skipped. A custom host that catches a
panic outside the runtime, such as during painting, must also mark the
affected runtime failed with `App::mark_failed` or `Runtime::mark_failed`. This protection relies
on unwinding. A build configured with `panic = "abort"` exits immediately.
