//! Material Design 3 主题：色彩令牌（Color Tokens）、字体与全局样式。
//!
//! 调色板基于蓝色种子色（#0B57D0）派生，提供浅色 / 深色两套方案；
//! 界面组件只引用语义化令牌（如 `primary_container`、`on_surface_variant`），
//! 不直接写死颜色值。

use crate::config::ThemeMode;
use egui::{
    Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
};
use std::path::PathBuf;
use std::sync::Arc;

/// 一套完整的 Material 3 色彩令牌。
#[derive(Clone, Debug)]
pub struct Palette {
    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,

    pub secondary: Color32,
    pub on_secondary: Color32,
    pub secondary_container: Color32,
    pub on_secondary_container: Color32,

    pub tertiary: Color32,
    pub on_tertiary: Color32,
    pub tertiary_container: Color32,
    pub on_tertiary_container: Color32,

    pub error: Color32,
    pub on_error: Color32,
    pub error_container: Color32,
    pub on_error_container: Color32,

    /// 扩展语义色：成功。
    pub success: Color32,
    pub on_success: Color32,
    pub success_container: Color32,
    pub on_success_container: Color32,

    /// 扩展语义色：警告。
    pub warning: Color32,
    pub warning_container: Color32,
    pub on_warning_container: Color32,

    pub surface: Color32,
    pub surface_container_lowest: Color32,
    pub surface_container_low: Color32,
    pub surface_container: Color32,
    pub surface_container_high: Color32,
    pub surface_container_highest: Color32,
    pub on_surface: Color32,
    pub on_surface_variant: Color32,
    pub outline: Color32,
    pub outline_variant: Color32,

    pub inverse_surface: Color32,
    pub inverse_on_surface: Color32,

    /// 图表：下载 / 上传曲线。
    pub chart_down: Color32,
    pub chart_up: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    )
}

impl Palette {
    /// Material 3 浅色方案（seed #0B57D0）。
    pub const fn light() -> Self {
        Self {
            primary: rgb(0x0B57D0),
            on_primary: rgb(0xFFFFFF),
            primary_container: rgb(0xD9E2FF),
            on_primary_container: rgb(0x001A41),

            secondary: rgb(0x575E71),
            on_secondary: rgb(0xFFFFFF),
            secondary_container: rgb(0xDBE2F9),
            on_secondary_container: rgb(0x141B2C),

            tertiary: rgb(0x715573),
            on_tertiary: rgb(0xFFFFFF),
            tertiary_container: rgb(0xFBD7FC),
            on_tertiary_container: rgb(0x29132D),

            error: rgb(0xBA1A1A),
            on_error: rgb(0xFFFFFF),
            error_container: rgb(0xFFDAD6),
            on_error_container: rgb(0x410002),

            success: rgb(0x146C2E),
            on_success: rgb(0xFFFFFF),
            success_container: rgb(0xC4EED0),
            on_success_container: rgb(0x00210A),

            warning: rgb(0x8A5100),
            warning_container: rgb(0xFFDDB3),
            on_warning_container: rgb(0x2C1600),

            surface: rgb(0xFDFBFF),
            surface_container_lowest: rgb(0xFFFFFF),
            surface_container_low: rgb(0xF6F4FB),
            surface_container: rgb(0xF0EEF5),
            surface_container_high: rgb(0xEAE8EF),
            surface_container_highest: rgb(0xE4E2E9),
            on_surface: rgb(0x1A1B21),
            on_surface_variant: rgb(0x43464F),
            outline: rgb(0x73777F),
            outline_variant: rgb(0xC3C6D0),

            inverse_surface: rgb(0x2F3036),
            inverse_on_surface: rgb(0xF1F0F7),

            chart_down: rgb(0x0B57D0),
            chart_up: rgb(0xA23CA8),
        }
    }

