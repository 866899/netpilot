//! Material Design 3 基础组件库。
//!
//! 所有组件都基于 egui 的 `Painter` 手工绘制，以精确还原 MD3 的圆角、色调、
//! 状态层（state layer）与排版层级；组件只依赖 [`Palette`] 语义色，不感知具体页面。

use super::icons;
use super::theme::{alpha, blend, bold, icon_font, regular, Palette};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Frame, Id,
    Layout, Margin, Painter, Pos2, Response, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
    Vec2,
};
use std::hash::{Hash, Hasher};

/// 胶囊/标签的语义色调。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Primary,
    Secondary,
    Tertiary,
    Success,
    Warning,
    Error,
    Neutral,
    /// 普通信息提示（Toast 等），配色与主色一致。
    Info,
}

impl Tone {
    /// 返回 `(容器背景色, 前景色)`。
    pub fn colors(self, p: &Palette) -> (Color32, Color32) {
        match self {
            Self::Primary => (p.primary_container, p.on_primary_container),
            Self::Secondary => (p.secondary_container, p.on_secondary_container),
            Self::Tertiary => (p.tertiary_container, p.on_tertiary_container),
            Self::Success => (p.success_container, p.on_success_container),
            Self::Warning => (p.warning_container, p.on_warning_container),
            Self::Error => (p.error_container, p.on_error_container),
            Self::Neutral => (p.surface_container_high, p.on_surface_variant),
            Self::Info => (p.primary_container, p.on_primary_container),
        }
    }

    /// 强调色（用于状态圆点、进度条）。
    pub fn accent(self, p: &Palette) -> Color32 {
        match self {
            Self::Primary => p.primary,
            Self::Secondary => p.secondary,
            Self::Tertiary => p.tertiary,
            Self::Success => p.success,
            Self::Warning => p.warning,
            Self::Error => p.error,
            Self::Neutral => p.outline,
            Self::Info => p.primary,
        }
    }
}

/// MD3 按钮类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnKind {
    /// 主要操作：主色填充。
    Filled,
    /// 次要操作：次要容器色填充。
    Tonal,
    /// 描边按钮：透明底 + 轮廓线。
    Outlined,
    /// 文本按钮：无底色。
    Text,
    /// 危险操作：错误色填充。
    Danger,
    /// 危险操作（柔和）：错误容器色填充。
    DangerTonal,
    /// 表面按钮：在彩色容器上使用的白色/表面色按钮。
    Surface,
}

impl BtnKind {
    fn colors(self, p: &Palette) -> (Color32, Color32, Option<Color32>) {
        match self {
            Self::Filled => (p.primary, p.on_primary, None),
            Self::Tonal => (p.secondary_container, p.on_secondary_container, None),
            Self::Outlined => (Color32::TRANSPARENT, p.primary, Some(p.outline)),
            Self::Text => (Color32::TRANSPARENT, p.primary, None),
            Self::Danger => (p.error, p.on_error, None),
            Self::DangerTonal => (p.error_container, p.on_error_container, None),
            Self::Surface => (p.surface_container_lowest, p.on_surface, None),
        }
    }
}

// ---------------------------------------------------------------------------
// 容器与布局
// ---------------------------------------------------------------------------

/// 标准卡片：表面容器色 + 1px 轮廓 + 20px 圆角 + 20px 内边距。
pub fn card_frame(p: &Palette) -> Frame {
    card_frame_pad(p, 20)
}

/// 可自定义内边距的卡片。
pub fn card_frame_pad(p: &Palette, pad: i8) -> Frame {
    Frame::new()
        .fill(p.surface_container_lowest)
        .stroke(Stroke::new(1.0_f32, alpha(p.outline_variant, 0.72)))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::same(pad))
}

/// 更紧凑的次级容器（用于卡片内嵌区域）。
pub fn inset_frame(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.surface_container_low)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(14, 10))
}

/// 垂直滚动容器，滚动条悬浮不占布局宽度。
pub fn page_scroll<R>(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, add)
        .inner
}

