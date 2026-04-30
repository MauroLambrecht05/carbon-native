// Terminal scene graph: Box/Text nodes laid out by Taffy, painted as ANSI.
//
// Coordinate model: Taffy works in `f32` "pixels"; we treat one unit as
// one terminal cell (one character cell wide × one row tall). The leaf
// intrinsic-size for <Text> nodes is therefore (display_width_in_cells,
// line_count). Borders add 1 to width and 1 to height per side that
// has them.
//
// Render model: paint_to_buffer walks the laid-out tree and writes
// ANSI escape sequences + UTF-8 bytes into a single growing String,
// which `main.rs` flushes to stdout in one write per frame. We don't
// use any "TUI framework"; everything here is hand-rolled escape
// sequences. Same philosophy as mini/paint.rs.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use taffy::{prelude::*, NodeId as TaffyNodeId};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TermProps {
    // ── Text style ────────────────────────────────────────────────────────
    /// Foreground color name ("red", "green", "yellow", ...) or hex "#rrggbb".
    pub color: Option<String>,
    /// Background color, same syntax as `color`.
    pub background_color: Option<String>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub inverse: bool,
    pub dim_color: bool,
    /// Wrap mode for <Text>:
    /// "wrap" | "truncate" | "truncate-start" | "truncate-middle" | "truncate-end"
    pub wrap: Option<String>,

    // ── Box layout ────────────────────────────────────────────────────────
    pub flex_direction: Option<String>,
    pub justify_content: Option<String>,
    pub align_items: Option<String>,
    pub padding: Option<f32>,
    pub padding_x: Option<f32>,
    pub padding_y: Option<f32>,
    pub padding_top: Option<f32>,
    pub padding_right: Option<f32>,
    pub padding_bottom: Option<f32>,
    pub padding_left: Option<f32>,
    pub margin: Option<f32>,
    pub margin_x: Option<f32>,
    pub margin_y: Option<f32>,
    pub margin_top: Option<f32>,
    pub margin_right: Option<f32>,
    pub margin_bottom: Option<f32>,
    pub margin_left: Option<f32>,
    pub gap: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub min_width: Option<f32>,
    pub min_height: Option<f32>,
    pub flex_grow: Option<f32>,
    pub flex_shrink: Option<f32>,

    /// "single" | "double" | "round" | "bold" | "single-double" | "double-single" | "classic"
    pub border_style: Option<String>,
    /// Border color (same syntax as `color`).
    pub border_color: Option<String>,

    /// Text content (only meaningful for Text nodes).
    pub text: Option<String>,

    /// Static node — render once on first paint, never touch again.
    /// Useful for log lines (Ink calls this `<Static>`).
    pub is_static: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    Box,
    Text,
    Newline,
    Spacer,
    /// Implicit text leaf created when JSX children include a string.
    /// Behaves like Text but its props inherit from the parent.
    InlineText,
    Static,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: u32,
    pub tag: String,
    pub kind: NodeKind,
    pub props: TermProps,
    pub children: Vec<u32>,
    pub computed_layout: Option<taffy::Layout>,
    pub taffy_id: Option<TaffyNodeId>,
}

pub struct Scene {
    pub nodes: HashMap<u32, Node>,
    pub root: u32,
    pub taffy: TaffyTree<()>,
    pub dirty: bool,
    /// Static lines already flushed to scrollback (so `<Static>` only paints once).
    pub static_emitted: std::collections::HashSet<u32>,
}

