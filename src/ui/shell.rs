//! 应用外壳：Material 3 导航栏（Navigation Rail）、顶部应用栏、Toast 与确认对话框。

use super::components::{self, BtnKind, Tone};
use super::icons;
use super::theme::{alpha, blend, bold, icon_font, regular, Palette};
use crate::app::{ConfirmAction, DiagTab, NetPilotApp};
use crate::domain::Page;
use egui::{
    pos2, vec2, Align, Align2, Area, Color32, CornerRadius, CursorIcon, Frame, Id, Key, Layout,
    Margin, Order, Sense, Stroke, Ui,
};

struct NavItem {
    page: Page,
    label: &'static str,
    icon: &'static str,
}

const NAV_ITEMS: [NavItem; 8] = [
    NavItem { page: Page::Dashboard, label: "总览", icon: icons::DASHBOARD },
    NavItem { page: Page::Connections, label: "连接", icon: icons::LAN },
    NavItem { page: Page::Traffic, label: "流量", icon: icons::MONITOR_HEART },
    NavItem { page: Page::Interfaces, label: "接口", icon: icons::SETTINGS_ETHERNET },
    NavItem { page: Page::Ipv4Config, label: "IPv4", icon: icons::TUNE },
    NavItem { page: Page::DnsRoutes, label: "DNS 路由", icon: icons::PUBLIC },
    NavItem { page: Page::Diagnostics, label: "诊断", icon: icons::NETWORK_CHECK },
    NavItem { page: Page::Settings, label: "设置", icon: icons::SETTINGS },
];

/// 页面标题与副标题（显示在顶部应用栏）。
pub fn page_meta(page: Page) -> (&'static str, &'static str) {
    match page {
        Page::Dashboard => ("总览", "实时掌握本机网络状态与关键指标"),
        Page::Connections => ("连接与端口", "查看当前活动的 TCP / UDP 连接与监听端口"),
        Page::Traffic => ("流量监控", "按接口实时采样网络吞吐，观察速率变化"),
        Page::Interfaces => ("网络接口", "查看适配器 IP 配置，启用或禁用网络接口"),
        Page::Ipv4Config => (
            "IPv4 配置",
            "管理接口的静态 IP、子网掩码、默认网关与 DNS，支持配置档案持久化",
        ),
        Page::DnsRoutes => ("DNS 与路由", "解析域名记录、刷新缓存，并检查本机路由表"),
        Page::Diagnostics => ("连通性诊断", "使用 Ping 与 Traceroute 定位连通性与路径"),
        Page::Settings => ("设置", "外观、采样、诊断偏好与本地数据"),
    }
}

