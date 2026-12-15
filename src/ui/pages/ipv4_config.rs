//! IPv4 配置页：读取当前配置、编辑静态草稿、校验、保存 / 更新 / 删除配置档案，
//! 以及经确认后把配置应用到接口或恢复 DHCP。
//!
//! 页面本身不直接调用 Windows API：所有读写都通过 [`NetPilotApp`] 的方法进入服务层 / 平台层，
//! 这样后续扩展 IPv6 或增加更多配置项时只需复用同一套“草稿 → 校验 → 档案 / 应用”流程。

use crate::app::NetPilotApp;
use crate::domain::ipv4::{
    parse_subnet_mask, Ipv4Field, Ipv4InterfaceConfig, Ipv4Mode, Ipv4Profile,
};
use crate::domain::{IfaceKind, IfaceStatus, ValidatedIpv4Config};
use crate::services::Ipv4JobKind;
use crate::ui::components::{self, card_frame, card_frame_pad, elide, BtnKind, Tone};
use crate::ui::icons;
use crate::ui::theme::{alpha, bold, icon_font, mono, regular, Palette};
use egui::{
    pos2, vec2, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Sense, Spinner,
    Ui,
};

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

fn mode_tone(mode: Ipv4Mode) -> Tone {
    match mode {
        Ipv4Mode::Dhcp => Tone::Primary,
        Ipv4Mode::Static => Tone::Secondary,
        Ipv4Mode::Unknown => Tone::Neutral,
    }
}

fn mode_hint(mode: Ipv4Mode) -> &'static str {
    match mode {
        Ipv4Mode::Dhcp => "地址与 DNS 由 DHCP 服务器自动下发",
        Ipv4Mode::Static => "地址与 DNS 为手工指定的静态配置",
        Ipv4Mode::Unknown => "未检测到 IPv4 配置，或接口当前未启用 IPv4",
    }
}

