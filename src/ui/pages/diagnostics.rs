//! 连通性诊断页：Ping 延迟测试与 Traceroute 路由追踪。

use crate::app::{DiagTab, NetPilotApp};
use crate::domain::format::{format_duration_short, format_elapsed_ms};
use crate::domain::{PingReply, TraceHop};
use crate::ui::components::{self, card_frame, elide, Tone};
use crate::ui::icons;
use crate::ui::theme::{alpha, bold, mono, regular, Palette};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Sense, Stroke, Ui,
};

pub fn show(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    let ctx = ui.ctx().clone();

    // 顶部：视图切换
    ui.horizontal(|ui| {
        let mut tab = if app.diag_tab == DiagTab::Ping { 0 } else { 1 };
        let changed = components::segmented(
            ui,
            p,
            "diag_tabs",
            &[
                ("Ping 延迟测试", Some(icons::BOLT)),
                ("Traceroute 路由追踪", Some(icons::ROUTE)),
            ],
            &mut tab,
        );
        if changed {
            app.diag_tab = if tab == 0 { DiagTab::Ping } else { DiagTab::Trace };
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                egui::RichText::new("基于 ICMP Echo · 无需管理员权限 · 支持随时停止")
                    .font(regular(11.5))
                    .color(alpha(p.on_surface_variant, 0.9)),
            );
        });
    });
    ui.add_space(8.0);

    match app.diag_tab {
        DiagTab::Ping => ping_view(app, ui, p, &ctx),
        DiagTab::Trace => trace_view(app, ui, p, &ctx),
    }
}

// ===========================================================================
// 通用小组件
// ===========================================================================

#[allow(clippy::too_many_arguments)]
fn mini_stat(
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    icon: &str,
    tone: Tone,
    label: &str,
    value: &str,
    unit: &str,
    sub: &str,
    value_color: Color32,
    mono_value: bool,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 88.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(18), p.surface_container_lowest);
    painter.rect_stroke(
        rect,
        CornerRadius::same(18),
        Stroke::new(1.0_f32, alpha(p.outline_variant, 0.65)),
        egui::StrokeKind::Inside,
    );

    let (bg, fg) = tone.colors(p);
    components::paint_icon_tile(
        painter,
        egui::Rect::from_min_size(pos2(rect.left() + 14.0, rect.top() + 14.0), vec2(34.0, 34.0)),
        icon,
        bg,
        fg,
    );

    let label_x = rect.left() + 56.0;
    painter.text(
        pos2(label_x, rect.top() + 31.0),
        Align2::LEFT_CENTER,
        label,
        regular(12.5),
        p.on_surface_variant,
    );

    let sub_max = (rect.width() - 56.0 - 14.0 - 64.0).max(40.0);
    if !sub.is_empty() {
        painter.text(
            pos2(rect.right() - 14.0, rect.top() + 31.0),
            Align2::RIGHT_CENTER,
            elide(painter, sub, regular(10.5), alpha(p.on_surface_variant, 0.85), sub_max),
            regular(10.5),
            alpha(p.on_surface_variant, 0.85),
        );
    }

    let count = value.chars().count();
    let value_font = if mono_value {
        mono(if count > 12 { 14.0 } else if count > 8 { 17.0 } else { 20.0 })
    } else {
        bold(if count > 8 { 17.0 } else { 23.0 })
    };
    let unit_font = regular(12.5);
    let unit_w = if unit.is_empty() { 0.0 } else { 46.0 };
    let value_text = elide(painter, value, value_font.clone(), value_color, rect.width() - 30.0 - unit_w);
    let vg = painter.layout_no_wrap(value_text, value_font, value_color);
    let top = rect.top() + 47.0;
    let vx = rect.left() + 14.0;
    painter.galley(pos2(vx, top), vg.clone(), value_color);
    if !unit.is_empty() {
        let ug = painter.layout_no_wrap(unit.to_string(), unit_font, p.on_surface_variant);
        painter.galley(
            pos2(vx + vg.size().x + 5.0, top + vg.size().y - ug.size().y - 3.0),
            ug,
            p.on_surface_variant,
        );
    }
}