/// 左侧导航栏。
pub fn nav_rail(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    let rail_rect = ui.max_rect();
    // 右侧分隔线
    ui.painter().vline(
        rail_rect.right() - 0.5,
        rail_rect.y_range(),
        Stroke::new(1.0_f32, alpha(p.outline_variant, 0.55)),
    );

    ui.add_space(18.0);
    ui.vertical_centered(|ui| {
        // 品牌标识
        let (rect, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 32.0, alpha(p.primary, 0.10));
        ui.painter().rect_filled(rect, CornerRadius::same(17), p.primary);
        let galley = ui
            .painter()
            .layout_no_wrap(icons::LOGO.to_string(), icon_font(30.0), p.on_primary);
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, p.on_primary);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("NetPilot")
                .font(bold(11.5))
                .color(p.on_surface),
        );
    });
    ui.add_space(16.0);

    for item in &NAV_ITEMS {
        let selected = app.page == item.page;
        let (rect, resp) = ui.allocate_exact_size(vec2(80.0, 62.0), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let hovered = resp.hovered();

        let pill_rect = egui::Rect::from_center_size(
            pos2(rect.center().x, rect.top() + 21.0),
            vec2(56.0, 32.0),
        );
        let painter = ui.painter();
        if selected {
            painter.rect_filled(pill_rect, CornerRadius::same(16), p.primary_container);
        } else if hovered {
            painter.rect_filled(
                pill_rect,
                CornerRadius::same(16),
                blend(Color32::TRANSPARENT, p.on_surface, 0.08),
            );
        }
        let icon_color = if selected {
            p.on_primary_container
        } else {
            p.on_surface_variant
        };
        let icon_galley =
            painter.layout_no_wrap(item.icon.to_string(), icon_font(23.0), icon_color);
        painter.galley(
            pos2(
                pill_rect.center().x - icon_galley.size().x / 2.0,
                pill_rect.center().y - icon_galley.size().y / 2.0,
            ),
            icon_galley,
            icon_color,
        );
        let label_color = if selected { p.on_surface } else { p.on_surface_variant };
        let label_font = if selected { bold(11.5) } else { regular(11.5) };
        let label_galley = painter.layout_no_wrap(item.label.to_string(), label_font, label_color);
        painter.galley(
            pos2(
                rect.center().x - label_galley.size().x / 2.0,
                rect.top() + 42.0,
            ),
            label_galley,
            label_color,
        );
        if selected {
            painter.circle_filled(pos2(rect.center().x, rect.bottom() - 2.0), 2.0, p.primary);
        }

        if resp.clicked() {
            app.set_page(item.page);
        }
        ui.add_space(4.0);
    }

    // 底部版本信息
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        ui.add_space(14.0);
        ui.label(
            egui::RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                .font(regular(10.5))
                .color(alpha(p.on_surface_variant, 0.8)),
        );
        ui.add_space(2.0);
        let (dot_rect, _) = ui.allocate_exact_size(vec2(64.0, 16.0), Sense::hover());
        let text = "实时采集中";
        let g = ui
            .painter()
            .layout_no_wrap(text.to_string(), regular(10.0), alpha(p.on_surface_variant, 0.85));
        let total = 10.0 + g.size().x;
        let x = dot_rect.center().x - total / 2.0;
        ui.painter().circle_filled(pos2(x + 4.0, dot_rect.center().y), 3.0, p.success);
        ui.painter().galley(
            pos2(x + 10.0, dot_rect.center().y - g.size().y / 2.0),
            g.clone(),
            p.on_surface_variant,
        );
    });
}

/// 顶部应用栏：页面标题、副标题 + 自动刷新状态 / 权限胶囊 / 主题切换。
pub fn top_bar(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    let (title, subtitle) = page_meta(app.page);
    ui.allocate_ui_with_layout(
        ui.available_size(),
        Layout::left_to_right(Align::Center),
        |ui| {
            // 标题区
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    egui::RichText::new(title)
                        .font(bold(24.0))
                        .color(p.on_surface),
                );
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(regular(12.5))
                        .color(p.on_surface_variant),
                );
            });

            // 右侧操作区（从右向左排列）
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;

                // 主题切换
                let (theme_icon, theme_tip) = if app.theme.is_dark() {
                    (icons::LIGHT_MODE, "切换到浅色主题")
                } else {
                    (icons::DARK_MODE, "切换到深色主题")
                };
                if components::icon_button(ui, p, theme_icon, false, true)
                    .on_hover_text(theme_tip)
                    .clicked()
                {
                    app.toggle_theme();
                }

                // 权限胶囊
                if app.admin {
                    components::action_pill(
                        ui,
                        p,
                        "管理员权限",
                        Some(icons::ADMIN),
                        p.success_container,
                        p.on_success_container,
                        false,
                    )
                    .on_hover_text("已具备启用/禁用网络接口的权限");
                } else {
                    let resp = components::action_pill(
                        ui,
                        p,
                        "标准权限 · 提权",
                        Some(icons::LOCK),
                        p.warning_container,
                        p.on_warning_container,
                        true,
                    )
                    .on_hover_text("点击后通过 UAC 以管理员身份重新启动，以启用/禁用网络接口");
                    if resp.clicked() {
                        app.promote_admin();
                    }
                }

                // 刷新策略胶囊
                let (refresh_label, refresh_icon) = if app.cfg.auto_refresh {
                    (
                        format!("自动刷新 · {}s", app.cfg.refresh_interval_secs),
                        icons::SYNC,
                    )
                } else {
                    ("手动刷新".to_string(), icons::REFRESH)
                };
                components::action_pill(
                    ui,
                    p,
                    &refresh_label,
                    Some(refresh_icon),
                    p.surface_container_low,
                    p.on_surface_variant,
                    false,
                )
                .on_hover_text("可在“设置”中调整刷新策略");
            });
        },
    );
}

