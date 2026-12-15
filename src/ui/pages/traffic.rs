//! 流量监控页：接口选择器、实时速率主卡、双面积曲线与逐接口明细。

use crate::app::NetPilotApp;
use crate::domain::format::{
    format_bytes, format_link_speed, format_rate, format_rate_parts,
};
use crate::domain::{IfaceKind, LiveInterface, RatePoint};
use crate::ui::components::{self, card_frame, elide, Tone};
use crate::ui::icons;
use crate::ui::theme::{alpha, bold, icon_font, mono, regular, Palette};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Layout, Rect, Sense, Stroke, Ui};

pub fn kind_icon(kind: IfaceKind) -> &'static str {
    match kind {
        IfaceKind::Wifi => icons::WIFI,
        IfaceKind::Ethernet => icons::CABLE,
        IfaceKind::Tunnel => icons::VPN_KEY,
        IfaceKind::Loopback => icons::SYNC,
        IfaceKind::Other => icons::ROUTER,
    }
}

pub fn show(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    // ---------- 快照 ----------
    let (agg_down, agg_up, aggregate, ifaces, updated_clock, agg_physical, totals, samples_taken, traffic_err) = {
        let s = app.monitor.store();
        (
            s.down_bps,
            s.up_bps,
            s.aggregate.iter().copied().collect::<Vec<_>>(),
            s.interfaces.clone(),
            s.updated_at.map(|t| t.format("%H:%M:%S").to_string()),
            s.aggregate_uses_physical,
            s.totals(),
            s.samples_taken,
            s.error.clone(),
        )
    };

    // 选中的接口必须仍然存在且处于启用状态，否则回退到聚合视图
    let selected_idx = app
        .traffic_selected
        .filter(|idx| ifaces.iter().any(|i| i.if_index == *idx && i.oper_up));
    if selected_idx != app.traffic_selected {
        app.traffic_selected = selected_idx;
    }
    let selected: Option<LiveInterface> = selected_idx
        .and_then(|idx| ifaces.iter().find(|i| i.if_index == idx).cloned());

    let window = app.cfg.chart_points;
    let interval_ms = app.cfg.traffic_interval_ms;
    let (series, cur_down, cur_up): (Vec<RatePoint>, f64, f64) = match &selected {
        Some(i) => (i.samples.iter().copied().collect(), i.down_bps, i.up_bps),
        None => (aggregate.clone(), agg_down, agg_up),
    };
    let peak_down = series.iter().map(|x| x.down_bps).fold(0.0, f64::max);
    let peak_up = series.iter().map(|x| x.up_bps).fold(0.0, f64::max);
    let n = series.len().max(1) as f64;
    let avg_down = series.iter().map(|x| x.down_bps).sum::<f64>() / n;
    let avg_up = series.iter().map(|x| x.up_bps).sum::<f64>() / n;
    let up_count = ifaces.iter().filter(|i| i.oper_up).count();

    let scope_title = match &selected {
        Some(i) => i.name.clone(),
        None => {
            if agg_physical {
                "物理网卡聚合".to_string()
            } else {
                "全部接口聚合".to_string()
            }
        }
    };
    let scope_desc = match &selected {
        Some(i) => match i.kind {
            IfaceKind::Wifi => "无线网络接口".to_string(),
            IfaceKind::Ethernet => "有线以太网接口".to_string(),
            IfaceKind::Tunnel => "隧道 / VPN 接口".to_string(),
            _ => i.description.clone(),
        },
        None => format!(
            "{} 个接口在线 · {}",
            up_count,
            if agg_physical { "仅统计物理网卡，避免隧道重复计数" } else { "统计全部已启用接口" }
        ),
    };
    let scope_link_bps = match &selected {
        Some(i) => i.link_speed_bps,
        None => scope_link_bps(&ifaces, agg_physical),
    };
    let scope_ip = selected
        .as_ref()
        .and_then(|i| {
            app.interfaces
                .iter()
                .find(|x| x.if_index == i.if_index)
                .map(|x| x.primary_ipv4().to_string())
        })
        .unwrap_or_default();
    let scope_meta = if scope_ip.is_empty() {
        format!("链路速率 {}", format_link_speed(scope_link_bps))
    } else {
        format!("{scope_ip} · 链路 {}", format_link_speed(scope_link_bps))
    };

    components::page_scroll(ui, "traffic_scroll", |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;

        // ---------- 接口选择器 ----------
        let clock = updated_clock.clone().unwrap_or_else(|| "—".to_string());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if components::filter_chip(ui, p, "全部接口", Some(icons::HUB), None, app.traffic_selected.is_none())
                .clicked()
            {
                app.traffic_selected = None;
            }
            for iface in &ifaces {
                let selected = app.traffic_selected == Some(iface.if_index);
                let mut label = iface.name.clone();
                if !iface.oper_up {
                    label.push_str("（未启用）");
                }
                if components::filter_chip(ui, p, &label, Some(kind_icon(iface.kind)), None, selected)
                    .clicked()
                    && iface.oper_up
                {
                    app.traffic_selected = Some(iface.if_index);
                }
            }
        });
        ui.add_space(0.0);

        if let Some(err) = &traffic_err {
            components::banner(ui, p, Tone::Warning, icons::WARNING, &format!("流量采样暂时不可用：{err}"), None);
        }

        // ---------- 三张主卡 ----------
        let avail = ui.available_width();
        let gap = 14.0;
        let card_w = ((avail - gap * 2.0) / 3.0).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            rate_hero_card(
                ui,
                card_w,
                HeroStyle {
                    bg: p.primary_container,
                    fg: p.on_primary_container,
                    tile_bg: p.primary,
                    tile_fg: p.on_primary,
                },
                "实时下载",
                icons::DOWNLOAD,
                cur_down,
                peak_down,
                avg_down,
            );
            rate_hero_card(
                ui,
                card_w,
                HeroStyle {
                    bg: p.tertiary_container,
                    fg: p.on_tertiary_container,
                    tile_bg: p.tertiary,
                    tile_fg: p.on_tertiary,
                },
                "实时上传",
                icons::UPLOAD,
                cur_up,
                peak_up,
                avg_up,
            );
            scope_card(ui, p, card_w, &scope_title, &scope_desc, &scope_meta);
        });

        // ---------- 速率曲线 ----------
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("速率曲线")
                        .font(bold(16.0))
                        .color(p.on_surface),
                );
                let meta = format!(
                    "过去 {} 个采样点 · {} ms 间隔 · 更新于 {clock} · 已采样 {samples_taken} 次",
                    window, interval_ms
                );
                ui.label(
                    egui::RichText::new(meta)
                        .font(regular(12.0))
                        .color(p.on_surface_variant),
                );
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    legend_value(ui, p, "上传", cur_up, p.chart_up);
                    legend_value(ui, p, "下载", cur_down, p.chart_down);
                });
            });
            ui.add_space(4.0);
            crate::ui::charts::traffic_chart(ui, p, &series, window, 204.0);
        });

        // ---------- 接口明细 ----------
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("接口实时明细")
                        .font(bold(16.0))
                        .color(p.on_surface),
                );
                ui.label(
                    egui::RichText::new("点击任意行可切换上方曲线")
                        .font(regular(12.0))
                        .color(p.on_surface_variant),
                );
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(if agg_physical {
                            "聚合口径：已启用物理网卡"
                        } else {
                            "聚合口径：全部已启用接口"
                        })
                        .font(regular(11.5))
                        .color(alpha(p.on_surface_variant, 0.9)),
                    );
                });
            });
            ui.add_space(6.0);

            if ifaces.is_empty() {
                components::empty_state(ui, p, icons::MONITOR_HEART, "暂无可统计的网络接口", "等待系统返回接口计数器，或检查网络适配器是否启用", 180.0);
                return;
            }

            let card_w = ui.available_width();
            let inner = (card_w - 24.0).max(200.0);
            let name_w = (inner * 0.34).max(200.0);
            let down_w = (inner * 0.15).max(110.0);
            let up_w = (inner * 0.15).max(110.0);
            let link_w = (inner * 0.13).max(96.0);
            let total_w = (inner - name_w - down_w - up_w - link_w).max(140.0);

            components::table_header(
                ui,
                p,
                &[
                    ("接口", name_w, egui::Align::LEFT),
                    ("实时下载", down_w, egui::Align::RIGHT),
                    ("实时上传", up_w, egui::Align::RIGHT),
                    ("链路速率", link_w, egui::Align::RIGHT),
                    ("累计流量", total_w, egui::Align::RIGHT),
                ],
            );

            ui.add_space(4.0);
            let mut clicked_agg = false;
            let mut clicked_iface: Option<u32> = None;

            let (a_rx, a_tx) = totals;
            // 聚合行
            let agg_selected = app.traffic_selected.is_none();
            if interface_live_row(
                ui,
                p,
                inner,
                LiveRowData {
                    icon: icons::HUB,
                    title: "全部接口（聚合）".to_string(),
                    desc: if agg_physical {
                        format!("物理网卡聚合 · {up_count} 个接口在线")
                    } else {
                        format!("全部已启用接口 · {up_count} 个接口在线")
                    },
                    down_bps: agg_down,
                    up_bps: agg_up,
                    link_speed_bps: scope_link_bps,
                    rx_total: a_rx,
                    tx_total: a_tx,
                    up: up_count > 0,
                    selected: agg_selected,
                    widths: [name_w, down_w, up_w, link_w, total_w],
                },
            )
            .clicked()
            {
                clicked_agg = true;
            }
            ui.add_space(4.0);

            for iface in &ifaces {
                if interface_live_row(
                    ui,
                    p,
                    inner,
                    LiveRowData {
                        icon: kind_icon(iface.kind),
                        title: iface.name.clone(),
                        desc: iface.description.clone(),
                        down_bps: iface.down_bps,
                        up_bps: iface.up_bps,
                        link_speed_bps: iface.link_speed_bps,
                        rx_total: iface.rx_total,
                        tx_total: iface.tx_total,
                        up: iface.oper_up,
                        selected: app.traffic_selected == Some(iface.if_index),
                        widths: [name_w, down_w, up_w, link_w, total_w],
                    },
                )
                .clicked()
                    && iface.oper_up
                {
                    clicked_iface = Some(iface.if_index);
                }
                ui.add_space(4.0);
            }

            if clicked_agg {
                app.traffic_selected = None;
            } else if let Some(idx) = clicked_iface {
                app.traffic_selected = Some(idx);
            }
        });
    });
}

