use crate::api::normalize_language;
use crate::model::{format_bytes, version_cmp, TaskStatus, UniqueProduct, VersionInfo};
use crate::ui::{
    accent_button_lg, block_title, card_frame, language_name, notice_box, page_header, pill,
    segmented, soft_button, soft_button_lg, text_field, tint_bg, App, DownloadRequestData, Page,
    C_ACCENT, C_ACCENT_SOFT, C_AMBER, C_CARD, C_CARD_HOVER, C_GREEN, C_INNER, C_MUTED, C_RED,
    C_STROKE, C_TEXT,
};
use eframe::egui;
use std::collections::{BTreeMap, HashSet};

/// 左列（版本列表）固定宽度
const LIST_W: f32 = 430.0;

/// 细分隔线（内嵌在信息框里）
fn thin_line(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(r, egui::CornerRadius::same(0), egui::Color32::from_rgb(48, 54, 64));
    ui.add_space(4.0);
}

/// 内嵌信息框（比卡片再深一层的圆角底）
fn inner_box(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::default()
        .fill(C_INNER)
        .stroke(egui::Stroke::new(1.0, C_STROKE))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// 信息行：左标签（灰）+ 右数值（亮），可选等宽字体
fn kv_row(ui: &mut egui::Ui, label: &str, value: &str, mono: bool) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).size(12.5).color(C_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut rt = egui::RichText::new(value).size(12.8).color(C_TEXT);
            if mono {
                rt = rt.monospace();
            }
            ui.add(egui::Label::new(rt).truncate());
        });
    });
}

/// 下拉样式的选择按钮（点击后由调用方弹出选择窗口）
fn select_button(ui: &mut egui::Ui, width: f32, text: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 36.0), egui::Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    let bg = if hovered {
        egui::Color32::from_rgb(40, 46, 58)
    } else {
        crate::ui::C_FIELD
    };
    p.rect_filled(rect, egui::CornerRadius::same(9), bg);
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(9),
        egui::Stroke::new(
            1.0,
            if hovered {
                egui::Color32::from_rgb(92, 110, 140)
            } else {
                C_STROKE
            },
        ),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.left_center() + egui::vec2(12.0, 0.0),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::proportional(13.5),
        C_TEXT,
    );
    p.text(
        rect.right_center() - egui::vec2(12.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        "▾",
        egui::FontId::proportional(12.0),
        C_MUTED,
    );
    resp.clicked()
}

