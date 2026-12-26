use crate::engine::{Command, SETUP_EXE, UNINSTALLER_EXE};
use crate::model::{language_display, APP_NAME, APP_VERSION, GITHUB_URL, SUPPORTED_LANGUAGES};
use crate::ui::{
    card_frame, danger_button, page_header, segmented, soft_button, App, Page, C_ACCENT_SOFT,
    C_CARD, C_GREEN, C_INNER, C_MUTED, C_RED, C_STROKE, C_TEXT,
};
use eframe::egui;

// ======================= 本页专用小组件 =======================

/// 左侧导航项：标题 + 说明，选中时左侧出现蓝色竖条并高亮底色
fn nav_item(ui: &mut egui::Ui, width: f32, title: &str, desc: &str, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, 50.0), egui::Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    if selected {
        p.rect_filled(
            rect,
            egui::CornerRadius::same(10),
            egui::Color32::from_rgb(27, 50, 84),
        );
        let bar = egui::Rect::from_min_size(
            rect.min + egui::vec2(0.0, 12.0),
            egui::vec2(3.0, 26.0),
        );
        p.rect_filled(bar, egui::CornerRadius::same(2), C_ACCENT_SOFT);
    } else if hovered {
        p.rect_filled(
            rect,
            egui::CornerRadius::same(10),
            egui::Color32::from_rgb(44, 49, 60),
        );
    }
    p.text(
        rect.min + egui::vec2(16.0, 17.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(14.5),
        if selected {
            egui::Color32::WHITE
        } else {
            egui::Color32::from_rgb(216, 222, 232)
        },
    );
    p.text(
        rect.min + egui::vec2(16.0, 35.0),
        egui::Align2::LEFT_CENTER,
        desc,
        egui::FontId::proportional(11.0),
        C_MUTED,
    );
    resp.clicked()
}

/// 细分隔线
fn divider(ui: &mut egui::Ui) {
    ui.add_space(14.0);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(r, egui::CornerRadius::same(0), egui::Color32::from_rgb(52, 58, 70));
    ui.add_space(14.0);
}

/// 分区标题 + 说明
fn group_title(ui: &mut egui::Ui, title: &str, desc: &str) {
    ui.label(
        egui::RichText::new(title)
            .strong()
            .size(17.0)
            .color(C_TEXT),
    );
    if !desc.is_empty() {
        ui.add_space(3.0);
        ui.label(egui::RichText::new(desc).size(12.0).color(C_MUTED));
    }
    ui.add_space(16.0);
}

/// 小分组标签
fn sub_title(ui: &mut egui::Ui, title: &str, desc: &str) {
    ui.label(
        egui::RichText::new(title)
            .strong()
            .size(13.5)
            .color(C_TEXT),
    );
    if !desc.is_empty() {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(desc).size(11.5).color(C_MUTED));
    }
    ui.add_space(8.0);
}

/// 左标题/说明 + 右控件的设置行
fn setting_row(ui: &mut egui::Ui, title: &str, desc: &str, add: impl FnOnce(&mut egui::Ui)) {
    let avail = ui.available_width();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((avail - 260.0).max(160.0));
            ui.label(egui::RichText::new(title).size(14.0).color(C_TEXT));
            if !desc.is_empty() {
                ui.add_space(2.0);
                ui.label(egui::RichText::new(desc).size(11.5).color(C_MUTED));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add(ui);
        });
    });
    ui.add_space(8.0);
}

/// 上方标签/说明 + 下方整行控件（用于路径输入框）
fn field_block(ui: &mut egui::Ui, label: &str, desc: &str, add: impl FnOnce(&mut egui::Ui)) {
    if !label.is_empty() {
        ui.label(egui::RichText::new(label).size(13.5).color(C_TEXT));
    }
    if !desc.is_empty() {
        ui.add_space(2.0);
        ui.label(egui::RichText::new(desc).size(11.5).color(C_MUTED));
    }
    ui.add_space(6.0);
    add(ui);
    ui.add_space(14.0);
}

/// 图标文字说明框
fn notice_box(ui: &mut egui::Ui, tooltip: &str, text: &str) {
    egui::Frame::default()
        .fill(egui::Color32::from_rgb(34, 40, 50))
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(56, 66, 84)))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tooltip)
                        .strong()
                        .size(13.0)
                        .color(C_ACCENT_SOFT),
                );
                ui.label(egui::RichText::new(text).size(12.5).color(C_MUTED));
            });
        });
}