pub fn show(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    let interfaces = app.ipv4.interfaces.clone();
    let admin = app.admin;
    let job = app.ipv4.job;
    let updated_clock = app
        .ipv4
        .updated_clock
        .clone()
        .unwrap_or_else(|| "—".to_string());

    components::page_scroll(ui, "ipv4_config_scroll", |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;

        // ================= 目标接口选择 =================
        card_frame_pad(p, 16).show(ui, |ui| {
            let inner = ui.available_width();
            ui.set_width(inner);
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                components::icon_tile(ui, icons::TUNE, 36.0, p.primary_container, p.on_primary_container);
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        egui::RichText::new("目标网络接口")
                            .font(bold(14.5))
                            .color(p.on_surface),
                    );
                    ui.label(
                        egui::RichText::new("选择要查看或修改 IPv4 配置的适配器；当前配置每轮自动刷新时同步读取")
                            .font(regular(11.5))
                            .color(alpha(p.on_surface_variant, 0.9)),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let tip = if app.ipv4.job.is_some() {
                        "IPv4 配置任务执行中，完成后再刷新"
                    } else {
                        "重新读取系统当前的 IPv4 配置"
                    };
                    if components::icon_button(ui, p, icons::REFRESH, false, job.is_none())
                        .on_hover_text(tip)
                        .clicked()
                    {
                        app.refresh_ipv4(true);
                    }
                    ui.label(
                        egui::RichText::new(format!("更新于 {updated_clock}"))
                            .font(regular(11.5))
                            .color(alpha(p.on_surface_variant, 0.9)),
                    );
                });
            });
            ui.add_space(6.0);
            if interfaces.is_empty() {
                ui.label(
                    egui::RichText::new("未读取到可配置的网络接口，请检查适配器状态后点击右上角刷新。")
                        .font(regular(12.5))
                        .color(p.error),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                    for iface in &interfaces {
                        let selected = app.ipv4.selected.as_deref() == Some(iface.name.as_str());
                        if components::filter_chip(
                            ui,
                            p,
                            &iface.name,
                            Some(kind_icon(iface.kind)),
                            None,
                            selected,
                        )
                        .clicked()
                            && !selected
                        {
                            app.select_ipv4_interface(iface.name.clone());
                        }
                    }
                });
            }
        });

        // ================= 提示横幅 =================
        let load_warnings = app.ipv4.profiles.load_warnings.clone();
        if !load_warnings.is_empty() {
            let body = load_warnings.join("\n");
            notice_box(
                ui,
                p,
                Tone::Warning,
                icons::WARNING,
                &format!("配置档案加载告警（{} 条）", load_warnings.len()),
                &body,
                None,
            );
        }
        if let Some(err) = app.ipv4.error.clone() {
            if let Some(resp) = notice_box(
                ui,
                p,
                Tone::Error,
                icons::ERROR,
                "读取 IPv4 配置失败",
                &err,
                Some("重试读取"),
            ) {
                if resp.clicked() {
                    app.refresh_ipv4(true);
                }
            }
        }
        if !admin {
            if let Some(resp) = components::banner(
                ui,
                p,
                Tone::Warning,
                icons::LOCK,
                "当前为标准权限：可编辑、校验并保存配置档案；应用静态配置或恢复 DHCP 需要管理员权限。",
                Some("以管理员身份重启"),
            ) {
                if resp.clicked() {
                    app.promote_admin();
                }
            }
        }
        if let Some(job) = job {
            let (bg, fg) = Tone::Primary.colors(p);
            Frame::new()
                .fill(bg)
                .corner_radius(CornerRadius::same(16))
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(Spinner::new().size(16.0).color(p.primary));
                        ui.label(
                            egui::RichText::new(format!(
                                "正在执行：{}，完成后会自动重新读取接口与 IPv4 配置…",
                                job.label()
                            ))
                            .font(regular(13.0))
                            .color(fg),
                        );
                    });
                });
        }

        if interfaces.is_empty() {
            card_frame(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                components::empty_state(
                    ui,
                    p,
                    icons::TUNE,
                    "暂无可配置的网络接口",
                    "请确认系统网络适配器可用，然后点击刷新重新读取",
                    220.0,
                );
            });
            return;
        }

        // 选择器点击后重新读取当前选中接口，保证同帧内容与选项一致
        let selected_iface = app.ipv4.selected_interface().cloned();
        let profiles = app.ipv4.profiles.profiles.clone();
        let profiles_clock = app.ipv4.profiles.last_saved_clock.clone();
        let profiles_path = app.paths.config_dir.clone();

        let avail = ui.available_width();
        let gap = 16.0;
        let stack = avail < 980.0;
        let left_w = ((avail - gap) * 0.39).clamp(380.0, 470.0).floor();
        let right_w = (avail - gap - left_w).max(420.0);

        if stack {
            current_config_card(app, ui, p, avail, selected_iface.as_ref(), admin, job);
            form_card(app, ui, p, avail, selected_iface.as_ref(), admin, job);
            profiles_card(
                app,
                ui,
                p,
                avail,
                &profiles,
                profiles_clock.as_deref(),
                &profiles_path,
                job,
            );
        } else {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    vec2(left_w, 10.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(left_w);
                        current_config_card(app, ui, p, left_w, selected_iface.as_ref(), admin, job);
                    },
                );
                ui.allocate_ui_with_layout(
                    vec2(right_w, 10.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(right_w);
                        ui.spacing_mut().item_spacing.y = 12.0;
                        form_card(app, ui, p, right_w, selected_iface.as_ref(), admin, job);
                        profiles_card(
                            app,
                            ui,
                            p,
                            right_w,
                            &profiles,
                            profiles_clock.as_deref(),
                            &profiles_path,
                            job,
                        );
                    },
                );
            });
        }
    });
}

// ===========================================================================
// 左栏：当前生效配置（读取）
// ===========================================================================

