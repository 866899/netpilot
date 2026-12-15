//! 设置页：外观、采样、自动刷新、诊断与 DNS 默认值、本地数据与权限。
//!
//! 所有更改即时生效并触发延迟保存（650 ms 防抖）；页面同时展示当前配置与日志路径。

use crate::app::NetPilotApp;
use crate::config::ThemeMode;
use crate::domain::format::format_clock_now;
use crate::ui::components::{self, card_frame, elide, BtnKind, Tone};
use crate::ui::icons;
use crate::ui::theme::{alpha, bold, icon_font, mono, regular, Palette};
use egui::{
    pos2, vec2, Align, Align2, CornerRadius, CursorIcon, Layout, Rect, Sense, Stroke, Ui,
};

pub fn show(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    components::page_scroll(ui, "settings_scroll", |ui| {
        let avail = ui.available_width();
        let gap = 16.0;
        let two_cols = avail >= 980.0;
        let col_w = if two_cols {
            ((avail - gap) / 2.0).floor()
        } else {
            avail
        };

        if two_cols {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(vec2(col_w, 10.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(col_w);
                    ui.spacing_mut().item_spacing.y = 14.0;
                    appearance_card(app, ui, p, col_w);
                    monitor_card(app, ui, p, col_w);
                    refresh_card(app, ui, p, col_w);
                });
                ui.allocate_ui_with_layout(vec2(col_w, 10.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(col_w);
                    ui.spacing_mut().item_spacing.y = 14.0;
                    diagnostics_card(app, ui, p, col_w);
                    storage_card(app, ui, p, col_w);
                });
            });
        } else {
            ui.set_width(col_w);
            ui.spacing_mut().item_spacing.y = 14.0;
            appearance_card(app, ui, p, col_w);
            monitor_card(app, ui, p, col_w);
            refresh_card(app, ui, p, col_w);
            diagnostics_card(app, ui, p, col_w);
            storage_card(app, ui, p, col_w);
        }
    });
}

fn card_header(ui: &mut Ui, p: &Palette, icon: &str, tone: Tone, title: &str, desc: &str) {
    ui.horizontal(|ui| {
        let (bg, fg) = tone.colors(p);
        components::icon_tile(ui, icon, 38.0, bg, fg);
        ui.add_space(2.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(
                egui::RichText::new(title)
                    .font(bold(16.0))
                    .color(p.on_surface),
            );
            ui.label(
                egui::RichText::new(desc)
                    .font(regular(11.5))
                    .color(p.on_surface_variant),
            );
        });
    });
    ui.add_space(10.0);
    components::divider(ui, p);
    ui.add_space(10.0);
}

fn setting_label(ui: &mut Ui, p: &Palette, title: &str, desc: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(bold(13.0))
            .color(p.on_surface),
    );
    if !desc.is_empty() {
        ui.label(
            egui::RichText::new(desc)
                .font(regular(11.5))
                .color(alpha(p.on_surface_variant, 0.9)),
        );
    }
}

// ===========================================================================
// 外观
// ===========================================================================

fn appearance_card(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette, width: f32) {
    let inner = (width - 40.0).max(200.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(inner);
        ui.spacing_mut().item_spacing.y = 4.0;
        card_header(
            ui,
            p,
            icons::DARK_MODE,
            Tone::Primary,
            "外观",
            "Material Design 3 动态配色 · 浅色 / 深色主题即时切换",
        );
        let gap = 12.0;
        let tile_w = ((inner - gap) / 2.0).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for mode in [ThemeMode::Light, ThemeMode::Dark] {
                let selected = app.cfg.theme == mode;
                let resp = theme_tile(ui, p, tile_w, mode, selected);
                if resp.clicked() && !selected {
                    app.apply_theme_mode(mode);
                }
            }
        });
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("也可以随时点击顶部栏右侧的月亮 / 太阳图标快速切换主题。")
                .font(regular(11.5))
                .color(alpha(p.on_surface_variant, 0.85)),
        );
    });
}