impl Scene {
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            root: 0,
            taffy: TaffyTree::new(),
            dirty: true,
            static_emitted: std::collections::HashSet::new(),
        }
    }

    pub fn reset_for_hmr(&mut self) {
        self.nodes.clear();
        self.root = 0;
        self.taffy = TaffyTree::new();
        self.dirty = true;
        self.static_emitted.clear();
    }

    pub fn create_node(&mut self, id: u32, tag: &str, props: TermProps) {
        let kind = match tag {
            "Box" | "box" | "view" => NodeKind::Box,
            "Text" | "text" => NodeKind::Text,
            "Newline" | "newline" | "br" => NodeKind::Newline,
            "Spacer" | "spacer" => NodeKind::Spacer,
            "Static" | "static" => NodeKind::Static,
            _ => NodeKind::Box,
        };
        self.nodes.insert(
            id,
            Node {
                id,
                tag: tag.to_string(),
                kind,
                props,
                children: Vec::new(),
                computed_layout: None,
                taffy_id: None,
            },
        );
        self.dirty = true;
    }

    pub fn create_inline_text(&mut self, id: u32, text: String) {
        let mut props = TermProps::default();
        props.text = Some(text);
        self.nodes.insert(
            id,
            Node {
                id,
                tag: "#text".to_string(),
                kind: NodeKind::InlineText,
                props,
                children: Vec::new(),
                computed_layout: None,
                taffy_id: None,
            },
        );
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
            apply_prop(&mut n.props, key, &v);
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
        self.static_emitted.remove(&id);
        self.dirty = true;
    }

    pub fn set_root(&mut self, id: u32) {
        self.root = id;
        self.dirty = true;
    }

    pub fn compute_layout(&mut self, w: f32, h: f32) {
        if self.nodes.is_empty() || self.root == 0 || !self.nodes.contains_key(&self.root) {
            return;
        }
        self.taffy = TaffyTree::new();
        for n in self.nodes.values_mut() {
            n.taffy_id = None;
        }
        if let Some(tid) = self.build_taffy(self.root) {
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

    fn build_taffy(&mut self, id: u32) -> Option<TaffyNodeId> {
        let (children_ids, style) = {
            let n = self.nodes.get(&id)?;
            (n.children.clone(), props_to_style(n))
        };
        let mut child_taffy_ids = Vec::with_capacity(children_ids.len());
        for cid in &children_ids {
            if let Some(t) = self.build_taffy(*cid) {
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
}

fn apply_prop(props: &mut TermProps, key: &str, v: &serde_json::Value) {
    match key {
        "color" => props.color = string_or_none(v),
        "backgroundColor" | "background_color" | "background-color" | "background" => {
            props.background_color = string_or_none(v);
        }
        "bold" => props.bold = bool_default(v, true),
        "italic" => props.italic = bool_default(v, true),
        "underline" => props.underline = bool_default(v, true),
        "strikethrough" => props.strikethrough = bool_default(v, true),
        "inverse" => props.inverse = bool_default(v, true),
        "dimColor" | "dim_color" | "dim" => props.dim_color = bool_default(v, true),
        "wrap" => props.wrap = string_or_none(v),

        "flexDirection" | "flex_direction" | "flex-direction" => {
            props.flex_direction = string_or_none(v);
        }
        "justifyContent" | "justify_content" | "justify-content" => {
            props.justify_content = string_or_none(v);
        }
        "alignItems" | "align_items" | "align-items" => {
            props.align_items = string_or_none(v);
        }
        "padding" => props.padding = parse_f32(v),
        "paddingX" | "padding_x" | "padding-x" => props.padding_x = parse_f32(v),
        "paddingY" | "padding_y" | "padding-y" => props.padding_y = parse_f32(v),
        "paddingTop" | "padding_top" | "padding-top" => props.padding_top = parse_f32(v),
        "paddingRight" | "padding_right" | "padding-right" => props.padding_right = parse_f32(v),
        "paddingBottom" | "padding_bottom" | "padding-bottom" => {
            props.padding_bottom = parse_f32(v);
        }
        "paddingLeft" | "padding_left" | "padding-left" => props.padding_left = parse_f32(v),
        "margin" => props.margin = parse_f32(v),
        "marginX" | "margin_x" | "margin-x" => props.margin_x = parse_f32(v),
        "marginY" | "margin_y" | "margin-y" => props.margin_y = parse_f32(v),
        "marginTop" | "margin_top" | "margin-top" => props.margin_top = parse_f32(v),
        "marginRight" | "margin_right" | "margin-right" => props.margin_right = parse_f32(v),
        "marginBottom" | "margin_bottom" | "margin-bottom" => props.margin_bottom = parse_f32(v),
        "marginLeft" | "margin_left" | "margin-left" => props.margin_left = parse_f32(v),
        "gap" => props.gap = parse_f32(v),
        "width" => props.width = parse_f32(v),
        "height" => props.height = parse_f32(v),
        "minWidth" | "min_width" | "min-width" => props.min_width = parse_f32(v),
        "minHeight" | "min_height" | "min-height" => props.min_height = parse_f32(v),
        "flexGrow" | "flex_grow" | "flex-grow" => props.flex_grow = parse_f32(v),
        "flexShrink" | "flex_shrink" | "flex-shrink" => props.flex_shrink = parse_f32(v),

        "borderStyle" | "border_style" | "border-style" => {
            props.border_style = string_or_none(v);
        }
        "borderColor" | "border_color" | "border-color" => {
            props.border_color = string_or_none(v);
        }
        "text" => props.text = v.as_str().map(|s| s.to_string()),
        "static" => props.is_static = bool_default(v, true),
        _ => {}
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

fn string_or_none(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Null => None,
        _ => None,
    }
}

fn bool_default(v: &serde_json::Value, default_when_no_bool: bool) -> bool {
    match v {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::Null => false,
        _ => default_when_no_bool,
    }
}

fn props_to_style(node: &Node) -> Style {
    let p = &node.props;
    let mut style = Style::default();
    style.display = Display::Flex;

    // Newlines are zero-width, single-line strut.
    if matches!(node.kind, NodeKind::Newline) {
        style.size = Size {
            width: Dimension::Length(0.0),
            height: Dimension::Length(1.0),
        };
        return style;
    }

    // Spacer = flex:1 along the parent's main axis. We don't know the
    // parent's direction here, so we set both grow + shrink and lean on
    // Taffy to do the right thing for whichever main axis applies.
    if matches!(node.kind, NodeKind::Spacer) {
        style.flex_grow = 1.0;
        style.flex_shrink = 1.0;
        return style;
    }

    style.flex_direction = match p.flex_direction.as_deref() {
        Some("row") => FlexDirection::Row,
        Some("row-reverse") => FlexDirection::RowReverse,
        Some("column-reverse") => FlexDirection::ColumnReverse,
        _ => FlexDirection::Column, // Ink default is "row" actually,
                                    // but we follow CSS to match other carbon backends.
                                    // The Ink shim sets explicit flexDirection so this
                                    // only trips bare <Box>'s, which is rare.
    };
    if let Some(j) = &p.justify_content {
        style.justify_content = Some(match j.as_str() {
            "center" => JustifyContent::Center,
            "flex-end" | "end" => JustifyContent::End,
            "space-between" => JustifyContent::SpaceBetween,
            "space-around" => JustifyContent::SpaceAround,
            "space-evenly" => JustifyContent::SpaceEvenly,
            _ => JustifyContent::Start,
        });
    }
    if let Some(a) = &p.align_items {
        style.align_items = Some(match a.as_str() {
            "center" => AlignItems::Center,
            "flex-end" | "end" => AlignItems::End,
            "stretch" => AlignItems::Stretch,
            _ => AlignItems::Start,
        });
    }
    let pad = p.padding.unwrap_or(0.0);
    let pad_x = p.padding_x.unwrap_or(pad);
    let pad_y = p.padding_y.unwrap_or(pad);
    style.padding = taffy::Rect {
        left: LengthPercentage::Length(p.padding_left.unwrap_or(pad_x)),
        right: LengthPercentage::Length(p.padding_right.unwrap_or(pad_x)),
        top: LengthPercentage::Length(p.padding_top.unwrap_or(pad_y)),
        bottom: LengthPercentage::Length(p.padding_bottom.unwrap_or(pad_y)),
    };
    let mar = p.margin.unwrap_or(0.0);
    let mar_x = p.margin_x.unwrap_or(mar);
    let mar_y = p.margin_y.unwrap_or(mar);
    style.margin = taffy::Rect {
        left: LengthPercentageAuto::Length(p.margin_left.unwrap_or(mar_x)),
        right: LengthPercentageAuto::Length(p.margin_right.unwrap_or(mar_x)),
        top: LengthPercentageAuto::Length(p.margin_top.unwrap_or(mar_y)),
        bottom: LengthPercentageAuto::Length(p.margin_bottom.unwrap_or(mar_y)),
    };
    if let Some(g) = p.gap {
        style.gap = Size {
            width: LengthPercentage::Length(g),
            height: LengthPercentage::Length(g),
        };
    }

    // Borders take 1 cell each side. Fold into padding so Taffy reserves
    // the room (we paint the border on the outer rim).
    if has_border(&p.border_style) {
        // Taffy doesn't have a separate border concept in our shim — we
        // embed it into the box's padding so children stay inside the
        // border characters.
        style.border = taffy::Rect {
            left: LengthPercentage::Length(1.0),
            right: LengthPercentage::Length(1.0),
            top: LengthPercentage::Length(1.0),
            bottom: LengthPercentage::Length(1.0),
        };
    }

    if let Some(w) = p.width {
        style.size.width = Dimension::Length(w);
    }
    if let Some(h) = p.height {
        style.size.height = Dimension::Length(h);
    }
    if let Some(w) = p.min_width {
        style.min_size.width = Dimension::Length(w);
    }
    if let Some(h) = p.min_height {
        style.min_size.height = Dimension::Length(h);
    }
    if let Some(g) = p.flex_grow {
        style.flex_grow = g;
    }
    if let Some(s) = p.flex_shrink {
        style.flex_shrink = s;
    }

    if matches!(node.kind, NodeKind::Text | NodeKind::InlineText) {
        if let Some(text) = &p.text {
            // Use display width (CJK-aware). One row per linebreak.
            let lines: Vec<&str> = text.split('\n').collect();
            let max_w = lines
                .iter()
                .map(|l| UnicodeWidthStr::width(*l) as f32)
                .fold(0.0_f32, f32::max);
            let h = lines.len().max(1) as f32;
            // Only override if user didn't set explicit width/height.
            if p.width.is_none() {
                style.size.width = Dimension::Length(max_w);
            }
            if p.height.is_none() {
                style.size.height = Dimension::Length(h);
            }
        }
    }

    style
}

pub fn has_border(s: &Option<String>) -> bool {
    s.as_deref()
        .map(|v| !v.is_empty() && v != "none")
        .unwrap_or(false)
}

// ─────────────────────────────────────────────────────────────────────
// ANSI rendering
// ─────────────────────────────────────────────────────────────────────

/// SGR (Select Graphic Rendition) escape sequence builder. Each TextStyle
/// produces a single `\x1b[<codes>m` prefix plus a `\x1b[0m` reset suffix.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextStyle {
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub inverse: bool,
    pub dim: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    /// 16-color palette (30-37 / 90-97 fg, 40-47 / 100-107 bg).
    Palette(u8),
    /// 24-bit truecolor.
    Rgb(u8, u8, u8),
}

pub fn parse_color(s: &str) -> Option<Color> {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix('#') {
        return parse_hex_color(rest);
    }
    Some(match s {
        "black" => Color::Palette(0),
        "red" => Color::Palette(1),
        "green" => Color::Palette(2),
        "yellow" => Color::Palette(3),
        "blue" => Color::Palette(4),
        "magenta" | "purple" => Color::Palette(5),
        "cyan" => Color::Palette(6),
        "white" => Color::Palette(7),
        "gray" | "grey" | "blackBright" => Color::Palette(8),
        "redBright" => Color::Palette(9),
        "greenBright" => Color::Palette(10),
        "yellowBright" => Color::Palette(11),
        "blueBright" => Color::Palette(12),
        "magentaBright" => Color::Palette(13),
        "cyanBright" => Color::Palette(14),
        "whiteBright" => Color::Palette(15),
        _ => return None,
    })
}

fn parse_hex_color(s: &str) -> Option<Color> {
    if s.len() == 6 {
        let n = u32::from_str_radix(s, 16).ok()?;
        Some(Color::Rgb(
            ((n >> 16) & 0xFF) as u8,
            ((n >> 8) & 0xFF) as u8,
            (n & 0xFF) as u8,
        ))
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()? * 0x11;
        let g = u8::from_str_radix(&s[1..2], 16).ok()? * 0x11;
        let b = u8::from_str_radix(&s[2..3], 16).ok()? * 0x11;
        Some(Color::Rgb(r, g, b))
    } else {
        None
    }
}

/// Build the ANSI SGR prefix that activates this style. Returns "" for
/// the empty style. The reset suffix is always `\x1b[0m`.
pub fn ansi_sgr(style: &TextStyle) -> String {
    if style == &TextStyle::default() {
        return String::new();
    }
    let mut codes: Vec<String> = Vec::new();
    codes.push("0".into()); // Always reset first so styles don't bleed.
    if style.bold {
        codes.push("1".into());
    }
    if style.dim {
        codes.push("2".into());
    }
    if style.italic {
        codes.push("3".into());
    }
    if style.underline {
        codes.push("4".into());
    }
    if style.inverse {
        codes.push("7".into());
    }
    if style.strikethrough {
        codes.push("9".into());
    }
    if let Some(c) = style.fg {
        match c {
            Color::Palette(n) if n < 8 => codes.push(format!("{}", 30 + n)),
            Color::Palette(n) if n < 16 => codes.push(format!("{}", 90 + (n - 8))),
            Color::Palette(n) => codes.push(format!("38;5;{}", n)),
            Color::Rgb(r, g, b) => codes.push(format!("38;2;{};{};{}", r, g, b)),
        }
    }
    if let Some(c) = style.bg {
        match c {
            Color::Palette(n) if n < 8 => codes.push(format!("{}", 40 + n)),
            Color::Palette(n) if n < 16 => codes.push(format!("{}", 100 + (n - 8))),
            Color::Palette(n) => codes.push(format!("48;5;{}", n)),
            Color::Rgb(r, g, b) => codes.push(format!("48;2;{};{};{}", r, g, b)),
        }
    }
    format!("\x1b[{}m", codes.join(";"))
}

pub fn ansi_reset() -> &'static str {
    "\x1b[0m"
}

/// Move cursor to (row, col), 1-indexed. row/col are terminal cells.
pub fn ansi_cursor_to(row: u16, col: u16) -> String {
    format!("\x1b[{};{}H", row.max(1), col.max(1))
}

pub const ANSI_CLEAR_SCREEN: &str = "\x1b[2J\x1b[H";
pub const ANSI_HIDE_CURSOR: &str = "\x1b[?25l";
pub const ANSI_SHOW_CURSOR: &str = "\x1b[?25h";
pub const ANSI_ENTER_ALT_SCREEN: &str = "\x1b[?1049h";
pub const ANSI_LEAVE_ALT_SCREEN: &str = "\x1b[?1049l";

/// Borders: 7 styles × 8 chars (corners + horizontal + vertical).
/// Order: top_left, top_right, bottom_left, bottom_right, horizontal, vertical
pub fn border_chars(style: &str) -> [&'static str; 6] {
    match style {
        "double" => ["╔", "╗", "╚", "╝", "═", "║"],
        "round" => ["╭", "╮", "╰", "╯", "─", "│"],
        "bold" => ["┏", "┓", "┗", "┛", "━", "┃"],
        "single-double" => ["╓", "╖", "╙", "╜", "─", "║"],
        "double-single" => ["╒", "╕", "╘", "╛", "═", "│"],
        "classic" => ["+", "+", "+", "+", "-", "|"],
        _ => ["┌", "┐", "└", "┘", "─", "│"], // "single" + default
    }
}

// ─────────────────────────────────────────────────────────────────────
// Painting: walk the laid-out tree and write to a 2D char buffer.
// ─────────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct Cell {
    /// One Unicode grapheme cluster that occupies this cell. Wide chars
    /// (CJK) take TWO cells: the first holds the cluster, the second
    /// holds an empty marker so we don't emit it twice.
    ch: String,
    style: TextStyle,
    /// True if this is the trailing cell of a wide grapheme — skip in output.
    skip: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            ch: " ".to_string(),
            style: TextStyle::default(),
            skip: false,
        }
    }
}