    /// Material 3 深色方案。
    pub const fn dark() -> Self {
        Self {
            primary: rgb(0xB0C6FF),
            on_primary: rgb(0x002E6A),
            primary_container: rgb(0x0842A0),
            on_primary_container: rgb(0xD9E2FF),

            secondary: rgb(0xBFC6DC),
            on_secondary: rgb(0x293041),
            secondary_container: rgb(0x3F4759),
            on_secondary_container: rgb(0xDBE2F9),

            tertiary: rgb(0xDEBCDF),
            on_tertiary: rgb(0x402843),
            tertiary_container: rgb(0x583E5B),
            on_tertiary_container: rgb(0xFBD7FC),

            error: rgb(0xFFB4AB),
            on_error: rgb(0x690005),
            error_container: rgb(0x93000A),
            on_error_container: rgb(0xFFDAD6),

            success: rgb(0x7DDA93),
            on_success: rgb(0x003917),
            success_container: rgb(0x0B5222),
            on_success_container: rgb(0xA6F2B9),

            warning: rgb(0xFFB95C),
            warning_container: rgb(0x663D00),
            on_warning_container: rgb(0xFFDDB3),

            surface: rgb(0x111318),
            surface_container_lowest: rgb(0x0C0E13),
            surface_container_low: rgb(0x191C20),
            surface_container: rgb(0x1D2024),
            surface_container_high: rgb(0x282A2F),
            surface_container_highest: rgb(0x33353A),
            on_surface: rgb(0xE3E2E9),
            on_surface_variant: rgb(0xC4C6D0),
            outline: rgb(0x8E9099),
            outline_variant: rgb(0x43464F),

            inverse_surface: rgb(0xE3E2E9),
            inverse_on_surface: rgb(0x2F3036),

            chart_down: rgb(0xB0C6FF),
            chart_up: rgb(0xE8B0E8),
        }
    }
}

/// 主题 = 模式 + 调色板。
#[derive(Clone, Debug)]
pub struct Theme {
    pub mode: ThemeMode,
    pub p: Palette,
}

impl Theme {
    pub fn new(mode: ThemeMode) -> Self {
        let p = match mode {
            ThemeMode::Light => Palette::light(),
            ThemeMode::Dark => Palette::dark(),
        };
        Self { mode, p }
    }

    pub fn is_dark(&self) -> bool {
        matches!(self.mode, ThemeMode::Dark)
    }
}

// ---------------------------------------------------------------------------
// 颜色工具
// ---------------------------------------------------------------------------

/// 线性混合两种颜色：`t=0` 返回 `a`，`t=1` 返回 `b`。
pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

/// 给颜色设置透明度（0.0~1.0）。
pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// 悬停状态叠加（state layer）：向 `overlay` 方向混合 8%。
pub fn hover_tint(base: Color32, overlay: Color32) -> Color32 {
    blend(base, overlay, 0.08)
}

/// 按下状态叠加 12%。
pub fn press_tint(base: Color32, overlay: Color32) -> Color32 {
    blend(base, overlay, 0.12)
}

// ---------------------------------------------------------------------------
// 字体
// ---------------------------------------------------------------------------

/// 常规字体（Segoe UI + 微软雅黑）。
pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// 粗体（Segoe UI Bold + 微软雅黑 Bold）。
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from("bold")))
}

/// 等宽字体（Consolas + 微软雅黑，用于 IP / 端口 / 路由）。
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// Material Symbols 图标字体。
pub fn icon_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from("icons")))
}

fn windows_fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts")
}

fn read_font(name: &str) -> Option<FontData> {
    let path = windows_fonts_dir().join(name);
    std::fs::read(path).ok().map(FontData::from_owned)
}

