//! 总览页：实时流量主卡、四张关键指标卡、接口状态与活跃连接速览。

use crate::app::{ConnFilter, NetPilotApp};
use crate::domain::format::{format_rate, format_rate_parts};
use crate::domain::{ConnectionEntry, IfaceKind, IfaceStatus, InterfaceInfo, Page, Protocol};
use crate::ui::components::{self, card_frame, elide, Tone};
use crate::ui::icons;
use crate::ui::theme::{alpha, blend, bold, icon_font, mono, regular, Palette};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Layout, Rect, Sense, Stroke, Ui};
use std::collections::HashMap;

/// 页面入口。
pub fn show(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    // 先取一份流量快照并释放锁，避免后续闭包中持有锁导致借用冲突
    let (down_bps, up_bps, points, live_ifaces, updated_clock, agg_physical, totals, samples, traffic_err) = {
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

    let total_conn = app.connections.len();
    let established = ConnFilter::Established.count(&app.connections);
    let tcp_listen = app
        .connections
        .iter()
        .filter(|c| c.protocol == Protocol::Tcp && c.state.is_listening())
        .count();
    let udp_count = ConnFilter::Udp.count(&app.connections);
    let up_ifaces = app.interfaces.iter().filter(|i| i.is_up()).count();
    let total_ifaces = app.interfaces.len();
    let default_gw = app
        .routes
        .iter()
        .find(|r| r.is_default() && r.family == crate::domain::IpFamily::V4 && !r.on_link)
        .map(|r| r.next_hop.clone())
        .or_else(|| {
            app.routes
                .iter()
                .find(|r| r.is_default() && r.family == crate::domain::IpFamily::V4)
                .map(|r| r.next_hop_display().to_string())
        })
        .unwrap_or_else(|| "—".to_string());
    let route_count = app.routes.len();
    let first_dns = app
        .interfaces
        .iter()
        .flat_map(|i| i.dns_servers.iter())
        .next()
        .cloned()
        .unwrap_or_else(|| "未配置".to_string());

    let live_rates: HashMap<u32, (f64, f64)> = live_ifaces
        .iter()
        .map(|i| (i.if_index, (i.down_bps, i.up_bps)))
        .collect();

    // 概览接口：优先已连接，最多 4 个
    let mut dash_ifaces: Vec<&InterfaceInfo> = app.interfaces.iter().filter(|i| i.is_up()).collect();
    if dash_ifaces.len() < 4 {
        for i in app.interfaces.iter() {
            if !i.is_up() && dash_ifaces.len() < 4 {
                dash_ifaces.push(i);
            }
        }
    }
    dash_ifaces.truncate(4);
    let iface_rows: Vec<IfaceRow> = dash_ifaces
        .iter()
        .map(|i| {
            let (down, up) = live_rates.get(&i.if_index).copied().unwrap_or((0.0, 0.0));
            IfaceRow {
                name: i.name.clone(),
                description: i.description.clone(),
                kind: i.kind,
                status: i.status,
                ip: i.primary_ipv4().to_string(),
                down_bps: down,
                up_bps: up,
            }
        })
        .collect();

    let recent: Vec<ConnectionEntry> = app
        .connections
        .iter()
        .filter(|c| c.state.is_established())
        .take(4)
        .cloned()
        .collect();

    let chart_points = app.cfg.chart_points;
    let interval_ms = app.cfg.traffic_interval_ms;

    components::page_scroll(ui, "dashboard_scroll", |ui| {
        ui.spacing_mut().item_spacing.y = 16.0;

        // ============================ 实时流量主卡 ============================
        card_frame(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;

            // 卡片头部：标题 + 图例 + 快捷操作
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(vec2(10.0, 22.0), Sense::hover());
                ui.painter().circle_filled(
                    pos2(dot_rect.left() + 4.0, dot_rect.center().y),
                    4.0,
                    if samples > 0 { p.success } else { p.warning },
                );
                ui.label(
                    egui::RichText::new("实时流量")
                        .font(bold(16.5))
                        .color(p.on_surface),
                );
                let scope = if agg_physical { "物理网卡聚合" } else { "全部接口聚合" };
                let meta = format!(
                    "{scope} · {} ms 采样 · 更新于 {}",
                    interval_ms,
                    updated_clock.as_deref().unwrap_or("—")
                );
                ui.label(
                    egui::RichText::new(meta)
                        .font(regular(12.0))
                        .color(p.on_surface_variant),
                );

                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if components::action_chip(ui, p, "连通性诊断", icons::NETWORK_CHECK).clicked() {
                        crate::ui::shell::open_diag_tab(app, crate::app::DiagTab::Ping);
                    }
                    if components::action_chip(ui, p, "刷新 DNS 缓存", icons::CLEANING).clicked() {
                        app.flush_dns_cache();
                    }
                    // 图例（从右向左：上传、下载）
                    legend_item(ui, p, "上传", p.chart_up);
                    legend_item(ui, p, "下载", p.chart_down);
                });
            });

            ui.add_space(10.0);

            if let Some(err) = &traffic_err {
                components::banner(ui, p, Tone::Warning, icons::WARNING, &format!("流量采样暂时不可用：{err}"), None);
                ui.add_space(8.0);
            }

            let full_w = ui.available_width();
            let left_w = (full_w * 0.30).clamp(280.0, 340.0);
            // 双栏骨架
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                ui.allocate_ui_with_layout(
                    vec2(left_w, 10.0),
                    Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(left_w);
                        rate_metric(ui, p, left_w, icons::DOWNLOAD, Tone::Primary, "下载速率", down_bps, &points);
                        ui.add_space(2.0);
                        rate_metric(ui, p, left_w, icons::UPLOAD, Tone::Tertiary, "上传速率", up_bps, &points);
                        ui.add_space(6.0);
                        components::divider(ui, p);
                        ui.add_space(6.0);

                        let total = down_bps + up_bps;
                        let ratio = if total > 0.01 { (down_bps / total) as f32 } else { 0.0 };
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("下行占比")
                                    .font(regular(12.0))
                                    .color(p.on_surface_variant),
                            );
                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                if total > 0.01 {
                                    ui.label(
                                        egui::RichText::new(format!("{:.0}%", ratio * 100.0))
                                            .font(bold(12.0))
                                            .color(p.chart_down),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new("等待样本")
                                            .font(regular(12.0))
                                            .color(p.on_surface_variant),
                                    );
                                }
                            });
                        });
                        ui.add_space(2.0);
                        crate::ui::charts::progress_bar(ui, p, ratio, p.chart_down, 8.0);

                        ui.add_space(10.0);
                        let (rx, tx) = totals;
                        ui.label(
                            egui::RichText::new(format!(
                                "接口累计   ↓ {}   ↑ {}",
                                crate::domain::format::format_bytes(rx),
                                crate::domain::format::format_bytes(tx)
                            ))
                            .font(regular(11.0))
                            .color(alpha(p.on_surface_variant, 0.85)),
                        );
                    },
                );
                ui.vertical(|ui| {
                    let chart_h = 178.0;
                    let chart_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        vec2(chart_w, chart_h),
                        Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            crate::ui::charts::traffic_chart(ui, p, &points, chart_points, chart_h);
                        },
                    );
                });
            });
        });

        // ============================ 关键指标卡 ============================
        let avail_w = ui.available_width();
        let cards: Vec<StatCard> = vec![
            StatCard {
                icon: icons::LAN,
                tone: Tone::Primary,
                label: "活动连接",
                value: established.to_string(),
                unit: "条已建立".to_string(),
                sub: format!("共 {total_conn} 条连接与端口记录"),
                page: Page::Connections,
            },
            StatCard {
                icon: icons::RADAR,
                tone: Tone::Secondary,
                label: "开放端口",
                value: (tcp_listen + udp_count).to_string(),
                unit: "个".to_string(),
                sub: format!("TCP 监听 {tcp_listen} · UDP {udp_count}"),
                page: Page::Connections,
            },
            StatCard {
                icon: icons::SETTINGS_ETHERNET,
                tone: Tone::Tertiary,
                label: "已连接接口",
                value: format!("{up_ifaces}/{total_ifaces}"),
                unit: String::new(),
                sub: format!("{} 个适配器在线", up_ifaces),
                page: Page::Interfaces,
            },
            StatCard {
                icon: icons::ROUTER,
                tone: Tone::Neutral,
                label: "默认网关",
                value: default_gw.clone(),
                unit: String::new(),
                sub: format!("{route_count} 条路由 · DNS {first_dns}"),
                page: Page::DnsRoutes,
            },
        ];
        let cols = if avail_w >= 860.0 { 4 } else { 2 };
        let gap = 16.0;
        let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        for chunk in cards.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for card in chunk {
                    let resp = stat_card(ui, p, card_w, card);
                    if resp.clicked() {
                        app.set_page(card.page);
                    }
                }
            });
            if cols == 2 {
                ui.add_space(0.0);
            }
        }

        // ============================ 下方双栏 ============================
        let avail_w = ui.available_width();
        let stack = avail_w < 900.0;
        if stack {
            interface_overview_card(ui, p, avail_w, &iface_rows, app);
            connection_overview_card(ui, p, avail_w, &recent, app);
        } else {
            let gap = 16.0;
            let left_w = ((avail_w - gap) * 0.52).floor();
            let right_w = avail_w - gap - left_w;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    vec2(left_w, 10.0),
                    Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(left_w);
                        interface_overview_card(ui, p, left_w, &iface_rows, app);
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(right_w, 10.0),
                    Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_width(right_w);
                        connection_overview_card(ui, p, right_w, &recent, app);
                    },
                );
            });
        }

        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(format!(
                "NetPilot 已运行 {} · 数据来自 Windows IP Helper API",
                crate::domain::format::format_duration_short(app.started_at.elapsed().as_millis())
            ))
            .font(regular(11.0))
            .color(alpha(p.on_surface_variant, 0.75)),
        );
    });
}

