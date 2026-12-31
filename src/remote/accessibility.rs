//! The browser mirrors the semantic tree and sends actions by generational id.
use super::{
    fields::Fields,
    wire::{Bytes, WINDOW},
};
use crate::{App, NodeId, Role, SemanticNode, Size};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Mirror {
    previous: Vec<SemanticNode>,
    size: Option<Size>,
    ids: HashMap<u64, NodeId>,
    fields: HashMap<NodeId, i32>,
}

impl Mirror {
    pub fn sync(
        &mut self,
        nodes: Vec<SemanticNode>,
        fields: &Fields,
        size: Size,
        title: &str,
        out: &mut Vec<Bytes>,
    ) {
        let inputs: HashMap<_, _> = nodes
            .iter()
            .filter_map(|n| Some((n.id, fields.id(n.id)?)))
            .collect();
        if self.previous == nodes && self.size == Some(size) && self.fields == inputs {
            return;
        }
        self.ids.clear();
        self.ids.extend(nodes.iter().map(|n| (n.id.to_u64(), n.id)));
        self.fields = inputs;
        self.size = Some(size);
        let mut children: HashMap<_, Vec<&SemanticNode>> = HashMap::new();
        for n in &nodes {
            let parent = n.parent.filter(|id| self.ids.contains_key(&id.to_u64()));
            children.entry(parent).or_default().push(n);
        }
        let roots = children
            .get(&None)
            .into_iter()
            .flatten()
            .map(|node| self.element(node, &children, 0., 0.))
            .collect::<Vec<_>>();
        let tree = json!({"lo":0,"hi":0,"attrs":{"role":"application","aria-label":title},
            "bounds":[0,0,size.width,size.height],"children":roots});
        let mut m = Bytes::message(34, WINDOW);
        m.int(fields.seen);
        m.text(&tree.to_string());
        out.push(m);
        self.previous = nodes;
    }

    fn element(
        &self,
        n: &SemanticNode,
        children: &HashMap<Option<NodeId>, Vec<&SemanticNode>>,
        x: f32,
        y: f32,
    ) -> Value {
        let id = n.id.to_u64();
        let r = n.bounds;
        let role = match n.role {
            Role::Text => "generic",
            Role::Button => "button",
            Role::TextInput => "textbox",
            Role::Image => "img",
            Role::CheckBox => "checkbox",
            Role::Link => "link",
            Role::List => "list",
            Role::ListItem => "listitem",
            Role::Dialog => "dialog",
            Role::Slider => "slider",
            Role::Document => "document",
            Role::Group | Role::Scroll => "group",
        };
        let clickable = matches!(n.role, Role::Button | Role::CheckBox | Role::Link);
        let mut attrs = json!({"role":role});
        if !n.name.is_empty() && n.role != Role::Text {
            attrs["aria-label"] = json!(n.name);
        }
        if n.disabled {
            attrs["aria-disabled"] = json!("true");
        }
        if n.role == Role::CheckBox {
            attrs["aria-checked"] = json!(n.selected.to_string());
        } else if n.selected {
            attrs["aria-selected"] = json!("true");
        }
        let mut node = json!({"lo":id as i32,"hi":(id>>32) as i32,"bounds":[r.x-x,r.y-y,r.width,r.height],
            "focus":n.focusable&&!n.disabled,"focused":n.focused,"click":clickable&&!n.disabled});
        if let Some(field) = self.fields.get(&n.id) {
            node["field"] = json!(field);
            node["attrs"] = json!({"aria-owns":format!("fuju-field-{field}")});
            node["fieldAttrs"] = attrs;
        } else {
            node["attrs"] = attrs;
            if n.role == Role::Text {
                node["text"] = json!(n.name);
            }
        }
        if let Some(kids) = children.get(&Some(n.id)) {
            node["children"] = Value::Array(
                kids.iter()
                    .map(|k| self.element(k, children, r.x, r.y))
                    .collect(),
            );
        }
        node
    }
    pub fn action(&self, app: &mut App, lo: i32, hi: i32, action: i32) {
        let key = (hi as u32 as u64) << 32 | lo as u32 as u64;
        if let Some(&id) = self.ids.get(&key) {
            match action {
                0 => {
                    app.activate(id);
                }
                1 => app.focus(Some(id)),
                _ => {}
            }
        }
    }
}