/// 水平分隔线。
pub fn divider(ui: &mut Ui, p: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, alpha(p.outline_variant, 0.6)),
    );
}

/// 图标块：圆角方形底色 + 居中图标。
pub fn icon_tile(ui: &mut Ui, icon: &str, size: f32, bg: Color32, fg: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_icon_tile(ui.painter(), rect, icon, bg, fg);
    resp
}

/// 在指定矩形内绘制图标块（供自定义卡片使用）。
pub fn paint_icon_tile(painter: &Painter, rect: egui::Rect, icon: &str, bg: Color32, fg: Color32) {
    painter.rect_filled(rect, CornerRadius::same((rect.width() * 0.30).round() as u8), bg);
    let galley = painter.layout_no_wrap(icon.to_string(), icon_font(rect.width() * 0.52), fg);
    painter.galley(
        rect.center() - galley.size() / 2.0,
        galley,
        fg,
    );
}

/// 空状态占位。
pub fn empty_state(ui: &mut Ui, p: &Palette, icon: &str, title: &str, desc: &str, min_height: f32) {
    let width = ui.available_width();
    ui.allocate_ui_with_layout(vec2(width, min_height), Layout::top_down(Align::Center), |ui| {
        ui.add_space((min_height * 0.18).min(42.0));
        let (rect, _) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 36.0, p.surface_container_high);
        let galley = ui
            .painter()
            .layout_no_wrap(icon.to_string(), icon_font(34.0), p.on_surface_variant);
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, p.on_surface_variant);
        ui.add_space(14.0);
        ui.label(
            egui::RichText::new(title)
                .font(bold(15.0))
                .color(p.on_surface),
        );
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(desc)
                .font(regular(12.5))
                .color(p.on_surface_variant),
        );
    });
}

/// 信息横幅，返回操作按钮的响应（若提供）。
pub fn banner(
    ui: &mut Ui,
    p: &Palette,
    tone: Tone,
    icon: &str,
    text: &str,
    action_label: Option<&str>,
) -> Option<Response> {
    let (bg, fg) = tone.colors(p);
    let mut action_resp = None;
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.set_min_height(40.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                let galley = ui
                    .painter()
                    .layout_no_wrap(icon.to_string(), icon_font(20.0), fg);
                ui.painter().galley(
                    pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                    galley,
                    fg,
                );
                ui.label(egui::RichText::new(text).font(regular(13.0)).color(fg));
                if let Some(label) = action_label {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let resp = button(ui, p, label, None, BtnKind::Surface, true);
                        action_resp = Some(resp);
                    });
                }
            });
        });
    action_resp
}

// ---------------------------------------------------------------------------
// 按钮
// ---------------------------------------------------------------------------