fn scope_link_bps(ifaces: &[LiveInterface], physical_only: bool) -> u64 {
    ifaces
        .iter()
        .filter(|i| i.oper_up && (!physical_only || i.is_hardware))
        .map(|i| i.link_speed_bps)
        .fold(0u64, u64::max)
}

struct HeroStyle {
    bg: Color32,
    fg: Color32,
    tile_bg: Color32,
    tile_fg: Color32,
}

#[allow(clippy::too_many_arguments)]
fn rate_hero_card(
    ui: &mut Ui,
    width: f32,
    style: HeroStyle,
    label: &str,
    icon: &str,
    bps: f64,
    peak: f64,
    avg: f64,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 124.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(20), style.bg);
    let fg = style.fg;

    components::paint_icon_tile(
        painter,
        Rect::from_min_size(pos2(rect.left() + 18.0, rect.top() + 18.0), vec2(38.0, 38.0)),
        icon,
        style.tile_bg,
        style.tile_fg,
    );
    painter.text(
        pos2(rect.left() + 66.0, rect.top() + 37.0),
        Align2::LEFT_CENTER,
        label,
        regular(13.0),
        alpha(fg, 0.88),
    );
    // 右上角迷你趋势图标
    let trend = painter.layout_no_wrap(icons::SHOW_CHART.to_string(), icon_font(20.0), alpha(fg, 0.55));
    painter.galley(
        pos2(rect.right() - 18.0 - trend.size().x, rect.top() + 27.0),
        trend,
        alpha(fg, 0.55),
    );

    let (value, unit) = format_rate_parts(bps);
    let vg = painter.layout_no_wrap(value, bold(34.0), fg);
    let ug = painter.layout_no_wrap(unit.to_string(), regular(14.0), alpha(fg, 0.85));
    let top = rect.top() + 56.0;
    let baseline = top + vg.size().y - 5.0;
    painter.galley(pos2(rect.left() + 18.0, top), vg.clone(), fg);
    painter.galley(
        pos2(rect.left() + 18.0 + vg.size().x + 6.0, baseline - ug.size().y),
        ug,
        alpha(fg, 0.85),
    );

    painter.text(
        pos2(rect.left() + 18.0, rect.bottom() - 11.0),
        Align2::LEFT_CENTER,
        format!("峰值 {} · 均值 {}", format_rate(peak), format_rate(avg)),
        regular(11.0),
        alpha(fg, 0.78),
    );
}