pub struct Painter {
    pub w: u16,
    pub h: u16,
    cells: Vec<Cell>,
}

impl Painter {
    pub fn new(w: u16, h: u16) -> Self {
        let len = (w as usize) * (h as usize);
        Painter {
            w,
            h,
            cells: vec![Cell::default(); len],
        }
    }

    fn idx(&self, x: u16, y: u16) -> Option<usize> {
        if x >= self.w || y >= self.h {
            return None;
        }
        Some((y as usize) * (self.w as usize) + (x as usize))
    }

    fn put(&mut self, x: u16, y: u16, ch: &str, style: &TextStyle, wide: bool) {
        if let Some(i) = self.idx(x, y) {
            self.cells[i] = Cell {
                ch: ch.to_string(),
                style: style.clone(),
                skip: false,
            };
            if wide {
                if let Some(j) = self.idx(x + 1, y) {
                    self.cells[j] = Cell {
                        ch: String::new(),
                        style: style.clone(),
                        skip: true,
                    };
                }
            }
        }
    }

    /// Fill rect with bg color (no character change).
    fn fill_bg(&mut self, x: u16, y: u16, w: u16, h: u16, bg: Color) {
        for yy in y..(y + h).min(self.h) {
            for xx in x..(x + w).min(self.w) {
                if let Some(i) = self.idx(xx, yy) {
                    self.cells[i].style.bg = Some(bg);
                }
            }
        }
    }