/// MD3 胶囊按钮。返回的 `Response` 可用于 `.clicked()` 或 `.on_hover_text()`。
pub fn button(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    icon: Option<&str>,
    kind: BtnKind,
    enabled: bool,
) -> Response {
    let font = regular(14.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::PLACEHOLDER);
    let icon_galley = icon.map(|i| {
        ui.painter()
            .layout_no_wrap(i.to_string(), icon_font(18.0), Color32::PLACEHOLDER)
    });
    let icon_w = icon_galley
        .as_ref()
        .map(|g| g.size().x + 7.0)
        .unwrap_or(0.0);
    let width = (galley.size().x + icon_w + 40.0).max(64.0).ceil();
    let height = 40.0;
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), sense);

    let (base_bg, base_fg, border) = kind.colors(p);
    let (bg, fg) = if enabled {
        let bg = if resp.is_pointer_button_down_on() {
            blend(base_bg, base_fg, 0.12)
        } else if resp.hovered() {
            blend(base_bg, base_fg, 0.08)
        } else {
            base_bg
        };
        (bg, base_fg)
    } else {
        // 统一的禁用态：中性浅灰底 + onSurface 48% 文本，确保“需要管理员权限”
        // 等被锁定的按钮仍然清晰可辨，同时与可用按钮形成明确区分。
        let bg = match kind {
            BtnKind::Outlined | BtnKind::Text => Color32::TRANSPARENT,
            _ => alpha(p.on_surface, 0.09),
        };
        (bg, alpha(p.on_surface, 0.48))
    };

    let painter = ui.painter();
    if bg.a() > 0 || kind == BtnKind::Surface {
        painter.rect_filled(rect, CornerRadius::same(20), bg);
    }
    if let Some(border_color) = border {
        painter.rect_stroke(
            rect,
            CornerRadius::same(20),
            Stroke::new(1.0_f32, if enabled { border_color } else { alpha(border_color, 0.4) }),
            StrokeKind::Inside,
        );
    }

    let content_w = galley.size().x + icon_w;
    let mut x = rect.center().x - content_w / 2.0;
    if let Some(ig) = &icon_galley {
        let pos = pos2(x, rect.center().y - ig.size().y / 2.0);
        painter.galley(pos, ig.clone(), fg);
        x += ig.size().x + 7.0;
    }
    painter.galley(
        pos2(x, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );

    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 圆形图标按钮（40×40）。
pub fn icon_button(
    ui: &mut Ui,
    p: &Palette,
    icon: &str,
    selected: bool,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), sense);
    let base_bg = if selected {
        p.primary_container
    } else {
        Color32::TRANSPARENT
    };
    let base_fg = if selected {
        p.on_primary_container
    } else if enabled {
        p.on_surface_variant
    } else {
        alpha(p.on_surface, 0.38)
    };
    let bg = if enabled && resp.is_pointer_button_down_on() {
        blend(base_bg, base_fg, 0.12)
    } else if enabled && resp.hovered() {
        blend(base_bg, base_fg, 0.08)
    } else {
        base_bg
    };
    let painter = ui.painter();
    if bg.a() > 0 || resp.hovered() {
        painter.circle_filled(rect.center(), 20.0, bg);
    }
    let galley = painter.layout_no_wrap(icon.to_string(), icon_font(22.0), base_fg);
    painter.galley(rect.center() - galley.size() / 2.0, galley, base_fg);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// 小型圆形图标按钮（28×28），用于步进器等紧凑场景。
pub fn mini_icon_button(ui: &mut Ui, p: &Palette, icon: &str, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), sense);
    let fg = if enabled {
        p.on_surface_variant
    } else {
        alpha(p.on_surface, 0.30)
    };
    if enabled && resp.hovered() {
        ui.painter()
            .circle_filled(rect.center(), 14.0, blend(Color32::TRANSPARENT, p.on_surface, 0.08));
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let galley = ui
        .painter()
        .layout_no_wrap(icon.to_string(), icon_font(20.0), fg);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp
}

// ---------------------------------------------------------------------------
// 胶囊 / 状态标签
// ---------------------------------------------------------------------------

/// 在画布上绘制一枚 24px 高的胶囊，返回其尺寸。`top_left` 为左上角坐标。
pub fn paint_pill(
    painter: &Painter,
    top_left: Pos2,
    label: &str,
    bg: Color32,
    fg: Color32,
    dot: Option<Color32>,
    icon: Option<&str>,
    font: FontId,
) -> Vec2 {
    let text = painter.layout_no_wrap(label.to_string(), font.clone(), fg);
    let icon_galley = icon.map(|i| {
        painter.layout_no_wrap(i.to_string(), icon_font(font.size + 3.0), fg)
    });
    let dot_w = if dot.is_some() { 12.0 } else { 0.0 };
    let icon_w = icon_galley
        .as_ref()
        .map(|g| g.size().x + 5.0)
        .unwrap_or(0.0);
    let pad = 10.0;
    let h = 24.0;
    let w = pad * 2.0 + dot_w + icon_w + text.size().x;
    let rect = egui::Rect::from_min_size(top_left, vec2(w, h));
    painter.rect_filled(rect, CornerRadius::same(12), bg);

    let mut x = rect.left() + pad;
    if let Some(c) = dot {
        painter.circle_filled(pos2(x + 3.0, rect.center().y), 3.0, c);
        x += 12.0;
    }
    if let Some(g) = &icon_galley {
        painter.galley(pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), fg);
        x += g.size().x + 5.0;
    }
    painter.galley(
        pos2(x, rect.center().y - text.size().y / 2.0),
        text,
        fg,
    );
    rect.size()
}

