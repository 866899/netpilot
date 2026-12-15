//! DNS 与路由页：左侧域名解析与缓存刷新，右侧本机路由表。

use crate::app::{NetPilotApp, RouteFilter};
use crate::domain::{DnsAnswer, RouteEntry};
use crate::ui::components::{self, card_frame, elide, Tone};
use crate::ui::icons;
use crate::ui::theme::{alpha, bold, mono, regular, Palette};
use egui::{vec2, Align, Key, Layout, Sense, Ui};

const QUICK_DOMAINS: [&str; 3] = ["example.com", "baidu.com", "github.com"];

fn record_tone(record_type: &str) -> Tone {
    match record_type {
        "A" | "AAAA" => Tone::Primary,
        "CNAME" => Tone::Secondary,
        "MX" => Tone::Tertiary,
        "NS" => Tone::Success,
        _ => Tone::Neutral,
    }
}

pub fn show(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette) {
    let page_h = ui.available_height().max(560.0);
    let ctx = ui.ctx().clone();

    // 路由统计（在可变借用 app 之前算好）
    let route_total = app.routes.len();
    let route_counts: Vec<usize> = RouteFilter::ALL
        .iter()
        .map(|f| app.routes.iter().filter(|r| f.matches(r)).count())
        .collect();
    let route_clock = app.route_updated_clock.clone().unwrap_or_else(|| "—".to_string());

    components::page_scroll(ui, "dns_routes_scroll", |ui| {
        let avail_w = ui.available_width();
        let gap = 16.0;
        let left_w = (avail_w * 0.37).clamp(400.0, 500.0).floor();
        let right_w = (avail_w - gap - left_w).max(360.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;

            // ================= 左栏：DNS =================
            ui.allocate_ui_with_layout(
                vec2(left_w, 10.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(left_w);
                    ui.spacing_mut().item_spacing.y = 12.0;
                    dns_card(app, ui, p, left_w, &ctx);
                    cache_card(app, ui, p, left_w);
                },
            );

            // ================= 右栏：路由表 =================
            ui.allocate_ui_with_layout(
                vec2(right_w, page_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(right_w);
                    routes_card(
                        app,
                        ui,
                        p,
                        right_w,
                        page_h,
                        route_total,
                        &route_counts,
                        &route_clock,
                    );
                },
            );
        });
    });
}

