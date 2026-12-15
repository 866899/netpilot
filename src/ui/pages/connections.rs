//! 连接与端口页：搜索、状态筛选、分页滚动表格。

use crate::app::{ConnFilter, NetPilotApp};
use crate::domain::{ConnState, IpFamily, Protocol};
use crate::ui::components::{self, card_frame, elide, Tone};
use crate::ui::icons;
use crate::ui::theme::{alpha, bold, mono, regular, Palette};
use egui::{vec2, Align, Layout, Sense, Ui};

/// 状态到“展示文本 + 语义色”的映射。
pub fn state_badge(state: ConnState) -> (&'static str, Tone) {
    match state {
        ConnState::Established => ("已建立", Tone::Success),
        ConnState::Listen => ("监听中", Tone::Primary),
        ConnState::SynSent | ConnState::SynReceived => ("连接中", Tone::Warning),
        ConnState::TimeWait | ConnState::DeleteTcb => ("TIME_WAIT", Tone::Neutral),
        ConnState::CloseWait => ("CLOSE_WAIT", Tone::Warning),
        ConnState::FinWait1 | ConnState::FinWait2 | ConnState::LastAck | ConnState::Closing => {
            ("关闭中", Tone::Neutral)
        }
        ConnState::Closed => ("已关闭", Tone::Neutral),
        ConnState::Udp => ("无连接", Tone::Secondary),
        ConnState::Unknown(_) => ("未知", Tone::Neutral),
    }
}

fn protocol_text(protocol: Protocol, family: IpFamily) -> String {
    match (protocol, family) {
        (Protocol::Tcp, IpFamily::V4) => "TCP4".to_string(),
        (Protocol::Tcp, IpFamily::V6) => "TCP6".to_string(),
        (Protocol::Udp, IpFamily::V4) => "UDP4".to_string(),
        (Protocol::Udp, IpFamily::V6) => "UDP6".to_string(),
    }
}