/// 流式布局中的状态胶囊（不可点击，自动占据宽度）。
pub fn status_pill(ui: &mut Ui, p: &Palette, label: &str, tone: Tone) -> Response {
    tone_pill(ui, p, label, tone, Some(tone.accent(p)))
}

/// 自定义底色的状态胶囊。
pub fn tone_pill(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    tone: Tone,
    dot: Option<Color32>,
) -> Response {
    let (bg, fg) = tone.colors(p);
    let font = regular(12.0);
    let painter = ui.painter().clone();
    let text = painter.layout_no_wrap(label.to_string(), font.clone(), fg);
    let w = 20.0 + if dot.is_some() { 12.0 } else { 0.0 } + text.size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(w.ceil(), 24.0), Sense::hover());
    paint_pill(&painter, rect.min, label, bg, fg, dot, None, font);
    resp
}

/// 表格单元格内的胶囊标签（左对齐、固定列宽）。
pub fn badge_cell(ui: &mut Ui, p: &Palette, width: f32, label: &str, tone: Tone) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let (bg, fg) = tone.colors(p);
    let clipped = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    paint_pill(
        &clipped,
        pos2(rect.left(), rect.top()),
        label,
        bg,
        fg,
        Some(tone.accent(p)),
        None,
        regular(12.0),
    );
    resp
}

/// 可自定义底色的表格单元格胶囊。
pub fn pill_cell(
    ui: &mut Ui,
    _p: &Palette,
    width: f32,
    label: &str,
    bg: Color32,
    fg: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let clipped = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    paint_pill(
        &clipped,
        pos2(rect.left(), rect.top()),
        label,
        bg,
        fg,
        None,
        None,
        regular(12.0),
    );
    resp
}