/// 关于页的信息行
fn info_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(key).size(12.5).color(C_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(value).size(13.0).color(C_TEXT));
        });
    });
    ui.add_space(7.0);
}

/// 语言选择卡片
fn lang_card(ui: &mut egui::Ui, title: &str, sub: &str, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(230.0, 78.0), egui::Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    let bg = if selected {
        egui::Color32::from_rgb(26, 48, 80)
    } else if hovered {
        egui::Color32::from_rgb(46, 51, 62)
    } else {
        C_CARD
    };
    let stroke = egui::Stroke::new(
        if selected { 1.5 } else { 1.0 },
        if selected { C_ACCENT_SOFT } else { C_STROKE },
    );
    p.rect(
        rect,
        egui::CornerRadius::same(12),
        bg,
        stroke,
        egui::StrokeKind::Inside,
    );
    let c = rect.min + egui::vec2(26.0, 39.0);
    p.circle_stroke(
        c,
        8.0,
        egui::Stroke::new(
            1.5,
            if selected {
                C_ACCENT_SOFT
            } else {
                egui::Color32::from_rgb(110, 118, 132)
            },
        ),
    );
    if selected {
        p.circle_filled(c, 4.0, C_ACCENT_SOFT);
    }
    p.text(
        rect.min + egui::vec2(46.0, 29.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(15.5),
        C_TEXT,
    );
    p.text(
        rect.min + egui::vec2(46.0, 50.0),
        egui::Align2::LEFT_CENTER,
        sub,
        egui::FontId::proportional(11.5),
        C_MUTED,
    );
    resp.clicked()
}

impl App {
    pub fn paint_settings(&mut self, ui: &mut egui::Ui) {
        let back_label = self.bi("返回首页", "Home");
        let title = self.tr("settings");
        let subtitle = self.bi(
            "调整接口版本、下载与安装位置以及界面偏好",
            "Configure API version, folders and interface preferences",
        );
        if page_header(ui, &back_label, &title, &subtitle) {
            self.page = Page::Home;
            return;
        }

        let sections: Vec<(String, String)> = vec![
            (
                self.tr("general"),
                self.bi("接口版本与运行环境", "API version & environment"),
            ),
            (
                self.tr("downloads_settings"),
                self.bi("目录、安装语言与并发", "Folders, language & concurrency"),
            ),
            (
                self.tr("interface_language"),
                self.bi("App 显示语言", "App display language"),
            ),
            (
                self.tr("about"),
                self.bi("版本信息与声明", "Version & notices"),
            ),
        ];
        let mut chosen: Option<usize> = None;
        let mut goto_log = false;
        let setup_ok = std::path::Path::new(SETUP_EXE).is_file();

        ui.horizontal_top(|ui| {
            // ---------- 左侧导航 ----------
            ui.vertical(|ui| {
                ui.set_width(230.0);
                card_frame()
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(210.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for (i, (t, d)) in sections.iter().enumerate() {
                            if nav_item(ui, 210.0, t, d, self.settings_state.section == i) {
                                chosen = Some(i);
                            }
                        }
                        ui.add_space(4.0);
                        divider(ui);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("●")
                                    .size(11.0)
                                    .color(if setup_ok { C_GREEN } else { C_RED }),
                            );
                            ui.label(
                                egui::RichText::new(self.tr("install_progress"))
                                    .strong()
                                    .size(13.0)
                                    .color(C_TEXT),
                            );
                        });
                        ui.add_space(3.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(if setup_ok {
                                    self.tr("setup_found")
                                } else {
                                    self.tr("setup_missing")
                                })
                                .size(11.5)
                                .color(C_MUTED),
                            )
                            .truncate(),
                        );
                        ui.add_space(8.0);
                        let log_label = self.bi("查看安装 / 卸载日志 →", "View install / uninstall log →");
                        if soft_button(ui, &log_label, true) {
                            goto_log = true;
                        }
                    });
            });
            ui.add_space(14.0);
            // ---------- 右侧内容卡片 ----------
            ui.vertical(|ui| {
                let outer_w = ui.available_width();
                card_frame()
                    .inner_margin(egui::Margin::same(22))
                    .show(ui, |ui| {
                        ui.set_width(outer_w - 44.0);
                        match self.settings_state.section {
                            0 => self.paint_settings_general(ui),
                            1 => self.paint_settings_downloads(ui),
                            2 => self.paint_settings_language(ui),
                            _ => self.paint_settings_about(ui),
                        }
                    });
            });
        });

        if goto_log {
            self.page = Page::InstallProgress;
        } else if let Some(i) = chosen {
            self.settings_state.section = i;
        }
    }

    // ---------- 通用 ----------
    fn paint_settings_general(&mut self, ui: &mut egui::Ui) {
        let title = self.tr("general");
        let desc = self.bi(
            "选择 Adobe 官方产品目录的接口版本与目标平台",
            "Choose the Adobe catalog API version and target platform",
        );
        group_title(ui, &title, &desc);

        let api_idx = match self.settings.api_version.as_str() {
            "4" => 0,
            "5" => 1,
            _ => 2,
        };
        let api_title = self.tr("api_version");
        let api_desc = self.bi(
            "默认 v6；若目录加载失败可在 v5 / v4 间切换后刷新",
            "Default v6; switch to v5/v4 if the catalog fails to load",
        );
        let mut new_api: Option<usize> = None;
        setting_row(ui, &api_title, &api_desc, |ui| {
            new_api = segmented(ui, &["v4", "v5", "v6"], api_idx);
        });
        if let Some(i) = new_api {
            self.settings.api_version = ["4", "5", "6"][i].to_string();
            self.settings.save();
            self.refresh_catalog(false);
        }

        let plat_idx = if self.settings.platform == "winarm64" { 1 } else { 0 };
        let plat_title = self.tr("platform");
        let plat_desc = self.bi(
            "下载的程序包所对应的 Windows 平台架构",
            "Windows architecture of the downloaded packages",
        );
        let mut new_plat: Option<usize> = None;
        setting_row(ui, &plat_title, &plat_desc, |ui| {
            new_plat = segmented(ui, &["win64", "winarm64"], plat_idx);
        });
        if let Some(i) = new_plat {
            self.settings.platform = ["win64", "winarm64"][i].to_string();
            self.settings.save();
            self.refresh_catalog(false);
        }

        let lang_idx = if self.settings.ui_language.to_lowercase().starts_with("zh") { 0 } else { 1 };
        let lang_title = self.tr("interface_language");
        let lang_desc = self.bi("工具界面显示语言，切换后立即生效", "Tool UI language, applied immediately");
        let mut new_lang: Option<usize> = None;
        setting_row(ui, &lang_title, &lang_desc, |ui| {
            new_lang = segmented(ui, &["简体中文", "English"], lang_idx);
        });
        if let Some(i) = new_lang {
            self.settings.ui_language = if i == 0 { "zh_CN" } else { "en_US" }.to_string();
            self.settings.save();
        }

        divider(ui);

        // Adobe 官方安装器状态
        let inst_title = self.tr("install_progress");
        let found = std::path::Path::new(SETUP_EXE).is_file();
        sub_title(
            ui,
            &inst_title,
            &self.bi(
                "安装 Adobe 软件需本机已安装 Adobe Creative Cloud 桌面组件",
                "Installing Adobe apps requires the Adobe Creative Cloud desktop components",
            ),
        );
        egui::Frame::default()
            .fill(C_INNER)
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(54, 60, 72)))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("●")
                            .size(12.0)
                            .color(if found { C_GREEN } else { C_RED }),
                    );
                    ui.label(
                        egui::RichText::new(if found {
                            self.tr("setup_found")
                        } else {
                            self.tr("setup_missing")
                        })
                        .strong()
                        .size(13.0)
                        .color(C_TEXT),
                    );
                });
                ui.add_space(5.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(SETUP_EXE)
                            .monospace()
                            .size(11.5)
                            .color(C_MUTED),
                    )
                    .truncate(),
                );
                if !found {
                    ui.add_space(6.0);
                    ui.hyperlink_to(
                        self.bi(
                            "前往 Adobe Creative Cloud 官方下载页面 →",
                            "Get Adobe Creative Cloud desktop →",
                        ),
                        crate::model::ADOBE_CC_DOWNLOAD_PAGE,
                    );
                }
            });
        ui.add_space(16.0);

        // 卸载器
        let un_title = self.bi("卸载 Adobe 应用", "Uninstall Adobe apps");
        let un_desc = self.bi(
            "调用官方 AdobeUninstaller.exe（参数来自 Adobe 官方文档）",
            "Launches the official AdobeUninstaller.exe (flags from Adobe documentation)",
        );
        sub_title(ui, &un_title, &un_desc);
        ui.add(
            egui::Label::new(
                egui::RichText::new(format!("\"{}\" --list", UNINSTALLER_EXE))
                    .monospace()
                    .size(11.5)
                    .color(C_MUTED),
            )
            .truncate(),
        );
        ui.add_space(10.0);
        let b_list = self.bi("运行卸载器 --list", "Run uninstaller --list");
        let b_all = self.bi("卸载全部 Adobe 应用 (--all)", "Uninstall all Adobe apps (--all)");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if soft_button(ui, &b_list, true) {
                let _ = self.engine.tx.send(Command::LaunchUninstall {
                    args: "--list".into(),
                });
                self.page = Page::InstallProgress;
            }
            if danger_button(ui, &b_all, true) {
                let _ = self.engine.tx.send(Command::LaunchUninstall {
                    args: "--all".into(),
                });
                self.page = Page::InstallProgress;
            }
        });
    }

    // ---------- 下载与安装 ----------
    fn paint_settings_downloads(&mut self, ui: &mut egui::Ui) {
        let title = self.tr("downloads_settings");
        let desc = self.bi(
            "设置任务包与安装的目标位置、默认安装语言及同时下载数量",
            "Set target folders, default install language and parallel downloads",
        );
        group_title(ui, &title, &desc);

        let browse = self.tr("browse");
        let l_dl = self.tr("download_dir");
        let l_in = self.tr("install_dir");
        let d_dl = self.bi(
            "下载的安装包、application.json 与 driver.xml 保存在此",
            "Downloaded packages, application.json and driver.xml are stored here",
        );
        let d_in = self.bi(
            "写入 driver.xml 的 InstallDir；实际安装目录仍由 Adobe 安装器决定",
            "Written to driver.xml as InstallDir; the actual folder is decided by Adobe Setup",
        );

        sub_title(ui, &self.bi("存储位置", "Storage"), "");
        field_block(ui, &l_dl, &d_dl, |ui| {
            ui.horizontal(|ui| {
                let edit_w = (ui.available_width() - 86.0).max(160.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings.download_dir)
                        .desired_width(edit_w),
                );
                if soft_button(ui, &browse, true) {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.settings.download_dir = folder.to_string_lossy().to_string();
                        self.settings.save();
                    }
                }
            });
        });
        field_block(ui, &l_in, &d_in, |ui| {
            ui.horizontal(|ui| {
                let edit_w = (ui.available_width() - 86.0).max(160.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.settings.install_dir)
                        .desired_width(edit_w),
                );
                if soft_button(ui, &browse, true) {
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.settings.install_dir = folder.to_string_lossy().to_string();
                        self.settings.save();
                    }
                }
            });
        });

        divider(ui);

        sub_title(
            ui,
            &self.bi("安装语言", "Install language"),
            &self.bi(
                "开启后，版本选择页默认使用下面的语言；关闭则按你手动选择",
                "When enabled, the version picker defaults to this language",
            ),
        );
        let use_default_label = self.tr("use_default_language");
        if ui
            .checkbox(
                &mut self.settings.use_default_language,
                egui::RichText::new(&use_default_label).size(13.5),
            )
            .changed()
        {
            self.settings.save();
        }
        ui.add_space(8.0);
        let def_lang_label = self.bi("默认语言", "Default language");
        let cur_lang_text = language_display(&self.settings.default_language);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&def_lang_label).size(12.5).color(C_MUTED));
            egui::ComboBox::from_id_salt("default_language")
                .selected_text(cur_lang_text)
                .width(260.0)
                .show_ui(ui, |ui| {
                    for (code, _) in SUPPORTED_LANGUAGES {
                        let sel = self.settings.default_language == *code;
                        if ui.selectable_label(sel, language_display(code)).clicked() && !sel {
                            self.settings.default_language = (*code).to_string();
                            self.settings.save();
                        }
                    }
                });
        });
        ui.add_space(14.0);

        divider(ui);

        let conc_title = self.tr("concurrency");
        let conc_desc = self.bi(
            "同时下载的文件数（1 - 8）；过大可能触发 CDN 限速",
            "Simultaneous file downloads (1-8); too high may hit CDN limits",
        );
        ui.label(egui::RichText::new(&conc_title).size(13.5).color(C_TEXT));
        ui.add_space(2.0);
        ui.label(egui::RichText::new(&conc_desc).size(11.5).color(C_MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let mut n = self.settings.concurrency;
            if ui
                .add(egui::Slider::new(&mut n, 1..=8).show_value(true))
                .changed()
            {
                self.settings.concurrency = n;
                self.settings.save();
            }
        });
    }

    // ---------- 界面语言 ----------
    fn paint_settings_language(&mut self, ui: &mut egui::Ui) {
        let title = self.tr("interface_language");
        let desc = self.bi(
            "切换 Adobe Downloader 的界面显示语言，点击后立即生效",
            "Switch the display language of Adobe Downloader, applied immediately",
        );
        group_title(ui, &title, &desc);

        let cur = self.settings.ui_language.clone();
        let mut choose: Option<&'static str> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            if lang_card(ui, "简体中文", "Chinese (Simplified)", cur == "zh_CN") {
                choose = Some("zh_CN");
            }
            if lang_card(ui, "English", "English (US)", cur == "en_US") {
                choose = Some("en_US");
            }
        });
        if let Some(c) = choose {
            self.settings.ui_language = c.to_string();
            self.settings.save();
        }
        ui.add_space(18.0);
        let tip = self.bi(
            "此处仅影响本工具界面。要修改 Adobe 软件的安装语言，请到「下载与安装」设置默认语言，或在版本选择页按该版本实际支持的语言选择。",
            "This only affects the tool UI. To change the Adobe install language, set the default under Downloads & Install or choose it on the version page.",
        );
        notice_box(ui, "i", &tip);
    }

    // ---------- 关于 ----------
    fn paint_settings_about(&mut self, ui: &mut egui::Ui) {
        let title = format!("关于 {}", APP_NAME);
        let desc = self.bi(
            "Windows 图形版 · Rust + egui 实现",
            "Windows GUI edition · built with Rust + egui",
        );
        group_title(ui, &title, &desc);

        // 头部卡片：图标块 + 名称/版本
        egui::Frame::default()
            .fill(C_INNER)
            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(54, 60, 72)))
            .corner_radius(12.0)
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        r,
                        egui::CornerRadius::same(14),
                        egui::Color32::from_rgb(0, 102, 220),
                    );
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "A",
                        egui::FontId::proportional(28.0),
                        egui::Color32::WHITE,
                    );
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(APP_NAME)
                                    .strong()
                                    .size(19.0)
                                    .color(C_TEXT),
                            );
                            ui.add_space(4.0);
                            crate::ui::pill(
                                ui,
                                &format!("v{}", APP_VERSION),
                                C_ACCENT_SOFT,
                                crate::ui::tint_bg(C_ACCENT_SOFT),
                            );
                        });
                        ui.add_space(3.0);
                        ui.label(
                            egui::RichText::new(self.bi(
                                "Adobe 官方渠道下载与安装辅助工具",
                                "Helper for downloading and installing Adobe apps from official channels",
                            ))
                            .size(12.5)
                            .color(C_MUTED),
                        );
                    });
                });
            });
        ui.add_space(16.0);

        info_row(ui, &self.bi("版本", "Version"), APP_VERSION);
        info_row(
            ui,
            &self.bi("实现语言", "Language"),
            "Rust + egui / eframe",
        );
        info_row(
            ui,
            &self.bi("上游界面参考", "Upstream UI reference"),
            "shaliuxin/Adobe-Downloader (GPLv3)",
        );
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(self.bi("项目主页", "Project")).size(12.5).color(C_MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.hyperlink_to("GitHub", GITHUB_URL);
            });
        });
        ui.add_space(16.0);

        divider(ui);
        let disclaimer = format!(
            "{} {}",
            self.bi(
                "Adobe Downloader 中的所有 Adobe 应用均来自 Adobe 官方渠道，并非破解版本。",
                "All Adobe apps downloaded by Adobe Downloader come from official Adobe channels, not cracks.",
            ),
            self.tr("warning_unverified")
        );
        notice_box(ui, "!", &disclaimer);
    }
}