fn theme_tile(ui: &mut Ui, p: &Palette, width: f32, mode: ThemeMode, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 88.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let preview = match mode {
        ThemeMode::Light => Palette::light(),
        ThemeMode::Dark => Palette::dark(),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(16), preview.surface);
    painter.rect_stroke(
        rect,
        CornerRadius::same(16),
        Stroke::new(
            if selected { 2.4_f32 } else if resp.hovered() { 1.6_f32 } else { 1.0_f32 },
            if selected {
                p.primary
            } else if resp.hovered() {
                p.outline
            } else {
                alpha(p.outline_variant, 0.9)
            },
        ),
        egui::StrokeKind::Inside,
    );

    // 迷你界面预览
    let mini = Rect::from_min_size(pos2(rect.left() + 14.0, rect.center().y - 22.0), vec2(64.0, 44.0));
    painter.rect_filled(mini, CornerRadius::same(9), preview.surface_container_low);
    painter.rect_stroke(
        mini,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, alpha(preview.outline_variant, 0.8)),
        egui::StrokeKind::Inside,
    );
    // 侧边栏
    let side = Rect::from_min_size(pos2(mini.left() + 3.0, mini.top() + 3.0), vec2(12.0, mini.height() - 6.0));
    painter.rect_filled(side, CornerRadius::same(4), preview.surface_container_high);
    painter.circle_filled(pos2(side.center().x, side.top() + 8.0), 3.0, preview.primary);
    painter.circle_filled(pos2(side.center().x, side.top() + 19.0), 2.5, alpha(preview.on_surface_variant, 0.6));
    painter.circle_filled(pos2(side.center().x, side.top() + 28.0), 2.5, alpha(preview.on_surface_variant, 0.6));
    // 内容块
    let block = Rect::from_min_size(pos2(mini.left() + 20.0, mini.top() + 8.0), vec2(38.0, 12.0));
    painter.rect_filled(block, CornerRadius::same(4), preview.primary_container);
    painter.rect_filled(
        Rect::from_min_size(pos2(block.left() + 4.0, block.center().y - 1.5), vec2(16.0, 3.0)),
        CornerRadius::same(2),
        preview.on_primary_container,
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(mini.left() + 20.0, mini.top() + 24.0), vec2(18.0, 4.0)),
        CornerRadius::same(2),
        alpha(preview.on_surface_variant, 0.45),
    );
    painter.rect_filled(
        Rect::from_min_size(pos2(mini.left() + 20.0, mini.top() + 31.0), vec2(28.0, 4.0)),
        CornerRadius::same(2),
        alpha(preview.on_surface_variant, 0.25),
    );

    let label_x = mini.right() + 12.0;
    let label_color = preview.on_surface;
    painter.text(
        pos2(label_x, rect.center().y - 10.0),
        Align2::LEFT_CENTER,
        mode.label(),
        bold(14.0),
        label_color,
    );
    painter.text(
        pos2(label_x, rect.center().y + 10.0),
        Align2::LEFT_CENTER,
        if mode == ThemeMode::Light { "明亮 · 清爽" } else { "沉浸 · 低眩光" },
        regular(11.0),
        alpha(label_color, 0.7),
    );
    if selected {
        let check = painter.layout_no_wrap(icons::CHECK_CIRCLE.to_string(), icon_font(20.0), p.primary);
        painter.galley(
            pos2(rect.right() - 13.0 - check.size().x, rect.top() + 13.0),
            check,
            p.primary,
        );
    }
    resp
}

// ===========================================================================
// 流量监控
// ===========================================================================