fn scope_card(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    title: &str,
    desc: &str,
    meta: &str,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 124.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(20), p.surface_container_low);
    painter.rect_stroke(
        rect,
        CornerRadius::same(20),
        Stroke::new(1.0_f32, alpha(p.outline_variant, 0.65)),
        egui::StrokeKind::Inside,
    );

    components::paint_icon_tile(
        painter,
        Rect::from_min_size(pos2(rect.left() + 18.0, rect.top() + 16.0), vec2(38.0, 38.0)),
        icons::TUNE,
        p.secondary_container,
        p.on_secondary_container,
    );
    painter.text(
        pos2(rect.left() + 66.0, rect.top() + 35.0),
        Align2::LEFT_CENTER,
        "当前视图",
        regular(12.5),
        p.on_surface_variant,
    );

    let title_text = elide(painter, title, bold(20.0), p.on_surface, width - 36.0);
    painter.text(
        pos2(rect.left() + 18.0, rect.top() + 58.0),
        Align2::LEFT_TOP,
        title_text,
        bold(20.0),
        p.on_surface,
    );

    let desc_text = elide(painter, desc, regular(11.0), p.on_surface_variant, width - 36.0);
    painter.text(
        pos2(rect.left() + 18.0, rect.top() + 94.0),
        Align2::LEFT_CENTER,
        desc_text,
        regular(11.0),
        p.on_surface_variant,
    );
    let meta_text = elide(painter, meta, regular(11.0), alpha(p.on_surface_variant, 0.85), width - 36.0);
    painter.text(
        pos2(rect.left() + 18.0, rect.bottom() - 11.0),
        Align2::LEFT_CENTER,
        meta_text,
        regular(11.0),
        alpha(p.on_surface_variant, 0.85),
    );
}

