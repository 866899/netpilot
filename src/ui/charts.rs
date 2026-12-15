//! 自绘图表：实时流量双面积图与 Ping 延迟柱状图。
//!
//! 全部基于 `egui::Painter` 绘制，颜色取自当前 Material 3 调色板，
//! 因此在浅色 / 深色主题下都有正确的对比度。

use super::theme::{alpha, mono, regular, Palette};
use crate::domain::format::format_rate_axis;
use crate::domain::{PingReply, RatePoint};
use egui::epaint::PathShape;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui};

/// 向上取整到“好看”的坐标轴最大值（1/1.5/2/2.5/3/4/5/6/8/10 × 10^n）。
pub fn nice_ceiling(value: f64) -> f64 {
    if value <= 0.0 || !value.is_finite() {
        return 1.0;
    }
    let target = value * 1.12;
    let exp = target.log10().floor();
    let base = 10f64.powf(exp);
    let n = target / base;
    let nice = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0]
        .into_iter()
        .find(|c| n <= *c + 1e-9)
        .unwrap_or(10.0);
    nice * base
}

fn draw_grid_and_y_labels(
    painter: &Painter,
    p: &Palette,
    plot: Rect,
    max_value: f64,
    label_fn: &dyn Fn(f64) -> String,
) {
    for i in 0..=3 {
        let frac = i as f32 / 3.0;
        let y = plot.bottom() - frac * plot.height();
        let color = if i == 0 {
            alpha(p.outline_variant, 0.9)
        } else {
            alpha(p.outline_variant, 0.55)
        };
        painter.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0_f32, color),
        );
        painter.text(
            pos2(plot.right() + 8.0, y),
            Align2::LEFT_CENTER,
            label_fn(max_value * frac as f64),
            mono(10.0),
            alpha(p.on_surface_variant, 0.85),
        );
    }
}

fn trailing_subslice(points: &[RatePoint], cap: usize) -> &[RatePoint] {
    if points.len() > cap {
        &points[points.len() - cap..]
    } else {
        points
    }
}

/// 实时流量双面积图（下载 + 上传）。
///
/// - `points`：速率历史（旧 → 新），最多显示最后 `capacity` 个点；
/// - 曲线从右向左生长，最新的采样点始终贴近右侧“现在”；
/// - 若尚无数据，显示占位提示。
pub fn traffic_chart(
    ui: &mut Ui,
    p: &Palette,
    points: &[RatePoint],
    capacity: usize,
    height: f32,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let cap = capacity.max(2);
    let data = trailing_subslice(points, cap);

    let right_margin = 68.0;
    let bottom_margin = 28.0;
    let plot = Rect::from_min_max(
        pos2(rect.left() + 2.0, rect.top() + 10.0),
        pos2(rect.right() - right_margin, rect.bottom() - bottom_margin),
    );
    if plot.width() < 40.0 || plot.height() < 20.0 {
        return;
    }

    let peak = data
        .iter()
        .map(|pt| pt.down_bps.max(pt.up_bps))
        .fold(0.0f64, f64::max);
    let axis_max = nice_ceiling(peak);

    let painter = ui.painter();
    draw_grid_and_y_labels(painter, p, plot, axis_max, &|v| format_rate_axis(v));

    // X 轴起止标签
    painter.text(
        pos2(plot.left(), rect.bottom() - 1.0),
        Align2::LEFT_BOTTOM,
        format!("-{}s", cap),
        mono(10.0),
        alpha(p.on_surface_variant, 0.8),
    );
    painter.text(
        pos2(plot.right() + 8.0, rect.bottom() - 1.0),
        Align2::LEFT_BOTTOM,
        "现在",
        regular(10.5),
        alpha(p.on_surface_variant, 0.8),
    );

    if data.is_empty() {
        painter.text(
            plot.center(),
            Align2::CENTER_CENTER,
            "正在采集流量样本…",
            regular(12.5),
            alpha(p.on_surface_variant, 0.85),
        );
        return;
    }

    let clipped = painter.with_clip_rect(plot.expand2(vec2(4.0, 3.0)));
    let step = if cap > 1 {
        plot.width() / (cap - 1) as f32
    } else {
        plot.width()
    };
    let build_points = |up: bool| -> Vec<Pos2> {
        data.iter()
            .enumerate()
            .map(|(i, pt)| {
                // 最新采样点贴右，历史点向左延伸；样本不足时曲线从右侧生长
                let from_right = (data.len() - 1 - i) as f32;
                let x = plot.right() - from_right * step;
                let value = if up { pt.up_bps } else { pt.down_bps };
                let y = plot.bottom() - (value / axis_max).clamp(0.0, 1.0) as f32 * plot.height();
                pos2(x, y)
            })
            .collect()
    };

    let down_pts = build_points(false);
    let up_pts = build_points(true);

    let draw = |pts: &[Pos2], color: Color32| {
        if pts.is_empty() {
            return;
        }
        if pts.len() == 1 {
            clipped.circle_filled(pts[0], 4.5, color);
            clipped.circle_filled(pts[0], 2.0, p.surface_container_lowest);
            return;
        }
        // 面积填充
        let mut fill_pts = pts.to_vec();
        fill_pts.push(pos2(pts[pts.len() - 1].x, plot.bottom()));
        fill_pts.push(pos2(pts[0].x, plot.bottom()));
        clipped.add(Shape::Path(PathShape {
            points: fill_pts,
            closed: true,
            fill: alpha(color, 0.14),
            stroke: Stroke::NONE.into(),
        }));
        // 折线
        clipped.add(Shape::line(
            pts.to_vec(),
            Stroke::new(2.2_f32, color),
        ));
        // 末端强调点
        let last = pts[pts.len() - 1];
        clipped.circle_filled(last, 5.5, alpha(color, 0.20));
        clipped.circle_filled(last, 3.2, color);
        clipped.circle_filled(last, 1.4, p.surface_container_lowest);
    };

    // 上传在下层，下载线在上层
    draw(&up_pts, p.chart_up);
    draw(&down_pts, p.chart_down);

    if peak <= 0.5 {
        painter.text(
            pos2(plot.left() + 12.0, plot.top() + 14.0),
            Align2::LEFT_CENTER,
            "当前无流量活动",
            regular(11.5),
            alpha(p.on_surface_variant, 0.8),
        );
    }
}