/// 顶部栏等位置使用的可点击胶囊（管理员状态、快捷状态）。
pub fn action_pill(
    ui: &mut Ui,
    _p: &Palette,
    label: &str,
    icon: Option<&str>,
    bg: Color32,
    fg: Color32,
    clickable: bool,
) -> Response {
    let font = regular(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), fg);
    let icon_galley = icon.map(|i| {
        ui.painter()
            .layout_no_wrap(i.to_string(), icon_font(16.0), fg)
    });
    let icon_w = icon_galley
        .as_ref()
        .map(|g| g.size().x + 6.0)
        .unwrap_or(0.0);
    let width = (galley.size().x + icon_w + 26.0).ceil();
    let sense = if clickable { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(width.max(36.0), 32.0), sense);

    let bg = if clickable && resp.is_pointer_button_down_on() {
        blend(bg, fg, 0.12)
    } else if clickable && resp.hovered() {
        blend(bg, fg, 0.08)
    } else {
        bg
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(16), bg);
    let content_w = galley.size().x + icon_w;
    let mut x = rect.center().x - content_w / 2.0;
    if let Some(ig) = &icon_galley {
        painter.galley(pos2(x, rect.center().y - ig.size().y / 2.0), ig.clone(), fg);
        x += ig.size().x + 6.0;
    }
    painter.galley(
        pos2(x, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    if clickable {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

// ---------------------------------------------------------------------------
// 筛选 Chip / 分段按钮 / 开关
// ---------------------------------------------------------------------------

/// MD3 筛选 Chip：可带前置图标与右侧计数。选中时显示对勾并使用 secondaryContainer。
pub fn filter_chip(
    ui: &mut Ui,
    p: &Palette,
    label: &str,
    icon: Option<&str>,
    count: Option<usize>,
    selected: bool,
) -> Response {
    let font = regular(13.0);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::PLACEHOLDER);
    let leading_icon: Option<&str> = if selected { Some(icons::CHECK) } else { icon };
    let lead = leading_icon.map(|i| {
        ui.painter()
            .layout_no_wrap(i.to_string(), icon_font(17.0), Color32::PLACEHOLDER)
    });
    let lead_w = lead.as_ref().map(|g| g.size().x + 6.0).unwrap_or(0.0);
    let count_text = count.map(|c| {
        ui.painter().layout_no_wrap(
            c.to_string(),
            bold(11.5),
            Color32::PLACEHOLDER,
        )
    });
    let count_w = count_text
        .as_ref()
        .map(|g| g.size().x + 7.0)
        .unwrap_or(0.0);
    let width = (12.0 * 2.0 + lead_w + text.size().x + count_w + 2.0).ceil();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());

    let (bg, fg, border) = if selected {
        (p.secondary_container, p.on_secondary_container, None)
    } else {
        (
            Color32::TRANSPARENT,
            p.on_surface_variant,
            Some(alpha(p.outline, 0.75)),
        )
    };
    let bg = if resp.is_pointer_button_down_on() {
        blend(bg, fg, 0.12)
    } else if resp.hovered() {
        blend(bg, fg, 0.08)
    } else {
        bg
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    if let Some(border_color) = border {
        let stroke_color = if resp.hovered() { p.outline } else { border_color };
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, stroke_color),
            StrokeKind::Inside,
        );
    }
    let mut x = rect.left() + 12.0;
    if let Some(g) = &lead {
        painter.galley(pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), fg);
        x += g.size().x + 6.0;
    }
    painter.galley(
        pos2(x, rect.center().y - text.size().y / 2.0),
        text.clone(),
        fg,
    );
    x += text.size().x + 7.0;
    if let Some(g) = &count_text {
        painter.galley(pos2(x, rect.center().y - g.size().y / 2.0), g.clone(), alpha(fg, 0.72));
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// 快捷操作 Chip（无选中态，带图标）。
pub fn action_chip(ui: &mut Ui, p: &Palette, label: &str, icon: &str) -> Response {
    let font = regular(13.0);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), p.on_surface_variant);
    let lead = ui
        .painter()
        .layout_no_wrap(icon.to_string(), icon_font(17.0), p.on_surface_variant);
    let width = (12.0 * 2.0 + lead.size().x + 6.0 + text.size().x).ceil();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    let fg = p.on_surface_variant;
    let bg = if resp.is_pointer_button_down_on() {
        blend(Color32::TRANSPARENT, fg, 0.12)
    } else if resp.hovered() {
        blend(Color32::TRANSPARENT, fg, 0.08)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, if resp.hovered() { p.outline } else { alpha(p.outline, 0.75) }),
        StrokeKind::Inside,
    );
    let x = rect.left() + 12.0;
    painter.galley(
        pos2(x, rect.center().y - lead.size().y / 2.0),
        lead.clone(),
        fg,
    );
    painter.galley(
        pos2(x + lead.size().x + 6.0, rect.center().y - text.size().y / 2.0),
        text,
        fg,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// MD3 分段按钮：用于页面内视图切换。返回选中索引是否发生变化。
pub fn segmented(
    ui: &mut Ui,
    p: &Palette,
    id: impl Hash,
    options: &[(&str, Option<&str>)],
    selected: &mut usize,
) -> bool {
    let mut changed = false;
    ui.push_id(id, |ui| {
        Frame::new()
            .fill(p.surface_container_low)
            .stroke(Stroke::new(1.0_f32, alpha(p.outline_variant, 0.6)))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(4))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.horizontal(|ui| {
                    for (idx, (label, icon)) in options.iter().enumerate() {
                        let is_selected = *selected == idx;
                        let font = if is_selected { bold(13.0) } else { regular(13.0) };
                        let fg = if is_selected {
                            p.on_secondary_container
                        } else {
                            p.on_surface_variant
                        };
                        let text = ui
                            .painter()
                            .layout_no_wrap(label.to_string(), font.clone(), fg);
                        let icon_galley = icon.map(|i| {
                            ui.painter()
                                .layout_no_wrap(i.to_string(), icon_font(17.0), fg)
                        });
                        let icon_w = icon_galley
                            .as_ref()
                            .map(|g| g.size().x + 6.0)
                            .unwrap_or(0.0);
                        let w = (text.size().x + icon_w + 30.0).max(88.0).ceil();
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(w, 34.0), Sense::click());
                        let bg = if is_selected {
                            p.secondary_container
                        } else if resp.hovered() {
                            blend(Color32::TRANSPARENT, fg, 0.08)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let painter = ui.painter();
                        if bg.a() > 0 {
                            painter.rect_filled(rect, CornerRadius::same(10), bg);
                        }
                        let content_w = text.size().x + icon_w;
                        let mut x = rect.center().x - content_w / 2.0;
                        if let Some(ig) = &icon_galley {
                            painter.galley(
                                pos2(x, rect.center().y - ig.size().y / 2.0),
                                ig.clone(),
                                fg,
                            );
                            x += ig.size().x + 6.0;
                        }
                        painter.galley(
                            pos2(x, rect.center().y - text.size().y / 2.0),
                            text,
                            fg,
                        );
                        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() && !is_selected {
                            *selected = idx;
                            changed = true;
                        }
                    }
                });
            });
    });
    changed
}