/// 顶层浮层：Snackbar 与确认对话框。
pub fn overlays(ctx: &egui::Context, app: &mut NetPilotApp, p: &Palette) {
    // ---------- Toast ----------
    if let Some(toast) = app.toast.clone() {
        let remaining = 5.0 - toast.created.elapsed().as_secs_f32();
        let alpha_mul = (remaining / 0.35).clamp(0.0, 1.0);
        let icon = match toast.tone {
            Tone::Success => icons::CHECK_CIRCLE,
            Tone::Error => icons::ERROR,
            Tone::Warning => icons::WARNING,
            _ => icons::INFO,
        };
        let accent = match toast.tone {
            Tone::Success => p.success,
            Tone::Error => p.error,
            Tone::Warning => p.warning,
            _ => p.primary,
        };
        let bg = alpha(p.inverse_surface, alpha_mul);
        let fg = alpha(p.inverse_on_surface, alpha_mul);
        Area::new(Id::new("netpilot_toast"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_BOTTOM, [0.0, -22.0])
            .interactable(false)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(bg)
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::symmetric(18, 12))
                    .stroke(Stroke::new(1.0_f32, alpha(p.outline_variant, 0.25 * alpha_mul)))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 6],
                        blur: 22,
                        spread: 0,
                        color: alpha(Color32::BLACK, 0.22 * alpha_mul),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                            let g = ui
                                .painter()
                                .layout_no_wrap(icon.to_string(), icon_font(20.0), accent);
                            ui.painter().galley(
                                pos2(r.left(), r.center().y - g.size().y / 2.0),
                                g,
                                accent,
                            );
                            ui.label(
                                egui::RichText::new(&toast.message)
                                    .font(regular(13.5))
                                    .color(fg),
                            );
                        });
                    });
            });
    }

    // ---------- 确认对话框（接口启停 / IPv4 应用 / 恢复 DHCP / 删除档案） ----------
    let Some(action) = app.confirm.clone() else {
        return;
    };
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        app.dismiss_dialog();
        return;
    }
    let spec = build_dialog_spec(&action);

    // 半透明遮罩（Middle 层，拦截底层点击）
    let screen = ctx.screen_rect();
    Area::new(Id::new("netpilot_dialog_scrim"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, alpha(Color32::BLACK, 0.36));
        });

    let mut decision: Option<bool> = None; // Some(true)=确认, Some(false)=取消
    Area::new(Id::new("netpilot_confirm_dialog"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            Frame::new()
                .fill(p.surface_container_high)
                .corner_radius(CornerRadius::same(28))
                .inner_margin(Margin::same(24))
                .stroke(Stroke::new(1.0_f32, alpha(p.outline_variant, 0.7)))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 10],
                    blur: 36,
                    spread: 0,
                    color: alpha(Color32::BLACK, 0.30),
                })
                .show(ui, |ui| {
                    ui.set_width(spec.width);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let (bg, fg) = spec.tone.colors(p);

                    // 标题行
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(52.0, 52.0), Sense::hover());
                        components::paint_icon_tile(ui.painter(), r, spec.icon, bg, fg);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(
                                egui::RichText::new(&spec.title)
                                    .font(bold(20.0))
                                    .color(p.on_surface),
                            );
                            ui.label(
                                egui::RichText::new(&spec.subtitle)
                                    .font(regular(12.5))
                                    .color(p.on_surface_variant),
                            );
                        });
                    });
                    ui.add_space(14.0);
                    components::paragraph(ui, &spec.body, regular(13.5), p.on_surface_variant);
                    ui.add_space(12.0);

                    // 警示块（长文本自动换行）
                    if let Some(warning) = &spec.warning {
                        let warn_tone = if spec.tone == Tone::Error {
                            Tone::Error
                        } else {
                            Tone::Warning
                        };
                        let (warn_bg, warn_fg) = warn_tone.colors(p);
                        Frame::new()
                            .fill(warn_bg)
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_width(spec.width - 24.0);
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                                    let g = ui.painter().layout_no_wrap(
                                        icons::WARNING.to_string(),
                                        icon_font(18.0),
                                        warn_fg,
                                    );
                                    ui.painter().galley(pos2(r.left(), r.top() + 1.0), g, warn_fg);
                                    let text_w = (spec.width - 24.0 - 28.0).max(120.0);
                                    ui.allocate_ui_with_layout(
                                        vec2(text_w, 20.0),
                                        Layout::top_down(Align::LEFT),
                                        |ui| {
                                            ui.set_width(text_w);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(warning)
                                                        .font(regular(12.5))
                                                        .color(warn_fg),
                                                )
                                                .wrap(),
                                            );
                                        },
                                    );
                                });
                            });
                        ui.add_space(12.0);
                    }

                    // 配置明细（键值对）
                    if !spec.details.is_empty() {
                        components::inset_frame(p).show(ui, |ui| {
                            let inner = (spec.width - 28.0).max(160.0);
                            ui.set_width(inner);
                            ui.spacing_mut().item_spacing.y = 5.0;
                            for (label, value) in &spec.details {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(86.0, 20.0), Sense::hover());
                                    ui.painter().text(
                                        pos2(r.left(), r.top() + 1.0),
                                        Align2::LEFT_TOP,
                                        label,
                                        regular(12.0),
                                        alpha(p.on_surface_variant, 0.9),
                                    );
                                    let value_w = inner - 86.0;
                                    ui.allocate_ui_with_layout(
                                        vec2(value_w, 20.0),
                                        Layout::top_down(Align::LEFT),
                                        |ui| {
                                            ui.set_width(value_w);
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(value)
                                                        .font(regular(12.5))
                                                        .color(p.on_surface),
                                                )
                                                .wrap(),
                                            );
                                        },
                                    );
                                });
                            }
                        });
                        ui.add_space(12.0);
                    }

                    if let Some(meta) = &spec.meta {
                        ui.label(
                            egui::RichText::new(meta)
                                .font(regular(12.0))
                                .color(alpha(p.on_surface_variant, 0.9)),
                        );
                        ui.add_space(6.0);
                    }
                    ui.add_space(14.0);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if components::button(ui, p, &spec.confirm_label, None, spec.confirm_kind, true)
                            .clicked()
                        {
                            decision = Some(true);
                        }
                        if components::button(ui, p, "取消", None, BtnKind::Outlined, true).clicked()
                        {
                            decision = Some(false);
                        }
                    });
                });
        });

    match decision {
        Some(true) => app.confirm_action(ctx),
        Some(false) => app.dismiss_dialog(),
        None => {}
    }
}

