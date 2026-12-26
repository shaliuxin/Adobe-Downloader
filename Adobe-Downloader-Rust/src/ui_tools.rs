use crate::cleanup::CleanupItem;
use crate::engine::Command;
use crate::model::format_bytes;
use crate::ui::{
    accent_button, block_title, card_frame, check_box, chip_button, danger_button, draw_progress,
    notice_box, page_header, pill, soft_button, text_field, tint_bg, App, Page, C_ACCENT_SOFT,
    C_AMBER, C_CARD, C_GREEN, C_MUTED, C_RED, C_STROKE, C_TEXT,
};
use eframe::egui;

impl App {
    pub fn paint_cleanup(&mut self, ui: &mut egui::Ui) {
        let back = self.bi("返回首页", "Home");
        let title = self.tr("cleanup");
        let subtitle = self.bi(
            "扫描本机 Adobe 残留缓存、配置与临时文件，勾选后移入回收站（可随时还原）",
            "Scan local Adobe caches, settings and temp files; selected items go to the Recycle Bin",
        );
        if page_header(ui, &back, &title, &subtitle) {
            self.page = Page::Home;
            return;
        }

        let items: Vec<CleanupItem> = self.cleanup.items.clone();
        let scanning = self.cleanup.scanning;
        let total_size: u64 = items.iter().map(|i| i.size_bytes).sum();
        let selected_size: u64 = items
            .iter()
            .filter(|i| self.cleanup.selected.contains(&i.path))
            .map(|i| i.size_bytes)
            .sum();
        let selected_count = items
            .iter()
            .filter(|i| self.cleanup.selected.contains(&i.path))
            .count();
        let all_selected = !items.is_empty() && selected_count == items.len();

        // ---------- 操作条 ----------
        let scan_label = self.tr("scan");
        let scanning_text = self.bi("正在扫描残留内容…", "Scanning for leftovers…");
        let found_label = self.bi(
            &format!("共发现 {} 项 · {}", items.len(), format_bytes(total_size)),
            &format!("{} items found · {}", items.len(), format_bytes(total_size)),
        );
        let sel_label = self.bi(
            &format!("已选 {} 项 · {}", selected_count, format_bytes(selected_size)),
            &format!("{} selected · {}", selected_count, format_bytes(selected_size)),
        );
        let toggle_label = if all_selected {
            self.bi("取消全选", "Deselect all")
        } else {
            self.tr("select_all")
        };
        let mut scan_clicked = false;
        let mut toggle_all = false;
        card_frame()
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if accent_button(ui, &scan_label, !scanning) {
                        scan_clicked = true;
                    }
                    if scanning {
                        ui.spinner();
                        ui.label(egui::RichText::new(&scanning_text).size(12.5).color(C_MUTED));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if !items.is_empty() && soft_button(ui, &toggle_label, !scanning) {
                            toggle_all = true;
                        }
                        if selected_count > 0 {
                            pill(ui, &sel_label, C_ACCENT_SOFT, tint_bg(C_ACCENT_SOFT));
                        }
                        if !items.is_empty() {
                            pill(
                                ui,
                                &found_label,
                                C_MUTED,
                                egui::Color32::from_rgb(44, 49, 59),
                            );
                        }
                    });
                });
            });
        if scan_clicked {
            self.cleanup.scanning = true;
            self.cleanup.message.clear();
            let _ = self.engine.tx.send(Command::ScanCleanup);
        }
        if toggle_all {
            if all_selected {
                self.cleanup.selected.clear();
            } else {
                self.cleanup.selected = items.iter().map(|i| i.path.clone()).collect();
            }
        }
        ui.add_space(10.0);

        // ---------- 上次清理结果提示 ----------
        if !self.cleanup.message.is_empty() {
            let msg = self.cleanup.message.clone();
            let failed = msg.contains("失败") || msg.to_lowercase().contains("fail");
            let accent = if failed { C_AMBER } else { C_GREEN };
            notice_box(ui, if failed { "!" } else { "✓" }, &msg, accent);
            ui.add_space(10.0);
        }

        // ---------- 尚未扫描 / 无残留 ----------
        if items.is_empty() {
            if scanning {
                card_frame()
                    .inner_margin(egui::Margin::symmetric(20, 30))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.spinner();
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(&scanning_text)
                                    .size(13.0)
                                    .color(C_MUTED),
                            );
                        });
                    });
                return;
            }
            let scanned_before = !self.cleanup.message.is_empty();
            let empty_title = if scanned_before {
                self.bi("没有发现可清理的 Adobe 残留", "No Adobe leftovers found")
            } else {
                self.bi("尚未扫描", "Not scanned yet")
            };
            let empty_hint = if scanned_before {
                self.bi(
                    "本机 Adobe 缓存与临时目录已经很干净，可随时重新扫描。",
                    "Adobe caches and temp folders are already clean; scan again anytime.",
                )
            } else {
                self.bi(
                    "点击上方「扫描」检查 Adobe 本地缓存、用户配置与临时目录占用的空间。",
                    "Click Scan above to inspect Adobe local caches, user settings and temp folders.",
                )
            };
            ui.add_space(26.0);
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
                            if scanned_before { "✓" } else { "◎" },
                            egui::FontId::proportional(26.0),
                            if scanned_before { C_GREEN } else { C_ACCENT_SOFT },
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

        // ---------- 按类别分组展示 ----------
        let mut groups: Vec<(String, Vec<&CleanupItem>)> = Vec::new();
        for item in &items {
            if let Some(g) = groups.iter_mut().find(|(c, _)| c == &item.category) {
                g.1.push(item);
            } else {
                groups.push((item.category.clone(), vec![item]));
            }
        }
        let files_unit = self.bi("个文件", "files");
        let list_h = (ui.available_height() - 118.0).max(160.0);
        egui::ScrollArea::vertical()
            .id_salt("cleanup_list_scroll")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (ci, (cat, list)) in groups.iter().enumerate() {
                    if ci > 0 {
                        ui.add_space(14.0);
                    }
                    let cat_size: u64 = list.iter().map(|i| i.size_bytes).sum();
                    let cat_meta = self.bi(
                        &format!("{} 项 · {}", list.len(), format_bytes(cat_size)),
                        &format!("{} items · {}", list.len(), format_bytes(cat_size)),
                    );
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(cat)
                                .strong()
                                .size(13.5)
                                .color(C_TEXT),
                        );
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new(cat_meta).size(11.5).color(C_MUTED));
                    });
                    ui.add_space(6.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for item in list {
                        let checked = self.cleanup.selected.contains(&item.path);
                        let frame = if checked {
                            egui::Frame::default()
                                .fill(egui::Color32::from_rgb(26, 45, 76))
                                .stroke(egui::Stroke::new(
                                    1.0,
                                    egui::Color32::from_rgb(0, 96, 196),
                                ))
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
                                            self.cleanup.selected.remove(&item.path);
                                        } else {
                                            self.cleanup.selected.insert(item.path.clone());
                                        }
                                    }
                                    ui.vertical(|ui| {
                                        let meta_w = 110.0;
                                        ui.set_width(
                                            (ui.available_width() - meta_w).max(140.0),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&item.path)
                                                    .size(13.0)
                                                    .color(C_TEXT),
                                            )
                                            .truncate(),
                                        );
                                        ui.add_space(2.0);
                                        let meta = self.bi(
                                            &format!(
                                                "{} {} · {}",
                                                item.file_count,
                                                files_unit,
                                                format_bytes(item.size_bytes)
                                            ),
                                            &format!(
                                                "{} {} · {}",
                                                item.file_count,
                                                files_unit,
                                                format_bytes(item.size_bytes)
                                            ),
                                        );
                                        ui.label(
                                            egui::RichText::new(meta)
                                                .size(11.5)
                                                .color(C_MUTED),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            pill(
                                                ui,
                                                &format_bytes(item.size_bytes),
                                                C_AMBER,
                                                tint_bg(C_AMBER),
                                            );
                                        },
                                    );
                                });
                            });
                    }
                }
                ui.add_space(4.0);
            });
        ui.add_space(10.0);

        // ---------- 底部操作栏 ----------
        let unit_items = self.bi("项", "items");
        let clean_label = self.tr("clean_selected");
        let clean_note = self.bi(
            "所选内容将移入 Windows 回收站，可随时从回收站还原；不会删除已安装的软件。",
            "Selected items are moved to the Windows Recycle Bin and can be restored; installed apps are untouched.",
        );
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
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "{} {} · {}",
                                        selected_count,
                                        unit_items,
                                        format_bytes(selected_size)
                                    ))
                                    .strong()
                                    .size(15.0)
                                    .color(C_TEXT),
                                )
                                .truncate(),
                            );
                        });
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&clean_note).size(11.5).color(C_MUTED),
                            )
                            .truncate(),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if danger_button(ui, &clean_label, selected_count > 0 && !scanning) {
                            self.cleanup.confirm = true;
                        }
                    });
                });
            });

        // ---------- 确认弹窗 ----------
        if self.cleanup.confirm {
            let q_title = self.bi("确认清理", "Confirm cleanup");
            let q_body = self.tr("cleanup_confirm");
            let q_hint = self.bi(
                "所选项目将移入 Windows 回收站，可直接恢复。",
                "Selected items will be moved to the Windows Recycle Bin and can be restored.",
            );
            let q_summary = self.bi(
                &format!(
                    "即将移入回收站：{} {} · {}",
                    selected_count,
                    unit_items,
                    format_bytes(selected_size)
                ),
                &format!(
                    "Moving to Recycle Bin: {} {} · {}",
                    selected_count,
                    unit_items,
                    format_bytes(selected_size)
                ),
            );
            let cancel_label = self.tr("cancel");
            let confirm_label = self.bi("移入回收站", "Move to Recycle Bin");
            egui::Window::new(q_title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
                .show(ui.ctx(), |ui| {
                    ui.set_width(380.0);
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(egui::RichText::new(q_body).size(13.5).color(C_TEXT))
                            .wrap(),
                    );
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(egui::RichText::new(&q_hint).size(12.0).color(C_MUTED))
                            .wrap(),
                    );
                    ui.add_space(10.0);
                    pill(ui, &q_summary, C_AMBER, tint_bg(C_AMBER));
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if soft_button(ui, &cancel_label, true) {
                            self.cleanup.confirm = false;
                        }
                        if danger_button(ui, &confirm_label, true) {
                            let paths: Vec<String> =
                                self.cleanup.selected.iter().cloned().collect();
                            let _ = self
                                .engine
                                .tx
                                .send(Command::ExecuteCleanup { paths });
                            self.cleanup.confirm = false;
                        }
                    });
                });
        }
    }

    pub fn paint_install_progress(&mut self, ui: &mut egui::Ui) {
        let back = self.bi("返回首页", "Home");
        let title = self.tr("install_progress");
        let subtitle = self.bi(
            "内置安装引擎的实时进度与日志，并可调用 Adobe 官方卸载器管理已安装产品",
            "Live progress and logs of the built-in install engine, plus the official Adobe uninstaller",
        );
        if page_header(ui, &back, &title, &subtitle) {
            self.page = Page::Home;
            return;
        }

        let ctx = ui.ctx().clone();
        let lines_count = self.logs.len();
        let logs_meta = self.bi(
            &format!("{} 行日志", lines_count),
            &format!("{} log lines", lines_count),
        );

        // ---------- 安装状态卡（内置安装引擎进度） ----------
        let active = self.install.active;
        let done = self.install.done;
        let ok = self.install.ok;
        let percent = self.install.percent.clamp(0.0, 1.0);
        let status_msg = if self.install.message.is_empty() {
            self.bi(
                "暂无安装任务：在下载页对已完成的任务点击“安装”，或勾选“下载后自动安装”",
                "No install job yet: click Install on a completed task, or tick install-after-download",
            )
        } else {
            self.install.message.clone()
        };
        let summary = self.install.summary.clone();
        let engine_pill = self.bi("内置安装引擎", "Built-in install engine");
        let st_title = self.bi("安装状态", "Install status");
        let st_desc = self.bi(
            "由程序内置引擎部署文件、写入注册表并创建快捷方式，安装过程中会弹出系统 UAC 授权",
            "The built-in engine deploys files, writes registry entries and creates shortcuts; Windows UAC will prompt",
        );
        let state_pill = if active {
            self.bi("安装中", "Installing")
        } else if done && ok {
            self.bi("安装成功", "Installed")
        } else if done && !ok {
            self.bi("安装失败", "Failed")
        } else {
            self.bi("空闲", "Idle")
        };
        let state_col = if active {
            C_ACCENT_SOFT
        } else if done && ok {
            C_GREEN
        } else if done && !ok {
            C_RED
        } else {
            C_MUTED
        };
        card_frame()
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                block_title(ui, &st_title, &st_desc);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    pill(
                        ui,
                        &format!("● {}", state_pill),
                        state_col,
                        tint_bg(state_col),
                    );
                    pill(ui, &engine_pill, C_ACCENT_SOFT, tint_bg(C_ACCENT_SOFT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.1}%", percent * 100.0))
                                .strong()
                                .size(13.0)
                                .color(C_TEXT),
                        );
                    });
                });
                ui.add_space(10.0);
                let bar_col = if done && !ok {
                    C_RED
                } else if done && ok {
                    C_GREEN
                } else {
                    C_ACCENT_SOFT
                };
                draw_progress(ui, percent, bar_col, 10.0);
                ui.add_space(8.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&status_msg).size(12.5).color(C_TEXT),
                    )
                    .wrap(),
                );
                if done && !ok && !summary.is_empty() {
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(format!("详情：{}", summary))
                                .size(12.0)
                                .color(C_MUTED),
                        )
                        .wrap(),
                    );
                }
            });
        ui.add_space(10.0);

        // ---------- Creative Cloud 桌面版依赖提示 ----------
        if done && ok && !cc_desktop_installed() {
            let cc_title = self.bi(
                "未检测到 Creative Cloud 桌面版",
                "Creative Cloud desktop app not detected",
            );
            let cc_desc = self.bi(
                "新版 Photoshop 等 Adobe 应用启动时必须与 Creative Cloud 桌面版通信，并登录有效订阅，否则会提示“无法与 Creative Cloud 桌面版通信”。内置引擎只负责部署文件，不会安装 Creative Cloud 桌面版，也不处理账号登录；请先安装并登录 Creative Cloud 桌面版再启动应用。",
                "Recent Adobe apps such as Photoshop require the Creative Cloud desktop app to be running and signed in with an active subscription, otherwise they fail with “cannot communicate with the Creative Cloud desktop application”. The built-in engine only deploys files; install and sign in to Creative Cloud before launching the app.",
            );
            egui::Frame::default()
                .fill(egui::Color32::from_rgb(52, 44, 28))
                .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(120, 96, 40)))
                .corner_radius(10.0)
                .inner_margin(egui::Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("!")
                                .strong()
                                .size(13.0)
                                .color(C_AMBER),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(&cc_title)
                                .strong()
                                .size(12.5)
                                .color(C_AMBER),
                        );
                    });
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&cc_desc).size(12.0).color(C_TEXT),
                        )
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    ui.hyperlink_to(
                        self.bi(
                            "获取 Creative Cloud 桌面版 →",
                            "Get Creative Cloud desktop →",
                        ),
                        crate::model::ADOBE_CC_DOWNLOAD_PAGE,
                    );
                });
            ui.add_space(10.0);
        }

        // ---------- 日志工具条 ----------
        let copy_label = self.tr("copy_log");
        let clear_label = self.tr("clear");
        let mut copy_clicked = false;
        let mut clear_clicked = false;
        card_frame()
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if soft_button(ui, &copy_label, lines_count > 0) {
                        copy_clicked = true;
                    }
                    if soft_button(ui, &clear_label, lines_count > 0) {
                        clear_clicked = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        pill(
                            ui,
                            &logs_meta,
                            C_MUTED,
                            egui::Color32::from_rgb(44, 49, 59),
                        );
                    });
                });
            });
        if copy_clicked {
            let text = self.logs.join("\n");
            ctx.copy_text(text);
            self.notify(self.bi("日志已复制到剪贴板", "Log copied to clipboard"));
        }
        if clear_clicked {
            self.logs.clear();
        }
        ui.add_space(10.0);

        // ---------- 日志控制台 ----------
        let no_logs = self.tr("no_logs");
        let log_h = (ui.available_height() * 0.52).max(180.0);
        egui::Frame::default()
            .fill(egui::Color32::from_rgb(22, 25, 31))
            .stroke(egui::Stroke::new(1.0, C_STROKE))
            .corner_radius(12.0)
            .inner_margin(egui::Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("install_log_scroll")
                    .max_height(log_h)
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if self.logs.is_empty() {
                            ui.add_space(40.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new(&no_logs)
                                        .size(12.5)
                                        .color(C_MUTED),
                                );
                            });
                        } else {
                            for line in &self.logs {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(line)
                                            .monospace()
                                            .size(12.0)
                                            .color(egui::Color32::from_rgb(198, 210, 226)),
                                    )
                                    .wrap(),
                                );
                            }
                        }
                    });
            });
        ui.add_space(14.0);

        // ---------- 内置卸载（按已下载的安装包反向清理） ----------
        let installed: Vec<(String, String)> = self
            .tasks
            .iter()
            .filter(|t| {
                t.status == crate::model::TaskStatus::Completed
                    && !t.install_folder.is_empty()
                    && std::path::Path::new(&t.install_folder)
                        .join("driver.xml")
                        .is_file()
            })
            .map(|t| {
                (
                    format!("{} {}", t.display_name, t.version),
                    t.install_folder.clone(),
                )
            })
            .collect();
        let mut builtin_uninstall: Option<String> = None;
        if !installed.is_empty() {
            let b_title = self.bi(
                "内置卸载（已下载的安装包）",
                "Built-in uninstall (downloaded packages)",
            );
            let b_desc = self.bi(
                "不依赖 AdobeUninstaller.exe：按安装包清单反向删除已部署的文件、注册表值与快捷方式（会弹出系统 UAC 授权）",
                "No AdobeUninstaller.exe needed: removes deployed files, registry values and shortcuts using the package manifests (triggers UAC)",
            );
            let b_btn = self.bi("内置卸载", "Uninstall");
            card_frame()
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    block_title(ui, &b_title, &b_desc);
                    for (name, folder) in &installed {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    egui::RichText::new(name)
                                        .strong()
                                        .size(13.0)
                                        .color(C_TEXT),
                                );
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(folder).size(11.0).color(C_MUTED),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if danger_button(ui, &b_btn, true) {
                                        builtin_uninstall = Some(folder.clone());
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);
                    }
                });
            ui.add_space(10.0);
        }

        // ---------- 卸载 Adobe 产品 ----------
        let uni_title = self.bi("卸载 Adobe 产品", "Uninstall Adobe apps");
        let uni_desc = self.bi(
            "填写参数后调用 Adobe 官方卸载器 AdobeUninstaller.exe（企业工具，需从 Admin Console 下载；本机未找到时请用上方“内置卸载”）",
            "Runs the official AdobeUninstaller.exe with your arguments (enterprise tool from Admin Console; use the built-in uninstall above if missing)",
        );
        let arg_hint = self.bi(
            "--products=PHSP#28.0 或 --all",
            "--products=PHSP#28.0 or --all",
        );
        let uni_label = self.tr("uninstall");
        let quick_title = self.bi("快捷填入：", "Quick fill:");
        let docs = self.bi(
            "官方参数说明：--list 列出已安装产品；--products=SAP#BaseVersion 卸载指定产品；--all 卸载 Creative Cloud 桌面应用。",
            "Official arguments: --list shows installed products; --products=SAP#BaseVersion uninstalls a product; --all uninstalls Creative Cloud desktop.",
        );
        let mut run_uninstall = false;
        card_frame()
            .inner_margin(egui::Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                block_title(ui, &uni_title, &uni_desc);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let btn_w = 96.0;
                    let field_w = (ui.available_width() - btn_w - 8.0).max(180.0);
                    text_field(ui, &mut self.install.uninstall_args, &arg_hint, field_w);
                    let enabled = !self.install.uninstall_args.trim().is_empty();
                    if danger_button(ui, &uni_label, enabled) {
                        run_uninstall = true;
                    }
                });
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    ui.label(egui::RichText::new(&quick_title).size(11.5).color(C_MUTED));
                    for preset in ["--list", "--all", "--products=PHSP#28.0"] {
                        if chip_button(ui, preset) {
                            self.install.uninstall_args = preset.to_string();
                        }
                    }
                });
                ui.add_space(12.0);
                notice_box(ui, "i", &docs, C_ACCENT_SOFT);
            });

        if run_uninstall {
            let args = self.install.uninstall_args.trim().to_string();
            let _ = self.engine.tx.send(Command::LaunchUninstall { args });
        }
        if let Some(folder) = builtin_uninstall {
            self.install.reset_for_new_install();
            self.install.message = "准备卸载…".to_string();
            let _ = self
                .engine
                .tx
                .send(Command::UninstallBuiltin { install_folder: folder });
            self.page = Page::InstallProgress;
        }
    }
}

/// 检测本机是否安装了 Adobe Creative Cloud 桌面版。
fn cc_desktop_installed() -> bool {
    [
        r"C:\Program Files\Adobe\Adobe Creative Cloud\ACC\Creative Cloud.exe",
        r"C:\Program Files\Adobe\Adobe Creative Cloud\Creative Cloud.exe",
        r"C:\Program Files (x86)\Adobe\Adobe Creative Cloud\ACC\Creative Cloud.exe",
        r"C:\Program Files (x86)\Adobe\Adobe Creative Cloud\Creative Cloud.exe",
    ]
    .iter()
    .any(|p| std::path::Path::new(p).is_file())
}