/// MD3 Switch 开关。返回的 `Response` 可直接 `.clicked()`。
pub fn toggle(ui: &mut Ui, p: &Palette, id: impl Hash, checked: bool, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(52.0, 32.0), sense);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut hasher);
    let id = Id::new(("md3-toggle", hasher.finish()));
    let t = if enabled {
        ui.ctx().animate_bool(id, checked)
    } else {
        if checked { 1.0 } else { 0.0 }
    };
    let painter = ui.painter();
    // 轨道
    let track_fill = blend(p.surface_container_highest, p.primary, t);
    painter.rect_filled(rect, CornerRadius::same(16), track_fill);
    if t < 0.99 {
        let stroke_color = if enabled {
            alpha(p.outline, 1.0 - t * 0.6)
        } else {
            alpha(p.on_surface, 0.25)
        };
        painter.rect_stroke(
            rect,
            CornerRadius::same(16),
            Stroke::new(2.0_f32, stroke_color),
            StrokeKind::Inside,
        );
    }
    // 手柄
    let cx = rect.left() + 16.0 + t * (rect.width() - 32.0);
    let radius = 8.0 + 4.0 * t;
    let cy = rect.center().y;
    if enabled && resp.hovered() {
        painter.circle_filled(
            pos2(cx, cy),
            radius + 7.0,
            alpha(if checked { p.primary } else { p.on_surface }, 0.10),
        );
    }
    let handle_color = blend(
        if enabled { p.outline } else { alpha(p.outline, 0.55) },
        if enabled { p.on_primary } else { alpha(p.on_surface, 0.55) },
        t,
    );
    painter.circle_filled(pos2(cx, cy), radius, handle_color);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

// ---------------------------------------------------------------------------
// 输入控件
// ---------------------------------------------------------------------------

/// MD3 Filled Text Field：容器色底、圆角 14、左侧可选图标、聚焦时显示主色描边。
///
/// 返回内部 `TextEdit` 的 `Response`，可直接检查 `.changed()` / `.lost_focus()`。
pub fn text_field(
    ui: &mut Ui,
    p: &Palette,
    id: impl Hash,
    hint: &str,
    value: &mut String,
    width: f32,
    leading_icon: Option<&str>,
) -> Response {
    text_field_ex(ui, p, id, hint, value, width, leading_icon, None)
}