fn current_config_card(
    app: &mut NetPilotApp,
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    iface: Option<&Ipv4InterfaceConfig>,
    admin: bool,
    job: Option<Ipv4JobKind>,
) {
    card_frame(p).show(ui, |ui| {
        let inner = (width - 40.0).max(200.0);
        ui.set_width(inner);
        ui.spacing_mut().item_spacing.y = 0.0;

        let Some(iface) = iface else {
            components::empty_state(
                ui,
                p,
                icons::TUNE,
                "请选择一个网络接口",
                "选择后这里会显示该接口当前生效的 IPv4 配置",
                260.0,
            );
            return;
        };

        // 标题区
        ui.horizontal(|ui| {
            let (tile_bg, tile_fg) = match iface.status {
                IfaceStatus::Up => (p.primary_container, p.on_primary_container),
                IfaceStatus::Disconnected => (p.surface_container_high, p.on_surface_variant),
                IfaceStatus::Disabled => (p.error_container, p.on_error_container),
            };
            components::icon_tile(ui, kind_icon(iface.kind), 42.0, tile_bg, tile_fg);
            ui.add_space(2.0);
            let text_w = (inner - 42.0 - 100.0 - 16.0).max(100.0);
            ui.allocate_ui_with_layout(vec2(text_w, 46.0), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(text_w);
                ui.spacing_mut().item_spacing.y = 1.0;
                let (r, _) = ui.allocate_exact_size(vec2(text_w, 22.0), Sense::hover());
                components::paint_cell(
                    ui.painter(),
                    r,
                    ui.clip_rect(),
                    &elide(ui.painter(), &iface.name, bold(16.0), p.on_surface, text_w),
                    bold(16.0),
                    p.on_surface,
                    Align::LEFT,
                );
                let sub = format!("{} · {}", iface.kind.label(), iface.description);
                let (r, _) = ui.allocate_exact_size(vec2(text_w, 18.0), Sense::hover());
                components::paint_cell(
                    ui.painter(),
                    r,
                    ui.clip_rect(),
                    &elide(ui.painter(), &sub, regular(11.0), p.on_surface_variant, text_w),
                    regular(11.0),
                    p.on_surface_variant,
                    Align::LEFT,
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                components::status_pill(ui, p, iface.status.label(), status_tone(iface.status));
            });
        });
        ui.add_space(10.0);
        components::divider(ui, p);
        ui.add_space(10.0);

        // 获取方式 + 配置字段
        ui.spacing_mut().item_spacing.y = 7.0;
        info_row(
            ui,
            p,
            "获取方式",
            InfoValue::Mode(iface.mode),
            inner,
        );

        let ips: Vec<String> = iface
            .addresses
            .iter()
            .map(|a| format!("{} / {}  (/{})", a.ip, a.mask, a.prefix_len))
            .collect();
        let masks: Vec<String> = iface.addresses.iter().map(|a| a.mask.clone()).collect();
        info_row(
            ui,
            p,
            "IPv4 地址",
            if ips.is_empty() { InfoValue::Empty("未分配 IPv4 地址") } else { InfoValue::MonoList(&ips) },
            inner,
        );
        info_row(
            ui,
            p,
            "子网掩码",
            if masks.is_empty() { InfoValue::Empty("—") } else { InfoValue::MonoList(&masks) },
            inner,
        );
        info_row(
            ui,
            p,
            "默认网关",
            if iface.gateways.is_empty() { InfoValue::Empty("未配置默认网关") } else { InfoValue::MonoList(&iface.gateways) },
            inner,
        );
        info_row(
            ui,
            p,
            "DNS 服务器",
            if iface.dns_servers.is_empty() { InfoValue::Empty("未配置 DNS 服务器") } else { InfoValue::MonoList(&iface.dns_servers) },
            inner,
        );
        info_row(
            ui,
            p,
            "MAC 地址",
            InfoValue::Mono(&iface.mac),
            inner,
        );

        ui.add_space(8.0);
        Frame::new()
            .fill(p.surface_container_low)
            .corner_radius(CornerRadius::same(12))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width((inner - 24.0).max(100.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let g = ui.painter().layout_no_wrap(
                        icons::INFO.to_string(),
                        icon_font(15.0),
                        p.on_surface_variant,
                    );
                    let (r, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
                    ui.painter().galley(pos2(r.left(), r.center().y - g.size().y / 2.0), g, p.on_surface_variant);
                    let text_w = (inner - 24.0 - 22.0).max(80.0);
                    ui.allocate_ui_with_layout(vec2(text_w, 18.0), Layout::top_down(Align::LEFT), |ui| {
                        ui.set_width(text_w);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!(
                                    "{}。{}",
                                    mode_hint(iface.mode),
                                    if iface.is_static() {
                                        "可用“恢复 DHCP”删除静态配置。"
                                    } else {
                                        "如需固定地址，可在右侧生成草稿并应用为静态配置。"
                                    }
                                ))
                                .font(regular(11.5))
                                .color(p.on_surface_variant),
                            )
                            .wrap(),
                        );
                    });
                });
            });

        ui.add_space(12.0);
        components::divider(ui, p);
        ui.add_space(10.0);

        // 操作按钮
        let can_generate = job.is_none();
        let can_reset = admin && iface.is_static() && job.is_none();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let gen = components::button(
                ui,
                p,
                "从当前配置生成草稿",
                Some(icons::COPY),
                BtnKind::Tonal,
                can_generate,
            );
            let gen = if can_generate {
                gen.on_hover_text("把当前读取到的 IP、掩码、网关与 DNS 填入右侧表单，作为新配置的起点")
            } else {
                gen.on_hover_text("正在执行 IPv4 配置任务，请稍候")
            };
            if gen.clicked() {
                app.fill_ipv4_draft_from_current();
            }

            let reset_icon = if admin { icons::RESTART } else { icons::LOCK };
            let reset = components::button(ui, p, "恢复 DHCP", Some(reset_icon), BtnKind::DangerTonal, can_reset);
            let reset = if can_reset {
                reset.on_hover_text("删除该接口的静态 IPv4 地址、网关与静态 DNS，恢复自动获取")
            } else if !admin {
                reset.on_hover_text("需要管理员权限：点击上方“以管理员身份重启”或顶部栏的提权入口")
            } else if iface.is_static() {
                reset.on_hover_text("正在执行 IPv4 配置任务，请稍候")
            } else {
                reset.on_hover_text("当前接口不是静态 IPv4 配置，无需恢复 DHCP")
            };
            if reset.clicked() {
                app.request_reset_ipv4_dhcp();
            }
        });

        if let Some(job) = job {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add(Spinner::new().size(13.0).color(p.primary));
                ui.label(
                    egui::RichText::new(format!("{} 执行中…", job.label()))
                        .font(regular(11.5))
                        .color(p.primary),
                );
            });
        }
    });
}