struct IfaceRow {
    name: String,
    description: String,
    kind: IfaceKind,
    status: IfaceStatus,
    ip: String,
    down_bps: f64,
    up_bps: f64,
}

struct StatCard {
    icon: &'static str,
    tone: Tone,
    label: &'static str,
    value: String,
    unit: String,
    sub: String,
    page: Page,
}

fn legend_item(ui: &mut Ui, p: &Palette, label: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, color);
        ui.label(
            egui::RichText::new(label)
                .font(regular(12.0))
                .color(p.on_surface_variant),
        );
    });
}

fn rate_metric(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    icon: &str,
    tone: Tone,
    label: &str,
    bps: f64,
    series: &[crate::domain::RatePoint],
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 68.0), Sense::hover());
    let painter = ui.painter();
    let (bg, fg) = tone.colors(p);

    components::paint_icon_tile(
        painter,
        Rect::from_min_size(pos2(rect.left(), rect.top() + 10.0), vec2(44.0, 44.0)),
        icon,
        bg,
        fg,
    );

    let x = rect.left() + 58.0;
    let peak = if tone == Tone::Primary {
        series.iter().map(|pt| pt.down_bps).fold(0.0, f64::max)
    } else {
        series.iter().map(|pt| pt.up_bps).fold(0.0, f64::max)
    };
    painter.text(
        pos2(x, rect.top() + 3.0),
        Align2::LEFT_TOP,
        label,
        regular(12.5),
        p.on_surface_variant,
    );

    let (value, unit) = format_rate_parts(bps);
    let value_font = bold(31.0);
    let accent = if tone == Tone::Primary { p.chart_down } else { p.chart_up };
    let vg = painter.layout_no_wrap(value, value_font, p.on_surface);
    let ug = painter.layout_no_wrap(unit.to_string(), regular(14.0), p.on_surface_variant);
    let top = rect.top() + 20.0;
    let baseline = top + vg.size().y - 4.0;
    let vx = x;
    painter.galley(pos2(vx, top), vg.clone(), p.on_surface);
    painter.galley(pos2(vx + vg.size().x + 6.0, baseline - ug.size().y), ug, p.on_surface_variant);

    painter.text(
        pos2(rect.right(), rect.top() + 7.0),
        Align2::RIGHT_TOP,
        format!("峰值 {}", format_rate(peak)),
        regular(11.0),
        alpha(p.on_surface_variant, 0.85),
    );
    let _ = accent;
}