/// 带字段级错误提示的 Filled Text Field。
///
/// `error = Some(msg)` 时输入框使用错误色描边，并在下方展开一行带警告图标的红色说明，
/// 便于表单逐字段反馈非法输入；`None` 时行为与 [`text_field`] 完全一致。
#[allow(clippy::too_many_arguments)]
pub fn text_field_ex(
    ui: &mut Ui,
    p: &Palette,
    id: impl Hash,
    hint: &str,
    value: &mut String,
    width: f32,
    leading_icon: Option<&str>,
    error: Option<&str>,
) -> Response {
    ui.push_id(id, |ui| {
        let frame = Frame::new()
            .fill(p.surface_container_high)
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(14, 2));
        let inner = frame.show(ui, |ui| {
            let content_w = (width - 28.0).max(60.0);
            ui.set_width(content_w);
            // 强制从左到右布局：即使外层处于 right_to_left（如右对齐工具栏）也保持图标在左
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if let Some(icon) = leading_icon {
                    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 24.0), Sense::hover());
                    let icon_color = p.on_surface_variant;
                    let galley = ui.painter().layout_no_wrap(
                        icon.to_string(),
                        icon_font(20.0),
                        icon_color,
                    );
                    ui.painter().galley(
                        pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                        galley,
                        icon_color,
                    );
                }
                let edit_w = (ui.available_width() - 2.0).max(40.0);
                let edit = TextEdit::singleline(value)
                    .frame(false)
                    .hint_text(
                        egui::RichText::new(hint)
                            .font(regular(14.0))
                            .color(alpha(p.on_surface_variant, 0.7)),
                    )
                    .font(regular(14.0))
                    .text_color(p.on_surface)
                    .desired_width(edit_w)
                    .margin(Margin::symmetric(0, 12))
                    .vertical_align(Align::Center)
                    .clip_text(true);
                ui.add(edit)
            })
            .inner
        });
        let rect = inner.response.rect;
        let focused = inner.inner.has_focus();
        if let Some(_msg) = error {
            // 错误态优先于聚焦态：无论是否聚焦都用错误色描边
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(14),
                Stroke::new(if focused { 1.9_f32 } else { 1.6_f32 }, p.error),
                StrokeKind::Inside,
            );
        } else if focused {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(14),
                Stroke::new(1.8_f32, p.primary),
                StrokeKind::Inside,
            );
        } else if inner.response.hovered() {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(14),
                Stroke::new(1.0_f32, alpha(p.outline, 0.8)),
                StrokeKind::Inside,
            );
        }

        if let Some(msg) = error {
            ui.add_space(4.0);
            ui.allocate_ui_with_layout(
                vec2(width, 18.0),
                Layout::left_to_right(Align::TOP),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (icon_rect, _) = ui.allocate_exact_size(vec2(16.0, 17.0), Sense::hover());
                    let galley = ui.painter().layout_no_wrap(
                        icons::ERROR.to_string(),
                        icon_font(14.0),
                        p.error,
                    );
                    ui.painter().galley(
                        pos2(icon_rect.left(), icon_rect.top() + 2.0),
                        galley.clone(),
                        p.error,
                    );
                    let text_w = (width - 20.0).max(40.0);
                    ui.allocate_ui_with_layout(
                        vec2(text_w, 18.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(text_w);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(msg)
                                        .font(regular(11.5))
                                        .color(p.error),
                                )
                                .wrap(),
                            );
                        },
                    );
                },
            );
            ui.add_space(2.0);
        }
        inner.inner
    })
    .inner
}

/// 数字步进器：`[-] 数值 单位 [+]`。返回数值是否发生变化。
pub fn stepper(
    ui: &mut Ui,
    p: &Palette,
    id: impl Hash,
    value: &mut u32,
    min: u32,
    max: u32,
    step: u32,
    suffix: &str,
) -> bool {
    let mut changed = false;
    ui.push_id(id, |ui| {
        Frame::new()
            .fill(p.surface_container_high)
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(4, 4))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.horizontal(|ui| {
                    if mini_icon_button(ui, p, icons::REMOVE_CIRCLE, *value > min).clicked() {
                        *value = value.saturating_sub(step).max(min);
                        changed = true;
                    }
                    let (rect, _) = ui.allocate_exact_size(vec2(72.0, 32.0), Sense::hover());
                    let value_text = value.to_string();
                    let suffix_text = format!(" {suffix}");
                    let vg = ui
                        .painter()
                        .layout_no_wrap(value_text, bold(14.0), p.on_surface);
                    let sg = ui
                        .painter()
                        .layout_no_wrap(suffix_text, regular(12.0), p.on_surface_variant);
                    let total = vg.size().x + sg.size().x;
                    let x = rect.center().x - total / 2.0;
                    ui.painter().galley(
                        pos2(x, rect.center().y - vg.size().y / 2.0),
                        vg.clone(),
                        p.on_surface,
                    );
                    ui.painter().galley(
                        pos2(x + vg.size().x, rect.center().y - sg.size().y / 2.0 + 1.5),
                        sg,
                        p.on_surface_variant,
                    );
                    if mini_icon_button(ui, p, icons::ADD_CIRCLE, *value < max).clicked() {
                        *value = value.saturating_add(step).min(max);
                        changed = true;
                    }
                });
            });
    });
    changed
}

