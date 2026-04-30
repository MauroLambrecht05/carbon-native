// Scene graph + Taffy layout integration.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use taffy::{prelude::*, NodeId as TaffyNodeId};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PaintProps {
    /// 0xAARRGGBB. None = no fill.
    pub background: Option<u32>,
    /// 0xAARRGGBB.
    pub color: Option<u32>,
    pub font_size: Option<f32>,
    pub border_radius: f32,
    pub text: Option<String>,
    /// GPU canvas surface id (Phase 1). Set by `__cm_set_prop(id, "canvas_id", "<n>")`
    /// from the JS-side <canvas> intrinsic. The paint loop reads this and blits
    /// the corresponding wgpu surface's pixels into the tiny-skia pixmap.
    pub canvas_id: Option<u32>,
    /// flex direction: row|column
    pub flex_direction: Option<String>,
    /// justifyContent / alignItems shorthand strings (CSS-like)
    pub justify_content: Option<String>,
    pub align_items: Option<String>,
    pub padding: Option<f32>,
    pub padding_x: Option<f32>,
    pub padding_y: Option<f32>,
    pub gap: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    /// JS click handler id present in the JS-side map (we don't store the fn here).
    pub clickable: bool,
}

#[derive(Debug, Clone)]
pub enum NodeKind {
    View,
    Text,
    Button,
    /// GPU-backed offscreen surface. The actual pixels live in the
    /// global registry in `gpu.rs`; here we just store the id via
    /// `props.canvas_id` and a layout-box width/height. Paint phase
    /// reads back the surface and blits it.
    Canvas,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: u32,
    pub tag: String,
    pub kind: NodeKind,
    pub props: PaintProps,
    pub children: Vec<u32>,
    pub computed_layout: Option<taffy::Layout>,
    pub taffy_id: Option<TaffyNodeId>,
}

pub struct Scene {
    pub nodes: HashMap<u32, Node>,
    pub root: u32,
    pub taffy: TaffyTree<()>,
    pub dirty: bool,
}