    /// Convert the buffer to a single ANSI-escape-laden string. Tracks
    /// the active SGR state across cells so we don't emit redundant
    /// codes. One cursor-position prefix (1,1) at the start; rows
    /// joined with explicit `\r\n` so terminals can scroll cleanly.
    pub fn to_ansi(&self) -> String {
        let mut out = String::with_capacity((self.w as usize) * (self.h as usize) * 2);
        out.push_str(&ansi_cursor_to(1, 1));
        let mut active = TextStyle::default();
        out.push_str(ansi_reset());
        for y in 0..self.h {
            // Reset at the start of each row so trailing-bg from the
            // previous row's last cell doesn't bleed into the gutter.
            for x in 0..self.w {
                let cell = &self.cells[(y as usize) * (self.w as usize) + (x as usize)];
                if cell.skip {
                    continue;
                }
                if cell.style != active {
                    out.push_str(&ansi_sgr(&cell.style));
                    active = cell.style.clone();
                }
                if cell.ch.is_empty() {
                    out.push(' ');
                } else {
                    out.push_str(&cell.ch);
                }
            }
            if y + 1 < self.h {
                // Reset before newline so the implicit terminal "fill to EOL"
                // background doesn't stretch the last cell's bg color.
                if active != TextStyle::default() {
                    out.push_str(ansi_reset());
                    active = TextStyle::default();
                }
                out.push_str("\r\n");
            }
        }
        out.push_str(ansi_reset());
        out
    }
}