// ---------------------------------------------------------------------------
// 表格辅助
// ---------------------------------------------------------------------------

/// 在固定宽度单元格中左/中/右对齐绘制单行文本，并裁剪超出部分。
pub fn cell(
    ui: &mut Ui,
    width: f32,
    height: f32,
    text: &str,
    font: FontId,
    color: Color32,
    align: Align,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    paint_cell(ui.painter(), rect, ui.clip_rect(), text, font, color, align);
    resp
}

/// 在指定矩形内绘制裁剪后的单行文本。
pub fn paint_cell(
    painter: &Painter,
    rect: egui::Rect,
    clip: egui::Rect,
    text: &str,
    font: FontId,
    color: Color32,
    align: Align,
) {
    let clipped = painter.with_clip_rect(rect.intersect(clip).shrink2(vec2(1.0, 0.0)));
    let (pos, anchor) = match align {
        Align::LEFT => (pos2(rect.left(), rect.center().y), Align2::LEFT_CENTER),
        Align::Center => (rect.center(), Align2::CENTER_CENTER),
        Align::RIGHT => (pos2(rect.right(), rect.center().y), Align2::RIGHT_CENTER),
    };
    clipped.text(pos, anchor, text, font, color);
}

/// 表格表头行：圆角容器 + 小号标签。
pub fn table_header(ui: &mut Ui, p: &Palette, cols: &[(&str, f32, Align)]) {
    let total: f32 = cols.iter().map(|c| c.1).sum();
    Frame::new()
        .fill(p.surface_container_low)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| {
            ui.set_width(total);
            ui.set_min_height(36.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (label, width, align) in cols {
                    cell(
                        ui,
                        *width,
                        36.0,
                        label,
                        bold(11.5),
                        p.on_surface_variant,
                        *align,
                    );
                }
            });
        });
}

/// 表格数据行外壳：返回内部 `Ui` 闭包，自动应用左右 12px 内边距与圆角背景。
pub fn table_row<R>(
    ui: &mut Ui,
    p: &Palette,
    total_width: f32,
    striped: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let bg = if striped {
        p.surface_container_low
    } else {
        Color32::TRANSPARENT
    };
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 0))
        .show(ui, |ui| {
            ui.set_width(total_width);
            ui.set_min_height(40.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                add(ui)
            })
            .inner
        })
        .inner
}

// ---------------------------------------------------------------------------
// 细粒度排版辅助
// ---------------------------------------------------------------------------

/// 带颜色的标签文本。
pub fn label_colored(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    ui.add(egui::Label::new(egui::RichText::new(text).font(font).color(color)))
}

/// 段落说明文字（自动换行）。
pub fn paragraph(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    ui.add(
        egui::Label::new(egui::RichText::new(text).font(font).color(color)).wrap(),
    )
}

/// 若文本宽度超过 `max_width`，按字符截断并追加省略号。
pub fn elide(painter: &Painter, text: &str, font: FontId, color: Color32, max_width: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    if painter
        .layout_no_wrap(text.to_string(), font.clone(), color)
        .size()
        .x
        <= max_width
    {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let candidate = format!("{out}{ch}…");
        if painter
            .layout_no_wrap(candidate, font.clone(), color)
            .size()
            .x
            > max_width
        {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "…".to_string()
    } else {
        format!("{out}…")
    }
}
