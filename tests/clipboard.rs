use fuju::{App, Editor, Event, Modifiers, TextLayout};

fn shortcut(key: &str) -> Event {
    Event::Key {
        key: key.into(),
        modifiers: Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
        down: true,
        repeat: false,
    }
}

#[test]
fn a_cut_only_edits_the_selection_once_the_host_accepts_it() {
    let mut state = None;
    let mut app = App::new(|ui| {
        let draft = ui.state(String::from("A字B"));
        state = Some(draft);
        ui.text_field(draft).test_id("draft");
    });
    let draft = state.unwrap();
    let id = app.find("draft").unwrap();
    app.focus(Some(id));
    assert!(app.edit(id, "A字B".into(), 1..4));
    let before = app.field(id).unwrap();
    assert!(app.event_with_clipboard(shortcut("x"), |s| {
        assert_eq!(s, "字");
        false
    }));
    assert_eq!(app.field(id).unwrap(), before);
    assert_eq!(app.peek(|rx| draft.cloned(rx)), "A字B");
    assert!(app.take_clipboard().is_none());

    assert!(app.event_with_clipboard(Event::Copy, |s| s == "字"));
    assert_eq!(app.field(id).unwrap(), before);
    assert!(app.event_with_clipboard(Event::Cut, |s| s == "字"));
    assert_eq!(app.peek(|rx| draft.cloned(rx)), "AB");
    assert_eq!(app.field(id).unwrap().selection, 1..1);
    assert!(app.event(shortcut("z")));
    assert_eq!(app.field(id).unwrap(), before);
}

#[test]
fn headless_cut_remains_available_until_taken() {
    let mut app = App::new(|ui| {
        let draft = ui.state(String::from("abc"));
        ui.text_field(draft).test_id("draft");
    });
    let id = app.find("draft").unwrap();
    app.focus(Some(id));
    app.event(shortcut("a"));
    assert!(app.event(Event::Cut));
    app.event(Event::Text("other".into()));
    assert_eq!(app.take_clipboard().as_deref(), Some("abc"));
    assert!(app.take_clipboard().is_none());

    let mut editor = Editor::new("abc".into());
    editor.select(0, 2);
    let mut output = None;
    assert!(editor.handle(&shortcut("x"), &TextLayout::default(), &mut output));
    assert_eq!(output.as_deref(), Some("ab"));
    assert_eq!(editor.text(), "c");
}
