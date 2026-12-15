//! 网络接口页：适配器配置卡片与启用/禁用操作。
//!
//! 页面只负责展示与发起确认；真正的提权校验、二次确认和 netsh 调用
//! 由应用状态机与平台层完成。

use crate::app::NetPilotApp;
use crate::domain::format::format_link_speed;
use crate::domain::{IfaceKind, IfaceStatus, InterfaceInfo};
use crate::ui::components::{self, card_frame, elide, BtnKind, Tone};
use crate::ui::icons;
use crate::ui::theme::{alpha, bold, mono, regular, Palette};
use egui::{pos2, vec2, Align, Align2, Layout, Sense, Ui};

fn kind_icon(kind: IfaceKind) -> &'static str {
    match kind {
        IfaceKind::Wifi => icons::WIFI,
        IfaceKind::Ethernet => icons::CABLE,
        IfaceKind::Tunnel => icons::VPN_KEY,
        IfaceKind::Loopback => icons::SYNC,
        IfaceKind::Other => icons::ROUTER,
    }
}

fn status_tone(status: IfaceStatus) -> Tone {
    match status {
        IfaceStatus::Up => Tone::Success,
        IfaceStatus::Disconnected => Tone::Warning,
        IfaceStatus::Disabled => Tone::Error,
    }
}

pub fn show(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    let list = app.interfaces.clone();
    let up = list.iter().filter(|i| i.is_up()).count();
    let total = list.len();
    let admin = app.admin;
    let clock = app.if_updated_clock.clone().unwrap_or_else(|| "—".to_string());
    let auto = app.cfg.auto_refresh;
    let interval = app.cfg.refresh_interval_secs;

    components::page_scroll(ui, "interfaces_scroll", |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;

        // 权限提示横幅
        if admin {
            components::banner(
                ui,
                p,
                Tone::Success,
                icons::ADMIN,
                "管理员权限已就绪：可启用或禁用网络接口，变更会立即生效。",
                None,
            );
        } else {
            if let Some(resp) = components::banner(
                ui,
                p,
                Tone::Warning,
                icons::LOCK,
                "当前为标准权限：可查看全部接口配置；启用或禁用接口需要管理员权限。",
                Some("以管理员身份重启"),
            ) {
                if resp.clicked() {
                    app.promote_admin();
                }
            }
        }

        if let Some(err) = app.if_error.clone() {
            if let Some(resp) = components::banner(
                ui,
                p,
                Tone::Error,
                icons::ERROR,
                &format!("读取网络接口失败：{err}"),
                Some("重试"),
            ) {
                if resp.clicked() {
                    app.refresh_interfaces(true);
                }
            }
        }

        // 工具栏
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("{total} 个适配器"))
                    .font(bold(14.0))
                    .color(p.on_surface),
            );
            ui.label(
                egui::RichText::new(format!("{up} 个已连接"))
                    .font(regular(12.5))
                    .color(p.on_surface_variant),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if components::icon_button(ui, p, icons::REFRESH, false, true)
                    .on_hover_text("立即刷新网络接口与 IP 配置")
                    .clicked()
                {
                    app.refresh_interfaces(true);
                }
                if components::button(ui, p, "IPv4 配置", Some(icons::TUNE), BtnKind::Tonal, true)
                    .on_hover_text("管理该接口的静态 IP、子网掩码、默认网关与 DNS")
                    .clicked()
                {
                    app.set_page(crate::domain::Page::Ipv4Config);
                }
                let refresh_text = if auto {
                    format!("每 {interval} 秒自动刷新 · 更新于 {clock}")
                } else {
                    format!("手动刷新 · 更新于 {clock}")
                };
                ui.label(
                    egui::RichText::new(refresh_text)
                        .font(regular(11.5))
                        .color(alpha(p.on_surface_variant, 0.9)),
                );
            });
        });

        if list.is_empty() {
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                components::empty_state(ui, p, icons::SETTINGS_ETHERNET, "未发现非回环网络接口", "请检查网络适配器驱动，或点击刷新重试", 240.0);
            });
            return;
        }

        let gap = 16.0;
        let avail = ui.available_width();
        let cols = if avail >= 860.0 { 2 } else { 1 };
        let col_w = ((avail - gap * (cols - 1) as f32) / cols as f32).floor();

        for chunk in list.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for iface in chunk {
                    ui.allocate_ui_with_layout(
                        vec2(col_w, 10.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(col_w);
                            let action = interface_card(ui, p, iface, col_w, admin);
                            if let Some(enable) = action {
                                app.request_toggle_interface(iface.clone(), enable);
                            }
                        },
                    );
                }
            });
        }

        ui.add_space(2.0);
        ui.label(
            egui::RichText::new("提示：禁用接口会立即中断该适配器上的所有连接；重新启用后由系统重新获取 IP 地址。")
                .font(regular(11.0))
                .color(alpha(p.on_surface_variant, 0.8)),
        );
    });
}

