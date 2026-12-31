//! Fuju — a retained user interface with scope-owned state.
//! See the examples for a complete native and remote application.
#![deny(unsafe_op_in_unsafe_fn)]
pub mod reactive;
pub use reactive::*;
mod animation;
pub use animation::*;
mod paint;
pub use paint::*;
mod event;
pub use event::*;
mod text;
pub use text::*;
mod ui;
pub use ui::*;
mod app;
pub use app::*;
mod edit;
pub use edit::Editor;
pub use taffy;
#[cfg(all(feature = "native", target_vendor = "apple"))]
pub mod apple;
#[cfg(all(feature = "native", any(target_os = "linux", target_os = "android")))]
pub mod gpu;
#[cfg(feature = "native")]
mod instances;
#[cfg(feature = "native")]
pub mod native;
#[cfg(feature = "remote-web")]
pub mod remote;
#[cfg(feature = "webview")]
pub mod webview;
#[cfg(all(feature = "native", target_os = "windows"))]
pub mod win;
pub mod prelude {
    pub use crate::{
        Affine, Affinity, App, Button, Canvas, Color, Cursor, Cx, DragData, DragPhase, Easing,
        Element, Event, Font, Geometry, Image, Input, Invalidate, Keyed, LayoutChildren, Limits,
        ListAlign, ListInfo, ListPosition, Modifiers, NodeId, Paint, PaintTarget, Placement, Point,
        PointerEvents, PointerKind, PopupAlign, PopupMode, PopupOptions, Read, Rect, Role, Rx,
        ScrollSource, Size, State, Target, TextAlign, TextDirection, TextGeometry, TextHit,
        TextInput, TextLayout, TextOptions, TextSpan, TextStyle, TextSystem, Touch, Ui, View, bind,
    };
}