enum InfoValue<'a> {
    Mode(Ipv4Mode),
    Mono(&'a str),
    MonoList(&'a [String]),
    Empty(&'a str),
}

fn info_row(ui: &mut Ui, p: &Palette, label: &str, value: InfoValue<'_>, inner_width: f32) {
    const LABEL_W: f32 = 84.0;
    let value_w = (inner_width - LABEL_W).max(80.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (label_rect, _) = ui.allocate_exact_size(vec2(LABEL_W, 22.0), Sense::hover());
        ui.painter().text(
            pos2(label_rect.left(), label_rect.top() + 1.0),
            Align2::LEFT_TOP,
            label,
            regular(12.0),
            alpha(p.on_surface_variant, 0.9),
        );
        match value {
            InfoValue::Mode(mode) => {
                ui.allocate_ui_with_layout(vec2(value_w, 22.0), Layout::left_to_right(Align::Center), |ui| {
                    components::tone_pill(ui, p, mode.label(), mode_tone(mode), Some(mode_tone(mode).accent(p)));
                    ui.add_space(6.0);
                    let hint = mode_hint(mode);
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().max(10.0), 20.0), Sense::hover());
                    components::paint_cell(
                        ui.painter(),
                        r,
                        ui.clip_rect(),
                        &elide(ui.painter(), hint, regular(11.0), alpha(p.on_surface_variant, 0.8), r.width()),
                        regular(11.0),
                        alpha(p.on_surface_variant, 0.8),
                        Align::LEFT,
                    );
                });
            }
            InfoValue::Mono(text) => {
                let color = if text == "—" { alpha(p.on_surface_variant, 0.65) } else { p.on_surface };
                text_block(ui, value_w, text, true, color);
            }
            InfoValue::MonoList(items) => {
                text_block(ui, value_w, &items.join("\n"), true, p.on_surface);
            }
            InfoValue::Empty(text) => {
                text_block(ui, value_w, text, false, alpha(p.on_surface_variant, 0.65));
            }
        }
    });
}

/// 在固定宽度列中绘制可换行文本（等宽或常规字体）。
fn text_block(ui: &mut Ui, width: f32, text: &str, mono_font: bool, color: Color32) {
    ui.allocate_ui_with_layout(vec2(width, 20.0), Layout::top_down(Align::LEFT), |ui| {
        ui.set_width(width);
        let font = if mono_font { mono(12.0) } else { regular(12.5) };
        ui.add(egui::Label::new(egui::RichText::new(text).font(font).color(color)).wrap());
    });
}

// ===========================================================================
// 右栏：草稿表单（创建 / 修改 / 校验 / 应用 / 保存档案）
// ===========================================================================