fn monitor_card(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette, width: f32) {
    let inner = (width - 40.0).max(200.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(inner);
        ui.spacing_mut().item_spacing.y = 4.0;
        card_header(
            ui,
            p,
            icons::MONITOR_HEART,
            Tone::Tertiary,
            "流量监控",
            "采样在后台线程执行，修改后立即生效，无需重启",
        );

        setting_label(ui, p, "采样间隔", "越短越灵敏，但会产生更多后台唤醒与历史数据");
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (ms, label) in [(500u64, "0.5 秒"), (1000, "1 秒"), (2000, "2 秒")] {
                let selected = app.cfg.traffic_interval_ms == ms;
                if components::filter_chip(ui, p, label, None, None, selected).clicked() && !selected {
                    app.cfg.traffic_interval_ms = ms;
                    app.sync_monitor_config();
                }
            }
        });

        ui.add_space(14.0);
        setting_label(ui, p, "图表时间窗", "曲线保留的最近采样点数量；1 秒采样时等价于观察窗口的秒数");
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            for points in [30usize, 60, 120, 240] {
                let selected = app.cfg.chart_points == points;
                if components::filter_chip(ui, p, &format!("{points} 个点"), None, None, selected).clicked()
                    && !selected
                {
                    app.cfg.chart_points = points;
                    app.sync_monitor_config();
                }
            }
        });

        ui.add_space(12.0);
        components::inset_frame(p).show(ui, |ui| {
            ui.set_width((inner - 28.0).max(100.0));
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(icons::INFO)
                        .font(icon_font(16.0))
                        .color(p.on_surface_variant),
                );
                ui.label(
                    egui::RichText::new("存在已启用的物理网卡时，“全部接口”聚合只统计物理网卡，避免 VPN 隧道流量被重复计算。")
                        .font(regular(11.5))
                        .color(p.on_surface_variant),
                );
            });
        });
    });
}

// ===========================================================================
// 自动刷新
// ===========================================================================

fn refresh_card(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette, width: f32) {
    let inner = (width - 40.0).max(200.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(inner);
        ui.spacing_mut().item_spacing.y = 4.0;
        card_header(
            ui,
            p,
            icons::SYNC,
            Tone::Secondary,
            "自动刷新",
            "连接、接口与路由表共用的后台刷新策略",
        );

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("自动刷新数据")
                        .font(bold(13.0))
                        .color(p.on_surface),
                );
                ui.label(
                    egui::RichText::new("关闭后仅在点击各页面的刷新按钮时更新")
                        .font(regular(11.5))
                        .color(alpha(p.on_surface_variant, 0.9)),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let resp = components::toggle(ui, p, "settings_auto_refresh", app.cfg.auto_refresh, true);
                if resp.clicked() {
                    app.cfg.auto_refresh = !app.cfg.auto_refresh;
                    app.sync_auto_refresh();
                }
            });
        });

        ui.add_space(14.0);
        setting_label(ui, p, "刷新周期", "自动刷新连接、接口与路由表的间隔");
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            for secs in [2u64, 3, 5, 10, 30] {
                let selected = app.cfg.refresh_interval_secs == secs;
                if components::filter_chip(ui, p, &format!("{secs} 秒"), None, None, selected).clicked()
                    && !selected
                {
                    app.cfg.refresh_interval_secs = secs;
                    app.sync_auto_refresh();
                }
            }
        });

        ui.add_space(12.0);
        let policy = if app.cfg.auto_refresh {
            format!(
                "当前策略：每 {} 秒自动刷新一次；流量采样独立运行（{} ms）。",
                app.cfg.refresh_interval_secs, app.cfg.traffic_interval_ms
            )
        } else {
            "当前策略：手动刷新。各页面右上角的刷新按钮仍然可用。".to_string()
        };
        ui.label(
            egui::RichText::new(policy)
                .font(regular(11.5))
                .color(alpha(p.on_surface_variant, 0.9)),
        );
    });
}

// ===========================================================================
// 诊断与 DNS
// ===========================================================================