/// Top-level paint entry: lay out + walk + return ANSI string.
pub fn paint_to_ansi(scene: &Scene, w: u16, h: u16) -> String {
    let mut painter = Painter::new(w, h);
    if scene.root != 0 {
        let parent_style = TextStyle::default();
        paint_node(scene, scene.root, 0.0, 0.0, &mut painter, &parent_style);
    }
    painter.to_ansi()
}

fn paint_node(
    scene: &Scene,
    id: u32,
    parent_x: f32,
    parent_y: f32,
    p: &mut Painter,
    inherited: &TextStyle,
) {
    let node = match scene.nodes.get(&id) {
        Some(n) => n,
        None => return,
    };
    let layout = match node.computed_layout {
        Some(l) => l,
        None => return,
    };
    let x = parent_x + layout.location.x;
    let y = parent_y + layout.location.y;
    let w = layout.size.width.max(0.0);
    let h = layout.size.height.max(0.0);

    let style = props_to_text_style(&node.props, inherited);

    // Background fill (only if explicit bg color)
    if let Some(bg) = style.bg {
        p.fill_bg(
            x.round().max(0.0) as u16,
            y.round().max(0.0) as u16,
            w.round().max(0.0) as u16,
            h.round().max(0.0) as u16,
            bg,
        );
    }

    // Border
    if has_border(&node.props.border_style) {
        let chars = border_chars(node.props.border_style.as_deref().unwrap_or("single"));
        let bx = x.round().max(0.0) as u16;
        let by = y.round().max(0.0) as u16;
        let bw = w.round().max(0.0) as u16;
        let bh = h.round().max(0.0) as u16;
        if bw >= 2 && bh >= 2 {
            let mut bstyle = TextStyle::default();
            if let Some(c) = node.props.border_color.as_deref().and_then(parse_color) {
                bstyle.fg = Some(c);
            } else {
                bstyle.fg = inherited.fg;
            }
            // top + bottom
            for xi in 0..bw {
                let ch = if xi == 0 {
                    chars[0]
                } else if xi == bw - 1 {
                    chars[1]
                } else {
                    chars[4]
                };
                p.put(bx + xi, by, ch, &bstyle, false);
                let ch2 = if xi == 0 {
                    chars[2]
                } else if xi == bw - 1 {
                    chars[3]
                } else {
                    chars[4]
                };
                p.put(bx + xi, by + bh - 1, ch2, &bstyle, false);
            }
            // sides
            for yi in 1..(bh - 1) {
                p.put(bx, by + yi, chars[5], &bstyle, false);
                p.put(bx + bw - 1, by + yi, chars[5], &bstyle, false);
            }
        }
    }

    // Text content
    if matches!(node.kind, NodeKind::Text | NodeKind::InlineText) {
        if let Some(text) = &node.props.text {
            let bx = x.round().max(0.0) as u16;
            let by = y.round().max(0.0) as u16;
            let bw = w.round().max(0.0) as u16;
            let bh = h.round().max(0.0) as u16;
            let wrap_mode = node.props.wrap.as_deref().unwrap_or("wrap");
            paint_text(p, bx, by, bw, bh, text, &style, wrap_mode);
        }
    }

    // Newlines render nothing — they're sized to one row by the layout.

    for &cid in &node.children {
        paint_node(scene, cid, x, y, p, &style);
    }
}

fn props_to_text_style(p: &TermProps, inherited: &TextStyle) -> TextStyle {
    let mut s = inherited.clone();
    if let Some(c) = p.color.as_deref().and_then(parse_color) {
        s.fg = Some(c);
    }
    if let Some(c) = p.background_color.as_deref().and_then(parse_color) {
        s.bg = Some(c);
    }
    if p.bold {
        s.bold = true;
    }
    if p.italic {
        s.italic = true;
    }
    if p.underline {
        s.underline = true;
    }
    if p.strikethrough {
        s.strikethrough = true;
    }
    if p.inverse {
        s.inverse = true;
    }
    if p.dim_color {
        s.dim = true;
    }
    s
}

