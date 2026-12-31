use fuju::*;
use std::{cell::Cell, rc::Rc, time::Duration};
fn key(name: &str) -> Event {
    Event::Key {
        key: name.into(),
        modifiers: Modifiers::default(),
        down: true,
        repeat: false,
    }
}
fn click(app: &mut App, position: Point) {
    let modifiers = Modifiers::default();
    let button = Button::Primary;
    app.event(Event::PointerDown {
        position,
        button,
        modifiers,
    });
    app.event(Event::PointerUp {
        position,
        button,
        modifiers,
    });
}

#[test]
fn nested_targets_capture_then_activate_and_retire_the_focused_branch() {
    let mut app = App::new(|ui| {
        let open = ui.state(true);
        let count = ui.state(0);
        ui.column(|ui| {
            ui.show(open, move |ui| {
                ui.row(|ui| {
                    ui.text("close");
                })
                .on_activate(move |cx| {
                    assert_eq!(count.get(cx), 1);
                    open.set(cx, false);
                })
                .padding(5.25)
                .test_id("close");
            });
            ui.text(count.select(|n| n.to_string()));
        })
        .on_capture(move |cx, event| {
            if matches!(event, Event::Activate) {
                count.update(cx, |n| *n += 1);
            }
            false
        });
    });
    app.flush();
    let close = app.find("close").unwrap();
    click(&mut app, Point::new(10., 9.));
    assert_eq!(app.focused(), None);
    assert!(app.bounds(close).is_none());
    assert!(!app.activate(close));
    assert!(app.semantics().iter().any(|n| n.name == "1"));
}

#[test]
fn composition_is_local_until_commit_and_backspace_deletes_a_grapheme() {
    let mut model = None;
    let mut app = App::new(|ui| {
        let v = ui.state(String::new());
        model = Some(v);
        ui.text_field(v).width(70.).test_id("field").padding(3.25);
        ui.text("disabled").focusable().enabled(false);
        ui.text("next").focusable().test_id("next");
    });
    let v = model.unwrap();
    app.event(key("Tab"));
    let id = app.find("field").unwrap();
    assert_eq!(app.focused(), Some(id));
    let before = app.caret().unwrap();
    app.event(Event::Preedit {
        text: "pin".into(),
        selection: Some(3..3),
    });
    assert!(app.caret().unwrap().x > before.x);
    assert!(app.peek(|rx| v.cloned(rx)).is_empty());
    app.event(Event::Text("拼👩‍💻".into()));
    app.event(key("Backspace"));
    assert_eq!(app.peek(|rx| v.cloned(rx)), "拼");
    app.event(Event::Key {
        key: "a".into(),
        down: true,
        repeat: false,
        modifiers: Modifiers {
            ctrl: true,
            ..Default::default()
        },
    });
    app.event(Event::Cut);
    assert_eq!(app.take_clipboard().as_deref(), Some("拼"));
    app.event(Event::Key {
        key: "z".into(),
        down: true,
        repeat: false,
        modifiers: Modifiers {
            meta: true,
            ..Default::default()
        },
    });
    assert_eq!(app.field(id).unwrap().text, "拼");
    assert!(!app.edit(id, "拼".into(), 1..2));
    app.event(key("Tab"));
    assert_eq!(app.focused(), app.find("next"));
}
#[test]
fn subpixel_scrolling_repositions_cached_draws_without_repainting() {
    let draws = Rc::new(Cell::new(0));
    let mut app = App::new(|ui| {
        ui.scroll(|ui| {
            let draws = draws.clone();
            ui.canvas(move |c| {
                draws.set(draws.get() + 1);
                c.fill(c.size.into(), Color::BLACK, 0.);
            })
            .height(90.5)
            .test_id("target");
        })
        .size(80.5, 35.125)
        .transform(Affine::translate(0.125, 0.375))
        .test_id("scroll");
    });
    let a = app.scene();
    assert_eq!(a.items[0].origin, Point::new(0.125, 0.375));
    app.event(Event::Scroll {
        position: Point::new(8., 5.),
        delta: Point::new(0., 2.75),
    });
    app.resize(app.size(), 1.25);
    let b = app.scene();
    assert_eq!(b.items[0].origin.y, -2.375);
    assert_eq!(b.items[0].clip.height, 35.125);
    assert_eq!(draws.get(), 1);
    assert_eq!(app.hit_test(Point::new(3., 10.)), app.find("target"));
    assert_ne!(app.hit_test(Point::new(3., 50.)), app.find("target"));
    assert!(!app.needs_frame());
}
#[test]
fn retarget_animation_uses_previous_interpolated_value_and_goes_idle() {
    let mut target = None;
    let mut app = App::new(|ui| {
        let width = ui.state(10.);
        target = Some(width);
        let animated = ui.animate(width.read(), Duration::from_secs(1), Easing::Linear);
        ui.spacer().width(animated).test_id("animated");
    });
    let id = app.find("animated").unwrap();
    let target = target.unwrap();
    app.update(|cx| target.set(cx, 110.));
    app.advance(Duration::from_millis(500));
    assert_eq!(app.bounds(id).unwrap().width, 60.);
    app.update(|cx| target.set(cx, 20.));
    app.advance(Duration::from_millis(250));
    assert_eq!(app.bounds(id).unwrap().width, 50.);
    app.advance(Duration::from_millis(750));
    app.scene();
    assert_eq!(app.bounds(id).unwrap().width, 20.);
    assert!(!app.needs_frame());
}