#[allow(clippy::too_many_arguments)]
fn form_card(
    app: &mut NetPilotApp,
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    iface: Option<&Ipv4InterfaceConfig>,
    admin: bool,
    job: Option<Ipv4JobKind>,
) {
    card_frame(p).show(ui, |ui| {
        let inner = (width - 40.0).max(200.0);
        ui.set_width(inner);
        ui.spacing_mut().item_spacing.y = 0.0;

        // ---------- 标题 ----------
        ui.horizontal(|ui| {
            components::icon_tile(ui, icons::STAR, 38.0, p.secondary_container, p.on_secondary_container);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    egui::RichText::new("IPv4 静态配置")
                        .font(bold(16.0))
                        .color(p.on_surface),
                );
                ui.label(
                    egui::RichText::new("填写 → 校验 → 保存为档案或应用到接口（创建 / 修改同一表单）")
                        .font(regular(11.5))
                        .color(alpha(p.on_surface_variant, 0.9)),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                match &app.ipv4.editing_profile {
                    Some(name) => {
                        let label = format!("正在编辑：{name}");
                        components::action_pill(
                            ui,
                            p,
                            &label,
                            Some(icons::STAR),
                            p.secondary_container,
                            p.on_secondary_container,
                            false,
                        )
                        .on_hover_text("当前草稿来自已保存档案；修改后点击“保存修改”，或直接应用");
                    }
                    None => {
                        components::action_pill(
                            ui,
                            p,
                            "新建配置",
                            Some(icons::ADD_CIRCLE),
                            p.surface_container_low,
                            p.on_surface_variant,
                            false,
                        );
                    }
                }
            });
        });
        ui.add_space(10.0);
        components::divider(ui, p);
        ui.add_space(12.0);

        let can_edit = job.is_none();

        // ---------- 档案名称 ----------
        field_caption(ui, p, "档案名称", "保存为本机配置模板时使用；仅应用而不保存时可留空");
        let err_name = app.ipv4.error_for(Ipv4Field::ProfileName).map(|s| s.to_string());
        let changed = components::text_field_ex(
            ui,
            p,
            "ipv4_profile_name",
            "例如：办公室静态（1–32 个字符）",
            &mut app.ipv4.draft.profile_name,
            inner,
            Some(icons::STAR),
            err_name.as_deref(),
        )
        .changed();
        if changed {
            app.ipv4_draft_edited();
        }
        ui.add_space(12.0);

        // ---------- IP 地址 + 子网掩码 ----------
        let gap = 12.0;
        let col_w = ((inner - gap) / 2.0).floor().max(160.0);
        let err_ip = app.ipv4.error_for(Ipv4Field::Ip).map(|s| s.to_string());
        let err_mask = app.ipv4.error_for(Ipv4Field::Mask).map(|s| s.to_string());

        // 前缀校验提示（仅当掩码合法且尚无字段错误时显示）
        let mask_helper: Option<String> = {
            let mask_text = app.ipv4.draft.mask.clone();
            match parse_subnet_mask(&mask_text) {
                Ok((_mask, prefix)) => {
                    let usable = (1u64 << (32 - prefix as u32)) - 2;
                    Some(format!("前缀 /{prefix} · 可用主机地址 {usable} 个"))
                }
                Err(_) => None,
            }
        };

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            // IP 列
            ui.allocate_ui_with_layout(vec2(col_w, 10.0), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(col_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                field_caption(ui, p, "IP 地址 *", "点分十进制，例如 192.168.1.50");
                let changed = components::text_field_ex(
                    ui,
                    p,
                    "ipv4_addr_input",
                    "192.168.1.50",
                    &mut app.ipv4.draft.ip,
                    col_w,
                    Some(icons::LAN),
                    err_ip.as_deref(),
                )
                .changed();
                if changed {
                    app.ipv4_draft_edited();
                }
            });
            // 掩码列
            ui.allocate_ui_with_layout(vec2(col_w, 10.0), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(col_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                field_caption(ui, p, "子网掩码 *", "支持 255.255.255.0、/24 或 24");
                let changed = components::text_field_ex(
                    ui,
                    p,
                    "ipv4_mask_input",
                    "255.255.255.0 或 /24",
                    &mut app.ipv4.draft.mask,
                    col_w,
                    Some(icons::HUB),
                    err_mask.as_deref(),
                )
                .changed();
                if changed {
                    app.ipv4_draft_edited();
                }
                if err_mask.is_none() {
                    if let Some(helper) = &mask_helper {
                        ui.add_space(5.0);
                        ui.label(
                            egui::RichText::new(helper)
                                .font(regular(11.0))
                                .color(alpha(p.on_surface_variant, 0.85)),
                        );
                    }
                }
            });
        });
        ui.add_space(12.0);

        // ---------- 默认网关 ----------
        field_caption(ui, p, "默认网关（可选）", "留空表示不配置默认网关；填写时必须与 IP 地址处于同一子网");
        let err_gw = app.ipv4.error_for(Ipv4Field::Gateway).map(|s| s.to_string());
        let changed = components::text_field_ex(
            ui,
            p,
            "ipv4_gateway_input",
            "例如 192.168.1.1（可留空）",
            &mut app.ipv4.draft.gateway,
            inner,
            Some(icons::ROUTER),
            err_gw.as_deref(),
        )
        .changed();
        if changed {
            app.ipv4_draft_edited();
        }
        ui.add_space(12.0);

        // ---------- DNS 服务器 ----------
        field_caption(ui, p, "DNS 服务器（可选，最多 2 个）", "全部留空表示应用时设为自动获取；填备用 DNS 前需先填主 DNS");
        let err_d1 = app.ipv4.error_for(Ipv4Field::DnsPrimary).map(|s| s.to_string());
        let err_d2 = app.ipv4.error_for(Ipv4Field::DnsSecondary).map(|s| s.to_string());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(vec2(col_w, 10.0), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(col_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                let changed = components::text_field_ex(
                    ui,
                    p,
                    "ipv4_dns_primary",
                    "主 DNS，例如 223.5.5.5",
                    &mut app.ipv4.draft.dns_primary,
                    col_w,
                    Some(icons::DNS),
                    err_d1.as_deref(),
                )
                .changed();
                if changed {
                    app.ipv4_draft_edited();
                }
            });
            ui.allocate_ui_with_layout(vec2(col_w, 10.0), Layout::top_down(Align::LEFT), |ui| {
                ui.set_width(col_w);
                ui.spacing_mut().item_spacing.y = 0.0;
                let changed = components::text_field_ex(
                    ui,
                    p,
                    "ipv4_dns_secondary",
                    "备用 DNS（可留空）",
                    &mut app.ipv4.draft.dns_secondary,
                    col_w,
                    Some(icons::DNS),
                    err_d2.as_deref(),
                )
                .changed();
                if changed {
                    app.ipv4_draft_edited();
                }
            });
        });
        ui.add_space(10.0);

        // ---------- 实时预览（网络参数全部合法时） ----------
        let preview: Option<ValidatedIpv4Config> = {
            let d = &app.ipv4.draft;
            crate::domain::ipv4::validate_ipv4_fields(
                &d.ip,
                &d.mask,
                &d.gateway,
                &d.dns_primary,
                &d.dns_secondary,
            )
            .ok()
        };
        if let Some(cfg) = &preview {
            Frame::new()
                .fill(p.surface_container_low)
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.set_width((inner - 24.0).max(120.0));
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let g = ui.painter().layout_no_wrap(
                            icons::CHECK_CIRCLE.to_string(),
                            icon_font(17.0),
                            p.success,
                        );
                        let (r, _) = ui.allocate_exact_size(vec2(18.0, 19.0), Sense::hover());
                        ui.painter().galley(pos2(r.left(), r.top() + 1.0), g, p.success);
                        let text_w = (inner - 24.0 - 26.0).max(100.0);
                        ui.allocate_ui_with_layout(vec2(text_w, 19.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_width(text_w);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!("参数校验通过，可应用：{}", cfg.summary()))
                                        .font(regular(12.0))
                                        .color(p.on_surface),
                                )
                                .wrap(),
                            );
                        });
                    });
                });
            ui.add_space(10.0);
        }

        if !app.ipv4.errors.is_empty() {
            ui.label(
                egui::RichText::new(format!(
                    "共有 {} 项输入问题，已在对应字段下方用红色标出；修正后请重新校验或保存。",
                    app.ipv4.errors.len()
                ))
                .font(regular(11.5))
                .color(p.error),
            );
            ui.add_space(8.0);
        }

        // ---------- 操作按钮 ----------
        let admin_for_apply = admin;
        let selected_name = iface.map(|i| i.name.clone()).unwrap_or_else(|| "—".to_string());
        let disabled_iface = iface.map(|i| i.status == IfaceStatus::Disabled).unwrap_or(false);
        let apply_enabled = admin_for_apply && job.is_none() && iface.is_some() && !disabled_iface;
        let apply_label = if job == Some(Ipv4JobKind::ApplyStatic) {
            "正在应用…"
        } else {
            "应用静态配置"
        };
        let apply_icon = if admin_for_apply { icons::CHECK_CIRCLE } else { icons::LOCK };

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let check_btn = components::button(
                ui,
                p,
                "校验配置",
                Some(icons::CHECK),
                BtnKind::Outlined,
                can_edit,
            );
            let check_btn = if can_edit {
                check_btn.on_hover_text("仅校验网络参数并规范化输入，不写入系统、不保存档案")
            } else {
                check_btn
            };
            if check_btn.clicked() {
                app.check_ipv4_form();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let apply_btn = components::button(
                    ui,
                    p,
                    apply_label,
                    Some(apply_icon),
                    BtnKind::Filled,
                    apply_enabled,
                );
                let apply_btn = if apply_enabled {
                    apply_btn.on_hover_text(format!(
                        "校验通过后弹出确认框，把配置应用到接口“{selected_name}”并由 Windows 持久化"
                    ))
                } else if !admin_for_apply {
                    apply_btn.on_hover_text("需要管理员权限：请点击上方“以管理员身份重启”或顶部栏的提权入口")
                } else if disabled_iface {
                    apply_btn.on_hover_text("目标接口已禁用：请先在“网络接口”页启用")
                } else if job.is_some() {
                    apply_btn.on_hover_text("正在执行 IPv4 配置任务，请稍候")
                } else {
                    apply_btn.on_hover_text("请先选择一个目标网络接口")
                };
                if apply_btn.clicked() {
                    app.request_apply_ipv4();
                }

                let save_label = app.ipv4_save_label();
                let save_btn = components::button(
                    ui,
                    p,
                    save_label,
                    Some(icons::STAR),
                    BtnKind::Tonal,
                    can_edit,
                );
                let save_btn = if can_edit {
                    save_btn.on_hover_text("校验并写入 %APPDATA%\\NetPilot\\ipv4_profiles.toml，不修改系统配置")
                } else {
                    save_btn
                };
                if save_btn.clicked() {
                    app.save_ipv4_profile();
                }
            });
        });
    });
}