/// 安装字体：系统拉丁字体 + 中文字体 + 内置 Material Symbols 图标字体。
///
/// 中文字体从 Windows 系统字体目录加载（微软雅黑 → 黑体 → 宋体），
/// 避免把十几 MB 的 CJK 字体打包进可执行文件。
pub fn install_fonts(ctx: &Context) {
    let defaults = FontDefinitions::default();
    let prop_fallback = defaults
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mono_fallback = defaults
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let mut fonts = FontDefinitions::default();
    // 图标字体（内置，保证任何机器上图标一致）
    fonts.font_data.insert(
        "icons".to_owned(),
        Arc::new(FontData::from_static(
            &include_bytes!("../../assets/fonts/MaterialSymbolsRounded.ttf")[..],
        )),
    );
    fonts.families.insert(
        FontFamily::Name(Arc::from("icons")),
        vec!["icons".to_owned()],
    );

    // 常规：拉丁 + 中文
    let mut prop: Vec<String> = Vec::new();
    if let Some(data) = read_font("segoeui.ttf") {
        fonts.font_data.insert("latin".to_owned(), Arc::new(data));
        prop.push("latin".to_owned());
    }
    let mut cjk_loaded = false;
    for candidate in ["msyh.ttc", "msyh.ttf", "simhei.ttf", "simsun.ttc"] {
        if let Some(data) = read_font(candidate) {
            fonts.font_data.insert("cjk".to_owned(), Arc::new(data));
            prop.push("cjk".to_owned());
            cjk_loaded = true;
            break;
        }
    }
    prop.extend(prop_fallback.clone());
    fonts.families.insert(FontFamily::Proportional, prop.clone());
    // 图标字体族追加常规字体作为兜底：图标码点仍优先由 Material Symbols 命中，
    // 同时让 egui 能在该字体族中找到替换字符（◻ / ?），避免无意义告警。
    if let Some(chain) = fonts.families.get_mut(&FontFamily::Name(Arc::from("icons"))) {
        chain.extend(prop.clone());
    }

    // 粗体：Segoe UI Bold + 微软雅黑 Bold（缺失时回退到常规字体）
    let mut bold_chain: Vec<String> = Vec::new();
    if let Some(data) = read_font("segoeuib.ttf") {
        fonts
            .font_data
            .insert("latin_bold".to_owned(), Arc::new(data));
        bold_chain.push("latin_bold".to_owned());
    }
    let mut cjk_bold = false;
    for candidate in ["msyhbd.ttc", "msyhbd.ttf"] {
        if let Some(data) = read_font(candidate) {
            fonts
                .font_data
                .insert("cjk_bold".to_owned(), Arc::new(data));
            bold_chain.push("cjk_bold".to_owned());
            cjk_bold = true;
            break;
        }
    }
    if !cjk_bold && cjk_loaded {
        bold_chain.push("cjk".to_owned());
    }
    if bold_chain.is_empty() {
        bold_chain = prop.clone();
    } else {
        // 追加默认字体作为兜底（emoji 等）
        for fb in &prop_fallback {
            if !bold_chain.contains(fb) {
                bold_chain.push(fb.clone());
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name(Arc::from("bold")), bold_chain);

    // 等宽：Consolas + 中文
    let mut mono: Vec<String> = Vec::new();
    if let Some(data) = read_font("consola.ttf") {
        fonts.font_data.insert("mono".to_owned(), Arc::new(data));
        mono.push("mono".to_owned());
    }
    if cjk_loaded {
        mono.push("cjk".to_owned());
    }
    mono.extend(mono_fallback);
    fonts.families.insert(FontFamily::Monospace, mono);

    ctx.set_fonts(fonts);
}

/// 把主题写入 egui 全局样式（字体、圆角、间距、选区、滚动条等）。
pub fn apply_style(ctx: &Context, theme: &Theme) {
    let p = &theme.p;
    let mut style = (*ctx.style()).clone();

    style.visuals.dark_mode = theme.is_dark();
    style.visuals.override_text_color = Some(p.on_surface);
    style.visuals.panel_fill = p.surface;
    style.visuals.window_fill = p.surface_container_low;
    style.visuals.window_stroke = Stroke::new(1.0_f32, p.outline_variant);
    style.visuals.window_corner_radius = CornerRadius::same(24);
    style.visuals.menu_corner_radius = CornerRadius::same(12);
    style.visuals.extreme_bg_color = p.surface_container_highest;
    style.visuals.faint_bg_color = p.surface_container_low;
    style.visuals.code_bg_color = p.surface_container_high;
    style.visuals.selection.bg_fill = p.primary_container;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, p.primary);

    style.visuals.widgets.noninteractive.bg_fill = p.surface;
    style.visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.outline_variant);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.on_surface);

    style.visuals.widgets.inactive.bg_fill = p.surface_container_high;
    style.visuals.widgets.inactive.weak_bg_fill = p.surface_container_high;
    style.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.on_surface);
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(10);

    style.visuals.widgets.hovered.bg_fill = p.surface_container_highest;
    style.visuals.widgets.hovered.weak_bg_fill = p.surface_container_highest;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.outline_variant);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, p.on_surface);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(10);

    style.visuals.widgets.active.bg_fill = p.surface_container_highest;
    style.visuals.widgets.active.weak_bg_fill = p.surface_container_highest;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, p.primary);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, p.on_surface);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(10);

    style.visuals.widgets.open.bg_fill = p.surface_container_high;
    style.visuals.widgets.open.weak_bg_fill = p.surface_container_high;
    style.visuals.widgets.open.bg_stroke = Stroke::NONE;
    style.visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.on_surface);
    style.visuals.widgets.open.corner_radius = CornerRadius::same(10);

    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 36.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.floating_width = 8.0;
    style.spacing.scroll.floating_allocated_width = 0.0;

    style.text_styles.insert(TextStyle::Body, regular(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, regular(14.0));
    style
        .text_styles
        .insert(TextStyle::Small, regular(11.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, mono(13.0));
    style
        .text_styles
        .insert(TextStyle::Heading, bold(22.0));

    ctx.set_style(style);
}

/// 以 2× 超采样程序化生成应用图标（64×64）：品牌蓝圆角底 + 白色网络节点图形。
///
/// 不依赖外部图片资源，避免打包遗漏；同时让窗口标题栏与任务栏图标保持统一。
pub fn app_icon() -> egui::IconData {
    const OUT: usize = 64;
    const SS: usize = 2;
    const N: usize = OUT * SS;

    fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
        let (vx, vy) = (bx - ax, by - ay);
        let (wx, wy) = (px - ax, py - ay);
        let len2 = vx * vx + vy * vy;
        let t = ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0);
        let (dx, dy) = (px - (ax + t * vx), py - (ay + t * vy));
        (dx * dx + dy * dy).sqrt()
    }

    let nodes = [(39.0f32, 41.0f32), (89.0, 41.0), (64.0, 91.0)];
    let edges = [(0usize, 1usize), (1, 2), (2, 0)];

    // 在超采样网格上计算颜色
    let sample = |sx: usize, sy: usize| -> [f32; 4] {
        let x = sx as f32 + 0.5;
        let y = sy as f32 + 0.5;
        let cx = 63.5f32;
        let cy = 63.5f32;
        // 圆角矩形有符号距离（半宽 57，圆角 27）
        let qx = (x - cx).abs() - 30.0;
        let qy = (y - cy).abs() - 30.0;
        let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
        let sd = outside + qx.max(qy).min(0.0) - 27.0;
        if sd > 0.5 {
            return [0.0, 0.0, 0.0, 0.0];
        }
        // 对角线渐变底色
        let t = ((x + y) / (2.0 * N as f32)).clamp(0.0, 1.0);
        let mut c = [
            11.0 + (58.0 - 11.0) * t,
            87.0 + (122.0 - 87.0) * t,
            208.0 + (238.0 - 208.0) * t,
            1.0,
        ];
        let mix_white = |c: &mut [f32; 4], k: f32| {
            let k = k.clamp(0.0, 1.0);
            c[0] += (255.0 - c[0]) * k;
            c[1] += (255.0 - c[1]) * k;
            c[2] += (255.0 - c[2]) * k;
        };
        // 连线
        let mut min_d = f32::MAX;
        for (a, b) in edges {
            min_d = min_d.min(dist_to_segment(x, y, nodes[a].0, nodes[a].1, nodes[b].0, nodes[b].1));
        }
        mix_white(&mut c, (3.2 - min_d).clamp(0.0, 1.0) * 0.92);
        // 节点
        for (nx, ny) in nodes {
            let d = ((x - nx).powi(2) + (y - ny).powi(2)).sqrt();
            mix_white(&mut c, (10.5 - d).clamp(0.0, 1.0));
        }
        // 中心留一个蓝色小圆点，让图形更像“枢纽”
        let dc = ((x - 64.0).powi(2) + (y - 57.5).powi(2)).sqrt();
        if dc < 4.2 {
            let k = (4.2 - dc).clamp(0.0, 1.0);
            c[0] += (11.0 - c[0]) * k;
            c[1] += (87.0 - c[1]) * k;
            c[2] += (208.0 - c[2]) * k;
        }
        // 圆角边缘抗锯齿
        let edge = (0.5 - sd).clamp(0.0, 1.0);
        c[3] *= edge;
        c
    };

    let mut rgba = vec![0u8; OUT * OUT * 4];
    for oy in 0..OUT {
        for ox in 0..OUT {
            let mut acc = [0.0f32; 4];
            for dy in 0..SS {
                for dx in 0..SS {
                    let s = sample(ox * SS + dx, oy * SS + dy);
                    // 预乘 alpha 后累加，避免边缘出现黑边
                    acc[0] += s[0] * s[3];
                    acc[1] += s[1] * s[3];
                    acc[2] += s[2] * s[3];
                    acc[3] += s[3];
                }
            }
            let n = (SS * SS) as f32;
            let a = acc[3] / n;
            let (r, g, b) = if a > 0.0 {
                (acc[0] / acc[3], acc[1] / acc[3], acc[2] / acc[3])
            } else {
                (0.0, 0.0, 0.0)
            };
            let i = (oy * OUT + ox) * 4;
            rgba[i] = r.round().clamp(0.0, 255.0) as u8;
            rgba[i + 1] = g.round().clamp(0.0, 255.0) as u8;
            rgba[i + 2] = b.round().clamp(0.0, 255.0) as u8;
            rgba[i + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    egui::IconData {
        rgba,
        width: OUT as u32,
        height: OUT as u32,
    }
}