impl Scene {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            root: 0,
            taffy: TaffyTree::new(),
            dirty: true,
        }
    }

    /// Drop every node + the Taffy tree so a fresh bundle re-eval can
    /// rebuild the scene from scratch. Used by --dev HMR. Cheap: a few
    /// hundred HashMap drops + a TaffyTree alloc, both well under a ms.
    pub fn reset_for_hmr(&mut self) {
        self.nodes.clear();
        self.root = 0;
        self.taffy = TaffyTree::new();
        self.dirty = true;
    }

    pub fn create_node(&mut self, id: u32, tag: &str, props: PaintProps) {
        let kind = match tag {
            "text" => NodeKind::Text,
            "button" => NodeKind::Button,
            "canvas" => NodeKind::Canvas,
            _ => NodeKind::View,
        };
        let node = Node {
            id,
            tag: tag.to_string(),
            kind,
            props,
            children: Vec::new(),
            computed_layout: None,
            taffy_id: None,
        };
        self.nodes.insert(id, node);
        self.dirty = true;
    }

    pub fn set_text(&mut self, id: u32, text: String) {
        if let Some(n) = self.nodes.get_mut(&id) {
            n.props.text = Some(text);
            self.dirty = true;
        }
    }

    pub fn set_prop(&mut self, id: u32, key: &str, value_json: &str) {
        let v: serde_json::Value = match serde_json::from_str(value_json) {
            Ok(v) => v,
            Err(_) => serde_json::Value::String(value_json.to_string()),
        };
        if let Some(n) = self.nodes.get_mut(&id) {
            match key {
                "background" => n.props.background = parse_color(&v),
                "color" => n.props.color = parse_color(&v),
                "font_size" | "fontSize" | "font-size" => n.props.font_size = parse_f32(&v),
                "border_radius" | "borderRadius" | "border-radius" => {
                    n.props.border_radius = parse_f32(&v).unwrap_or(0.0);
                }
                "text" => n.props.text = v.as_str().map(|s| s.to_string()),
                "flex_direction" | "flexDirection" | "flex-direction" => {
                    n.props.flex_direction = v.as_str().map(|s| s.to_string());
                }
                "justify_content" | "justifyContent" | "justify-content" => {
                    n.props.justify_content = v.as_str().map(|s| s.to_string());
                }
                "align_items" | "alignItems" | "align-items" => {
                    n.props.align_items = v.as_str().map(|s| s.to_string());
                }
                "padding" => n.props.padding = parse_f32(&v),
                "paddingX" | "padding_x" | "padding-x" => n.props.padding_x = parse_f32(&v),
                "paddingY" | "padding_y" | "padding-y" => n.props.padding_y = parse_f32(&v),
                "gap" => n.props.gap = parse_f32(&v),
                "width" => n.props.width = parse_f32(&v),
                "height" => n.props.height = parse_f32(&v),
                "clickable" | "onClick" => n.props.clickable = true,
                // Set by the JS <canvas> intrinsic. Stored as integer id
                // pointing into gpu::registry().
                "canvas_id" | "canvasId" => {
                    n.props.canvas_id = parse_f32(&v).map(|f| f as u32);
                }
                _ => {}
            }
            self.dirty = true;
        }
    }

    pub fn insert_node(&mut self, parent_id: u32, child_id: u32, before: Option<u32>) {
        if let Some(parent) = self.nodes.get_mut(&parent_id) {
            parent.children.retain(|&c| c != child_id);
            match before {
                Some(b) => {
                    if let Some(i) = parent.children.iter().position(|&c| c == b) {
                        parent.children.insert(i, child_id);
                    } else {
                        parent.children.push(child_id);
                    }
                }
                None => parent.children.push(child_id),
            }
            self.dirty = true;
        }
    }

    pub fn remove_node(&mut self, id: u32) {
        for n in self.nodes.values_mut() {
            n.children.retain(|&c| c != id);
        }
        self.nodes.remove(&id);
        self.dirty = true;
    }

    pub fn set_root(&mut self, id: u32) {
        self.root = id;
        self.dirty = true;
    }

    /// Build a fresh taffy tree from the current node graph and compute layout
    /// at the given window size. Stores computed layouts back on each node.
    pub fn compute_layout(&mut self, w: f32, h: f32, te: &mut crate::text::TextEngine) {
        if self.nodes.is_empty() || self.root == 0 || !self.nodes.contains_key(&self.root) {
            return;
        }
        self.taffy = TaffyTree::new();
        for n in self.nodes.values_mut() {
            n.taffy_id = None;
        }
        let root_taffy = self.build_taffy(self.root, te);
        if let Some(tid) = root_taffy {
            let _ = self.taffy.compute_layout(
                tid,
                Size {
                    width: AvailableSpace::Definite(w),
                    height: AvailableSpace::Definite(h),
                },
            );
            self.collect_layouts(self.root);
        }
        self.dirty = false;
    }

    fn build_taffy(&mut self, id: u32, te: &mut crate::text::TextEngine) -> Option<TaffyNodeId> {
        let (children_ids, style) = {
            let n = self.nodes.get(&id)?;
            let style = props_to_style(&n.props, matches!(n.kind, NodeKind::Text), te);
            (n.children.clone(), style)
        };

        let mut child_taffy_ids = Vec::with_capacity(children_ids.len());
        for cid in &children_ids {
            if let Some(t) = self.build_taffy(*cid, te) {
                child_taffy_ids.push(t);
            }
        }

        let tid = self.taffy.new_with_children(style, &child_taffy_ids).ok()?;
        if let Some(n) = self.nodes.get_mut(&id) {
            n.taffy_id = Some(tid);
        }
        Some(tid)
    }

    fn collect_layouts(&mut self, id: u32) {
        let (tid, children) = match self.nodes.get(&id) {
            Some(n) => (n.taffy_id, n.children.clone()),
            None => return,
        };
        if let Some(tid) = tid {
            if let Ok(layout) = self.taffy.layout(tid) {
                if let Some(n) = self.nodes.get_mut(&id) {
                    n.computed_layout = Some(*layout);
                }
            }
        }
        for c in children {
            self.collect_layouts(c);
        }
    }

    /// Hit test: return the deepest clickable node id under (x, y), if any.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<u32> {
        self.hit_test_recurse(self.root, x, y, 0.0, 0.0)
    }

    fn hit_test_recurse(&self, id: u32, x: f32, y: f32, ox: f32, oy: f32) -> Option<u32> {
        let n = self.nodes.get(&id)?;
        let layout = n.computed_layout?;
        let nx = ox + layout.location.x;
        let ny = oy + layout.location.y;
        let nw = layout.size.width;
        let nh = layout.size.height;
        if x < nx || y < ny || x > nx + nw || y > ny + nh {
            return None;
        }
        for &c in n.children.iter().rev() {
            if let Some(hit) = self.hit_test_recurse(c, x, y, nx, ny) {
                return Some(hit);
            }
        }
        if n.props.clickable {
            Some(id)
        } else {
            None
        }
    }
}