fn legend_value(ui: &mut Ui, p: &Palette, label: &str, bps: f64, color: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 20.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, color);
        ui.label(
            egui::RichText::new(format!("{label} {}", format_rate(bps)))
                .font(bold(12.0))
                .color(p.on_surface),
        );
    });
}

struct LiveRowData {
    icon: &'static str,
    title: String,
    desc: String,
    down_bps: f64,
    up_bps: f64,
    link_speed_bps: u64,
    rx_total: u64,
    tx_total: u64,
    up: bool,
    selected: bool,
    widths: [f32; 5],
}

fn interface_live_row(ui: &mut Ui, p: &Palette, inner_width: f32, data: LiveRowData) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(inner_width, 48.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let bg = if data.selected {
        p.primary_container
    } else if resp.hovered() {
        p.surface_container_low
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    if bg.a() > 0 {
        painter.rect_filled(rect, CornerRadius::same(10), bg);
    }
    let fg_main = if data.selected { p.on_primary_container } else { p.on_surface };
    let fg_muted = if data.selected { alpha(p.on_primary_container, 0.75) } else { p.on_surface_variant };

    let [name_w, down_w, up_w, link_w, total_w] = data.widths;
    let x0 = rect.left() + 6.0;

    // 接口名称区
    let (tile_bg, tile_fg) = if data.up {
        (if data.selected { p.primary } else { p.primary_container }, if data.selected { p.on_primary } else { p.on_primary_container })
    } else {
        (p.surface_container_high, p.on_surface_variant)
    };
    components::paint_icon_tile(
        &painter,
        Rect::from_min_size(pos2(x0, rect.center().y - 16.0), vec2(32.0, 32.0)),
        data.icon,
        tile_bg,
        tile_fg,
    );
    let text_x = x0 + 42.0;
    let name_max = (name_w - 42.0 - 8.0).max(40.0);
    painter.text(
        pos2(text_x, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        elide(&painter, &data.title, bold(13.0), fg_main, name_max),
        bold(13.0),
        fg_main,
    );
    let desc = if data.up {
        data.desc
    } else {
        format!("{}（未启用）", data.desc)
    };
    painter.text(
        pos2(text_x, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        elide(&painter, &desc, regular(11.0), fg_muted, name_max),
        regular(11.0),
        fg_muted,
    );

    // 数值列
    let mut col_x = rect.left() + name_w;
    let down_color = if data.selected { fg_main } else if data.up { p.chart_down } else { fg_muted };
    painter.text(
        pos2(col_x + down_w - 18.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format_rate(data.down_bps),
        mono(12.5),
        down_color,
    );
    let down_icon = painter.layout_no_wrap(icons::ARROW_DOWN.to_string(), icon_font(16.0), down_color);
    painter.galley(
        pos2(col_x + down_w - 2.0 - down_icon.size().x, rect.center().y - down_icon.size().y / 2.0),
        down_icon,
        down_color,
    );
    col_x += down_w;

    let up_color = if data.selected { fg_main } else if data.up { p.chart_up } else { fg_muted };
    painter.text(
        pos2(col_x + up_w - 18.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format_rate(data.up_bps),
        mono(12.5),
        up_color,
    );
    let up_icon = painter.layout_no_wrap(icons::ARROW_UP.to_string(), icon_font(16.0), up_color);
    painter.galley(
        pos2(col_x + up_w - 2.0 - up_icon.size().x, rect.center().y - up_icon.size().y / 2.0),
        up_icon,
        up_color,
    );
    col_x += up_w;

    painter.text(
        pos2(col_x + link_w - 14.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format_link_speed(data.link_speed_bps),
        mono(12.0),
        fg_muted,
    );
    let totals = format!("↓ {}  ↑ {}", format_bytes(data.rx_total), format_bytes(data.tx_total));
    painter.text(
        pos2(rect.right() - 14.0, rect.center().y),
        Align2::RIGHT_CENTER,
        elide(&painter, &totals, mono(11.5), fg_muted, total_w - 16.0),
        mono(11.5),
        fg_muted,
    );
    resp
}