#[test]
fn a_popup_flips_above_the_anchor_and_scopes_actions_and_tab() {
    struct Save;
    let mut app = App::new(|ui| {
        let open = ui.state(false);
        ui.spacer();
        let button = ui
            .text("Open")
            .on_activate(move |cx| {
                open.set(cx, true);
            })
            .test_id("anchor")
            .id();
        ui.popup(open, Some(button), |ui| {
            ui.text("Save")
                .on_action::<Save>(|_, _| true)
                .focusable()
                .test_id("save");
        });
    });
    app.resize(Size::new(240., 100.), 1.);
    app.event(key("Tab"));
    let button = app.find("anchor").unwrap();
    app.event(key("Enter"));
    let save = app.find("save").unwrap();
    assert!(app.bounds(save).unwrap().bottom() <= app.bounds(button).unwrap().y + 0.001);
    app.event(key("Tab"));
    assert_eq!(app.focused(), Some(save));
    assert!(app.action(Save));
    app.event(key("Escape"));
    assert_eq!(app.focused(), Some(button));
    assert!(!app.action(Save));
}

#[test]
fn a_pan_cancels_activation_even_when_release_is_inside_the_same_row() {
    let taps = Rc::new(Cell::new(0));
    let mut app = App::new(|ui| {
        ui.scroll(|ui| {
            let taps = taps.clone();
            ui.row(|_| {})
                .height(400.)
                .on_activate(move |_| taps.set(taps.get() + 1));
        })
        .height(100.)
        .test_id("list");
    });
    for (i, y) in [48., 27.5].into_iter().enumerate() {
        let id = i as u64;
        app.touch(id, Touch::Start, Point::new(8., 50.));
        app.touch(id, Touch::Move, Point::new(8., y));
        app.touch(id, Touch::End, Point::new(8., y));
        assert_eq!(taps.get(), 1);
    }
    assert_eq!(
        app.scroll_offset(app.find("list").unwrap()).unwrap().y,
        22.5
    );
}

#[test]
fn disabled_content_is_still_inside_an_open_popup() {
    let mut app = App::new(|ui| {
        let open = ui.state(true);
        ui.popup(open, None, |ui| {
            ui.text("Save")
                .enabled(false)
                .test_id("disabled")
                .size(80., 36.);
        });
    });
    app.flush();
    let id = app.find("disabled").unwrap();
    let p = app.bounds(id).unwrap().origin() + Point::new(2., 2.);
    click(&mut app, p);
    assert!(app.bounds(id).is_some());
    click(&mut app, Point::new(0., 0.));
    assert!(app.bounds(id).is_none());
}

#[test]
fn a_handler_can_focus_and_reveal_a_field_without_borrowing_the_layout() {
    let mut app = App::new(|ui| {
        let mut field = None;
        let mut scroller = ui
            .scroll(|ui| {
                ui.text("heading").height(180.);
                let draft = ui.state(String::new());
                field = Some(ui.text_field(draft).height(30.).test_id("input").target());
            })
            .height(90.);
        let offset = scroller.geometry();
        ui.text(offset.select(|g| format!("Offset {:.0}", g.scroll.y)));
        ui.text("Edit")
            .on_activate(move |cx| field.unwrap().focus(cx))
            .test_id("edit");
    });
    app.scene();
    app.activate(app.find("edit").unwrap());
    assert_eq!(app.focused(), app.find("input"));
    assert!(app.semantics().iter().any(|s| s.name == "Offset 120"));
}

#[test]
fn stack_aligns_the_new_branch_when_a_switch_changes() {
    let mut index = None;
    let mut app = App::new(|ui| {
        let active = ui.state(0);
        index = Some(active);
        ui.stack(|ui| {
            ui.text("under").test_id("base");
            ui.switch(active, |ui, key| {
                ui.text(format!("page {key}")).test_id("page");
            });
        });
    });
    app.flush();
    let old = app.find("page").unwrap();
    app.update(|cx| index.unwrap().set(cx, 1));
    let page = app.find("page").unwrap();
    assert_ne!(old, page);
    assert_eq!(
        app.bounds(page).unwrap().origin(),
        app.bounds(app.find("base").unwrap()).unwrap().origin()
    );
}