fn stat_card(ui: &mut Ui, p: &Palette, width: f32, card: &StatCard) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 112.0), Sense::click());
    let hovered = resp.hovered();
    let bg = if hovered {
        blend(p.surface_container_lowest, p.on_surface, 0.035)
    } else {
        p.surface_container_lowest
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(20), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(20),
        Stroke::new(1.0_f32, alpha(if hovered { p.outline } else { p.outline_variant }, 0.65)),
        egui::StrokeKind::Inside,
    );

    let (tone_bg, tone_fg) = card.tone.colors(p);
    components::paint_icon_tile(
        painter,
        Rect::from_min_size(pos2(rect.left() + 16.0, rect.top() + 16.0), vec2(36.0, 36.0)),
        card.icon,
        tone_bg,
        tone_fg,
    );

    painter.text(
        pos2(rect.left() + 62.0, rect.center().y - 20.0),
        Align2::LEFT_CENTER,
        card.label,
        regular(12.5),
        p.on_surface_variant,
    );

    // 右上角箭头
    let arrow = painter.layout_no_wrap(
        icons::ARROW_FORWARD.to_string(),
        icon_font(18.0),
        if hovered { p.primary } else { alpha(p.on_surface_variant, 0.7) },
    );
    painter.galley(
        pos2(rect.right() - 18.0 - arrow.size().x, rect.top() + 22.0),
        arrow,
        p.on_surface_variant,
    );

    // 数值与单位
    let value_font = if card.value.chars().count() > 10 {
        bold(19.0)
    } else if card.value.chars().count() > 7 {
        bold(22.0)
    } else {
        bold(27.0)
    };
    let value_color = p.on_surface;
    let max_value_w = width - 32.0 - if card.unit.is_empty() { 0.0 } else { 70.0 };
    let value_text = elide(painter, &card.value, value_font.clone(), value_color, max_value_w);
    let vg = painter.layout_no_wrap(value_text, value_font, value_color);
    let top = rect.top() + 52.0;
    let vx = rect.left() + 16.0;
    painter.galley(pos2(vx, top), vg.clone(), value_color);
    if !card.unit.is_empty() {
        let ug = painter.layout_no_wrap(card.unit.clone(), regular(12.5), p.on_surface_variant);
        painter.galley(
            pos2(vx + vg.size().x + 6.0, top + vg.size().y - ug.size().y - 4.0),
            ug,
            p.on_surface_variant,
        );
    }

    let sub = elide(painter, &card.sub, regular(11.0), alpha(p.on_surface_variant, 0.9), width - 32.0);
    painter.text(
        pos2(rect.left() + 16.0, rect.bottom() - 13.0),
        Align2::LEFT_CENTER,
        sub,
        regular(11.0),
        alpha(p.on_surface_variant, 0.9),
    );

    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn kind_icon(kind: IfaceKind) -> &'static str {
    match kind {
        IfaceKind::Wifi => icons::WIFI,
        IfaceKind::Ethernet => icons::CABLE,
        IfaceKind::Tunnel => icons::VPN_KEY,
        IfaceKind::Loopback => icons::SYNC,
        IfaceKind::Other => icons::ROUTER,
    }
}