fn dns_card(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette, width: f32, ctx: &egui::Context) {
    let card_inner = (width - 40.0).max(200.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(card_inner);
        ui.spacing_mut().item_spacing.y = 0.0;

        // 标题行
        ui.horizontal(|ui| {
            components::icon_tile(ui, icons::DNS, 38.0, p.primary_container, p.on_primary_container);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(
                    egui::RichText::new("域名解析")
                        .font(bold(16.0))
                        .color(p.on_surface),
                );
                ui.label(
                    egui::RichText::new("A · AAAA · CNAME · MX · NS · TXT")
                        .font(regular(11.0))
                        .color(p.on_surface_variant),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let server = app.cfg.dns_server.trim();
                let (label, bg, fg) = if server.is_empty() {
                    ("系统 DNS".to_string(), p.surface_container_high, p.on_surface_variant)
                } else {
                    (format!("自定义 {server}"), p.secondary_container, p.on_secondary_container)
                };
                components::action_pill(ui, p, &label, Some(icons::SETTINGS_ETHERNET), bg, fg, false)
                    .on_hover_text("可在“设置 → 诊断与 DNS”中修改 DNS 服务器");
            });
        });
        ui.add_space(12.0);

        // 输入行
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let btn_w = 92.0;
            let field_w = (ui.available_width() - btn_w - 8.0).max(120.0);
            let field = components::text_field(
                ui,
                p,
                "dns_domain_input",
                "输入域名，例如 www.example.com",
                &mut app.dns_input,
                field_w,
                Some(icons::SEARCH),
            );
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let running = app.dns_running;
            let click = components::button(
                ui,
                p,
                if running { "解析中" } else { "解析" },
                None,
                components::BtnKind::Filled,
                !running,
            )
            .clicked();
            if (enter || click) && !running {
                app.start_dns_lookup(ctx);
            }
        });
        ui.add_space(8.0);

        // 快捷域名
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            ui.label(
                egui::RichText::new("快捷查询")
                    .font(regular(11.5))
                    .color(alpha(p.on_surface_variant, 0.85)),
            );
            for domain in QUICK_DOMAINS {
                if components::action_chip(ui, p, domain, icons::PUBLIC).clicked() && !app.dns_running {
                    app.dns_input = domain.to_string();
                    app.start_dns_lookup(ctx);
                }
            }
        });

        ui.add_space(10.0);
        components::divider(ui, p);
        ui.add_space(8.0);

        // 结果区
        if app.dns_running {
            let busy = app.dns_busy_domain.clone();
            ui.allocate_ui_with_layout(
                vec2(card_inner, 150.0),
                Layout::top_down(Align::Center),
                |ui| {
                    ui.add_space(34.0);
                    ui.add(egui::Spinner::new().size(24.0).color(p.primary));
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(format!("正在解析 {busy} …"))
                            .font(regular(12.5))
                            .color(p.on_surface_variant),
                    );
                    ui.label(
                        egui::RichText::new("同时查询 6 种记录类型")
                            .font(regular(11.0))
                            .color(alpha(p.on_surface_variant, 0.75)),
                    );
                },
            );
            return;
        }

        let Some(report) = app.dns_result.clone() else {
            components::empty_state(
                ui,
                p,
                icons::PUBLIC,
                "输入域名开始解析",
                "支持 IPv4 / IPv6、别名、邮件、权威与文本记录",
                170.0,
            );
            return;
        };

        // 结果头部
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(&report.domain)
                    .font(bold(15.0))
                    .color(p.on_surface),
            );
            if report.is_success() {
                ui.label(
                    egui::RichText::new(format!("· {} 条记录 · {} ms", report.records.len(), report.elapsed_ms))
                        .font(regular(11.5))
                        .color(p.on_surface_variant),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(&report.server)
                        .font(regular(11.0))
                        .color(alpha(p.on_surface_variant, 0.85)),
                );
            });
        });
        ui.add_space(6.0);

        if let Some(err) = &report.error {
            components::banner(ui, p, Tone::Warning, icons::INFO, err, None);
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new("请检查域名拼写、网络连通性，或在设置中更换 DNS 服务器。")
                    .font(regular(11.5))
                    .color(alpha(p.on_surface_variant, 0.85)),
            );
            return;
        }

        let max_h = 236.0;
        egui::ScrollArea::vertical()
            .id_salt("dns_records_scroll")
            .auto_shrink([false, true])
            .max_height(max_h)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (idx, rec) in report.records.iter().enumerate() {
                    if idx > 0 {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                        ui.painter().hline(
                            r.x_range(),
                            r.center().y,
                            egui::Stroke::new(1.0_f32, alpha(p.outline_variant, 0.45)),
                        );
                    }
                    record_row(ui, p, rec, card_inner);
                }
            });
    });
}

fn record_row(ui: &mut Ui, p: &Palette, rec: &DnsAnswer, width: f32) {
    let tone = record_tone(&rec.record_type);
    let ttl_w = 72.0;
    let type_w = 58.0;
    let value_w = (width - type_w - ttl_w - 14.0).max(80.0);

    ui.allocate_ui_with_layout(
        vec2(width, 12.0),
        Layout::left_to_right(Align::TOP),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(6.0);
            // 类型胶囊
            ui.allocate_ui_with_layout(
                vec2(type_w, 26.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    components::badge_cell(ui, p, type_w, &rec.record_type, tone);
                },
            );
            ui.add_space(8.0);
            // 记录值（自动换行）
            ui.allocate_ui_with_layout(
                vec2(value_w, 24.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(value_w);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&rec.value)
                                .font(mono(12.0))
                                .color(p.on_surface),
                        )
                        .wrap(),
                    );
                },
            );
            // TTL
            ui.allocate_ui_with_layout(
                vec2(ttl_w, 24.0),
                Layout::top_down(Align::RIGHT),
                |ui| {
                    ui.set_width(ttl_w);
                    ui.label(
                        egui::RichText::new(format!("TTL {}s", rec.ttl))
                            .font(regular(10.5))
                            .color(alpha(p.on_surface_variant, 0.8)),
                    );
                },
            );
        },
    );
}

