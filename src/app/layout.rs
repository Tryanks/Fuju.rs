use super::*;
use taffy::prelude::length;

impl Node {
    pub(super) fn typeset(&mut self, fonts: &dyn TextSystem, width: f32) {
        let width = if self.wrap {
            width.max(0.)
        } else {
            f32::INFINITY
        };
        if self.text_width == width {
            return;
        }
        let content = if let Some(e) = &self.editor {
            e.presented()
        } else if let Some(text) = &self.text {
            text.as_ref().into()
        } else {
            return;
        };
        self.text_layout = TextLayout::new(fonts, &content, &self.inherited_font, width);
        self.text_width = width;
        self.redraw = true;
    }
    pub(super) fn measure(&mut self, fonts: &dyn TextSystem, limits: Limits) -> Size {
        if let Some(el) = self.custom.as_mut() {
            return el.measure(limits, fonts);
        }
        if let Some(image) = self.image.as_ref() {
            return Size::new(image.width as f32, image.height as f32);
        }
        self.typeset(fonts, limits.max.width);
        self.text_layout.size
    }
    pub(super) fn rebuild(&mut self, fonts: &dyn TextSystem, focused: bool, native: bool) {
        self.redraw = false;
        self.cache.clear();
        let rect = Rect::from(self.local_size);
        let mut c = Canvas {
            fonts,
            size: self.local_size,
            commands: &mut self.cache,
        };
        if let Some((p, blur, color)) = self.shadow {
            c.draw(Paint::Shadow {
                rect: rect.offset(p),
                radius: self.radius,
                blur,
                color,
            })
        }
        let color = if self.pressed { self.active } else { None }
            .or(if self.hover { self.hot } else { None })
            .unwrap_or(self.bg);
        if color.a > 0 || self.border > 0. {
            c.draw(Paint::Quad {
                rect,
                color,
                radius: self.radius,
                border: self.border,
                border_color: self.border_color,
            })
        }
        if let Some(image) = &self.image {
            c.image(
                image.clone(),
                Rect::from(self.content_size).offset(self.padding),
                self.radius,
            )
        }
        if self.text.is_some() && !native {
            let font = &self.inherited_font;
            let color = self.inherited_color;
            let mut p = self.padding;
            if let Some(e) = &self.editor {
                p = p - e.offset;
                if e.text().is_empty() && e.composition.is_none() && !self.placeholder.is_empty() {
                    let y = self
                        .text_layout
                        .lines
                        .first()
                        .map_or(font.size, |l| l.baseline);
                    c.text(
                        self.padding + Point::new(0., y),
                        self.placeholder.as_str(),
                        font.clone(),
                        Color {
                            a: color.a / 2,
                            ..color
                        },
                    );
                }
                if let Some((s, _)) = &e.composition {
                    let start = e.selection().start;
                    for r in self.text_layout.selection(start..start + s.len()) {
                        c.fill(
                            Rect::new(r.x, r.bottom() - 1., r.width, 1.).offset(p),
                            color,
                            0.,
                        );
                    }
                } else {
                    for r in self.text_layout.selection(e.selection()) {
                        c.fill(
                            r.offset(p),
                            Color::rgba(56, 132, 245, if focused { 95 } else { 45 }),
                            0.,
                        );
                    }
                }
                if focused {
                    c.fill(
                        self.text_layout.caret(e.presented_caret()).offset(p),
                        color,
                        0.,
                    );
                }
            }
            for l in &self.text_layout.lines {
                if !l.text.is_empty() {
                    c.draw(Paint::Text {
                        origin: p + Point::new(0., l.baseline),
                        text: l.text.clone(),
                        font: font.clone(),
                        color,
                        width: l.metrics.width,
                    })
                }
            }
        }
        if let Some(el) = &self.custom {
            el.paint(&mut c)
        }
        self.foreground = c.commands.len();
        if let Some(el) = &self.custom {
            el.paint_after(&mut c)
        }
    }
}

