use crate::api::normalize_language;
use crate::engine::Command;
use crate::model::{format_bytes, Package};
use crate::ui::{
    accent_button, accent_button_lg, card_frame, check_box, chip_button, notice_box, page_header,
    pill, soft_button, soft_button_lg, text_field, tint_bg, App, DownloadRequestData, Page,
    C_ACCENT, C_ACCENT_SOFT, C_AMBER, C_CARD, C_MUTED, C_RED, C_STROKE, C_TEXT,
};
use eframe::egui;
use std::collections::HashSet;

/// 顶部输入区的「小标签 + 输入框」组合
fn labeled_field(ui: &mut egui::Ui, label: &str, value: &mut String, hint: &str, width: f32) {
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(label).size(11.5).color(C_MUTED));
        ui.add_space(4.0);
        text_field(ui, value, hint, width);
    });
}

impl App {
    pub fn paint_custom_download(&mut self, ui: &mut egui::Ui) {
        let back_label = self.bi("返回首页", "Home");
        let title = self.tr("custom_download");
        let subtitle = self.tr("custom_hint");
        if page_header(ui, &back_label, &title, &subtitle) {
            self.page = Page::Home;
            return;
        }

        // ---------- 查询条件卡片 ----------
        let sap_label = self.tr("sap_code");
        let ver_label = self.bi("版本", "Version");
        let lang_label = self.bi("安装语言", "Install language");
        let load_label = self.tr("load_packages");
        let chip_title = self.bi("常用代码：", "Common codes:");
        let quick = [
            ("PHSP", "Photoshop"),
            ("ILST", "Illustrator"),
            ("PPRO", "Premiere"),
            ("AEFT", "After Effects"),
            ("UAM", "Universal Adobe Helper"),
        ];
        let mut pick_sap: Option<&str> = None;

        card_frame()
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    labeled_field(ui, &sap_label, &mut self.custom.sap, "PHSP", 160.0);
                    labeled_field(ui, &ver_label, &mut self.custom.version, "latest", 120.0);
                    labeled_field(ui, &lang_label, &mut self.custom.language, "zh_CN", 130.0);
                    ui.vertical(|ui| {
                        ui.add_space(21.0);
                        if accent_button(ui, &format!("⌕ {}", load_label), !self.custom.loading) {
                            self.load_custom_packages();
                        }
                    });
                });
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    ui.label(egui::RichText::new(chip_title).size(11.5).color(C_MUTED));
                    for (code, name) in quick {
                        if chip_button(ui, &format!("{} {}", code, name)) {
                            pick_sap = Some(code);
                        }
                    }
                });
            });
        if let Some(code) = pick_sap {
            self.custom.sap = code.to_string();
            if self.custom.version.trim().is_empty() {
                self.custom.version = "latest".to_string();
            }
        }
        if !self.custom.error.is_empty() {
            ui.add_space(10.0);
            notice_box(ui, "!", &self.custom.error, C_RED);
        }
        ui.add_space(12.0);

        // ---------- 获取中 ----------
        if self.custom.loading {
            card_frame()
                .inner_margin(egui::Margin::symmetric(20, 26))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.spinner();
                        ui.add_space(8.0);
                        let text = self.bi(
                            "正在从 Adobe 官方接口获取安装包清单…",
                            "Fetching the package list from Adobe…",
                        );
                        ui.label(egui::RichText::new(text).size(13.0).color(C_MUTED));
                    });
                });
            return;
        }

        // ---------- 尚未获取：空状态 ----------
        if self.custom.packages.is_empty() {
            let empty_title = self.bi("尚未获取安装包清单", "No package list yet");
            let empty_hint = self.bi(
                "在上方输入 SAP 代码与版本号（留空或 latest 表示最新版），或点选常用代码，然后点击「获取包清单」。",
                "Enter a SAP code and version above (empty or latest means newest), or pick a common code, then click Load Packages.",
            );
            ui.add_space(24.0);
            card_frame()
                .inner_margin(egui::Margin::same(26))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        let (r, _) = ui.allocate_exact_size(
                            egui::vec2(64.0, 64.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().circle_filled(
                            r.center(),
                            32.0,
                            egui::Color32::from_rgb(44, 50, 60),
                        );
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            "↓",
                            egui::FontId::proportional(26.0),
                            C_ACCENT_SOFT,
                        );
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new(empty_title)
                                .strong()
                                .size(17.0)
                                .color(C_TEXT),
                        );
                        ui.add_space(5.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(empty_hint).size(12.5).color(C_MUTED),
                            )
                            .wrap(),
                        );
                    });
                });
            return;
        }

        // ---------- 汇总 + 工具栏 ----------
        let packages: Vec<Package> = self.custom.packages.clone();
        let total_size: u64 = packages.iter().map(|p| p.size).sum();
        let selected_count = self.custom.selected.len();
        let selected_size: u64 = packages
            .iter()
            .filter(|p| self.custom.selected.contains(&p.name))
            .map(|p| p.size)
            .sum();
        let total_label = self.bi(
            &format!("共 {} 个安装包 · {}", packages.len(), format_bytes(total_size)),
            &format!("{} packages · {}", packages.len(), format_bytes(total_size)),
        );
        let sel_label = self.bi(
            &format!("已选 {} 项 · {}", selected_count, format_bytes(selected_size)),
            &format!("{} selected · {}", selected_count, format_bytes(selected_size)),
        );
        let all_selected = selected_count == packages.len() && !packages.is_empty();
        let all_label = if all_selected {
            self.bi("取消全选", "Deselect all")
        } else {
            self.tr("select_all")
        };
        let search_hint = self.bi("搜索包名或类型", "Search name or kind");

        let mut toggle_all = false;
        let mut action: Option<bool> = None;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            pill(
                ui,
                &self.custom.sap.trim().to_uppercase(),
                egui::Color32::WHITE,
                C_ACCENT,
            );
            pill(
                ui,
                &format!("v{}", self.custom.version),
                C_ACCENT_SOFT,
                tint_bg(C_ACCENT_SOFT),
            );
            if !self.custom.build_guid.is_empty() {
                pill(
                    ui,
                    &self.custom.build_guid,
                    C_MUTED,
                    egui::Color32::from_rgb(44, 49, 59),
                );
            }
            ui.add_space(4.0);
            pill(
                ui,
                &total_label,
                C_MUTED,
                egui::Color32::from_rgb(44, 49, 59),
            );
            pill(ui, &sel_label, C_ACCENT_SOFT, tint_bg(C_ACCENT_SOFT));
        });
        ui.add_space(10.0);

        card_frame()
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    // 清空按钮常驻占位（无内容时透明），避免输入首字后输入框被挤偏
                    let search_empty = self.custom.search.is_empty();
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
                        self.custom.search.clear();
                    }
                    text_field(ui, &mut self.custom.search, &search_hint, 320.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if soft_button(ui, &all_label, !packages.is_empty()) {
                            toggle_all = true;
                        }
                    });
                });
            });
        if toggle_all {
            if all_selected {
                self.custom.selected.clear();
            } else {
                self.custom.selected = packages.iter().map(|p| p.name.clone()).collect();
            }
        }
        ui.add_space(10.0);

        // ---------- 安装包列表 ----------
        let q = self.custom.search.trim().to_lowercase();
        let list_h = (ui.available_height() - 104.0).max(160.0);
        egui::ScrollArea::vertical()
            .id_salt("custom_pkg_scroll")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut shown = 0usize;
                for pkg in &packages {
                    if !q.is_empty()
                        && !pkg.name.to_lowercase().contains(&q)
                        && !pkg.kind.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    shown += 1;
                    let checked = self.custom.selected.contains(&pkg.name);
                    let frame = if checked {
                        egui::Frame::default()
                            .fill(egui::Color32::from_rgb(26, 45, 76))
                            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(0, 96, 196)))
                    } else {
                        egui::Frame::default()
                            .fill(C_CARD)
                            .stroke(egui::Stroke::new(1.0, C_STROKE))
                    };
                    frame
                        .corner_radius(11.0)
                        .inner_margin(egui::Margin::symmetric(14, 9))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                if check_box(ui, checked) {
                                    if checked {
                                        self.custom.selected.remove(&pkg.name);
                                    } else {
                                        self.custom.selected.insert(pkg.name.clone());
                                    }
                                }
                                if !pkg.kind.is_empty() {
                                    pill(
                                        ui,
                                        &pkg.kind,
                                        C_AMBER,
                                        tint_bg(C_AMBER),
                                    );
                                }
                                let size_w = 96.0;
                                let name_w = (ui.available_width() - size_w - 8.0).max(120.0);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(name_w, 24.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&pkg.name)
                                                    .size(13.0)
                                                    .color(C_TEXT),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(format_bytes(pkg.size))
                                                .strong()
                                                .size(13.0)
                                                .color(C_ACCENT_SOFT),
                                        );
                                    },
                                );
                            });
                        });
                }
                if shown == 0 {
                    ui.add_space(26.0);
                    ui.vertical_centered(|ui| {
                        let text = self.bi("没有匹配的安装包", "No matching packages");
                        ui.label(egui::RichText::new(text).size(12.5).color(C_MUTED));
                    });
                }
            });
        ui.add_space(10.0);

        // ---------- 底部操作栏 ----------
        let note = self.bi(
            "下载开始后可在「下载管理」查看进度、暂停或取消",
            "Track, pause or cancel downloads in Downloads",
        );
        let unit_items = self.bi("项", "items");
        card_frame()
            .inner_margin(egui::Margin::symmetric(18, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let head = self.bi("已选", "Selected");
                            ui.label(egui::RichText::new(head).size(12.5).color(C_MUTED));
                            ui.label(
                                egui::RichText::new(format!("{} {}", selected_count, unit_items))
                                    .strong()
                                    .size(15.0)
                                    .color(C_TEXT),
                            );
                            ui.label(
                                egui::RichText::new(format_bytes(selected_size))
                                    .strong()
                                    .size(15.0)
                                    .color(C_ACCENT_SOFT),
                            );
                        });
                        ui.add_space(2.0);
                        ui.label(egui::RichText::new(note).size(11.5).color(C_MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        let enabled = !self.custom.selected.is_empty();
                        let dl = format!("↓  {}", self.tr("download"));
                        let dl_install = format!("↓  {}", self.tr("download_and_install"));
                        if accent_button_lg(ui, &dl, enabled) {
                            action = Some(false);
                        }
                        if soft_button_lg(ui, &dl_install, enabled) {
                            action = Some(true);
                        }
                    });
                });
            });

        if let Some(install_after) = action {
            self.start_custom_download(install_after);
        }
    }

    fn load_custom_packages(&mut self) {
        let sap = self.custom.sap.trim().to_uppercase();
        if sap.is_empty() {
            self.custom.error = self.bi("请输入 SAP 代码", "Please enter a SAP code").to_string();
            return;
        }
        let Some(catalog) = self.catalog.as_ref() else {
            self.custom.error = self
                .bi("产品目录尚未加载，请稍候重试", "Catalog is not loaded yet, try again shortly")
                .to_string();
            return;
        };
        let Some(prod) = catalog.products.get(&sap) else {
            self.custom.error = self.bi(
                &format!("产品目录中不存在 SAP 代码 {}", sap),
                &format!("SAP code {} does not exist in the catalog", sap),
            );
            return;
        };
        let ver = self.custom.version.trim().to_lowercase();
        let version_info = if ver.is_empty() || ver == "latest" {
            prod.latest_version().cloned()
        } else {
            prod.versions.get(&ver).cloned()
        };
        let Some(info) = version_info else {
            self.custom.error = self.bi(
                &format!("{} 没有版本 {}", sap, ver),
                &format!("{} has no version {}", sap, ver),
            );
            return;
        };
        self.custom.version = info.version.clone();
        self.custom.build_guid = info.build_guid.clone();
        self.custom.cdn = catalog.cdn.clone();
        self.custom.loading = true;
        self.custom.error.clear();
        self.custom.packages.clear();
        self.custom.selected = HashSet::new();
        let _ = self.engine.tx.send(Command::FetchAppJson {
            key: info.build_guid.clone(),
            build_guid: info.build_guid.clone(),
        });
    }

    fn start_custom_download(&mut self, install_after: bool) {
        let packages: Vec<_> = self
            .custom
            .packages
            .iter()
            .filter(|p| self.custom.selected.contains(&p.name))
            .cloned()
            .collect();
        if packages.is_empty() {
            return;
        }
        let sap = self.custom.sap.trim().to_uppercase();
        self.start_download(DownloadRequestData {
            sap_code: sap.clone(),
            display_name: sap,
            version: self.custom.version.clone(),
            language: normalize_language(&self.custom.language),
            destination: self.settings.download_dir.clone(),
            install_after,
            packages: Some(packages),
        });
    }
}