/// Ping 延迟柱状图：成功回复绘制圆角柱，失败序号在基线处标记。
pub fn latency_chart(ui: &mut Ui, p: &Palette, replies: &[PingReply], height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());

    let plot = Rect::from_min_max(
        pos2(rect.left() + 2.0, rect.top() + 12.0),
        pos2(rect.right() - 68.0, rect.bottom() - 24.0),
    );
    if plot.width() < 40.0 || plot.height() < 20.0 {
        return;
    }

    let max_rtt = replies
        .iter()
        .filter_map(|r| r.rtt_ms)
        .max()
        .unwrap_or(0) as f64;
    let axis_max = nice_ceiling(max_rtt.max(1.0));
    let painter = ui.painter();
    draw_grid_and_y_labels(painter, p, plot, axis_max, &|v| format!("{:.0} ms", v));

    if replies.is_empty() {
        painter.text(
            plot.center(),
            Align2::CENTER_CENTER,
            "开始测试后，这里会显示每次探测的往返延迟",
            regular(12.5),
            alpha(p.on_surface_variant, 0.85),
        );
        return;
    }

    let n = replies.len();
    let slot_w = plot.width() / n as f32;
    let bar_w = (slot_w * 0.46).clamp(5.0, 30.0);
    let label_every = if n <= 12 {
        1
    } else {
        (n as f32 / 10.0).ceil() as usize
    };

    for (i, reply) in replies.iter().enumerate() {
        let cx = plot.left() + slot_w * (i as f32 + 0.5);
        match reply.rtt_ms {
            Some(rtt) => {
                let h = ((rtt as f64 / axis_max) * plot.height() as f64).max(3.0) as f32;
                let bar = Rect::from_min_max(
                    pos2(cx - bar_w / 2.0, plot.bottom() - h),
                    pos2(cx + bar_w / 2.0, plot.bottom()),
                );
                let color = if reply.success { p.primary } else { p.warning };
                painter.rect_filled(
                    bar,
                    CornerRadius {
                        nw: 5,
                        ne: 5,
                        sw: 0,
                        se: 0,
                    },
                    color,
                );
                // 高光：柱顶亮色细条
                painter.rect_filled(
                    Rect::from_min_max(bar.min, pos2(bar.right(), bar.top() + 3.0)),
                    CornerRadius {
                        nw: 5,
                        ne: 5,
                        sw: 0,
                        se: 0,
                    },
                    alpha(Color32::WHITE, 0.22),
                );
                if slot_w >= 34.0 {
                    painter.text(
                        pos2(cx, bar.top() - 3.0),
                        Align2::CENTER_BOTTOM,
                        format!("{rtt}"),
                        mono(10.0),
                        p.on_surface_variant,
                    );
                }
            }
            None => {
                painter.circle_filled(pos2(cx, plot.bottom() - 4.0), 3.2, p.error);
            }
        }
        if i % label_every == 0 || i == n - 1 {
            painter.text(
                pos2(cx, rect.bottom() - 3.0),
                Align2::CENTER_BOTTOM,
                format!("#{}", reply.seq),
                mono(10.0),
                alpha(p.on_surface_variant, 0.8),
            );
        }
    }
}

/// 计算应显示的 Y 轴标签文本宽度，供需要对齐的页面参考。
pub fn axis_label_width(_p: &Palette) -> f32 {
    68.0
}

/// 简单进度条（自绘），`ratio` 在 0.0~1.0 之间。
pub fn progress_bar(ui: &mut Ui, p: &Palette, ratio: f32, color: Color32, height: f32) -> Rect {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    paint_progress(ui.painter(), rect, p, ratio, color);
    rect
}

/// 在指定矩形中绘制进度条。
pub fn paint_progress(painter: &Painter, rect: Rect, p: &Palette, ratio: f32, color: Color32) {
    let radius = CornerRadius::same((rect.height() / 2.0).round() as u8);
    painter.rect_filled(rect, radius, p.surface_container_high);
    let ratio = ratio.clamp(0.0, 1.0);
    if ratio > 0.0 {
        let min_w = rect.height().min(rect.width());
        let w = (rect.width() * ratio).max(if ratio > 0.0 { min_w } else { 0.0 });
        let fill = Rect::from_min_size(rect.min, vec2(w, rect.height()));
        painter.rect_filled(fill, radius, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_ceiling_gives_headroom() {
        assert_eq!(nice_ceiling(0.0), 1.0);
        assert_eq!(nice_ceiling(900.0), 1500.0);
        assert_eq!(nice_ceiling(1000.0), 1500.0);
        assert_eq!(nice_ceiling(2400.0), 3000.0);
        assert_eq!(nice_ceiling(1_000_000.0), 1_500_000.0);
    }
}
