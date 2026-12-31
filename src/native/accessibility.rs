use crate::{App, Role};
use accesskit::{Action, Node, NodeId, Role as NativeRole, Tree, TreeId, TreeUpdate};
use std::collections::HashMap;

pub(super) fn update(app: &App, title: &str) -> TreeUpdate {
    let scale = f64::from(app.scale());
    let semantics = app.semantics();
    let root = NodeId(semantics[0].id.to_u64());
    let mut focus = root;
    let mut nodes: Vec<(NodeId, Node)> = Vec::with_capacity(semantics.len());
    let mut positions = HashMap::with_capacity(semantics.len());
    for entry in semantics {
        let id = NodeId(entry.id.to_u64());
        let role = if id == root {
            NativeRole::Window
        } else {
            match entry.role {
                Role::Group => NativeRole::Group,
                Role::Text => NativeRole::Label,
                Role::Button => NativeRole::Button,
                Role::Image => NativeRole::Image,
                Role::Link => NativeRole::Link,
                Role::Scroll => NativeRole::ScrollView,
                Role::TextInput => NativeRole::TextInput,
                Role::CheckBox => NativeRole::CheckBox,
                Role::List => NativeRole::List,
                Role::ListItem => NativeRole::ListItem,
                Role::Dialog => NativeRole::Dialog,
                Role::Slider => NativeRole::Slider,
                Role::Document => NativeRole::Document,
            }
        };
        let mut node = Node::new(role);
        if id == root {
            node.set_label(title)
        } else if entry.role == Role::Text {
            node.set_value(entry.name)
        } else if !entry.name.is_empty() {
            node.set_label(entry.name)
        }
        if entry.role == Role::TextInput
            && let Some(field) = app.field(entry.id)
        {
            if field.options.purpose == crate::InputPurpose::Password {
                node.set_role(NativeRole::PasswordInput);
            } else {
                if field.multiline {
                    node.set_role(NativeRole::MultilineTextInput);
                }
                node.set_value(field.text);
            }
            if field.options.read_only {
                node.set_read_only();
            } else {
                node.add_action(Action::SetValue)
            }
        }
        if entry.disabled {
            node.set_disabled()
        }
        if entry.focusable {
            node.add_action(Action::Focus)
        }
        if matches!(
            role,
            NativeRole::Button | NativeRole::CheckBox | NativeRole::Link
        ) {
            node.add_action(Action::Click)
        }
        if role == NativeRole::CheckBox {
            node.set_toggled(if entry.selected {
                accesskit::Toggled::True
            } else {
                accesskit::Toggled::False
            })
        }
        if role == NativeRole::ListItem {
            node.set_selected(entry.selected)
        }
        if entry.focused {
            focus = id
        }
        let b = entry.bounds;
        node.set_bounds(accesskit::Rect {
            x0: b.x as f64 * scale,
            y0: b.y as f64 * scale,
            x1: b.right() as f64 * scale,
            y1: b.bottom() as f64 * scale,
        });
        if let Some(parent) = entry.parent {
            let pos: usize = positions[&parent];
            nodes[pos].1.push_child(id);
        }
        positions.insert(entry.id, nodes.len());
        nodes.push((id, node));
    }
    TreeUpdate {
        nodes,
        tree: Some(Tree::new(root)),
        tree_id: TreeId::ROOT,
        focus,
    }
}

pub(super) fn act(app: &mut App, request: accesskit::ActionRequest) {
    let Some(id) = app
        .semantics()
        .iter()
        .find(|s| s.id.to_u64() == request.target_node.0)
        .map(|s| s.id)
    else {
        return;
    };
    match request.action {
        Action::Click => {
            app.activate(id);
        }
        Action::Focus => app.focus(Some(id)),
        Action::ScrollIntoView => app.reveal(id),
        Action::SetValue => {
            if let Some(accesskit::ActionData::Value(text)) = request.data {
                let end = text.len();
                app.edit(id, text.to_string(), end..end);
            }
        }
        _ => (),
    }
}