fn cache_card(app: &mut NetPilotApp, ui: &mut Ui, p: &Palette, width: f32) {
    let card_inner = (width - 40.0).max(200.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(card_inner);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal_top(|ui| {
            components::icon_tile(ui, icons::CLEANING, 38.0, p.secondary_container, p.on_secondary_container);
            ui.add_space(4.0);
            let text_w = (card_inner - 38.0 - 12.0).max(120.0);
            ui.allocate_ui_with_layout(
                vec2(text_w, 10.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(text_w);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.label(
                        egui::RichText::new("DNS 缓存")
                            .font(bold(15.0))
                            .color(p.on_surface),
                    );
                    components::paragraph(
                        ui,
                        "刷新 Windows DNS 客户端缓存，让后续解析重新向上游服务器查询。",
                        regular(12.0),
                        p.on_surface_variant,
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let clicked = components::button(
                            ui,
                            p,
                            "刷新 DNS 缓存",
                            Some(icons::CLEANING),
                            components::BtnKind::Tonal,
                            true,
                        )
                        .clicked();
                        if clicked {
                            app.flush_dns_cache();
                        }
                        if let Some(clock) = &app.dns_flush_clock {
                            ui.label(
                                egui::RichText::new(format!("上次刷新 {clock}"))
                                    .font(regular(11.0))
                                    .color(alpha(p.on_surface_variant, 0.85)),
                            );
                        }
                    });
                },
            );
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn routes_card(
    app: &mut NetPilotApp,
    ui: &mut Ui,
    p: &Palette,
    width: f32,
    page_h: f32,
    total: usize,
    counts: &[usize],
    clock: &str,
) {
    let card_inner = (width - 40.0).max(200.0);
    card_frame(p).show(ui, |ui| {
        ui.set_width(card_inner);
        ui.set_min_height((page_h - 40.0).max(320.0));
        ui.spacing_mut().item_spacing.y = 0.0;

        // 标题
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("路由表")
                    .font(bold(16.0))
                    .color(p.on_surface),
            );
            ui.label(
                egui::RichText::new(format!("共 {total} 条 · 更新于 {clock}"))
                    .font(regular(12.0))
                    .color(p.on_surface_variant),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if components::icon_button(ui, p, icons::REFRESH, false, true)
                    .on_hover_text("立即刷新路由表")
                    .clicked()
                {
                    app.refresh_routes(true);
                }
            });
        });
        ui.add_space(8.0);

        if let Some(err) = app.route_error.clone() {
            if let Some(resp) = components::banner(
                ui,
                p,
                Tone::Error,
                icons::ERROR,
                &format!("读取路由表失败：{err}"),
                Some("重试"),
            ) {
                if resp.clicked() {
                    app.refresh_routes(true);
                }
            }
            ui.add_space(6.0);
        }

        // 筛选行
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (idx, filter) in RouteFilter::ALL.iter().enumerate() {
                if components::filter_chip(ui, p, filter.label(), None, Some(counts[idx]), app.route_filter == *filter)
                    .clicked()
                {
                    app.route_filter = *filter;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let search_w = 196.0;
                components::text_field(
                    ui,
                    p,
                    "route_search",
                    "搜索目标 / 网关 / 接口",
                    &mut app.route_search,
                    search_w,
                    Some(icons::SEARCH),
                );
            });
        });
        ui.add_space(8.0);

        // 过滤（不可变借用 app.routes，闭包内不再修改 app）
        let query = app.route_search.trim().to_lowercase();
        let filter = app.route_filter;
        let filtered: Vec<&RouteEntry> = app
            .routes
            .iter()
            .filter(|r| filter.matches(r) && r.matches_query(&query))
            .collect();

        if filtered.is_empty() {
            let (title, desc) = if total == 0 {
                ("暂无路由数据", "点击右上角刷新按钮重新读取路由表")
            } else {
                ("没有匹配的路由", "切换筛选条件或清空搜索关键字")
            };
            components::empty_state(ui, p, icons::ROUTE, title, desc, 280.0);
            return;
        }

        let row_inner = (card_inner - 24.0).max(200.0);
        let dest_w = (row_inner * 0.27).clamp(140.0, 240.0);
        let gw_w = (row_inner * 0.23).clamp(120.0, 210.0);
        let iface_w = (row_inner * 0.23).clamp(100.0, 200.0);
        let metric_w = 58.0;
        let proto_w = (row_inner - dest_w - gw_w - iface_w - metric_w).max(70.0);
        let cols = [
            ("目标网络", dest_w, Align::LEFT),
            ("网关", gw_w, Align::LEFT),
            ("接口", iface_w, Align::LEFT),
            ("跃点", metric_w, Align::LEFT),
            ("类型", proto_w, Align::LEFT),
        ];
        components::table_header(ui, p, &cols);
        ui.add_space(4.0);

        // 预留表尾说明与间距，避免滚动区把表尾挤出卡片
        let scroll_h = (ui.available_height() - 26.0).max(140.0);
        egui::ScrollArea::vertical()
            .id_salt("routes_table_scroll")
            .auto_shrink([false, false])
            .max_height(scroll_h)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for (idx, route) in filtered.iter().enumerate() {
                    components::table_row(ui, p, row_inner, idx % 2 == 0, |ui| {
                        let is_default = route.is_default();
                        let dest_color = if is_default { p.primary } else { p.on_surface };
                        let dest_font = if is_default { bold(12.5) } else { mono(12.5) };
                        let dest = format!(
                            "{}",
                            elide(ui.painter(), &route.destination, dest_font.clone(), dest_color, dest_w - 8.0)
                        );
                        components::cell(ui, dest_w, 40.0, &dest, dest_font, dest_color, Align::LEFT);

                        let gw_color = if route.on_link {
                            alpha(p.on_surface_variant, 0.85)
                        } else {
                            p.on_surface
                        };
                        let gw_font = if route.on_link { regular(12.0) } else { mono(12.0) };
                        let gw = elide(ui.painter(), route.next_hop_display(), gw_font.clone(), gw_color, gw_w - 8.0);
                        components::cell(ui, gw_w, 40.0, &gw, gw_font, gw_color, Align::LEFT);

                        let iface = elide(ui.painter(), &route.interface, regular(12.5), p.on_surface, iface_w - 8.0);
                        components::cell(ui, iface_w, 40.0, &iface, regular(12.5), p.on_surface, Align::LEFT);

                        components::cell(
                            ui,
                            metric_w,
                            40.0,
                            &route.metric.to_string(),
                            mono(12.5),
                            p.on_surface_variant,
                            Align::LEFT,
                        );

                        let proto_color = if is_default { p.primary } else { p.on_surface_variant };
                        components::cell(
                            ui,
                            proto_w,
                            40.0,
                            route.protocol_label(),
                            regular(11.5),
                            proto_color,
                            Align::LEFT,
                        );
                    });
                }
            });

        // 表尾说明
        let hint = format!(
            "显示 {} / {total} 条 · 默认路由以主色高亮 · 路由表随自动刷新更新",
            filtered.len()
        );
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(hint)
                .font(regular(10.5))
                .color(alpha(p.on_surface_variant, 0.75)),
        );
    });
}