fn field_caption(ui: &mut Ui, p: &Palette, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            egui::RichText::new(title)
                .font(bold(12.5))
                .color(p.on_surface),
        );
        ui.label(
            egui::RichText::new(hint)
                .font(regular(11.0))
                .color(alpha(p.on_surface_variant, 0.85)),
        );
    });
    ui.add_space(5.0);
}

// ===========================================================================
// 配置档案列表（读取 / 载入 / 删除）
// ===========================================================================

#[allow(clippy::too_many_arguments)]
fn profiles_card(
    app: &mut NetPilotApp,
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    profiles: &[Ipv4Profile],
    saved_clock: Option<&str>,
    config_dir: &std::path::Path,
    job: Option<Ipv4JobKind>,
) {
    card_frame(p).show(ui, |ui| {
        let inner = (width - 40.0).max(200.0);
        ui.set_width(inner);
        ui.spacing_mut().item_spacing.y = 0.0;

        ui.horizontal(|ui| {
            components::icon_tile(ui, icons::HISTORY, 34.0, p.surface_container_high, p.on_surface_variant);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(
                    egui::RichText::new(format!("配置档案（{}）", profiles.len()))
                        .font(bold(15.0))
                        .color(p.on_surface),
                );
                let clock_text = match saved_clock {
                    Some(clock) => format!("最近保存 {clock}"),
                    None if profiles.is_empty() => "尚未保存".to_string(),
                    None => "启动时已从磁盘加载".to_string(),
                };
                ui.label(
                    egui::RichText::new(format!(
                        "保存在 ipv4_profiles.toml · {clock_text} · 与系统当前配置相互独立"
                    ))
                    .font(regular(11.0))
                    .color(alpha(p.on_surface_variant, 0.9)),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if components::button(ui, p, "打开目录", Some(icons::OPEN_IN_NEW), BtnKind::Text, true)
                    .on_hover_text("在资源管理器中打开配置档案所在目录")
                    .clicked()
                {
                    let _ = std::fs::create_dir_all(config_dir);
                    if let Err(err) = crate::platform::system::open_folder(config_dir) {
                        app.toast_now(err.user_message(), Tone::Error);
                    }
                }
            });
        });
        ui.add_space(10.0);
        components::divider(ui, p);
        ui.add_space(8.0);

        if profiles.is_empty() {
            components::empty_state(
                ui,
                p,
                icons::STAR,
                "暂无保存的配置档案",
                "填写上方表单并点击“保存为档案”，即可在本机持久化多套 IPv4 配置模板",
                120.0,
            );
            return;
        }

        let editing = app.ipv4.editing_profile.clone();
        let row_inner = (inner - 24.0).max(180.0);
        for profile in profiles {
            let selected = editing.as_deref() == Some(profile.name.as_str());
            let bg = if selected {
                crate::ui::theme::blend(p.surface_container_lowest, p.primary_container, 0.55)
            } else {
                p.surface_container_low
            };
            Frame::new()
                .fill(bg)
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::symmetric(12, 0))
                .show(ui, |ui| {
                    ui.set_width(row_inner);
                    ui.set_min_height(56.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let load_w = 78.0;
                        let del_w = 40.0;
                        let text_w = (row_inner - load_w - del_w - 12.0).max(80.0);
                        let (rect, _) = ui.allocate_exact_size(vec2(text_w, 56.0), Sense::hover());
                        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                        let name_color = if selected { p.on_primary_container } else { p.on_surface };
                        let title = if selected {
                            format!("{}  ·  当前编辑", profile.name)
                        } else {
                            profile.name.clone()
                        };
                        painter.text(
                            pos2(rect.left(), rect.center().y - 10.0),
                            Align2::LEFT_CENTER,
                            elide(&painter, &title, bold(13.0), name_color, text_w - 4.0),
                            bold(13.0),
                            name_color,
                        );
                        let summary = if profile.interface.trim().is_empty() {
                            profile.summary()
                        } else {
                            format!("{} · 接口 {}", profile.summary(), profile.interface)
                        };
                        let sub_color = if selected {
                            alpha(p.on_primary_container, 0.78)
                        } else {
                            alpha(p.on_surface_variant, 0.9)
                        };
                        painter.text(
                            pos2(rect.left(), rect.center().y + 10.0),
                            Align2::LEFT_CENTER,
                            elide(&painter, &summary, regular(11.0), sub_color, text_w - 4.0),
                            regular(11.0),
                            sub_color,
                        );

                        // 载入按钮（读取档案到草稿）
                        let load = components::button(ui, p, "载入", None, BtnKind::Text, job.is_none());
                        let load = if job.is_some() {
                            load.on_hover_text("正在执行 IPv4 配置任务，完成后再载入档案")
                        } else {
                            load.on_hover_text("把该档案填入上方草稿，可继续修改、保存或应用")
                        };
                        if load.clicked() {
                            app.load_ipv4_profile(&profile.name);
                        }
                        // 删除按钮（仅删除档案，不影响系统配置）
                        if components::icon_button(ui, p, icons::DELETE_SWEEP, false, job.is_none())
                            .on_hover_text("删除该配置档案（不修改当前接口配置）")
                            .clicked()
                        {
                            app.request_delete_ipv4_profile(&profile.name);
                        }
                    });
                });
            ui.add_space(6.0);
        }
    });
}