fn control_card_shell(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui)) {
    card_frame(p).show(ui, |ui| {
        let inner_w = ui.available_width();
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing.y = 4.0;
        add(ui);
    });
}

// ===========================================================================
// Ping
// ===========================================================================

fn ping_view(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette, ctx: &egui::Context) {
    components::page_scroll(ui, "ping_scroll", |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;

        // ---------- 控制卡 ----------
        control_card_shell(ui, p, |ui| {
            let inner_w = ui.available_width();
            let host_w = (inner_w - 140.0 - 140.0 - 121.0 - 24.0).max(180.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let field = components::text_field(
                    ui,
                    p,
                    "ping_host_input",
                    "输入域名或 IPv4 地址，例如 1.1.1.1",
                    &mut app.ping.host,
                    host_w,
                    Some(icons::PUBLIC),
                );
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                let count_changed = components::stepper(ui, p, "ping_count", &mut app.ping.count, 1, 20, 1, "次");
                let timeout_changed = components::stepper(
                    ui,
                    p,
                    "ping_timeout",
                    &mut app.ping.timeout_ms,
                    200,
                    5000,
                    100,
                    "ms",
                );
                if count_changed || timeout_changed {
                    app.mark_dirty();
                }

                let running = app.ping.running;
                let stopping = app.ping.stopping;
                let clicked = if running {
                    components::button(
                        ui,
                        p,
                        if stopping { "正在停止" } else { "停止测试" },
                        Some(icons::STOP),
                        components::BtnKind::DangerTonal,
                        !stopping,
                    )
                    .clicked()
                } else {
                    components::button(
                        ui,
                        p,
                        "开始测试",
                        Some(icons::PLAY),
                        components::BtnKind::Filled,
                        true,
                    )
                    .on_hover_text("按 Enter 也可开始")
                    .clicked()
                };

                if running {
                    if clicked {
                        app.stop_ping();
                    }
                } else if clicked || enter {
                    app.start_ping(ctx);
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("ICMP Echo 请求 · 次数 1–20 · 单次超时 200–5000 ms · 每次间隔约 250 ms")
                        .font(regular(11.0))
                        .color(alpha(p.on_surface_variant, 0.85)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if app.ping.running {
                        ui.add(egui::Spinner::new().size(14.0).color(p.primary));
                        ui.label(
                            egui::RichText::new(format!(
                                "正在测试 {} · 已发送 {}",
                                app.ping.host,
                                app.ping.replies.len()
                            ))
                            .font(regular(11.5))
                            .color(p.primary),
                        );
                    } else if let Some(addr) = &app.ping.target_label {
                        components::action_pill(
                            ui,
                            p,
                            &format!("解析目标 {addr}"),
                            Some(icons::MY_LOCATION),
                            p.surface_container_low,
                            p.on_surface_variant,
                            false,
                        );
                    }
                });
            });
        });

        // ---------- 统计 ----------
        let sent = app.ping.replies.len() as u32;
        let rtts: Vec<u32> = app.ping.replies.iter().filter_map(|r| r.rtt_ms).collect();
        let received = rtts.len() as u32;
        let loss_pct = if sent == 0 {
            0.0
        } else {
            (sent.saturating_sub(received) as f64 / sent as f64) * 100.0
        };
        let min_ms = rtts.iter().min().copied();
        let max_ms = rtts.iter().max().copied();
        let avg_ms = if rtts.is_empty() {
            None
        } else {
            Some((rtts.iter().map(|v| *v as u64).sum::<u64>() / rtts.len() as u64) as u32)
        };
        let success_rate = if sent == 0 {
            0.0
        } else {
            received as f64 / sent as f64 * 100.0
        };
        let elapsed_ms = if app.ping.running {
            app.ping.started_at.map(|t| t.elapsed().as_millis()).unwrap_or(0)
        } else {
            app.ping.summary.as_ref().map(|s| s.elapsed_ms).unwrap_or(0)
        };
        let target_text = app.ping.target_label.clone().unwrap_or_else(|| "—".to_string());

        let gap = 14.0;
        let avail = ui.available_width();
        let cols = if avail >= 820.0 { 4 } else { 2 };
        let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        let ping_stats: [(&str, Tone, &str, String, &str, String, Color32, bool); 4] = [
            (
                icons::RADAR,
                Tone::Primary,
                "已发送",
                sent.to_string(),
                "次",
                format!("计划 {} 次", app.ping.count),
                p.on_surface,
                false,
            ),
            (
                icons::CHECK_CIRCLE,
                Tone::Success,
                "已接收",
                received.to_string(),
                "次",
                format!("成功率 {success_rate:.0}%"),
                if received > 0 { p.success } else { p.on_surface },
                false,
            ),
            (
                icons::OFFLINE_BOLT,
                if loss_pct > 0.0 { Tone::Warning } else { Tone::Neutral },
                "丢包率",
                format!("{loss_pct:.0}"),
                "%",
                "超时或不可达".to_string(),
                if loss_pct > 0.0 { p.warning } else { p.on_surface },
                false,
            ),
            (
                icons::TIMER,
                Tone::Tertiary,
                "平均延迟",
                avg_ms.map(|v| v.to_string()).unwrap_or_else(|| "—".to_string()),
                if avg_ms.is_some() { "ms" } else { "" },
                match (min_ms, max_ms) {
                    (Some(a), Some(b)) => format!("最低 {a} · 最高 {b}"),
                    _ => "尚无成功回复".to_string(),
                },
                p.on_surface,
                false,
            ),
        ];
        for chunk in ping_stats.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (icon, tone, label, value, unit, sub, color, mono_value) in chunk {
                    mini_stat(ui, p, card_w, icon, *tone, label, value, unit, sub, *color, *mono_value);
                }
            });
        }
        // ---------- 曲线 + 明细 ----------
        let avail = ui.available_width();
        let gap = 16.0;
        let stack = avail < 880.0;
        let chart_w = if stack { avail } else { ((avail - gap) * 0.56).floor() };
        let table_w = if stack { avail } else { avail - gap - chart_w };

        let draw_chart = |ui: &mut Ui, w: f32| {
            card_frame(p).show(ui, |ui| {
                ui.set_width((w - 40.0).max(200.0));
                ui.set_min_height(250.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("延迟曲线")
                            .font(bold(16.0))
                            .color(p.on_surface),
                    );
                    let meta = if sent == 0 {
                        "等待开始测试".to_string()
                    } else {
                        format!(
                            "{sent} 次探测 · 收到 {received} 次 · 耗时 {}",
                            format_elapsed_ms(elapsed_ms)
                        )
                    };
                    ui.label(
                        egui::RichText::new(meta)
                            .font(regular(12.0))
                            .color(p.on_surface_variant),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if app.ping.running {
                            ui.add(egui::Spinner::new().size(15.0).color(p.primary));
                        } else if let Some(sum) = &app.ping.summary {
                            let tone = if sum.loss_pct == 0.0 { Tone::Success } else { Tone::Warning };
                            components::status_pill(
                                ui,
                                p,
                                if sum.loss_pct == 0.0 { "全部可达" } else { "存在丢包" },
                                tone,
                            );
                        }
                    });
                });
                ui.add_space(4.0);
                let replies: Vec<PingReply> = app.ping.replies.clone();
                crate::ui::charts::latency_chart(ui, p, &replies, 196.0);
            });
        };

        let draw_table = |ui: &mut Ui, w: f32| {
            card_frame(p).show(ui, |ui| {
                ui.set_width((w - 40.0).max(200.0));
                ui.set_min_height(250.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("探测明细")
                            .font(bold(16.0))
                            .color(p.on_surface),
                    );
                    ui.label(
                        egui::RichText::new(format!("{target_text} · {sent} 条"))
                            .font(regular(12.0))
                            .color(p.on_surface_variant),
                    );
                });
                ui.add_space(6.0);

                if app.ping.replies.is_empty() {
                    components::empty_state(
                        ui,
                        p,
                        icons::BOLT,
                        "尚无探测记录",
                        "输入目标并点击“开始测试”，结果会实时显示在这里",
                        180.0,
                    );
                    return;
                }

                let card_inner = ui.available_width();
                let row_inner = (card_inner - 24.0).max(180.0);
                let idx_w = 44.0;
                let res_w = 88.0;
                let target_w = 128.0;
                let rtt_w = 82.0;
                let note_w = (row_inner - idx_w - res_w - target_w - rtt_w).max(70.0);
                let rtt_col = rtt_w - 12.0;
                components::table_header(
                    ui,
                    p,
                    &[
                        ("#", idx_w, Align::LEFT),
                        ("结果", res_w, Align::LEFT),
                        ("目标地址", target_w, Align::LEFT),
                        ("延迟", rtt_col, Align::RIGHT),
                        ("", 12.0, Align::LEFT),
                        ("说明", note_w, Align::LEFT),
                    ],
                );
                ui.add_space(4.0);

                egui::ScrollArea::vertical()
                    .id_salt("ping_replies_scroll")
                    .auto_shrink([false, false])
                    .max_height(196.0)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for (i, reply) in app.ping.replies.iter().enumerate() {
                            components::table_row(ui, p, row_inner, i % 2 == 0, |ui| {
                                components::cell(
                                    ui,
                                    idx_w,
                                    38.0,
                                    &format!("{}", reply.seq),
                                    mono(12.0),
                                    p.on_surface_variant,
                                    Align::LEFT,
                                );
                                let (label, tone) = if reply.success {
                                    ("成功", Tone::Success)
                                } else if reply.note.contains("超时") {
                                    ("超时", Tone::Warning)
                                } else {
                                    ("失败", Tone::Error)
                                };
                                components::badge_cell(ui, p, res_w, label, tone);
                                let addr = reply.address.clone().unwrap_or_else(|| "—".to_string());
                                components::cell(
                                    ui,
                                    target_w,
                                    38.0,
                                    &addr,
                                    mono(12.0),
                                    p.on_surface,
                                    Align::LEFT,
                                );
                                let rtt_text = reply
                                    .rtt_ms
                                    .map(|v| format!("{v} ms"))
                                    .unwrap_or_else(|| "—".to_string());
                                components::cell(
                                    ui,
                                    rtt_col,
                                    38.0,
                                    &rtt_text,
                                    mono(12.0),
                                    if reply.success { p.on_surface } else { alpha(p.on_surface_variant, 0.6) },
                                    Align::RIGHT,
                                );
                                // 12px 列间距
                                let _ = ui.allocate_exact_size(vec2(12.0, 38.0), Sense::hover());
                                let note = elide(ui.painter(), &reply.note, regular(12.0), p.on_surface_variant, note_w - 4.0);
                                components::cell(ui, note_w, 38.0, &note, regular(12.0), p.on_surface_variant, Align::LEFT);
                            });
                        }
                    });
            });
        };

        if stack {
            draw_chart(ui, chart_w);
            draw_table(ui, table_w);
        } else {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(vec2(chart_w, 10.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(chart_w);
                    draw_chart(ui, chart_w);
                });
                ui.allocate_ui_with_layout(vec2(table_w, 10.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(table_w);
                    draw_table(ui, table_w);
                });
            });
        }
    });
}