fn interface_overview_card(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    rows: &[IfaceRow],
    app: &mut NetPilotApp,
) {
    card_frame(p).show(ui, |ui| {
        ui.set_width((width - 40.0).max(100.0));
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("网络接口")
                    .font(bold(16.0))
                    .color(p.on_surface),
            );
            ui.label(
                egui::RichText::new(format!("{} 个适配器", app.interfaces.len()))
                    .font(regular(12.0))
                    .color(p.on_surface_variant),
            );
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if components::button(ui, p, "查看全部", Some(icons::ARROW_FORWARD), components::BtnKind::Text, true).clicked() {
                    app.set_page(Page::Interfaces);
                }
            });
        });
        ui.add_space(4.0);

        if rows.is_empty() {
            components::empty_state(ui, p, icons::SETTINGS_ETHERNET, "未发现网络接口", "请检查系统网络适配器状态", 180.0);
            return;
        }

        let content_w = ui.available_width();
        for (idx, row) in rows.iter().enumerate() {
            if idx > 0 {
                thin_separator(ui, p, content_w);
            }
            let (rect, _) = ui.allocate_exact_size(vec2(content_w, 56.0), Sense::hover());
            let painter = ui.painter();
            let up = row.status.is_up();
            let (tile_bg, tile_fg) = if up {
                (p.primary_container, p.on_primary_container)
            } else {
                (p.surface_container_high, p.on_surface_variant)
            };
            components::paint_icon_tile(
                painter,
                Rect::from_min_size(pos2(rect.left(), rect.center().y - 18.0), vec2(36.0, 36.0)),
                kind_icon(row.kind),
                tile_bg,
                tile_fg,
            );

            let text_x = rect.left() + 48.0;
            let right_block = 176.0;
            let max_text_w = (rect.width() - 48.0 - right_block - 8.0).max(60.0);
            let name = elide(painter, &row.name, bold(13.5), p.on_surface, max_text_w);
            painter.text(
                pos2(text_x, rect.center().y - 10.0),
                Align2::LEFT_CENTER,
                name,
                bold(13.5),
                p.on_surface,
            );
            let desc = elide(painter, &row.description, regular(11.0), p.on_surface_variant, max_text_w);
            painter.text(
                pos2(text_x, rect.center().y + 10.0),
                Align2::LEFT_CENTER,
                desc,
                regular(11.0),
                p.on_surface_variant,
            );

            // 右侧：IP + 实时速率 或 状态胶囊
            let rx = rect.right();
            if up {
                painter.text(
                    pos2(rx, rect.center().y - 10.0),
                    Align2::RIGHT_CENTER,
                    &row.ip,
                    mono(12.0),
                    p.on_surface,
                );
                let down_text = format!("↓ {}", format_rate(row.down_bps));
                let up_text = format!("↑ {}", format_rate(row.up_bps));
                let ug = painter.layout_no_wrap(up_text, mono(11.0), p.chart_up);
                let dg = painter.layout_no_wrap(down_text, mono(11.0), p.chart_down);
                let ux = rx - ug.size().x;
                painter.galley(pos2(ux, rect.center().y + 2.0), ug, p.chart_up);
                painter.galley(
                    pos2(ux - 10.0 - dg.size().x, rect.center().y + 2.0),
                    dg,
                    p.chart_down,
                );
            } else {
                let (bg, fg) = if row.status == IfaceStatus::Disabled {
                    Tone::Neutral.colors(p)
                } else {
                    (p.surface_container_high, p.on_surface_variant)
                };
                let label = row.status.label();
                let g = painter.layout_no_wrap(label.to_string(), regular(11.5), fg);
                let pw = g.size().x + 24.0;
                let pill = Rect::from_min_size(pos2(rx - pw, rect.center().y - 11.0), vec2(pw, 22.0));
                painter.rect_filled(pill, CornerRadius::same(11), bg);
                painter.circle_filled(pos2(pill.left() + 10.0, pill.center().y), 2.5, p.outline);
                painter.galley(pos2(pill.left() + 17.0, pill.center().y - g.size().y / 2.0), g, fg);
            }
        }
    });
}