fn parse_color(v: &serde_json::Value) -> Option<u32> {
    if let Some(s) = v.as_str() {
        let s = s.trim_start_matches('#');
        if s.len() == 6 {
            let n = u32::from_str_radix(s, 16).ok()?;
            return Some(0xFF000000 | n);
        } else if s.len() == 8 {
            let n = u32::from_str_radix(s, 16).ok()?;
            let r = (n >> 24) & 0xFF;
            let g = (n >> 16) & 0xFF;
            let b = (n >> 8) & 0xFF;
            let a = n & 0xFF;
            return Some((a << 24) | (r << 16) | (g << 8) | b);
        } else if s.len() == 3 {
            let r = u32::from_str_radix(&s[0..1], 16).ok()? * 0x11;
            let g = u32::from_str_radix(&s[1..2], 16).ok()? * 0x11;
            let b = u32::from_str_radix(&s[2..3], 16).ok()? * 0x11;
            return Some(0xFF000000 | (r << 16) | (g << 8) | b);
        }
        None
    } else if let Some(n) = v.as_u64() {
        Some(n as u32)
    } else {
        None
    }
}

fn parse_f32(v: &serde_json::Value) -> Option<f32> {
    if let Some(f) = v.as_f64() {
        Some(f as f32)
    } else if let Some(s) = v.as_str() {
        s.parse::<f32>().ok()
    } else {
        None
    }
}

fn props_to_style(props: &PaintProps, is_text: bool, te: &mut crate::text::TextEngine) -> Style {
    let mut style = Style::default();
    style.display = Display::Flex;
    if let Some(dir) = &props.flex_direction {
        style.flex_direction = match dir.as_str() {
            "row" => FlexDirection::Row,
            "row-reverse" => FlexDirection::RowReverse,
            "column-reverse" => FlexDirection::ColumnReverse,
            _ => FlexDirection::Column,
        };
    } else {
        style.flex_direction = FlexDirection::Column;
    }
    if let Some(j) = &props.justify_content {
        style.justify_content = Some(match j.as_str() {
            "center" => JustifyContent::Center,
            "flex-end" | "end" => JustifyContent::End,
            "space-between" => JustifyContent::SpaceBetween,
            "space-around" => JustifyContent::SpaceAround,
            "space-evenly" => JustifyContent::SpaceEvenly,
            _ => JustifyContent::Start,
        });
    }
    if let Some(a) = &props.align_items {
        style.align_items = Some(match a.as_str() {
            "center" => AlignItems::Center,
            "flex-end" | "end" => AlignItems::End,
            "stretch" => AlignItems::Stretch,
            _ => AlignItems::Start,
        });
    }
    let pad = props.padding.unwrap_or(0.0);
    let pad_x = props.padding_x.unwrap_or(pad);
    let pad_y = props.padding_y.unwrap_or(pad);
    style.padding = taffy::Rect {
        left: LengthPercentage::Length(pad_x),
        right: LengthPercentage::Length(pad_x),
        top: LengthPercentage::Length(pad_y),
        bottom: LengthPercentage::Length(pad_y),
    };
    if let Some(g) = props.gap {
        style.gap = Size {
            width: LengthPercentage::Length(g),
            height: LengthPercentage::Length(g),
        };
    }
    if let Some(w) = props.width {
        style.size.width = Dimension::Length(w);
    }
    if let Some(h) = props.height {
        style.size.height = Dimension::Length(h);
    }
    if is_text {
        if let Some(text) = &props.text {
            let fs = props.font_size.unwrap_or(14.0);
            let (mw, mh) = te.measure(text, fs);
            if props.width.is_none() {
                style.size.width = Dimension::Length(mw);
            }
            if props.height.is_none() {
                style.size.height = Dimension::Length(mh);
            }
        }
    }
    style
}