fn diagnostics_card(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette, width: f32) {
    let inner = (width - 40.0).max(200.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(inner);
        ui.spacing_mut().item_spacing.y = 4.0;
        card_header(
            ui,
            p,
            icons::NETWORK_CHECK,
            Tone::Primary,
            "诊断与 DNS",
            "Ping / Traceroute 的默认参数，以及域名解析使用的 DNS 服务器",
        );

        setting_label(ui, p, "Ping 默认次数", "单次测试发送的 ICMP Echo 请求数量（1–20）");
        ui.add_space(4.0);
        let mut count = app.cfg.ping_count;
        if components::stepper(ui, p, "cfg_ping_count", &mut count, 1, 20, 1, "次") {
            app.cfg.ping_count = count;
            app.mark_dirty();
        }

        ui.add_space(12.0);
        setting_label(ui, p, "单次探测超时", "Ping 与 Traceroute 共用（200–5000 ms）");
        ui.add_space(4.0);
        let mut timeout = app.cfg.ping_timeout_ms;
        if components::stepper(ui, p, "cfg_ping_timeout", &mut timeout, 200, 5000, 100, "ms") {
            app.cfg.ping_timeout_ms = timeout;
            app.mark_dirty();
        }

        ui.add_space(12.0);
        setting_label(ui, p, "Traceroute 最大跳数", "超过该跳数仍未到达目标时停止追踪（3–30）");
        ui.add_space(4.0);
        let mut hops = app.cfg.trace_max_hops as u32;
        if components::stepper(ui, p, "cfg_trace_hops", &mut hops, 3, 30, 1, "跳") {
            app.cfg.trace_max_hops = hops.clamp(3, 30) as u8;
            app.mark_dirty();
        }

        ui.add_space(14.0);
        setting_label(
            ui,
            p,
            "自定义 DNS 服务器",
            "留空表示使用系统配置；填写 IPv4 / IPv6 地址后优先使用该服务器（端口 53）",
        );
        ui.add_space(6.0);
        let server_draft = app.cfg.dns_server.clone();
        let invalid = !server_draft.trim().is_empty() && server_draft.trim().parse::<std::net::IpAddr>().is_err();
        let edit = components::text_field(
            ui,
            p,
            "cfg_dns_server",
            "例如 1.1.1.1 或 223.5.5.5（留空使用系统 DNS）",
            &mut app.cfg.dns_server,
            inner,
            Some(icons::DNS),
        );
        if edit.changed() {
            app.mark_dirty();
        }
        if invalid {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("请输入合法的 IP 地址；当前草稿不会写入配置文件，也不会用于解析。")
                    .font(regular(11.0))
                    .color(p.error),
            );
        } else if !app.cfg.dns_server.trim().is_empty() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(format!(
                    "解析时将使用 {}:53；可在“DNS 与路由”页立即验证。",
                    app.cfg.dns_server.trim()
                ))
                .font(regular(11.0))
                .color(p.on_surface_variant),
            );
        } else {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("当前使用系统配置的 DNS 服务器。")
                    .font(regular(11.0))
                    .color(p.on_surface_variant),
            );
        }
    });
}

// ===========================================================================
// 本地数据与权限
// ===========================================================================