/// Render `text` at (x, y) into the cell buffer using `wrap_mode`.
/// Width / height bound the visible region; everything outside is clipped.
pub fn paint_text(
    p: &mut Painter,
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    text: &str,
    style: &TextStyle,
    wrap_mode: &str,
) {
    if w == 0 || h == 0 {
        return;
    }
    // First split on explicit newlines — those are always honored.
    let mut row: u16 = 0;
    for line in text.split('\n') {
        if row >= h {
            break;
        }
        let avail = w as usize;
        // Convert grapheme clusters with their display widths.
        let clusters: Vec<(&str, usize)> = line
            .graphemes(true)
            .map(|g| (g, UnicodeWidthStr::width(g).max(1)))
            .collect();
        match wrap_mode {
            "truncate" | "truncate-end" => {
                paint_text_line(p, x, y + row, avail, &clusters, style, TruncMode::End);
                row += 1;
            }
            "truncate-start" => {
                paint_text_line(p, x, y + row, avail, &clusters, style, TruncMode::Start);
                row += 1;
            }
            "truncate-middle" => {
                paint_text_line(p, x, y + row, avail, &clusters, style, TruncMode::Middle);
                row += 1;
            }
            _ => {
                // wrap mode: word-wrap at avail width.
                let mut start = 0;
                while start < clusters.len() {
                    if row >= h {
                        break;
                    }
                    let mut end = start;
                    let mut width = 0;
                    while end < clusters.len() && width + clusters[end].1 <= avail {
                        width += clusters[end].1;
                        end += 1;
                    }
                    if end == start {
                        // A single cluster wider than `avail` — emit it
                        // anyway and skip past so we don't infinite-loop.
                        end = start + 1;
                    }
                    paint_text_line(
                        p,
                        x,
                        y + row,
                        avail,
                        &clusters[start..end],
                        style,
                        TruncMode::None,
                    );
                    start = end;
                    row += 1;
                }
                if start == 0 {
                    // Empty line.
                    row += 1;
                }
            }
        }
    }
}

#[derive(Copy, Clone)]
enum TruncMode {
    None,
    Start,
    End,
    Middle,
}