fn connection_overview_card(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    recent: &[ConnectionEntry],
    app: &mut NetPilotApp,
) {
    card_frame(p).show(ui, |ui| {
        ui.set_width((width - 40.0).max(100.0));
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("活跃连接")
                    .font(bold(16.0))
                    .color(p.on_surface),
            );
            ui.label(
                egui::RichText::new("已建立 · 最近")
                    .font(regular(12.0))
                    .color(p.on_surface_variant),
            );
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if components::button(ui, p, "全部连接", Some(icons::ARROW_FORWARD), components::BtnKind::Text, true).clicked() {
                    app.set_page(Page::Connections);
                }
            });
        });
        ui.add_space(4.0);

        if recent.is_empty() {
            components::empty_state(ui, p, icons::LAN, "暂无已建立的连接", "当程序访问网络时，这里会显示活动连接", 180.0);
            return;
        }

        let content_w = ui.available_width();
        for (idx, conn) in recent.iter().enumerate() {
            if idx > 0 {
                thin_separator(ui, p, content_w);
            }
            let (rect, _) = ui.allocate_exact_size(vec2(content_w, 48.0), Sense::hover());
            let painter = ui.painter();

            // 协议胶囊
            let (bg, fg) = match conn.protocol {
                Protocol::Tcp => (p.primary_container, p.on_primary_container),
                Protocol::Udp => (p.secondary_container, p.on_secondary_container),
            };
            let proto_rect = Rect::from_min_size(pos2(rect.left(), rect.center().y - 11.0), vec2(46.0, 22.0));
            painter.rect_filled(proto_rect, CornerRadius::same(8), bg);
            let pg = painter.layout_no_wrap(conn.protocol.label().to_string(), bold(10.5), fg);
            painter.galley(
                pos2(
                    proto_rect.center().x - pg.size().x / 2.0,
                    proto_rect.center().y - pg.size().y / 2.0,
                ),
                pg,
                fg,
            );

            let text_x = rect.left() + 56.0;
            let remote = conn.remote_display();
            let remote_w = (content_w * 0.42).clamp(130.0, 200.0);
            let process_w = (rect.width() - 56.0 - remote_w - 10.0).max(50.0);
            let process = elide(painter, &conn.process, bold(13.0), p.on_surface, process_w);
            painter.text(
                pos2(text_x, rect.center().y - 9.0),
                Align2::LEFT_CENTER,
                process,
                bold(13.0),
                p.on_surface,
            );
            let local = format!("PID {} · 本地端口 {}", conn.pid, conn.local_port);
            painter.text(
                pos2(text_x, rect.center().y + 9.0),
                Align2::LEFT_CENTER,
                elide(painter, &local, regular(11.0), p.on_surface_variant, process_w),
                regular(11.0),
                p.on_surface_variant,
            );
            painter.text(
                pos2(rect.right(), rect.center().y),
                Align2::RIGHT_CENTER,
                elide(painter, &remote, mono(11.5), p.on_surface_variant, remote_w),
                mono(11.5),
                p.on_surface_variant,
            );
        }
    });
}

fn thin_separator(ui: &mut Ui, p: &Palette, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, alpha(p.outline_variant, 0.45)),
    );
}