/// 确认对话框的展示规格，由 [`ConfirmAction`] 映射得到。
struct DialogSpec {
    tone: Tone,
    icon: &'static str,
    title: String,
    subtitle: String,
    body: String,
    warning: Option<String>,
    details: Vec<(String, String)>,
    meta: Option<String>,
    confirm_label: String,
    confirm_kind: BtnKind,
    width: f32,
}

fn build_dialog_spec(action: &ConfirmAction) -> DialogSpec {
    match action {
        ConfirmAction::ToggleInterface { iface, enable } => {
            let enable = *enable;
            DialogSpec {
                tone: if enable { Tone::Primary } else { Tone::Error },
                icon: if enable { icons::POWER } else { icons::BLOCK },
                title: if enable { "启用网络接口？" } else { "禁用网络接口？" }.to_string(),
                subtitle: format!(
                    "{} · {} · 当前{}",
                    iface.name,
                    iface.kind.label(),
                    iface.status.label()
                ),
                body: if enable {
                    format!(
                        "将启用接口“{}”。启用后系统会重新获取 IP 地址并恢复网络连接，期间可能出现短暂中断。",
                        iface.name
                    )
                } else {
                    format!(
                        "将禁用接口“{}”。该接口上的所有网络连接会立即中断，依赖它的程序将暂时离线。",
                        iface.name
                    )
                },
                warning: if enable {
                    None
                } else {
                    Some("若你正通过远程桌面连接本机，禁用接口可能导致会话断开。".to_string())
                },
                details: Vec::new(),
                meta: Some(format!("接口：{}", iface.description)),
                confirm_label: if enable { "确认启用" } else { "确认禁用" }.to_string(),
                confirm_kind: if enable { BtnKind::Filled } else { BtnKind::Danger },
                width: 448.0,
            }
        }
        ConfirmAction::ApplyIpv4 { interface, config } => {
            let gateway = config
                .gateway
                .map(|g| g.to_string())
                .unwrap_or_else(|| "不配置默认网关".to_string());
            let dns = if config.dns_servers.is_empty() {
                "自动获取（DHCP）".to_string()
            } else {
                config
                    .dns_servers
                    .iter()
                    .map(|d| d.to_string())
                    .collect::<Vec<_>>()
                    .join("、")
            };
            DialogSpec {
                tone: Tone::Primary,
                icon: icons::TUNE,
                title: "应用静态 IPv4 配置？".to_string(),
                subtitle: format!("目标接口：{interface}"),
                body: "将把以下静态配置写入该接口，替换当前的 IPv4 地址、默认网关与 DNS 设置。应用过程中网络会短暂中断。".to_string(),
                warning: Some(
                    "配置由 Windows 持久保存，重启后仍然生效；若你正通过远程桌面操作本机，连接可能短暂断开。".to_string(),
                ),
                details: vec![
                    (
                        "IP 地址".to_string(),
                        format!("{} / {}（/{}）", config.ip, config.mask, config.prefix_len),
                    ),
                    ("默认网关".to_string(), gateway),
                    ("DNS 服务器".to_string(), dns),
                ],
                meta: Some("写入方式：netsh interface ipv4（store=persistent）".to_string()),
                confirm_label: "确认应用".to_string(),
                confirm_kind: BtnKind::Filled,
                width: 460.0,
            }
        }
        ConfirmAction::ResetIpv4 {
            interface,
            description,
        } => DialogSpec {
            tone: Tone::Warning,
            icon: icons::RESTART,
            title: "恢复 DHCP 自动获取？".to_string(),
            subtitle: format!("目标接口：{interface}"),
            body: "将删除该接口上的静态 IPv4 地址、默认网关与静态 DNS，并恢复为 DHCP 自动获取。".to_string(),
            warning: Some(
                "当前网络连接会短暂中断；若接口暂时无法联系到 DHCP 服务器，可能短时间内没有可用的 IPv4 地址。".to_string(),
            ),
            details: Vec::new(),
            meta: Some(format!("接口：{description}")),
            confirm_label: "确认恢复".to_string(),
            confirm_kind: BtnKind::Danger,
            width: 460.0,
        },
        ConfirmAction::DeleteIpv4Profile { name, summary } => DialogSpec {
            tone: Tone::Error,
            icon: icons::DELETE_SWEEP,
            title: "删除配置档案？".to_string(),
            subtitle: format!("档案：{name}"),
            body: "将从本机的 ipv4_profiles.toml 中永久删除该配置档案，删除后无法恢复。".to_string(),
            warning: Some("仅删除保存的配置模板，不会修改当前接口在 Windows 中的生效配置。".to_string()),
            details: vec![("配置摘要".to_string(), summary.clone())],
            meta: None,
            confirm_label: "确认删除".to_string(),
            confirm_kind: BtnKind::Danger,
            width: 460.0,
        },
    }
}

/// 占位：保留给页面跳转诊断 Tab 的辅助函数。
pub fn open_diag_tab(app: &mut NetPilotApp, tab: DiagTab) {
    app.diag_tab = tab;
    app.set_page(Page::Diagnostics);
}