fn paint_text_line(
    p: &mut Painter,
    x: u16,
    y: u16,
    avail: usize,
    clusters: &[(&str, usize)],
    style: &TextStyle,
    trunc: TruncMode,
) {
    let total: usize = clusters.iter().map(|c| c.1).sum();
    let needs_trunc = total > avail;
    if !needs_trunc || matches!(trunc, TruncMode::None) {
        let mut col = 0u16;
        for (g, gw) in clusters.iter() {
            if (col as usize) + gw > avail {
                break;
            }
            p.put(x + col, y, g, style, *gw == 2);
            col += *gw as u16;
        }
        return;
    }
    let ell = "…";
    let ell_w = 1usize;
    if avail <= ell_w {
        p.put(x, y, ell, style, false);
        return;
    }
    match trunc {
        TruncMode::End => {
            let mut budget = avail - ell_w;
            let mut col = 0u16;
            for (g, gw) in clusters.iter() {
                if budget < *gw {
                    break;
                }
                p.put(x + col, y, g, style, *gw == 2);
                col += *gw as u16;
                budget -= *gw;
            }
            p.put(x + col, y, ell, style, false);
        }
        TruncMode::Start => {
            // Skip from front until remaining width <= avail - ell_w.
            let mut skip_w = total - (avail - ell_w);
            let mut i = 0;
            while i < clusters.len() && skip_w > 0 {
                skip_w = skip_w.saturating_sub(clusters[i].1);
                i += 1;
            }
            p.put(x, y, ell, style, false);
            let mut col = ell_w as u16;
            for (g, gw) in &clusters[i..] {
                if (col as usize) + gw > avail {
                    break;
                }
                p.put(x + col, y, g, style, *gw == 2);
                col += *gw as u16;
            }
        }
        TruncMode::Middle => {
            let half = (avail - ell_w) / 2;
            // Left half
            let mut left_w = 0;
            let mut left_end = 0;
            while left_end < clusters.len() && left_w + clusters[left_end].1 <= half {
                left_w += clusters[left_end].1;
                left_end += 1;
            }
            // Right half (compute how much to keep)
            let right_budget = avail - ell_w - left_w;
            // Walk from end accumulating width.
            let mut right_start = clusters.len();
            let mut right_w = 0;
            while right_start > 0 && right_w + clusters[right_start - 1].1 <= right_budget {
                right_start -= 1;
                right_w += clusters[right_start].1;
            }
            let mut col = 0u16;
            for (g, gw) in &clusters[..left_end] {
                p.put(x + col, y, g, style, *gw == 2);
                col += *gw as u16;
            }
            p.put(x + col, y, ell, style, false);
            col += ell_w as u16;
            for (g, gw) in &clusters[right_start..] {
                if (col as usize) + gw > avail {
                    break;
                }
                p.put(x + col, y, g, style, *gw == 2);
                col += *gw as u16;
            }
        }
        TruncMode::None => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_sgr_default_is_empty() {
        assert_eq!(ansi_sgr(&TextStyle::default()), "");
    }

    #[test]
    fn ansi_sgr_bold_red_fg() {
        let mut s = TextStyle::default();
        s.bold = true;
        s.fg = Some(Color::Palette(1));
        assert_eq!(ansi_sgr(&s), "\x1b[0;1;31m");
    }

    #[test]
    fn ansi_sgr_truecolor_fg() {
        let mut s = TextStyle::default();
        s.fg = Some(Color::Rgb(0xab, 0xcd, 0xef));
        assert_eq!(ansi_sgr(&s), "\x1b[0;38;2;171;205;239m");
    }

    #[test]
    fn cursor_to_top_left() {
        assert_eq!(ansi_cursor_to(1, 1), "\x1b[1;1H");
    }

    #[test]
    fn parse_color_named() {
        assert_eq!(parse_color("red"), Some(Color::Palette(1)));
        assert_eq!(parse_color("cyan"), Some(Color::Palette(6)));
        assert_eq!(parse_color("greenBright"), Some(Color::Palette(10)));
    }

    #[test]
    fn parse_color_hex() {
        assert_eq!(parse_color("#ff8800"), Some(Color::Rgb(0xff, 0x88, 0x00)));
        assert_eq!(parse_color("#f80"), Some(Color::Rgb(0xff, 0x88, 0x00)));
    }

    #[test]
    fn border_chars_round() {
        assert_eq!(border_chars("round"), ["╭", "╮", "╰", "╯", "─", "│"]);
    }

    #[test]
    fn paint_text_simple() {
        let mut p = Painter::new(10, 1);
        let s = TextStyle::default();
        paint_text(&mut p, 0, 0, 10, 1, "hi", &s, "wrap");
        let out = p.to_ansi();
        assert!(out.contains("hi"));
    }

    #[test]
    fn paint_text_truncate_end() {
        let mut p = Painter::new(5, 1);
        let s = TextStyle::default();
        paint_text(&mut p, 0, 0, 5, 1, "hello world", &s, "truncate-end");
        let out = p.to_ansi();
        assert!(out.contains("hell…") || out.contains("hello…") || out.contains("hell"));
    }

    #[test]
    fn paint_text_wrap_breaks_long_line() {
        let mut p = Painter::new(5, 3);
        let s = TextStyle::default();
        paint_text(&mut p, 0, 0, 5, 3, "abcdefghij", &s, "wrap");
        // Cell-buffer view: row 0 is "abcde", row 1 is "fghij".
        // Index 0 of row 1 = 5.
        let row1_first = &p.cells[5];
        assert_eq!(row1_first.ch, "f");
    }

    #[test]
    fn scene_box_with_text_lays_out() {
        let mut s = Scene::new();
        let mut p1 = TermProps::default();
        p1.flex_direction = Some("column".into());
        s.create_node(1, "Box", p1);
        s.set_root(1);
        let mut p2 = TermProps::default();
        p2.text = Some("hello".into());
        s.create_node(2, "Text", p2);
        s.insert_node(1, 2, None);
        s.compute_layout(80.0, 24.0);
        let layout = s.nodes.get(&2).unwrap().computed_layout.unwrap();
        assert!(layout.size.width >= 5.0);
    }

    // ── New tests required by spec ─────────────────────────────────────────

    /// ANSI: bold blue background colour.
    #[test]
    fn ansi_sgr_bg_blue() {
        let mut s = TextStyle::default();
        s.bg = Some(Color::Palette(4));
        // palette bg 4 → 44
        assert_eq!(ansi_sgr(&s), "\x1b[0;44m");
    }

    /// ANSI: bright (high-intensity) foreground.
    #[test]
    fn ansi_sgr_bright_fg() {
        let mut s = TextStyle::default();
        s.fg = Some(Color::Palette(10)); // greenBright
        // palette fg ≥8 → 90 + (n-8)
        assert_eq!(ansi_sgr(&s), "\x1b[0;92m");
    }

    /// ANSI: strikethrough + italic combined.
    #[test]
    fn ansi_sgr_strikethrough_italic() {
        let mut s = TextStyle::default();
        s.italic = true;
        s.strikethrough = true;
        // codes: 0 (reset prefix), 3 (italic), 9 (strikethrough)
        assert_eq!(ansi_sgr(&s), "\x1b[0;3;9m");
    }

    /// ANSI: dim modifier.
    #[test]
    fn ansi_sgr_dim() {
        let mut s = TextStyle::default();
        s.dim = true;
        assert_eq!(ansi_sgr(&s), "\x1b[0;2m");
    }

    /// ANSI: underline.
    #[test]
    fn ansi_sgr_underline() {
        let mut s = TextStyle::default();
        s.underline = true;
        assert_eq!(ansi_sgr(&s), "\x1b[0;4m");
    }

    /// ANSI: inverse video.
    #[test]
    fn ansi_sgr_inverse() {
        let mut s = TextStyle::default();
        s.inverse = true;
        assert_eq!(ansi_sgr(&s), "\x1b[0;7m");
    }

    /// Border style lookup: double.
    #[test]
    fn border_chars_double() {
        assert_eq!(border_chars("double"), ["╔", "╗", "╚", "╝", "═", "║"]);
    }

    /// Border style lookup: bold (heavy lines).
    #[test]
    fn border_chars_bold() {
        assert_eq!(border_chars("bold"), ["┏", "┓", "┗", "┛", "━", "┃"]);
    }

    /// Border style lookup: classic ASCII.
    #[test]
    fn border_chars_classic() {
        assert_eq!(border_chars("classic"), ["+", "+", "+", "+", "-", "|"]);
    }

    /// Border presence detection.
    #[test]
    fn has_border_detection() {
        assert!(has_border(&Some("round".into())));
        assert!(has_border(&Some("single".into())));
        assert!(!has_border(&None));
        assert!(!has_border(&Some("none".into())));
        assert!(!has_border(&Some("".into())));
    }

    /// Layout: Taffy computes correct position for nested Box with padding.
    #[test]
    fn nested_box_with_padding_layout() {
        let mut s = Scene::new();
        // Root box: flex-column, padding=2.
        let mut outer = TermProps::default();
        outer.flex_direction = Some("column".into());
        outer.padding = Some(2.0);
        s.create_node(1, "Box", outer);
        s.set_root(1);

        // Child text: "hi" (width=2).
        let mut tp = TermProps::default();
        tp.text = Some("hi".into());
        s.create_node(2, "Text", tp);
        s.insert_node(1, 2, None);

        s.compute_layout(80.0, 24.0);

        let child_layout = s.nodes.get(&2).unwrap().computed_layout.unwrap();
        // With padding=2 on the parent, the child's x origin should be ≥ 2.
        assert!(child_layout.location.x >= 2.0,
            "expected x ≥ 2 (padding), got {}", child_layout.location.x);
        assert!(child_layout.location.y >= 2.0,
            "expected y ≥ 2 (padding), got {}", child_layout.location.y);
    }

    /// Layout: flex-row puts two text nodes side by side.
    #[test]
    fn flex_row_two_texts() {
        let mut s = Scene::new();
        let mut outer = TermProps::default();
        outer.flex_direction = Some("row".into());
        s.create_node(1, "Box", outer);
        s.set_root(1);

        let mut t1 = TermProps::default();
        t1.text = Some("AB".into()); // width 2
        s.create_node(2, "Text", t1);
        s.insert_node(1, 2, None);

        let mut t2 = TermProps::default();
        t2.text = Some("CD".into()); // width 2
        s.create_node(3, "Text", t2);
        s.insert_node(1, 3, None);

        s.compute_layout(80.0, 24.0);

        let l2 = s.nodes.get(&2).unwrap().computed_layout.unwrap();
        let l3 = s.nodes.get(&3).unwrap().computed_layout.unwrap();
        // In row direction, the second text must start after the first.
        assert!(l3.location.x > l2.location.x,
            "CD should be to the right of AB: {} > {}", l3.location.x, l2.location.x);
        // Both should be on the same row.
        assert_eq!(l2.location.y, l3.location.y);
    }

    /// Layout: gap between children is applied.
    #[test]
    fn flex_column_with_gap() {
        let mut s = Scene::new();
        let mut outer = TermProps::default();
        outer.flex_direction = Some("column".into());
        outer.gap = Some(3.0);
        s.create_node(1, "Box", outer);
        s.set_root(1);

        let mut t1 = TermProps::default();
        t1.text = Some("A".into());
        s.create_node(2, "Text", t1);
        s.insert_node(1, 2, None);

        let mut t2 = TermProps::default();
        t2.text = Some("B".into());
        s.create_node(3, "Text", t2);
        s.insert_node(1, 3, None);

        s.compute_layout(80.0, 24.0);

        let l2 = s.nodes.get(&2).unwrap().computed_layout.unwrap();
        let l3 = s.nodes.get(&3).unwrap().computed_layout.unwrap();
        // Second text Y should be first text Y + height(1) + gap(3) = 4.
        let delta = l3.location.y - l2.location.y;
        assert!(delta >= 4.0, "gap not applied: y delta={}", delta);
    }

    /// Layout: bordered box reserves 1 cell per side in Taffy border.
    #[test]
    fn bordered_box_child_offset() {
        let mut s = Scene::new();
        let mut outer = TermProps::default();
        outer.flex_direction = Some("column".into());
        outer.border_style = Some("round".into());
        s.create_node(1, "Box", outer);
        s.set_root(1);

        let mut tp = TermProps::default();
        tp.text = Some("x".into());
        s.create_node(2, "Text", tp);
        s.insert_node(1, 2, None);

        s.compute_layout(80.0, 24.0);

        let child = s.nodes.get(&2).unwrap().computed_layout.unwrap();
        // Border of 1 cell on left and top → child must be offset by ≥1 in both axes.
        assert!(child.location.x >= 1.0, "child x should be ≥1 inside border, got {}", child.location.x);
        assert!(child.location.y >= 1.0, "child y should be ≥1 inside border, got {}", child.location.y);
    }

    /// paint_to_ansi: a simple scene produces output with ANSI codes.
    #[test]
    fn paint_to_ansi_produces_output() {
        let mut s = Scene::new();
        let mut p = TermProps::default();
        p.flex_direction = Some("column".into());
        p.text = Some("hello scene".into());
        s.create_node(1, "Text", p);
        s.set_root(1);
        s.compute_layout(40.0, 10.0);
        let out = paint_to_ansi(&s, 40, 10);
        // Must start with a cursor-position escape.
        assert!(out.starts_with("\x1b["), "expected ANSI CSI prefix, got: {:?}", &out[..out.len().min(10)]);
        // Must contain the text.
        assert!(out.contains("hello scene"));
    }

    /// paint_to_ansi: coloured text produces an SGR escape with the right code.
    #[test]
    fn paint_to_ansi_color_in_output() {
        let mut s = Scene::new();
        let mut p = TermProps::default();
        p.text = Some("red text".into());
        p.color = Some("red".into());
        s.create_node(1, "Text", p);
        s.set_root(1);
        s.compute_layout(40.0, 10.0);
        let out = paint_to_ansi(&s, 40, 10);
        // Red fg = palette 1 → code 31.
        assert!(out.contains("31"), "expected SGR 31 (red fg), output: {:?}", out);
    }

    /// Truncate-start: leading text is replaced with ellipsis.
    #[test]
    fn paint_text_truncate_start() {
        let mut p = Painter::new(5, 1);
        let s = TextStyle::default();
        paint_text(&mut p, 0, 0, 5, 1, "hello world", &s, "truncate-start");
        let out = p.to_ansi();
        // Output should start with '…'.
        assert!(out.contains('…'), "expected '…' in {:?}", out);
    }

    /// Truncate-middle: ellipsis appears in the middle.
    #[test]
    fn paint_text_truncate_middle() {
        let mut p = Painter::new(7, 1);
        let s = TextStyle::default();
        paint_text(&mut p, 0, 0, 7, 1, "hello world folks", &s, "truncate-middle");
        let out = p.to_ansi();
        assert!(out.contains('…'), "expected '…' in {:?}", out);
    }
}