// ===========================================================================
// Traceroute
// ===========================================================================

fn trace_status(app: &NetPilotApp) -> (&'static str, Tone) {
    if app.trace.running {
        if app.trace.stopping {
            ("正在停止", Tone::Warning)
        } else {
            ("探测中", Tone::Primary)
        }
    } else if let Some(sum) = &app.trace.summary {
        if sum.reached {
            ("已到达目标", Tone::Success)
        } else if (sum.hops as usize) < app.trace.max_hops as usize {
            ("已停止", Tone::Neutral)
        } else {
            ("未到达目标", Tone::Warning)
        }
    } else {
        ("尚未开始", Tone::Neutral)
    }
}

fn trace_view(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette, ctx: &egui::Context) {
    components::page_scroll(ui, "trace_scroll", |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;

        // ---------- 控制卡 ----------
        control_card_shell(ui, p, |ui| {
            let inner_w = ui.available_width();
            let host_w = (inner_w - 140.0 - 140.0 - 121.0 - 24.0).max(180.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let field = components::text_field(
                    ui,
                    p,
                    "trace_host_input",
                    "输入域名或 IPv4 地址，例如 1.1.1.1",
                    &mut app.trace.host,
                    host_w,
                    Some(icons::PUBLIC),
                );
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                let mut hops_value = app.trace.max_hops as u32;
                let hops_changed = components::stepper(
                    ui,
                    p,
                    "trace_hops",
                    &mut hops_value,
                    3,
                    30,
                    1,
                    "跳",
                );
                if hops_changed {
                    app.trace.max_hops = hops_value.clamp(3, 30) as u8;
                    app.mark_dirty();
                }

                let timeout_changed = components::stepper(
                    ui,
                    p,
                    "trace_timeout",
                    &mut app.trace.timeout_ms,
                    200,
                    5000,
                    100,
                    "ms",
                );
                if timeout_changed {
                    app.mark_dirty();
                }

                let running = app.trace.running;
                let stopping = app.trace.stopping;
                let clicked = if running {
                    components::button(
                        ui,
                        p,
                        if stopping { "正在停止" } else { "停止追踪" },
                        Some(icons::STOP),
                        components::BtnKind::DangerTonal,
                        !stopping,
                    )
                    .clicked()
                } else {
                    components::button(
                        ui,
                        p,
                        "开始追踪",
                        Some(icons::PLAY),
                        components::BtnKind::Filled,
                        true,
                    )
                    .on_hover_text("按 Enter 也可开始")
                    .clicked()
                };

                if running {
                    if clicked {
                        app.stop_trace();
                    }
                } else if clicked || enter {
                    app.start_trace(ctx);
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("TTL 从 1 逐跳递增，每跳最多 3 次探测 · 最大 30 跳 · 单次超时 200–5000 ms")
                        .font(regular(11.0))
                        .color(alpha(p.on_surface_variant, 0.85)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if app.trace.running {
                        ui.add(egui::Spinner::new().size(14.0).color(p.primary));
                        ui.label(
                            egui::RichText::new(format!("正在追踪 {} · 已探测 {} 跳", app.trace.host, app.trace.hops.len()))
                                .font(regular(11.5))
                                .color(p.primary),
                        );
                    } else if let Some(addr) = &app.trace.target_label {
                        components::action_pill(
                            ui,
                            p,
                            &format!("目标 {addr}"),
                            Some(icons::MY_LOCATION),
                            p.surface_container_low,
                            p.on_surface_variant,
                            false,
                        );
                    }
                });
            });
        });

        // ---------- 概览 ----------
        let hop_count = app.trace.hops.len();
        let (status_label, status_tone) = trace_status(app);
        let elapsed_ms = if app.trace.running {
            app.trace.started_at.map(|t| t.elapsed().as_millis()).unwrap_or(0)
        } else {
            app.trace.summary.as_ref().map(|s| s.elapsed_ms).unwrap_or(0)
        };
        let resolved = app
            .trace
            .summary
            .as_ref()
            .and_then(|s| s.address.clone())
            .or_else(|| app.trace.target_label.clone())
            .unwrap_or_else(|| "—".to_string());
        let last_best = app.trace.hops.last().and_then(|h| h.best_rtt());
        let sub_target = app.trace.host.clone();
        let stats: [(&str, Tone, &str, String, &str, String, Color32, bool); 4] = [
            (
                icons::PUBLIC,
                Tone::Primary,
                "目标地址",
                resolved,
                "",
                sub_target,
                p.on_surface,
                true,
            ),
            (
                icons::ROUTE,
                Tone::Secondary,
                "已探测跳数",
                hop_count.to_string(),
                "跳",
                format!("上限 {} 跳", app.trace.max_hops),
                p.on_surface,
                false,
            ),
            (
                icons::NETWORK_CHECK,
                status_tone,
                "任务状态",
                status_label.to_string(),
                "",
                if elapsed_ms > 0 { format!("耗时 {}", format_duration_short(elapsed_ms)) } else { "等待开始".to_string() },
                if app.trace.summary.as_ref().map(|s| s.reached).unwrap_or(false) {
                    p.success
                } else {
                    p.on_surface
                },
                false,
            ),
            (
                icons::TIMER,
                Tone::Tertiary,
                "末跳最佳延迟",
                last_best.map(|v| v.to_string()).unwrap_or_else(|| "—".to_string()),
                if last_best.is_some() { "ms" } else { "" },
                "最新一跳的最佳 RTT".to_string(),
                p.on_surface,
                false,
            ),
        ];
        let gap = 14.0;
        let avail = ui.available_width();
        let cols = if avail >= 820.0 { 4 } else { 2 };
        let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).floor();
        for chunk in stats.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (icon, tone, label, value, unit, sub, color, mono_value) in chunk {
                    mini_stat(ui, p, card_w, icon, *tone, label, value, unit, sub, *color, *mono_value);
                }
            });
        }

        // ---------- 跳数列表 ----------
        card_frame(p).show(ui, |ui| {
            let inner_w = ui.available_width();
            ui.set_width(inner_w);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("路径跳数")
                        .font(bold(16.0))
                        .color(p.on_surface),
                );
                ui.label(
                    egui::RichText::new(format!("{hop_count} 跳 · 每跳 3 次 ICMP 探测"))
                        .font(regular(12.0))
                        .color(p.on_surface_variant),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if app.trace.running {
                        ui.add(egui::Spinner::new().size(15.0).color(p.primary));
                    } else if let Some(sum) = &app.trace.summary {
                        components::status_pill(ui, p, status_label, status_tone);
                        let _ = sum;
                    }
                });
            });
            ui.add_space(8.0);

            if app.trace.hops.is_empty() {
                if app.trace.running {
                    ui.allocate_ui_with_layout(
                        vec2(inner_w, 180.0),
                        Layout::top_down(Align::Center),
                        |ui| {
                            ui.add_space(48.0);
                            ui.add(egui::Spinner::new().size(24.0).color(p.primary));
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new("正在等待第一跳响应…")
                                    .font(regular(12.5))
                                    .color(p.on_surface_variant),
                            );
                        },
                    );
                } else {
                    components::empty_state(
                        ui,
                        p,
                        icons::ROUTE,
                        "追踪到目标的路由路径",
                        "输入目标并点击“开始追踪”，每一跳的地址与三次探测延迟会实时显示",
                        200.0,
                    );
                }
                return;
            }

            let row_inner = (inner_w - 24.0).max(200.0);
            let ttl_w = 56.0;
            let addr_w = 208.0;
            let probe_w = 86.0;
            let best_w = 90.0;
            let badge_w = 96.0;
            let bar_w = (row_inner - ttl_w - addr_w - probe_w * 3.0 - best_w - badge_w).max(80.0);
            components::table_header(
                ui,
                p,
                &[
                    ("跳", ttl_w, Align::LEFT),
                    ("路由器地址", addr_w, Align::LEFT),
                    ("探测 1", probe_w, Align::RIGHT),
                    ("探测 2", probe_w, Align::RIGHT),
                    ("探测 3", probe_w, Align::RIGHT),
                    ("最佳", best_w - 14.0, Align::RIGHT),
                    ("", 14.0, Align::LEFT),
                    ("状态", badge_w, Align::LEFT),
                    ("延迟对比", bar_w, Align::LEFT),
                ],
            );
            ui.add_space(4.0);

            let max_best = app
                .trace
                .hops
                .iter()
                .filter_map(|h| h.best_rtt())
                .max()
                .unwrap_or(0)
                .max(1) as f32;
            let hops: Vec<TraceHop> = app.trace.hops.clone();

            egui::ScrollArea::vertical()
                .id_salt("trace_hops_scroll")
                .auto_shrink([false, true])
                .max_height(430.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (i, hop) in hops.iter().enumerate() {
                        let bg = if hop.reached {
                            crate::ui::theme::blend(p.surface_container_lowest, p.success_container, 0.42)
                        } else if i % 2 == 0 {
                            p.surface_container_low
                        } else {
                            Color32::TRANSPARENT
                        };
                        Frame::new()
                            .fill(bg)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(12, 0))
                            .show(ui, |ui| {
                                ui.set_width(row_inner);
                                ui.set_min_height(44.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    // 跳数圆圈
                                    let (rect, _) = ui.allocate_exact_size(vec2(ttl_w, 44.0), Sense::hover());
                                    let (cbg, cfg) = if hop.reached {
                                        (p.success_container, p.on_success_container)
                                    } else if hop.responded() {
                                        (p.primary_container, p.on_primary_container)
                                    } else {
                                        (p.surface_container_high, p.on_surface_variant)
                                    };
                                    ui.painter().circle_filled(pos2(rect.left() + 15.0, rect.center().y), 14.0, cbg);
                                    let num = ui.painter().layout_no_wrap(hop.ttl.to_string(), bold(12.0), cfg);
                                    ui.painter().galley(
                                        pos2(
                                            rect.left() + 15.0 - num.size().x / 2.0,
                                            rect.center().y - num.size().y / 2.0,
                                        ),
                                        num,
                                        cfg,
                                    );

                                    // 地址
                                    let (addr, addr_color) = match &hop.address {
                                        Some(a) => (a.clone(), if hop.reached { p.on_surface } else { p.on_surface }),
                                        None => ("*  *  *".to_string(), alpha(p.on_surface_variant, 0.65)),
                                    };
                                    let addr_font = if hop.responded() { mono(12.5) } else { regular(12.5) };
                                    components::cell(ui, addr_w, 44.0, &addr, addr_font, addr_color, Align::LEFT);

                                    // 三次探测
                                    for probe in 0..3 {
                                        let w = probe_w - if probe == 2 { 0.0 } else { 6.0 };
                                        let text = hop.rtt_ms[probe]
                                            .map(|v| format!("{v} ms"))
                                            .unwrap_or_else(|| "*".to_string());
                                        let color = if hop.rtt_ms[probe].is_some() {
                                            p.on_surface
                                        } else {
                                            alpha(p.on_surface_variant, 0.6)
                                        };
                                        // 非最后一列右侧留 6px 间隔
                                        if probe < 2 {
                                            let (rect, _) = ui.allocate_exact_size(vec2(probe_w, 44.0), Sense::hover());
                                            components::paint_cell(
                                                ui.painter(),
                                                egui::Rect::from_min_size(rect.min, vec2(probe_w - 6.0, 44.0)),
                                                ui.clip_rect(),
                                                &text,
                                                mono(12.0),
                                                color,
                                                Align::RIGHT,
                                            );
                                        } else {
                                            components::cell(ui, w, 44.0, &text, mono(12.0), color, Align::RIGHT);
                                        }
                                    }

                                    // 最佳
                                    let best = hop
                                        .best_rtt()
                                        .map(|v| format!("{v} ms"))
                                        .unwrap_or_else(|| "—".to_string());
                                    let best_w_inner = best_w - 14.0;
                                    let (rect, _) = ui.allocate_exact_size(vec2(best_w, 44.0), Sense::hover());
                                    let best_color = if hop.responded() { p.primary } else { alpha(p.on_surface_variant, 0.6) };
                                    components::paint_cell(
                                        ui.painter(),
                                        egui::Rect::from_min_size(rect.min, vec2(best_w_inner, 44.0)),
                                        ui.clip_rect(),
                                        &best,
                                        mono(12.0),
                                        best_color,
                                        Align::RIGHT,
                                    );

                                    // 状态
                                    let (label, tone) = if hop.reached {
                                        ("已到达", Tone::Success)
                                    } else if hop.responded() {
                                        ("转发节点", Tone::Primary)
                                    } else {
                                        ("无响应", Tone::Neutral)
                                    };
                                    components::badge_cell(ui, p, badge_w, label, tone);

                                    // 延迟条
                                    let (rect, _) = ui.allocate_exact_size(vec2(bar_w, 44.0), Sense::hover());
                                    let track_w = (bar_w - 10.0).max(20.0);
                                    let track = egui::Rect::from_min_size(
                                        pos2(rect.left(), rect.center().y - 3.0),
                                        vec2(track_w, 6.0),
                                    );
                                    let ratio = hop
                                        .best_rtt()
                                        .map(|r| (r as f32 / max_best).clamp(0.0, 1.0))
                                        .unwrap_or(0.0);
                                    let bar_color = if hop.reached { p.success } else { p.primary };
                                    crate::ui::charts::paint_progress(ui.painter(), track, p, ratio, bar_color);
                                });
                            });
                    }
                });

            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("说明：中间路由器可能出于安全策略不回送 ICMP 超时报文，表现为“无响应”；这不代表路径中断。")
                    .font(regular(11.0))
                    .color(alpha(p.on_surface_variant, 0.8)),
            );
        });
    });
}