impl Tree {
    fn flatten(&self, id: NodeId, out: &mut Vec<taffy::NodeId>) {
        let node = &self.nodes[id];
        if node.overlay.is_some() {
            return;
        }
        if node.fragment {
            for &child in &node.children {
                self.flatten(child, out)
            }
        } else {
            out.push(id.to_u64().into())
        }
    }
    fn collect_overlays(&mut self, id: NodeId) {
        if self.nodes[id].hidden || self.nodes[id].style.display == taffy::Display::None {
            return;
        }
        if self.nodes[id].overlay.is_some() {
            self.overlays.push(id)
        }
        for i in 0..self.nodes[id].children.len() {
            self.collect_overlays(self.nodes[id].children[i])
        }
    }
    fn prepare(&mut self, id: NodeId, font: Font, color: Color, in_stack: bool) -> bool {
        let n = &mut self.nodes[id];
        let font = n.font.clone().unwrap_or(font);
        let color = n.color.unwrap_or(color);
        if n.inherited_font != font {
            n.inherited_font = font.clone();
            n.text_width = f32::NAN;
            n.dirty = true;
            n.redraw = true
        }
        if n.inherited_color != color {
            n.inherited_color = color;
            n.redraw = true
        }
        let mut dirty = n.dirty;
        if dirty {
            let style = &mut n.layout.style;
            style.clone_from(&n.style);
            if in_stack && n.overlay.is_none() {
                style.grid_row = taffy::prelude::line(1);
                style.grid_column = taffy::prelude::line(1);
            }
            if n.hidden {
                style.display = taffy::Display::None
            }
            n.dirty = false;
        }
        let stacked = n.stack || (n.fragment && in_stack);
        let custom = n.layout.placed.is_some();
        let fragment = n.fragment;
        for i in 0..n.children.len() {
            dirty |= self.prepare(self.nodes[id].children[i], font.clone(), color, stacked);
        }
        if !fragment && (self.structure || (dirty && custom)) {
            let mut children = Vec::new();
            for &child in &self.nodes[id].children {
                self.flatten(child, &mut children)
            }
            if custom {
                children.retain(|&key| {
                    self.nodes[engine::node(key)].layout.style.display != taffy::Display::None
                });
            }
            if id == self.root {
                children.extend(
                    self.overlays
                        .iter()
                        .map(|id| taffy::NodeId::from(id.to_u64())),
                )
            }
            if children != self.nodes[id].layout.children {
                self.nodes[id].layout.children = children;
                dirty = true;
            }
        }
        if dirty {
            self.nodes[id].layout.cache.clear();
        }
        dirty
    }
    pub(super) fn compute(&mut self, fonts: &dyn TextSystem, size: Size) {
        let old = std::mem::take(&mut self.overlays);
        self.collect_overlays(self.root);
        self.structure |= old != self.overlays;
        let root = &mut self.nodes[self.root];
        let dims = taffy::Size {
            width: length(size.width),
            height: length(size.height),
        };
        if root.style.size != dims {
            root.style.size = dims;
            root.dirty = true
        }
        self.prepare(self.root, Font::default(), Color::BLACK, false);
        engine::compute(self, fonts, size);
        self.structure = false;
        self.layout_dirty = false;
    }
    pub(super) fn place_all(&mut self, fonts: &dyn TextSystem, size: Size) {
        for &id in &self.order {
            if let Some(n) = self.nodes.get_mut(id) {
                n.layout.visible = false;
            }
        }
        self.order.clear();
        self.paint_order.clear();
        self.place(self.root, fonts, Affine::IDENTITY, size.into(), 1., true);
        for i in 0..self.overlays.len() {
            let id = self.overlays[i];
            let node = &self.nodes[id];
            let mut owner = node.parent;
            while let Some(parent) = owner
                && self.nodes[parent].fragment
            {
                owner = self.nodes[parent].parent;
            }
            if owner.is_some_and(|p| !self.nodes[p].layout.visible) {
                continue;
            }
            let l = node.layout.result;
            let popup = node.overlay.unwrap();
            let p = if let Some(anchor) = popup.anchor {
                if !self.order.contains(&anchor) {
                    continue;
                }
                let a = self.nodes[anchor].bounds;
                let y = if a.bottom() + l.size.height <= size.height {
                    a.bottom()
                } else {
                    a.y - l.size.height
                };
                Point::new(a.x, y)
            } else {
                Point::new(
                    (size.width - l.size.width) / 2.,
                    (size.height - l.size.height) / 2.,
                )
            };
            let x = p.x.min(size.width - l.size.width).max(0.) - l.location.x;
            let y = p.y.min(size.height - l.size.height).max(0.) - l.location.y;
            self.place(id, fonts, Affine::translate(x, y), size.into(), 1., true)
        }
    }
    fn place(
        &mut self,
        id: NodeId,
        fonts: &dyn TextSystem,
        mut world: Affine,
        mut clip: Rect,
        mut opacity: f32,
        mut enabled: bool,
    ) {
        let skipped = self.nodes[id]
            .parent
            .is_some_and(|parent| self.nodes[parent].skip_input);
        let n = &mut self.nodes[id];
        n.skip_input = skipped || n.pointer_events == PointerEvents::None;
        if n.hidden || n.style.display == taffy::Display::None {
            return;
        }
        if !n.fragment {
            let l = n.layout.result;
            n.layout.visible = true;
            let size = Size::new(l.size.width, l.size.height);
            world = world * Affine::translate(l.location.x, l.location.y) * n.transform;
            n.world = world;
            n.bounds = world.bounds(size.into());
            n.viewport = n.bounds.intersection(clip);
            if n.clip {
                clip = n.viewport
            }
            n.draw_clip = clip;
            n.redraw |= n.local_size != size;
            n.local_size = size;
            n.padding = Point::new(l.padding.left + l.border.left, l.padding.top + l.border.top);
            n.content_size = Size::new(
                (size.width - n.padding.x - l.padding.right - l.border.right).max(0.),
                (size.height - n.padding.y - l.padding.bottom - l.border.bottom).max(0.),
            );
            n.typeset(fonts, n.content_size.width);
            if let Some(e) = &mut n.editor {
                e.reveal(&n.text_layout, n.content_size)
            }
            opacity *= n.opacity;
            enabled &= n.enabled;
            n.effective_opacity = opacity;
            n.effective_enabled = enabled;
            if n.scrollable {
                n.scroll_max = Point::new(
                    if n.style.overflow.x == taffy::Overflow::Scroll {
                        l.scroll_width().max(0.)
                    } else {
                        0.
                    },
                    if n.style.overflow.y == taffy::Overflow::Scroll {
                        l.scroll_height().max(0.)
                    } else {
                        0.
                    },
                );
                n.scroll.x = n.scroll.x.clamp(0., n.scroll_max.x);
                n.scroll.y = n.scroll.y.clamp(0., n.scroll_max.y);
                world = world * Affine::translate(-n.scroll.x, -n.scroll.y)
            }
            self.order.push(id);
            self.paint_order.push((id, false));
        }
        let after = n.custom.is_some();
        if let Some(placed) = &n.layout.placed {
            for i in 0..placed.len() {
                let (child, child_clip) = self.nodes[id].layout.placed.as_ref().unwrap()[i];
                let child_clip =
                    child_clip.map_or(clip, |local| clip.intersection(world.bounds(local)));
                self.place(child, fonts, world, child_clip, opacity, enabled)
            }
        } else {
            for i in 0..n.children.len() {
                let child = self.nodes[id].children[i];
                if self.nodes[child].overlay.is_none() {
                    self.place(child, fonts, world, clip, opacity, enabled)
                }
            }
        }
        if after {
            self.paint_order.push((id, true))
        }
    }
}