fn storage_card(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette, width: f32) {
    let inner = (width - 40.0).max(200.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(inner);
        ui.spacing_mut().item_spacing.y = 4.0;
        card_header(
            ui,
            p,
            icons::DEVICES,
            Tone::Secondary,
            "本地数据与权限",
            "配置与日志均保存在当前用户目录，不会上传到任何服务器",
        );

        // 路径块
        components::inset_frame(p).show(ui, |ui| {
            ui.set_width((inner - 28.0).max(100.0));
            ui.spacing_mut().item_spacing.y = 4.0;
            path_row(ui, p, "配置文件", &app.paths.config_file.display().to_string());
            path_row(ui, p, "日志目录", &app.paths.log_dir.display().to_string());
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            if components::button(ui, p, "打开配置目录", Some(icons::OPEN_IN_NEW), BtnKind::Tonal, true).clicked() {
                let _ = std::fs::create_dir_all(&app.paths.config_dir);
                if let Err(err) = crate::platform::system::open_folder(&app.paths.config_dir) {
                    app.toast_now(err.user_message(), Tone::Error);
                }
            }
            if components::button(ui, p, "打开日志目录", Some(icons::OPEN_IN_NEW), BtnKind::Tonal, true).clicked() {
                let _ = std::fs::create_dir_all(&app.paths.log_dir);
                if let Err(err) = crate::platform::system::open_folder(&app.paths.log_dir) {
                    app.toast_now(err.user_message(), Tone::Error);
                }
            }
        });

        ui.add_space(14.0);
        // 保存状态
        ui.horizontal(|ui| {
            let (label, tone) = if let Some(since) = app.pending_save_age() {
                (format!("有更改待保存（{:.1} 秒后自动写入）", 0.65 - since.min(0.65)), Tone::Warning)
            } else {
                match &app.saved_clock {
                    Some(clock) => (format!("配置已保存 · 最近保存 {clock}"), Tone::Success),
                    None => ("配置已加载 · 修改后自动保存".to_string(), Tone::Neutral),
                }
            };
            components::status_pill(ui, p, &label, tone);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if components::button(ui, p, "立即保存", Some(icons::CLEANING), BtnKind::Text, true).clicked() {
                    app.save_config_now();
                    app.toast_now("配置已保存到磁盘", Tone::Success);
                }
            });
        });

        ui.add_space(12.0);
        components::divider(ui, p);
        ui.add_space(10.0);

        // 权限
        ui.horizontal(|ui| {
            components::icon_tile(
                ui,
                if app.admin { icons::ADMIN } else { icons::LOCK },
                36.0,
                if app.admin { p.success_container } else { p.warning_container },
                if app.admin { p.on_success_container } else { p.on_warning_container },
            );
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    egui::RichText::new(if app.admin { "管理员权限" } else { "标准权限" })
                        .font(bold(13.5))
                        .color(p.on_surface),
                );
                ui.label(
                    egui::RichText::new(if app.admin {
                        "可以启用或禁用网络接口。"
                    } else {
                        "查看不受影响；启用/禁用接口需要管理员权限。"
                    })
                    .font(regular(11.5))
                    .color(p.on_surface_variant),
                );
            });
            if !app.admin {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if components::button(ui, p, "以管理员身份重启", Some(icons::ADMIN), BtnKind::Tonal, true).clicked() {
                        app.promote_admin();
                    }
                });
            }
        });

        ui.add_space(14.0);
        components::divider(ui, p);
        ui.add_space(10.0);

        // 重置
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("恢复默认设置")
                        .font(bold(13.0))
                        .color(p.on_surface),
                );
                ui.label(
                    egui::RichText::new("主题、采样、刷新与诊断参数恢复初始值，不影响系统网络配置")
                        .font(regular(11.5))
                        .color(alpha(p.on_surface_variant, 0.9)),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if components::button(ui, p, "恢复默认设置", Some(icons::RESTART), BtnKind::DangerTonal, true).clicked() {
                    app.reset_config();
                }
            });
        });

        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!(
                "NetPilot v{} · 配置在每次修改后约 0.65 秒自动落盘 · 当前时间 {}",
                env!("CARGO_PKG_VERSION"),
                format_clock_now()
            ))
            .font(regular(10.5))
            .color(alpha(p.on_surface_variant, 0.75)),
        );
    });
}

fn path_row(ui: &mut Ui, p: &Palette, label: &str, path: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(regular(11.0))
            .color(alpha(p.on_surface_variant, 0.85)),
    );
    let width = ui.available_width();
    let text = elide(ui.painter(), path, mono(11.5), p.on_surface, width);
    ui.add(
        egui::Label::new(egui::RichText::new(text).font(mono(11.5)).color(p.on_surface)),
    )
    .on_hover_text(path);
}