impl App {
    pub fn paint_version_picker(&mut self, ui: &mut egui::Ui, sap: &str) {
        let back_label = self.bi("返回首页", "Home");
        // 只克隆当前这一个产品，避免每帧克隆整份产品目录
        let picked = self
            .catalog
            .as_ref()
            .and_then(|c| c.products.get(sap).map(|p| (p.clone(), c.cdn.clone())));
        let Some((prod, cdn)) = picked else {
            let title = self.tr("select_version");
            if page_header(ui, &back_label, &title, "") {
                self.page = Page::Home;
            }
            let msg = self.bi("未找到该产品或产品目录尚未加载", "Product not found or catalog not loaded");
            ui.label(egui::RichText::new(msg).color(C_MUTED));
            return;
        };

        let all_versions: Vec<VersionInfo> = prod.sorted_versions().into_iter().cloned().collect();
        let total_versions = all_versions.len();
        let latest_version = prod.latest_version().map(|v| v.version.clone());

        // ---------- 页头 ----------
        let title = format!("{} · {}", self.tr("select_version"), prod.display_name);
        let subtitle = self.bi(
            &format!(
                "产品代码 {} · 共 {} 个版本 · 当前平台 {}",
                sap, total_versions, self.settings.platform
            ),
            &format!(
                "Product {} · {} versions · platform {}",
                sap, total_versions, self.settings.platform
            ),
        );
        if page_header(ui, &back_label, &title, &subtitle) {
            self.page = Page::Home;
            return;
        }

        // ---------- 筛选 + 搜索 工具条 ----------
        if self.version.filter > 3 {
            self.version.filter = 0;
        }
        let filter_labels = [
            self.tr("filter_all"),
            self.tr("filter_latest"),
            self.tr("filter_downloaded"),
            self.tr("filter_deps"),
        ];
        let filter_refs: Vec<&str> = filter_labels.iter().map(|s| s.as_str()).collect();
        let search_hint = self.tr("version_search");
        let count_text = self.bi(
            &format!("显示 {} / {} 个版本", self.filtered_count(&all_versions, sap), total_versions),
            &format!(
                "Showing {} / {} versions",
                self.filtered_count(&all_versions, sap),
                total_versions
            ),
        );
        let mut new_filter: Option<usize> = None;
        card_frame()
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    if let Some(f) = segmented(ui, &filter_refs, self.version.filter) {
                        new_filter = Some(f);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        pill(ui, &count_text, C_ACCENT_SOFT, tint_bg(C_ACCENT_SOFT));
                        // 清空按钮常驻占位（无内容时透明），避免输入首字后输入框被挤偏
                        let search_empty = self.version.search.is_empty();
                        let clear_resp = ui.add(
                            egui::Button::new(
                                egui::RichText::new("×")
                                    .color(if search_empty {
                                        egui::Color32::TRANSPARENT
                                    } else {
                                        C_MUTED
                                    })
                                    .size(15.0),
                            )
                            .fill(egui::Color32::TRANSPARENT)
                            .stroke(egui::Stroke::NONE),
                        );
                        if clear_resp.clicked() && !search_empty {
                            self.version.search.clear();
                        }
                        text_field(ui, &mut self.version.search, &search_hint, 280.0);
                    });
                });
            });
        if let Some(f) = new_filter {
            self.version.filter = f;
        }
        ui.add_space(12.0);

        // ---------- 筛选数据 ----------
        let mut versions: Vec<VersionInfo> = all_versions.clone();
        match self.version.filter {
            1 => {
                // 各代最新：同一主版本号只保留最高版本
                let mut best: BTreeMap<String, VersionInfo> = BTreeMap::new();
                for v in &versions {
                    let major = v.version.split('.').next().unwrap_or(&v.version).to_string();
                    best.entry(major)
                        .and_modify(|cur| {
                            if version_cmp(&v.version, &cur.version) == std::cmp::Ordering::Greater
                            {
                                *cur = v.clone();
                            }
                        })
                        .or_insert_with(|| v.clone());
                }
                versions = best.into_values().collect();
                versions.sort_by(|a, b| version_cmp(&b.version, &a.version));
            }
            2 => {
                let done: HashSet<&str> = self
                    .tasks
                    .iter()
                    .filter(|t| t.sap_code == sap && t.status == TaskStatus::Completed)
                    .map(|t| t.version.as_str())
                    .collect();
                versions.retain(|v| done.contains(v.version.as_str()));
            }
            3 => versions.retain(|v| !v.dependencies.is_empty()),
            _ => {}
        }
        let query = self.version.search.trim().to_lowercase();
        if !query.is_empty() {
            versions.retain(|v| {
                v.version.to_lowercase().contains(&query)
                    || v.build_guid.to_lowercase().contains(&query)
                    || v.product_version.to_lowercase().contains(&query)
            });
        }

        // 已完成下载的版本集合（用于「已下载」徽章）
        let downloaded: HashSet<String> = self
            .tasks
            .iter()
            .filter(|t| t.sap_code == sap && t.status == TaskStatus::Completed)
            .map(|t| t.version.clone())
            .collect();

        // 当前选中的版本（必须仍在当前筛选结果里，否则按未选中处理）
        let selected: Option<VersionInfo> = self
            .version
            .selected_version
            .as_ref()
            .and_then(|sv| versions.iter().find(|v| &v.version == sv))
            .cloned();

        // ---------- 主体：左列表 + 右详情 ----------
        let avail_h = (ui.available_height() - 2.0).max(220.0);
        let mut chosen: Option<String> = None;
        let mut toggle_expand: Option<String> = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(LIST_W, avail_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(LIST_W);
                    self.paint_version_list(
                        ui,
                        &versions,
                        latest_version.as_deref(),
                        &downloaded,
                        avail_h,
                        &mut chosen,
                        &mut toggle_expand,
                    );
                },
            );
            ui.add_space(14.0);
            let right_w = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(right_w, avail_h),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_width(right_w);
                    self.paint_version_detail(
                        ui,
                        &prod,
                        sap,
                        &cdn,
                        selected.as_ref(),
                        latest_version.as_deref(),
                        &downloaded,
                        avail_h,
                    );
                },
            );
        });
        let had_chosen = chosen.is_some();
        if let Some(v) = chosen {
            self.version.selected_version = Some(v);
        }
        if let Some(v) = toggle_expand {
            if self.version.expanded.contains(&v) {
                self.version.expanded.remove(&v);
            } else {
                self.version.expanded.insert(v);
            }
        }

        // 已选版本被筛选条件隐藏时，清掉选中态，避免右侧仍显示不在列表里的版本
        if self.version.selected_version.is_some() && selected.is_none() && !had_chosen {
            self.version.selected_version = None;
        }

        if self.version.show_language_picker {
            self.paint_language_picker(ui, &prod, sap);
        }
    }

    /// 按当前筛选条件算一下显示条数（只用于工具条上的计数胶囊）
    fn filtered_count(&self, all: &[VersionInfo], sap: &str) -> usize {
        match self.version.filter {
            1 => {
                let mut majors: HashSet<&str> = HashSet::new();
                for v in all {
                    majors.insert(v.version.split('.').next().unwrap_or(&v.version));
                }
                majors.len()
            }
            2 => all
                .iter()
                .filter(|v| {
                    self.tasks.iter().any(|t| {
                        t.sap_code == sap
                            && t.version == v.version
                            && t.status == TaskStatus::Completed
                    })
                })
                .count(),
            3 => all.iter().filter(|v| !v.dependencies.is_empty()).count(),
            _ => all.len(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_version_list(
        &mut self,
        ui: &mut egui::Ui,
        versions: &[VersionInfo],
        latest: Option<&str>,
        downloaded: &HashSet<String>,
        avail_h: f32,
        chosen: &mut Option<String>,
        toggle_expand: &mut Option<String>,
    ) {
        if versions.is_empty() {
            ui.add_space(34.0);
            let title = self.bi("没有符合条件的版本", "No matching versions");
            let hint = self.bi(
                "换个筛选条件或清空搜索关键词再看看",
                "Try another filter or clear the search keyword",
            );
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(60.0, 60.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(r.center(), 30.0, egui::Color32::from_rgb(44, 50, 60));
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    "—",
                    egui::FontId::proportional(24.0),
                    C_ACCENT_SOFT,
                );
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(title)
                        .strong()
                        .size(15.5)
                        .color(C_TEXT),
                );
                ui.add_space(4.0);
                ui.label(egui::RichText::new(hint).size(12.0).color(C_MUTED));
            });
            return;
        }

        let latest_label = self.bi("最新", "Latest");
        let disabled_label = self.bi("已停用", "Disabled");
        let downloaded_label = self.bi("已下载", "Downloaded");
        let d_build = self.tr("build_guid");
        let d_platform = self.tr("platform");
        let d_langs = self.tr("languages");
        let d_deps = self.tr("dependencies");
        let d_size = self.tr("size");
        let unit_lang = self.bi(" 种", "");
        let unit_dep = self.bi(" 个", "");
        let unit_deps_badge = self.bi(" 个依赖", " deps");
        let unit_langs_badge = self.bi(" 种语言", " locales");

        egui::ScrollArea::vertical()
            .id_salt("version_list_scroll")
            .max_height(avail_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(LIST_W - 2.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                for ver in versions {
                    let sel = self.version.selected_version.as_deref() == Some(ver.version.as_str());
                    let expanded = self.version.expanded.contains(&ver.version);
                    let frame = if sel {
                        egui::Frame::default()
                            .fill(egui::Color32::from_rgb(26, 45, 76))
                            .stroke(egui::Stroke::new(1.2, C_ACCENT))
                    } else {
                        egui::Frame::default()
                            .fill(C_CARD)
                            .stroke(egui::Stroke::new(1.0, C_STROKE))
                    };
                    frame
                        .corner_radius(12.0)
                        .inner_margin(egui::Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            // ----- 列表行（自绘：单选圆点 + 版本号 + 完整版本 + 徽章 + 展开箭头）-----
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 40.0),
                                egui::Sense::click(),
                            );
                            let chev_rect = egui::Rect::from_center_size(
                                egui::pos2(rect.right() - 14.0, rect.center().y),
                                egui::vec2(26.0, 28.0),
                            );
                            let chev_resp = ui.interact(
                                chev_rect,
                                ui.scope_id().with(("ver_chev", ver.version.as_str())),
                                egui::Sense::click(),
                            );
                            let hovered = resp.hovered();
                            let p = ui.painter().clone();
                            let cy = rect.center().y;

                            if !sel && hovered {
                                p.rect_filled(
                                    rect,
                                    egui::CornerRadius::same(8),
                                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 12),
                                );
                            }

                            // 单选圆点
                            let ic = egui::pos2(rect.left() + 14.0, cy);
                            if sel {
                                p.circle_stroke(ic, 7.0, egui::Stroke::new(2.0, C_ACCENT_SOFT));
                                p.circle_filled(ic, 3.3, C_ACCENT_SOFT);
                            } else {
                                p.circle_stroke(
                                    ic,
                                    7.0,
                                    egui::Stroke::new(1.4, egui::Color32::from_rgb(98, 106, 120)),
                                );
                            }

                            // 版本号
                            let ver_color = if sel || hovered {
                                egui::Color32::WHITE
                            } else {
                                C_TEXT
                            };
                            let ver_galley = p.layout_no_wrap(
                                ver.version.clone(),
                                egui::FontId::proportional(15.5),
                                ver_color,
                            );
                            let ver_pos = egui::pos2(rect.left() + 30.0, cy);
                            let ver_w = ver_galley.size().x;
                            p.galley(
                                ver_pos - egui::vec2(0.0, ver_galley.size().y / 2.0),
                                ver_galley,
                                ver_color,
                            );

                            // 完整版本号（次要信息）
                            let sub = if ver.product_version.is_empty() {
                                ver.base_version.clone()
                            } else {
                                ver.product_version.clone()
                            };
                            let sub_x = ver_pos.x + ver_w + 9.0;
                            let sub_galley = p.layout_no_wrap(
                                sub,
                                egui::FontId::proportional(11.5),
                                C_MUTED,
                            );
                            let sub_w = sub_galley.size().x;
                            p.galley(
                                egui::pos2(sub_x, cy - sub_galley.size().y / 2.0),
                                sub_galley,
                                C_MUTED,
                            );
                            let text_right = sub_x + sub_w;

                            // 展开 / 收起箭头
                            let chev_color = if chev_resp.hovered() { C_TEXT } else { C_MUTED };
                            p.text(
                                chev_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                if expanded { "▾" } else { "▸" },
                                egui::FontId::proportional(14.0),
                                chev_color,
                            );
                            if chev_resp.hovered() {
                                p.rect_filled(
                                    chev_rect,
                                    egui::CornerRadius::same(6),
                                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                                );
                                // 悬停底色重新压住后补画箭头，保持图标清晰
                                p.text(
                                    chev_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    if expanded { "▾" } else { "▸" },
                                    egui::FontId::proportional(14.0),
                                    chev_color,
                                );
                            }

                            // 右侧徽章（从右往左依次排布）
                            let mut badges: Vec<(String, egui::Color32, egui::Color32)> = Vec::new();
                            if latest == Some(ver.version.as_str()) {
                                badges.push((
                                    latest_label.clone(),
                                    C_ACCENT_SOFT,
                                    tint_bg(C_ACCENT_SOFT),
                                ));
                            }
                            if downloaded.contains(&ver.version) {
                                badges.push((downloaded_label.clone(), C_GREEN, tint_bg(C_GREEN)));
                            }
                            if ver.disabled {
                                badges.push((disabled_label.clone(), C_RED, tint_bg(C_RED)));
                            }
                            if !ver.dependencies.is_empty() {
                                badges.push((
                                    format!("+{}{}", ver.dependencies.len(), unit_deps_badge),
                                    C_AMBER,
                                    tint_bg(C_AMBER),
                                ));
                            } else if ver.locales.len() > 1 {
                                badges.push((
                                    format!("{}{}", ver.locales.len(), unit_langs_badge),
                                    C_MUTED,
                                    egui::Color32::from_rgb(44, 49, 59),
                                ));
                            }
                            let mut bx = chev_rect.left() - 6.0;
                            let min_x = text_right + 8.0;
                            for (text, fg, bg) in badges {
                                let g = p.layout_no_wrap(
                                    text,
                                    egui::FontId::proportional(10.5),
                                    fg,
                                );
                                let w = g.size().x + 14.0;
                                if bx - w < min_x {
                                    break;
                                }
                                let pill_rect = egui::Rect::from_min_size(
                                    egui::pos2(bx - w, cy - 9.5),
                                    egui::vec2(w, 19.0),
                                );
                                p.rect_filled(pill_rect, egui::CornerRadius::same(9), bg);
                                p.galley(
                                    egui::pos2(
                                        pill_rect.left() + 7.0,
                                        cy - g.size().y / 2.0,
                                    ),
                                    g,
                                    fg,
                                );
                                bx -= w + 5.0;
                            }

                            // 交互：点箭头只展开/收起，点其余区域选中
                            if chev_resp.clicked() {
                                *toggle_expand = Some(ver.version.clone());
                            } else if resp.clicked() {
                                *chosen = Some(ver.version.clone());
                            }

                            // ----- 展开后的详情 -----
                            if expanded {
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(28.0);
                                    ui.vertical(|ui| {
                                        ui.add_space(2.0);
                                        ui.set_width((ui.available_width() - 6.0).max(120.0));
                                        kv_row(ui, &d_build, &ver.build_guid, true);
                                        ui.add_space(3.0);
                                        kv_row(ui, &d_platform, &ver.platform, false);
                                        ui.add_space(3.0);
                                        let lang_val = format!(
                                            "{}{}",
                                            ver.locales.len(),
                                            if unit_lang.is_empty() {
                                                String::new()
                                            } else {
                                                unit_lang.clone()
                                            }
                                        );
                                        kv_row(ui, &d_langs, lang_val.trim(), false);
                                        ui.add_space(3.0);
                                        let dep_val = format!("{}{}", ver.dependencies.len(), unit_dep);
                                        kv_row(ui, &d_deps, dep_val.trim(), false);
                                        if let Ok(n) = ver.install_size.parse::<u64>() {
                                            if n > 0 {
                                                ui.add_space(3.0);
                                                kv_row(ui, &d_size, &format_bytes(n), false);
                                            }
                                        }
                                        if !ver.dependencies.is_empty() {
                                            ui.add_space(6.0);
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                                                for dep in &ver.dependencies {
                                                    pill(
                                                        ui,
                                                        &format!(
                                                            "{} {}",
                                                            dep.sap_code, dep.version
                                                        ),
                                                        C_AMBER,
                                                        tint_bg(C_AMBER),
                                                    );
                                                }
                                            });
                                        }
                                    });
                                });
                            }
                        });
                }
                ui.add_space(4.0);
            });
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_version_detail(
        &mut self,
        ui: &mut egui::Ui,
        prod: &UniqueProduct,
        sap: &str,
        cdn: &str,
        ver: Option<&VersionInfo>,
        latest: Option<&str>,
        downloaded: &HashSet<String>,
        avail_h: f32,
    ) {
        let Some(ver) = ver else {
            // 未选择任何版本时的引导
            let title = self.bi("从左侧选择一个版本", "Pick a version on the left");
            let hint = self.bi(
                "选中后这里会显示构建信息、安装语言与保存位置",
                "Build info, install language and save location will appear here",
            );
            ui.add_space(56.0);
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(68.0, 68.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(r.center(), 34.0, egui::Color32::from_rgb(44, 50, 60));
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    "←",
                    egui::FontId::proportional(26.0),
                    C_ACCENT_SOFT,
                );
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new(title)
                        .strong()
                        .size(17.0)
                        .color(C_TEXT),
                );
                ui.add_space(5.0);
                ui.label(egui::RichText::new(hint).size(12.5).color(C_MUTED));
            });
            return;
        };

        let mut open_lang = false;
        let mut start: Option<bool> = None; // Some(install_after)

        let build_info_title = self.bi("构建信息", "Build info");
        let build_info_desc = self.bi(
            "该版本的完整标识与安装包规模",
            "Full identifiers and package size of this version",
        );
        let options_title = self.bi("安装选项", "Install options");
        let options_desc = self.bi(
            "决定下载哪套语言资源以及文件保存位置",
            "Choose which language resources to download and where to save them",
        );
        let lang_label = self.tr("select_language");
        let lang_desc = self.bi(
            "软件装好后使用的界面语言，决定下载的安装包版本",
            "Interface language after install; determines the package locale",
        );
        let save_label = self.tr("save_location");
        let save_desc = self.bi(
            "安装包与 driver.xml 的存放目录",
            "Folder for installation packages and driver.xml",
        );
        let dest_hint = self.bi("下载保存目录", "Download folder");
        let browse_label = self.tr("browse");
        let deps_title = self.tr("dependencies");
        let deps_desc = self.bi(
            "会与主程序一并下载安装的 Adobe 组件",
            "Adobe components downloaded and installed together",
        );
        let latest_label = self.bi("最新版本", "Latest");
        let downloaded_label = self.bi("已下载", "Downloaded");
        let disabled_label = self.bi("已停用", "Disabled");
        let dash = "—";

        let is_latest = latest == Some(ver.version.as_str());
        let is_downloaded = downloaded.contains(&ver.version);

        let icon_url = if ver.icon_url.is_empty() {
            prod.icon_url.clone()
        } else {
            ver.icon_url.clone()
        };

        // 底部操作栏固定高度（按钮行 + 参数提示条），窗口较矮时也始终可见，信息区独立滚动
        let footer_h = 120.0;
        let outer_w = (ui.available_width() - 12.0).max(200.0);

        egui::ScrollArea::vertical()
            .id_salt("version_detail_scroll")
            .max_height((avail_h - footer_h).max(160.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                card_frame()
                    .inner_margin(egui::Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(outer_w - 32.0);

                        // ---------- 头部：图标 + 产品名 + 版本胶囊 ----------
                        ui.horizontal(|ui| {
                            let icon_size = 58.0;
                            let (ir, _) = ui.allocate_exact_size(
                                egui::vec2(icon_size, icon_size),
                                egui::Sense::hover(),
                            );
                            if let Some(tex) = self.icon(&icon_url) {
                                ui.put(
                                    ir,
                                    egui::Image::from_texture(tex)
                                        .fit_to_exact_size(egui::vec2(icon_size, icon_size))
                                        .corner_radius(14.0),
                                );
                            } else {
                                self.request_icon(&icon_url);
                                ui.painter().rect_filled(
                                    ir,
                                    egui::CornerRadius::same(14),
                                    egui::Color32::from_rgb(50, 56, 68),
                                );
                                ui.painter().text(
                                    ir.center(),
                                    egui::Align2::CENTER_CENTER,
                                    sap,
                                    egui::FontId::proportional(15.0),
                                    C_MUTED,
                                );
                            }
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new(&prod.display_name)
                                        .strong()
                                        .size(21.0)
                                        .color(C_TEXT),
                                );
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    pill(
                                        ui,
                                        &format!("v{}", ver.version),
                                        egui::Color32::WHITE,
                                        C_ACCENT,
                                    );
                                    pill(
                                        ui,
                                        &ver.platform,
                                        C_MUTED,
                                        egui::Color32::from_rgb(44, 49, 59),
                                    );
                                    if is_latest {
                                        pill(
                                            ui,
                                            &latest_label,
                                            C_ACCENT_SOFT,
                                            tint_bg(C_ACCENT_SOFT),
                                        );
                                    }
                                    if is_downloaded {
                                        pill(ui, &downloaded_label, C_GREEN, tint_bg(C_GREEN));
                                    }
                                    if ver.disabled {
                                        pill(ui, &disabled_label, C_RED, tint_bg(C_RED));
                                    }
                                });
                            });
                        });
                        ui.add_space(10.0);
                        thin_line(ui);
                        ui.add_space(8.0);

                        // ---------- 构建信息 ----------
                        block_title(ui, &build_info_title, &build_info_desc);
                        inner_box(ui, |ui| {
                            let full = if ver.product_version.is_empty() {
                                ver.base_version.as_str()
                            } else {
                                ver.product_version.as_str()
                            };
                            kv_row(ui, &self.tr("full_version"), full, false);
                            thin_line(ui);
                            kv_row(ui, &self.tr("build_guid"), &ver.build_guid, true);
                            thin_line(ui);
                            kv_row(ui, &self.tr("platform"), &ver.platform, false);
                            thin_line(ui);
                            let size_text = ver
                                .install_size
                                .parse::<u64>()
                                .ok()
                                .filter(|n| *n > 0)
                                .map(format_bytes)
                                .unwrap_or_else(|| dash.to_string());
                            kv_row(ui, &self.tr("size"), &size_text, false);
                            thin_line(ui);
                            let lang_val = self.bi(
                                &format!("{} 种", ver.locales.len()),
                                &format!("{} locales", ver.locales.len()),
                            );
                            kv_row(ui, &self.tr("languages"), &lang_val, false);
                            if !cdn.is_empty() {
                                thin_line(ui);
                                kv_row(ui, "CDN", cdn, false);
                            }
                        });
                        ui.add_space(12.0);

                        // ---------- 依赖组件 ----------
                        if !ver.dependencies.is_empty() {
                            block_title(ui, &deps_title, &deps_desc);
                            inner_box(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                    for dep in &ver.dependencies {
                                        pill(
                                            ui,
                                            &format!("{}  {}", dep.sap_code, dep.version),
                                            C_AMBER,
                                            tint_bg(C_AMBER),
                                        );
                                    }
                                });
                            });
                            ui.add_space(12.0);
                        }

                        // ---------- 安装选项 ----------
                        block_title(ui, &options_title, &options_desc);
                        inner_box(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(&lang_label).size(13.5).color(C_TEXT),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(&lang_desc).size(11.5).color(C_MUTED),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let label = language_name(&self.version.language);
                                        if select_button(ui, 280.0, &label) {
                                            open_lang = true;
                                        }
                                    },
                                );
                            });
                            thin_line(ui);
                            ui.label(egui::RichText::new(&save_label).size(13.5).color(C_TEXT));
                            ui.add_space(2.0);
                            ui.label(egui::RichText::new(&save_desc).size(11.5).color(C_MUTED));
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let btn_w = 92.0;
                                let field_w = (ui.available_width() - btn_w - 8.0).max(140.0);
                                text_field(
                                    ui,
                                    &mut self.version.destination,
                                    &dest_hint,
                                    field_w,
                                );
                                if soft_button(ui, &browse_label, true) {
                                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                        self.version.destination =
                                            folder.to_string_lossy().to_string();
                                    }
                                }
                            });
                        });
                    });
                ui.add_space(6.0);
            });

        // ---------- 主操作（固定在右列底部，不随信息区滚动） ----------
        ui.add_space(8.0);
        card_frame()
            .inner_margin(egui::Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(outer_w - 32.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let dl_label = format!("↓  {}", self.tr("download"));
                    let dl_install_label = format!("↓  {}", self.tr("download_and_install"));
                    if accent_button_lg(ui, &dl_label, true) {
                        start = Some(false);
                    }
                    if soft_button_lg(ui, &dl_install_label, true) {
                        start = Some(true);
                    }
                });
                ui.add_space(8.0);
                notice_box(ui, "!", &self.tr("warning_unverified"), C_AMBER);
            });

        if open_lang {
            self.version.show_language_picker = true;
        }
        if let Some(install_after) = start {
            let dest = self.version.destination.clone();
            let language = self.version.language.clone();
            self.start_download(DownloadRequestData {
                sap_code: sap.to_string(),
                display_name: prod.display_name.clone(),
                version: ver.version.clone(),
                language,
                destination: dest,
                install_after,
                packages: None,
            });
        }
    }

    fn paint_language_picker(
        &mut self,
        ui: &mut egui::Ui,
        prod: &UniqueProduct,
        sap: &str,
    ) {
        let selected_ver = self.version.selected_version.clone();
        let locales = selected_ver
            .as_ref()
            .and_then(|v| prod.versions.get(v))
            .map(|v| v.locales.clone())
            .unwrap_or_default();
        let mut to_select: Option<String> = None;
        let mut close = false;

        let hint = self.bi("搜索语言名称或代码", "Search language name or code");
        let title = self.tr("select_language");
        let empty_text = self.bi("没有匹配的语言", "No matching language");
        let footer = format!("{} · {}  ({})", prod.display_name, sap, selected_ver.as_deref().unwrap_or(""));
        let mut list: Vec<String> = if locales.is_empty() {
            crate::model::SUPPORTED_LANGUAGES
                .iter()
                .map(|(c, _)| (*c).to_string())
                .collect()
        } else {
            locales
        };
        list.sort_by(|a, b| language_name(a).cmp(&language_name(b)));
        list.dedup();
        // 当前选中的语言置顶，打开弹窗即可看到
        let cur_lang = self.version.language.clone();
        if let Some(pos) = list.iter().position(|c| {
            c.eq_ignore_ascii_case(&cur_lang) || normalize_language(c) == cur_lang
        }) {
            let c = list.remove(pos);
            list.insert(0, c);
        }

        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, -30.0])
            .fixed_size([372.0, 500.0])
            .show(ui.ctx(), |ui| {
                ui.set_width(340.0);
                text_field(ui, &mut self.version.lang_search, &hint, 340.0);
                ui.add_space(10.0);
                let q = self.version.lang_search.trim().to_lowercase();
                egui::ScrollArea::vertical()
                    .id_salt("lang_picker_scroll")
                    .max_height(380.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let mut shown = 0usize;
                        for code in &list {
                            let label = language_name(code);
                            if !q.is_empty()
                                && !code.to_lowercase().contains(&q)
                                && !label.to_lowercase().contains(&q)
                            {
                                continue;
                            }
                            shown += 1;
                            let norm = normalize_language(code);
                            let sel = self.version.language.eq_ignore_ascii_case(code)
                                || self.version.language == norm;
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), 34.0),
                                egui::Sense::click(),
                            );
                            let p = ui.painter();
                            if sel {
                                p.rect_filled(
                                    rect,
                                    egui::CornerRadius::same(8),
                                    egui::Color32::from_rgb(27, 50, 84),
                                );
                            } else if resp.hovered() {
                                p.rect_filled(
                                    rect,
                                    egui::CornerRadius::same(8),
                                    C_CARD_HOVER,
                                );
                            }
                            p.text(
                                rect.left_center() + egui::vec2(12.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                &label,
                                egui::FontId::proportional(13.5),
                                if sel {
                                    egui::Color32::WHITE
                                } else {
                                    C_TEXT
                                },
                            );
                            if sel {
                                p.text(
                                    rect.right_center() - egui::vec2(12.0, 0.0),
                                    egui::Align2::RIGHT_CENTER,
                                    "✓",
                                    egui::FontId::proportional(13.0),
                                    C_ACCENT_SOFT,
                                );
                            }
                            if resp.clicked() {
                                to_select = Some(norm);
                                close = true;
                            }
                        }
                        if shown == 0 {
                            ui.add_space(24.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new(empty_text).size(12.5).color(C_MUTED),
                                );
                            });
                        }
                    });
                ui.add_space(8.0);
                thin_line(ui);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(footer).size(11.0).color(C_MUTED),
                        )
                        .truncate(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if soft_button(ui, &self.tr("close"), true) {
                            close = true;
                        }
                    });
                });
            });
        if let Some(code) = to_select {
            self.version.language = code;
        }
        if close {
            self.version.show_language_picker = false;
        }
    }
}