/// 绘制一张接口卡片；若用户点击了操作按钮，返回 `Some(enable)`。
fn interface_card(
    ui: &mut Ui,
    p: &Palette,
    iface: &InterfaceInfo,
    width: f32,
    admin: bool,
) -> Option<bool> {
    let mut action = None;
    let is_up = iface.is_up();
    let tone = status_tone(iface.status);

    card_frame(p).show(ui, |ui| {
        let inner_w = (width - 40.0).max(100.0);
        ui.set_width(inner_w);
        ui.spacing_mut().item_spacing.y = 4.0;

        // ---------- 头部 ----------
        ui.horizontal(|ui| {
            let (tile_bg, tile_fg) = match iface.status {
                IfaceStatus::Up => (p.primary_container, p.on_primary_container),
                IfaceStatus::Disconnected => (p.surface_container_high, p.on_surface_variant),
                IfaceStatus::Disabled => (p.error_container, p.on_error_container),
            };
            components::icon_tile(ui, kind_icon(iface.kind), 44.0, tile_bg, tile_fg);
            ui.add_space(2.0);

            // 名称与描述（限制宽度，避免挤掉状态胶囊）
            let right_reserved = 96.0;
            let text_w = (inner_w - 44.0 - right_reserved - 16.0).max(80.0);
            ui.allocate_ui_with_layout(
                vec2(text_w, 48.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(text_w, 22.0), Sense::hover());
                    components::paint_cell(
                        ui.painter(),
                        rect,
                        ui.clip_rect(),
                        &elide(ui.painter(), &iface.name, bold(16.0), p.on_surface, text_w),
                        bold(16.0),
                        p.on_surface,
                        Align::LEFT,
                    );
                    let sub = format!("{} · {}", iface.kind.label(), iface.description);
                    let (rect, _) = ui.allocate_exact_size(vec2(text_w, 18.0), Sense::hover());
                    components::paint_cell(
                        ui.painter(),
                        rect,
                        ui.clip_rect(),
                        &elide(ui.painter(), &sub, regular(11.5), p.on_surface_variant, text_w),
                        regular(11.5),
                        p.on_surface_variant,
                        Align::LEFT,
                    );
                },
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                components::status_pill(ui, p, iface.status.label(), tone);
            });
        });

        ui.add_space(8.0);
        components::divider(ui, p);
        ui.add_space(6.0);

        // ---------- 配置字段 ----------
        ui.spacing_mut().item_spacing.y = 5.0;
        let dim_style = !is_up;

        info_row(ui, p, "IPv4 地址", &join_or_dash(&iface.ipv4), true, false);
        info_row(ui, p, "IPv6 地址", &join_or_dash(&iface.ipv6), true, dim_style);
        info_row(ui, p, "默认网关", &join_or_dash(&iface.gateways), true, iface.gateways.is_empty());
        info_row(ui, p, "DNS 服务器", &join_or_dash(&iface.dns_servers), true, iface.dns_servers.is_empty());
        info_row(ui, p, "MAC 地址", &iface.mac, true, iface.mac == "—");

        let link = if iface.link_speed_bps > 0 {
            format!("{} · MTU {}", format_link_speed(iface.link_speed_bps), iface.mtu)
        } else {
            format!("— · MTU {}", iface.mtu)
        };
        info_row(ui, p, "链路 / MTU", &link, false, false);

        ui.add_space(8.0);
        components::divider(ui, p);
        ui.add_space(6.0);

        // ---------- 底部操作 ----------
        let enable_action = iface.status == IfaceStatus::Disabled;
        let (label, icon, kind) = if enable_action {
            ("启用接口", icons::POWER, BtnKind::Tonal)
        } else {
            ("禁用接口", icons::BLOCK, BtnKind::DangerTonal)
        };
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("接口索引 {}", iface.if_index))
                    .font(regular(11.0))
                    .color(alpha(p.on_surface_variant, 0.8)),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let shown_icon = if admin { icon } else { icons::LOCK };
                let resp = components::button(ui, p, label, Some(shown_icon), kind, admin);
                let resp = if admin {
                    resp.on_hover_text(if enable_action {
                        "启用后系统将重新获取 IP 地址并恢复网络连接"
                    } else {
                        "禁用后该接口上的所有网络连接会立即中断"
                    })
                } else {
                    resp.on_hover_text("需要管理员权限：请点击顶部栏的“标准权限 · 提权”")
                };
                if resp.clicked() {
                    action = Some(enable_action);
                }
            });
        });
    });

    action
}

fn join_or_dash(items: &[String]) -> String {
    if items.is_empty() {
        "—".to_string()
    } else {
        items.join("  ·  ")
    }
}

fn info_row(ui: &mut Ui, p: &Palette, label: &str, value: &str, mono_value: bool, dim: bool) {
    let value_w = (ui.available_width() - 86.0).max(80.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (rect, _) = ui.allocate_exact_size(vec2(86.0, 22.0), Sense::hover());
        ui.painter().text(
            pos2(rect.left(), rect.top() + 1.0),
            Align2::LEFT_TOP,
            label,
            regular(12.0),
            alpha(p.on_surface_variant, 0.9),
        );
        let font = if mono_value { mono(12.0) } else { regular(12.5) };
        let color = if dim {
            alpha(p.on_surface_variant, 0.6)
        } else {
            p.on_surface
        };
        ui.allocate_ui_with_layout(
            vec2(value_w, 22.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(value_w);
                ui.add(
                    egui::Label::new(egui::RichText::new(value).font(font).color(color)).wrap(),
                );
            },
        );
    });
}