// ===========================================================================
// 通用提示框
// ===========================================================================

fn notice_box(
    ui: &mut Ui,
    p: &Palette,
    tone: Tone,
    icon: &str,
    title: &str,
    message: &str,
    action_label: Option<&str>,
) -> Option<egui::Response> {
    let (bg, fg) = tone.colors(p);
    let mut action_resp = None;
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::symmetric(16, 11))
        .show(ui, |ui| {
            let inner = ui.available_width();
            ui.set_width(inner);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                let g = ui.painter().layout_no_wrap(icon.to_string(), icon_font(20.0), fg);
                ui.painter().galley(pos2(r.left(), r.top() + 1.0), g, fg);
                let action_w = if action_label.is_some() { 150.0 } else { 0.0 };
                let text_w = (inner - 22.0 - 10.0 - action_w - 8.0).max(160.0);
                ui.allocate_ui_with_layout(vec2(text_w, 20.0), Layout::top_down(Align::LEFT), |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(egui::RichText::new(title).font(bold(13.0)).color(fg));
                    ui.add(
                        egui::Label::new(egui::RichText::new(message).font(regular(12.0)).color(fg))
                            .wrap(),
                    );
                });
                if let Some(label) = action_label {
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        action_resp = Some(components::button(ui, p, label, None, BtnKind::Surface, true));
                    });
                }
            });
        });
    action_resp
}
