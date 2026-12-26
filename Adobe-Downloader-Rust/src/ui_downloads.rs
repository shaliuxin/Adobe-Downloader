use crate::engine::Command;
use crate::model::{format_bytes, format_speed, save_tasks, TaskStatus};
use crate::ui::{
    accent_button, card_frame, danger_button, draw_progress, page_header, pill, soft_button,
    status_color, status_label, tint_bg, App, Page, C_ACCENT_SOFT, C_AMBER, C_CARD, C_GREEN,
    C_MUTED, C_STROKE, C_TEXT,
};
use eframe::egui;

fn stat_tile(ui: &mut egui::Ui, label: &str, value: &str, color: egui::Color32) {
    egui::Frame::default()
        .fill(C_CARD)
        .stroke(egui::Stroke::new(1.0, C_STROKE))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.set_width(88.0);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(value)
                        .strong()
                        .size(20.0)
                        .color(color),
                );
                ui.add_space(1.0);
                ui.label(egui::RichText::new(label).size(12.0).color(C_MUTED));
            });
        });
}

impl App {
    pub fn paint_downloads(&mut self, ui: &mut egui::Ui) {
        let back_label = self.bi("返回首页", "Home");
        let title = self.tr("download_manager");
        let subtitle = self.bi(
            "查看下载进度，可暂停、继续、取消或启动安装",
            "Track progress: pause, resume, cancel or install",
        );
        if page_header(ui, &back_label, &title, &subtitle) {
            self.page = Page::Home;
            return;
        }

        // ---------- 顶部统计 ----------
        let running = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Downloading)
            .count();
        let waiting = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Queued)
            .count();
        let paused = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Paused)
            .count();
        let completed = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .count();
        let failed = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Failed)
            .count();
        let cancelled = self
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Cancelled)
            .count();
        let total_speed: f64 = self
            .tasks
            .iter()
            .filter(|t| t.status.is_active())
            .map(|t| t.speed)
            .sum();

        let l_running = self.tr("running");
        let l_waiting = self.tr("waiting");
        let l_paused = self.tr("paused");
        let l_completed = self.tr("completed");
        let l_failed = self.tr("failed");
        let l_cancelled = self.tr("cancelled");
        let l_speed = self.tr("speed");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
            stat_tile(ui, &l_running, &running.to_string(), C_ACCENT_SOFT);
            stat_tile(ui, &l_waiting, &waiting.to_string(), C_MUTED);
            stat_tile(ui, &l_paused, &paused.to_string(), C_AMBER);
            stat_tile(ui, &l_completed, &completed.to_string(), C_GREEN);
            stat_tile(
                ui,
                &l_failed,
                &failed.to_string(),
                egui::Color32::from_rgb(235, 96, 96),
            );
            stat_tile(ui, &l_cancelled, &cancelled.to_string(), C_MUTED);
            if total_speed > 0.0 {
                stat_tile(ui, &l_speed, &format_speed(total_speed), C_ACCENT_SOFT);
            }
        });
        ui.add_space(12.0);

        // ---------- 工具栏：搜索 + 批量操作 ----------
        let hint = self.bi(
            "搜索产品名 / 版本 / SAP 代码",
            "Search name / version / SAP code",
        );
        let label_clear = self.tr("clear_finished");
        let label_pause_all = self.tr("all_pause");
        let label_resume_all = self.tr("all_resume");
        let has_finished = completed + failed + cancelled > 0;
        let has_running = running + waiting > 0;
        let has_paused = paused > 0;

        card_frame()
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.downloads.search)
                            .hint_text(hint.as_str())
                            .desired_width(320.0),
                    );
                    if !self.downloads.search.is_empty()
                        && ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("×").color(C_MUTED).size(15.0),
                                )
                                .fill(egui::Color32::TRANSPARENT)
                                .stroke(egui::Stroke::NONE),
                            )
                            .clicked()
                    {
                        self.downloads.search.clear();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if soft_button(ui, &label_clear, has_finished) {
                            self.downloads.confirm_clear = true;
                        }
                        if soft_button(ui, &label_pause_all, has_running) {
                            for t in &mut self.tasks {
                                if t.status == TaskStatus::Downloading
                                    || t.status == TaskStatus::Queued
                                {
                                    t.set_paused(true);
                                    t.status = TaskStatus::Paused;
                                }
                            }
                            save_tasks(&self.tasks);
                        }
                        if soft_button(ui, &label_resume_all, has_paused) {
                            for t in &mut self.tasks {
                                if t.status == TaskStatus::Paused {
                                    t.set_paused(false);
                                    t.status = TaskStatus::Downloading;
                                }
                            }
                            save_tasks(&self.tasks);
                        }
                    });
                });
            });
        ui.add_space(12.0);

        // 先对任务列表做快照再遍历：循环体内可能“移除任务”导致 self.tasks 收缩，
        // 若继续用旧下标访问 self.tasks[idx] 会越界 panic（实测点“移除任务”闪退）。
        let q = self.downloads.search.trim().to_lowercase();
        let list: Vec<crate::model::DownloadTask> = self
            .tasks
            .iter()
            .filter(|t| {
                q.is_empty()
                    || t.display_name.to_lowercase().contains(&q)
                    || t.sap_code.to_lowercase().contains(&q)
                    || t.version.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();

        if list.is_empty() {
            // ---------- 空状态 ----------
            let empty_title = if self.tasks.is_empty() {
                self.bi("暂无下载任务", "No download tasks yet")
            } else {
                self.bi("没有匹配的任务", "No matching tasks")
            };
            let empty_hint = if self.tasks.is_empty() {
                self.bi(
                    "回到首页挑选需要的 Adobe 软件，进入版本选择页后点击「下载」即可开始。",
                    "Pick an Adobe app on the home page, choose a version and click Download.",
                )
            } else {
                self.bi("换个关键词试试，或清空搜索框查看全部任务。", "Try another keyword or clear the search box.")
            };
            let browse = self.bi("浏览全部产品", "Browse all products");
            ui.add_space(36.0);
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(r.center(), 32.0, egui::Color32::from_rgb(44, 50, 60));
                ui.painter().text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    "↓",
                    egui::FontId::proportional(28.0),
                    C_ACCENT_SOFT,
                );
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(empty_title)
                        .strong()
                        .size(17.0)
                        .color(C_TEXT),
                );
                ui.add_space(4.0);
                ui.label(egui::RichText::new(empty_hint).size(12.5).color(C_MUTED));
                ui.add_space(14.0);
                if accent_button(ui, &browse, true) {
                    self.page = Page::Home;
                }
            });
            return;
        }

        // ---------- 任务卡片列表 ----------
        let d_remove = self.tr("remove_task");
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                for task in list {
                    let accent = status_color(task.status);
                    let border = if task.status == TaskStatus::Downloading {
                        egui::Color32::from_rgb(0, 96, 196)
                    } else {
                        C_STROKE
                    };
                    egui::Frame::default()
                        .fill(C_CARD)
                        .stroke(egui::Stroke::new(1.0, border))
                        .corner_radius(14.0)
                        .inner_margin(egui::Margin::symmetric(18, 14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());

                            // 第一行：状态点 + 产品名 + 属性胶囊 + 右侧状态胶囊
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("●").color(accent).size(13.0),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new(&task.display_name)
                                        .strong()
                                        .size(16.0)
                                        .color(C_TEXT),
                                );
                                ui.add_space(6.0);
                                pill(
                                    ui,
                                    &task.version,
                                    egui::Color32::from_rgb(204, 212, 224),
                                    egui::Color32::from_rgb(52, 58, 70),
                                );
                                pill(
                                    ui,
                                    &task.language,
                                    C_MUTED,
                                    egui::Color32::from_rgb(44, 49, 59),
                                );
                                pill(
                                    ui,
                                    &task.platform,
                                    C_MUTED,
                                    egui::Color32::from_rgb(44, 49, 59),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let st = status_label(self, task.status);
                                        pill(ui, &st, accent, tint_bg(accent));
                                    },
                                );
                            });

                            // 第二行：进度 / 结果信息
                            match task.status {
                                TaskStatus::Downloading
                                | TaskStatus::Paused
                                | TaskStatus::Queued
                                | TaskStatus::Validating
                                | TaskStatus::Installing => {
                                    let paused = task.status == TaskStatus::Paused;
                                    ui.add_space(10.0);
                                    draw_progress(
                                        ui,
                                        task.progress_ratio(),
                                        if paused { C_AMBER } else { C_ACCENT_SOFT },
                                        10.0,
                                    );
                                    ui.add_space(7.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} / {}",
                                                format_bytes(task.downloaded),
                                                format_bytes(task.total)
                                            ))
                                            .size(12.5)
                                            .color(C_MUTED),
                                        );
                                        ui.label(egui::RichText::new("·").color(C_MUTED));
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{:.1}%",
                                                task.progress_ratio() * 100.0
                                            ))
                                            .strong()
                                            .size(12.5)
                                            .color(C_TEXT),
                                        );
                                        // 暂停时速度不再展示（避免停在暂停前的旧值）
                                        if task.speed > 0.0 && !paused {
                                            ui.label(
                                                egui::RichText::new("·").color(C_MUTED),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "↓ {}",
                                                    format_speed(task.speed)
                                                ))
                                                .strong()
                                                .size(12.5)
                                                .color(C_ACCENT_SOFT),
                                            );
                                        }
                                        if task.files_total > 0 {
                                            ui.label(
                                                egui::RichText::new("·").color(C_MUTED),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{} {}/{}",
                                                    self.bi("文件", "files"),
                                                    task.files_done,
                                                    task.files_total
                                                ))
                                                .size(12.5)
                                                .color(C_MUTED),
                                            );
                                        }
                                    });
                                    if !task.message.is_empty() {
                                        ui.add_space(4.0);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&task.message)
                                                    .size(12.0)
                                                    .color(egui::Color32::from_rgb(122, 130, 144)),
                                            )
                                            .truncate(),
                                        );
                                    }
                                }
                                TaskStatus::Completed => {
                                    ui.add_space(10.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("●")
                                                .color(C_GREEN)
                                                .size(11.0),
                                        );
                                        let msg = if task.message.is_empty() {
                                            self.bi(
                                                "下载并校验完成，可点击安装",
                                                "Downloaded and verified, ready to install",
                                            )
                                        } else {
                                            task.message.clone()
                                        };
                                        ui.label(
                                            egui::RichText::new(msg).size(12.5).color(C_MUTED),
                                        );
                                    });
                                    if !task.install_folder.is_empty() {
                                        ui.add_space(3.0);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&task.install_folder)
                                                    .size(12.0)
                                                    .color(egui::Color32::from_rgb(120, 128, 142)),
                                            )
                                            .truncate(),
                                        );
                                    }
                                }
                                TaskStatus::Failed | TaskStatus::Cancelled => {
                                    ui.add_space(10.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("●").color(accent).size(11.0),
                                        );
                                        let msg = if task.message.is_empty() {
                                            status_label(self, task.status)
                                        } else {
                                            task.message.clone()
                                        };
                                        ui.label(
                                            egui::RichText::new(msg).size(12.5).color(C_MUTED),
                                        );
                                    });
                                }
                                _ => {}
                            }

                            // 第三行：操作按钮
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let id = task.id.clone();
                                let can_pause = matches!(
                                    task.status,
                                    TaskStatus::Downloading | TaskStatus::Queued
                                );
                                let can_resume = task.status == TaskStatus::Paused;
                                // 暂停中的任务同样可以取消（api::download_file 的暂停等待循环会响应 cancel）
                                let can_cancel = task.status.is_active()
                                    || task.status == TaskStatus::Paused;
                                let can_install = task.status == TaskStatus::Completed
                                    && !task.driver_xml.is_empty();
                                let can_open = !task.install_folder.is_empty()
                                    && std::path::Path::new(&task.install_folder).is_dir();

                                if can_pause {
                                    let label = self.tr("pause");
                                    if soft_button(ui, &label, true) {
                                        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id)
                                        {
                                            t.set_paused(true);
                                            t.status = TaskStatus::Paused;
                                        }
                                        save_tasks(&self.tasks);
                                    }
                                }
                                if can_resume {
                                    let label = format!("▶ {}", self.tr("resume"));
                                    if accent_button(ui, &label, true) {
                                        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id)
                                        {
                                            t.set_paused(false);
                                            t.status = TaskStatus::Downloading;
                                        }
                                        save_tasks(&self.tasks);
                                    }
                                }
                                if can_cancel {
                                    let label = self.tr("cancel");
                                    if danger_button(ui, &label, true) {
                                        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id)
                                        {
                                            t.request_cancel();
                                            t.status = TaskStatus::Cancelled;
                                        }
                                        save_tasks(&self.tasks);
                                    }
                                }
                                if can_install {
                                    let label = self.tr("install");
                                    if accent_button(ui, &label, true) {
                                        let xml = task.driver_xml.clone();
                                        let _ = self
                                            .engine
                                            .tx
                                            .send(Command::LaunchInstall { driver_xml: xml });
                                        self.install.reset_for_new_install();
                                        self.page = Page::InstallProgress;
                                    }
                                }
                                if can_open {
                                    let label = self.tr("open_folder");
                                    if soft_button(ui, &label, true) {
                                        let path = task.install_folder.clone();
                                        let _ = self
                                            .engine
                                            .tx
                                            .send(Command::OpenFolder { path });
                                    }
                                }
                                // 暂停中的任务仍有后台线程在等待，不允许直接移除记录（先取消再移除）
                                if !task.status.is_active() && task.status != TaskStatus::Paused {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let b = egui::Button::new(
                                                egui::RichText::new(&d_remove)
                                                    .size(12.5)
                                                    .color(egui::Color32::from_rgb(140, 148, 162)),
                                            )
                                            .fill(egui::Color32::TRANSPARENT)
                                            .stroke(egui::Stroke::NONE);
                                            if ui.add(b).clicked() {
                                                self.tasks.retain(|t| t.id != id);
                                                save_tasks(&self.tasks);
                                            }
                                        },
                                    );
                                }
                            });
                        });
                }
                ui.add_space(10.0);
            });

        // ---------- 清空已完成 确认弹窗 ----------
        if self.downloads.confirm_clear {
            let title = self.bi("清空已完成任务", "Clear finished tasks");
            let body = self.bi(
                "将移除所有已完成、失败和已取消的任务记录。",
                "This removes all completed, failed and cancelled task records.",
            );
            let keep = self.bi(
                "已下载到本地的文件不会被删除。",
                "Files already downloaded to disk are kept.",
            );
            egui::Window::new(title)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
                .show(ui.ctx(), |ui| {
                    ui.set_width(340.0);
                    ui.add_space(2.0);
                    ui.label(egui::RichText::new(body).size(13.5).color(C_TEXT));
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(keep).size(12.0).color(C_MUTED));
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let cancel = self.tr("cancel");
                        let confirm = self.tr("confirm");
                        if soft_button(ui, &cancel, true) {
                            self.downloads.confirm_clear = false;
                        }
                        if accent_button(ui, &confirm, true) {
                            self.tasks.retain(|t| {
                                !matches!(
                                    t.status,
                                    TaskStatus::Completed
                                        | TaskStatus::Failed
                                        | TaskStatus::Cancelled
                                )
                            });
                            save_tasks(&self.tasks);
                            self.downloads.confirm_clear = false;
                        }
                    });
                });
        }
    }
}
