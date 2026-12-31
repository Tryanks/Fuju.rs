use crate::{Color, Font, NodeId, Point, Rect};
use std::ops::Range;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Primary,
    Secondary,
    Middle,
    Other(u16),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    PointerDown {
        position: Point,
        button: Button,
        modifiers: Modifiers,
    },
    PointerUp {
        position: Point,
        button: Button,
        modifiers: Modifiers,
    },
    PointerMove(Point),
    PointerLeave,
    PointerCancel,
    Scroll {
        position: Point,
        delta: Point,
    },
    Key {
        key: String,
        down: bool,
        modifiers: Modifiers,
        repeat: bool,
    },
    Text(String),
    Preedit {
        text: String,
        selection: Option<Range<usize>>,
    },
    Paste(String),
    Copy,
    Cut,
    Files(Vec<std::path::PathBuf>),
    WindowFocus(bool),
    Focus(bool),
    Hover(bool),
    Activate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Role {
    #[default]
    Group,
    Button,
    Text,
    TextInput,
    Image,
    CheckBox,
    Link,
    List,
    ListItem,
    Scroll,
    Dialog,
    Slider,
    Document,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SemanticNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub role: Role,
    pub name: String,
    pub bounds: Rect,
    pub disabled: bool,
    pub focused: bool,
    pub selected: bool,
    pub focusable: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub text: String,
    pub selection: Range<usize>,
    pub bounds: Rect,
    pub multiline: bool,
    pub disabled: bool,
    pub clip: Rect,
    pub opacity: f32,
    pub placeholder: String,
    pub font: Font,
    pub color: Color,
}

/// Phases of a contact on a touch surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    Start,
    Move,
    End,
    Cancel,
}