pub fn show(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    // 统计四个筛选项的数量（在可变借用 app 之前完成）
    let counts: Vec<usize> = ConnFilter::ALL
        .iter()
        .map(|f| f.count(&app.connections))
        .collect();
    let total = app.connections.len();

    // ---------------- 工具栏 ----------------
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (idx, filter) in ConnFilter::ALL.iter().enumerate() {
            if components::filter_chip(ui, p, filter.label(), None, Some(counts[idx]), app.conn_filter == *filter)
                .clicked()
            {
                app.conn_filter = *filter;
            }
        }

        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if components::icon_button(ui, p, icons::REFRESH, false, true)
                .on_hover_text("立即刷新连接与端口列表")
                .clicked()
            {
                app.refresh_connections(true);
            }
            components::text_field(
                ui,
                p,
                "connections_search",
                "搜索进程、地址、端口或 PID…",
                &mut app.conn_search,
                300.0,
                Some(icons::SEARCH),
            );
            if !app.conn_search.is_empty()
                && components::icon_button(ui, p, icons::CLOSE, false, true)
                    .on_hover_text("清空搜索")
                    .clicked()
            {
                app.conn_search.clear();
            }
        });
    });
    ui.add_space(6.0);

    if let Some(err) = app.conn_error.clone() {
        if let Some(resp) = components::banner(
            ui,
            p,
            Tone::Error,
            icons::ERROR,
            &format!("读取连接列表失败：{err}"),
            Some("重试"),
        ) {
            if resp.clicked() {
                app.refresh_connections(true);
            }
        }
        ui.add_space(8.0);
    }

    // 过滤后的索引
    let query = app.conn_search.trim().to_lowercase();
    let filter = app.conn_filter;
    let filtered: Vec<usize> = app
        .connections
        .iter()
        .enumerate()
        .filter(|(_, c)| filter.matches(c) && c.matches_query(&query))
        .map(|(i, _)| i)
        .collect();
    let shown = filtered.len();

    // ---------------- 表格卡片 ----------------
    let body_h = ui.available_height().max(240.0);
    let body_w = ui.available_width();
    ui.allocate_ui_with_layout(
        vec2(body_w, body_h),
        Layout::top_down(egui::Align::LEFT),
        |ui| {
            card_frame(p).show(ui, |ui| {
                ui.set_width((body_w - 40.0).max(200.0));
                ui.set_min_height((body_h - 40.0).max(200.0));
                ui.spacing_mut().item_spacing.y = 0.0;

                // 卡片标题行
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("连接列表")
                            .font(bold(16.0))
                            .color(p.on_surface),
                    );
                    let summary = if query.is_empty() {
                        format!("显示 {shown} / 共 {total} 条")
                    } else {
                        format!("搜索“{}”命中 {shown} / 共 {total} 条", app.conn_search.trim())
                    };
                    ui.label(
                        egui::RichText::new(summary)
                            .font(regular(12.0))
                            .color(p.on_surface_variant),
                    );
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let clock = app
                            .conn_updated_clock
                            .clone()
                            .unwrap_or_else(|| "—".to_string());
                        ui.label(
                            egui::RichText::new(format!("更新于 {clock}"))
                                .font(regular(11.5))
                                .color(alpha(p.on_surface_variant, 0.9)),
                        );
                        let toggled = components::toggle(
                            ui,
                            p,
                            "conn_auto_toggle",
                            app.cfg.auto_refresh,
                            true,
                        )
                        .on_hover_text("自动刷新连接、接口与路由表");
                        if toggled.clicked() {
                            app.cfg.auto_refresh = !app.cfg.auto_refresh;
                            app.sync_auto_refresh();
                        }
                        ui.label(
                            egui::RichText::new("自动刷新")
                                .font(regular(12.0))
                                .color(p.on_surface_variant),
                        );
                    });
                });
                ui.add_space(8.0);

                let card_w = ui.available_width();
                let row_inner = (card_w - 24.0).max(200.0);
                let proto_w = 62.0;
                let state_w = 112.0;
                let pid_w = 56.0;
                let process_w = (row_inner * 0.22).clamp(110.0, 200.0);
                let addr_w = ((row_inner - proto_w - state_w - pid_w - process_w) / 2.0).max(120.0);
                let remote_w = (row_inner - proto_w - state_w - pid_w - process_w - addr_w).max(120.0);
                let cols = [
                    ("协议", proto_w, Align::LEFT),
                    ("状态", state_w, Align::LEFT),
                    ("本地地址", addr_w, Align::LEFT),
                    ("远程地址", remote_w, Align::LEFT),
                    ("PID", pid_w, Align::LEFT),
                    ("进程", process_w, Align::LEFT),
                ];
                components::table_header(ui, p, &cols);

                if filtered.is_empty() {
                    let (title, desc) = if total == 0 {
                        ("暂无连接数据", "点击右上角刷新按钮重新采集")
                    } else if query.is_empty() {
                        ("当前筛选条件下没有连接", "切换筛选条件查看其他连接")
                    } else {
                        ("没有匹配的连接", "尝试更换关键字，或清空搜索条件")
                    };
                    components::empty_state(ui, p, icons::SEARCH, title, desc, 250.0);
                    return;
                }

                ui.add_space(4.0);
                let scroll_h = (ui.available_height() - 2.0).max(120.0);
                egui::ScrollArea::vertical()
                    .id_salt("connections_table_scroll")
                    .auto_shrink([false, false])
                    .max_height(scroll_h)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for (visible_idx, &idx) in filtered.iter().enumerate() {
                            let c = &app.connections[idx];
                            components::table_row(ui, p, row_inner, visible_idx % 2 == 0, |ui| {
                                // 协议胶囊
                                let (pbg, pfg) = match c.protocol {
                                    Protocol::Tcp => (p.primary_container, p.on_primary_container),
                                    Protocol::Udp => (p.secondary_container, p.on_secondary_container),
                                };
                                components::pill_cell(
                                    ui,
                                    p,
                                    proto_w,
                                    &protocol_text(c.protocol, c.family),
                                    pbg,
                                    pfg,
                                );

                                // 状态胶囊
                                let (label, tone) = state_badge(c.state);
                                components::badge_cell(ui, p, state_w, label, tone);

                                // 本地地址 + 端口
                                let local_text = format!("{}:{}", c.local_addr, c.local_port);
                                let local_rect_w = addr_w - 8.0;
                                let (rect, _) = ui.allocate_exact_size(vec2(addr_w, 40.0), Sense::hover());
                                components::paint_cell(
                                    ui.painter(),
                                    egui::Rect::from_min_size(rect.min, vec2(local_rect_w, 40.0)),
                                    ui.clip_rect(),
                                    &elide(ui.painter(), &local_text, mono(12.5), p.on_surface, local_rect_w),
                                    mono(12.5),
                                    p.on_surface,
                                    Align::LEFT,
                                );

                                // 远程地址 + 端口
                                let remote_text = c.remote_display();
                                let remote_rect_w = remote_w - 8.0;
                                let (rect, _) = ui.allocate_exact_size(vec2(remote_w, 40.0), Sense::hover());
                                let remote_color = if c.remote_addr.is_some() {
                                    p.on_surface
                                } else {
                                    alpha(p.on_surface_variant, 0.55)
                                };
                                components::paint_cell(
                                    ui.painter(),
                                    egui::Rect::from_min_size(rect.min, vec2(remote_rect_w, 40.0)),
                                    ui.clip_rect(),
                                    &elide(ui.painter(), &remote_text, mono(12.5), remote_color, remote_rect_w),
                                    mono(12.5),
                                    remote_color,
                                    Align::LEFT,
                                );

                                // PID
                                components::cell(
                                    ui,
                                    pid_w,
                                    40.0,
                                    &c.pid.to_string(),
                                    mono(12.0),
                                    p.on_surface_variant,
                                    Align::LEFT,
                                );

                                // 进程
                                let process_w_text = (process_w - 6.0).max(20.0);
                                let (rect, _) = ui.allocate_exact_size(vec2(process_w, 40.0), Sense::hover());
                                components::paint_cell(
                                    ui.painter(),
                                    rect,
                                    ui.clip_rect(),
                                    &elide(ui.painter(), &c.process, regular(13.0), p.on_surface, process_w_text),
                                    regular(13.0),
                                    p.on_surface,
                                    Align::LEFT,
                                );
                            });
                        }
                    });
            });
        },
    );
}
