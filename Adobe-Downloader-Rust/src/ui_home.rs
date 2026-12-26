use crate::model::UniqueProduct;
use crate::ui::{primary_button, App, Page};
use eframe::egui;

impl App {
    pub fn paint_home(&mut self, ui: &mut egui::Ui) {
        // 对应上游 BannerView
        ui.horizontal(|ui| {
            ui.weak("●");
            ui.hyperlink_to(self.tr("banner"), crate::model::GITHUB_URL);
        });
        ui.add_space(4.0);

        // 活跃下载横幅（对应 ActiveDownloadsBanner）
        let active_count = self.tasks.iter().filter(|t| t.status.is_active()).count();
        if active_count > 0 {
            let speed: f64 = self.tasks.iter().filter(|t| t.status.is_active()).map(|t| t.speed).sum();
            let banner_text = self.trf("active_tasks", &[("n", &active_count.to_string())]);
            let open_dl = self.tr("open_download_manager");
            egui::Frame::default()
                .fill(egui::Color32::from_rgb(32, 46, 66))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("↓")
                                .color(egui::Color32::from_rgb(90, 170, 255))
                                .strong(),
                        );
                        ui.label(egui::RichText::new(banner_text).strong());
                        if speed > 0.0 {
                            ui.label(
                                egui::RichText::new(crate::model::format_speed(speed))
                                    .color(egui::Color32::from_rgb(90, 170, 255)),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(format!("{} →", open_dl)).clicked() {
                                self.page = Page::Downloads;
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }

        if self.catalog_loading {
            self.paint_loading_skeleton(ui);
            return;
        }
        if !self.catalog_error.is_empty() {
            let err = self.catalog_error.clone();
            self.paint_load_failed(ui, &err);
            return;
        }
        let Some(catalog) = self.catalog.clone() else {
            self.paint_loading_skeleton(ui);
            return;
        };

        let mut products: Vec<UniqueProduct> = catalog.products.into_values().collect();
        products.sort_by(|a, b| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()));
        let query = self.search.trim().to_lowercase();
        let filtered: Vec<UniqueProduct> = if query.is_empty() {
            products
        } else {
            products
                .into_iter()
                .filter(|p| {
                    p.display_name.to_lowercase().contains(&query)
                        || p.sap_code.to_lowercase().contains(&query)
                })
                .collect()
        };

        let title = if query.is_empty() { self.tr("all_products") } else { self.tr("search_results") };
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(title).strong().size(15.0));
            ui.label(format!("· {}", filtered.len()));
        });
        ui.add_space(4.0);

        if filtered.is_empty() {
            let msg = if query.is_empty() {
                self.tr("no_products")
            } else {
                self.trf("empty_search", &[("q", self.search.trim())])
            };
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.label(egui::RichText::new(msg).size(16.0).strong());
                if !query.is_empty() {
                    ui.label(self.tr("empty_search_hint"));
                    if ui.button(self.tr("clear")).clicked() {
                        self.search.clear();
                    }
                }
            });
            return;
        }

        // 请求可见产品的官方图标（每帧最多补一批，避免瞬时并发过高）
        for p in &filtered {
            if !p.icon_url.is_empty() {
                self.request_icon(&p.icon_url);
            }
        }

        let avail = ui.available_width();
        let cols = (((avail + 14.0) / 214.0).floor() as usize).clamp(1, 5);
        let card_width = ((avail - 14.0 * (cols as f32 - 1.0)) / cols as f32).max(190.0);
        let card_height = 256.0;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Grid::new("product_grid")
                    .num_columns(cols)
                    .spacing([14.0, 14.0])
                    .show(ui, |ui| {
                        for (idx, product) in filtered.iter().enumerate() {
                            self.paint_app_card(ui, &product, card_width, card_height);
                            if (idx + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                        if filtered.len() % cols != 0 {
                            ui.end_row();
                        }
                    });
                ui.add_space(10.0);
            });
    }

    fn paint_app_card(
        &mut self,
        ui: &mut egui::Ui,
        product: &UniqueProduct,
        width: f32,
        height: f32,
    ) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let hovered = ui.rect_contains_pointer(rect);
        let bg = if hovered {
            egui::Color32::from_rgb(46, 52, 62)
        } else {
            egui::Color32::from_rgb(38, 42, 50)
        };
        let stroke = if hovered {
            egui::Stroke::new(1.0, egui::Color32::from_rgb(0, 122, 255))
        } else {
            egui::Stroke::new(0.7, egui::Color32::from_rgb(72, 78, 88))
        };
        let sap = product.sap_code.clone();
        let name = product.display_name.clone();
        let icon_url = product.icon_url.clone();
        let versions = product.versions.len();
        let deps = product
            .latest_version()
            .map(|v| v.dependencies.len())
            .unwrap_or(0);
        let active_task = self
            .tasks
            .iter()
            .find(|t| t.sap_code == sap && t.status.is_active())
            .cloned();
        let downloaded = self
            .tasks
            .iter()
            .any(|t| t.sap_code == sap && t.status == crate::model::TaskStatus::Completed);

        // 用分配好的完整卡片矩形绘制底色与边框，保证每张卡片高度一致
        ui.painter().rect(
            rect,
            egui::CornerRadius::same(14),
            bg,
            stroke,
            egui::StrokeKind::Inside,
        );
        let mut card = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Center))
                .id_salt(("app_card", &sap)),
        );
        egui::Frame::default()
            .corner_radius(14.0)
            .inner_margin(egui::Margin::same(12))
            .show(&mut card, |ui| {
                ui.set_width(width - 24.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.add_space(6.0);
                let icon_size = 76.0;
                let (icon_rect, _) = ui.allocate_exact_size(
                    egui::vec2(icon_size, icon_size),
                    egui::Sense::hover(),
                );
                if let Some(tex) = self.icon(&icon_url) {
                    let img = egui::Image::from_texture(tex)
                        .fit_to_exact_size(egui::vec2(icon_size, icon_size))
                        .corner_radius(18.0);
                    ui.put(icon_rect, img);
                } else {
                    let mut icon_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(icon_rect)
                            .layout(egui::Layout::top_down(egui::Align::Center))
                            .id_salt(("app_card_icon", &sap)),
                    );
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(55, 60, 70))
                        .corner_radius(18.0)
                        .show(&mut icon_ui, |ui| {
                            ui.centered_and_justified(|ui| {
                                ui.label(
                                    egui::RichText::new(&sap)
                                        .size(20.0)
                                        .color(egui::Color32::GRAY),
                                );
                            });
                        });
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&name).strong().size(15.0));
                ui.add_space(4.0);

                // 圆点徽章（对应 DotBadgeRow）；注意不能用 horizontal_centered：
                // 在垂直布局里它会撑满剩余高度，把后面的下载按钮挤出卡片
                ui.horizontal(|ui| {
                    if downloaded {
                        ui.label(
                            egui::RichText::new("●")
                                .color(egui::Color32::from_rgb(70, 200, 120)),
                        );
                        ui.label(self.tr("downloaded"));
                    } else if versions > 1 {
                        ui.label(egui::RichText::new("●").color(egui::Color32::GRAY));
                        ui.label(self.trf("versions_count", &[("n", &versions.to_string())]));
                    } else if deps > 0 {
                        ui.label(egui::RichText::new("●").color(egui::Color32::GRAY));
                        ui.label(self.trf("dependencies_count", &[("n", &deps.to_string())]));
                    } else {
                        ui.label(self.tr("latest_available"));
                    }
                });
                ui.add_space(8.0);

                if let Some(task) = active_task {
                    let pct = (task.progress_ratio() * 100.0) as i32;
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("↓ {}%", pct))
                                .small()
                                .color(egui::Color32::from_rgb(90, 170, 255)),
                        );
                    });
                    let bar = egui::ProgressBar::new(task.progress_ratio())
                        .desired_width(width - 36.0)
                        .show_percentage();
                    ui.add(bar);
                } else {
                    ui.add_space(18.0);
                }
                ui.add_space(2.0);
                // 关键交互：点击只打开版本选择页，绝不直接下载
                let label = format!("↓ {}", self.tr("download"));
                let btn = egui::Button::new(
                    egui::RichText::new(label)
                        .color(egui::Color32::WHITE)
                        .strong(),
                )
                .fill(egui::Color32::from_rgb(0, 122, 255))
                .corner_radius(8.0)
                .min_size(egui::vec2(width - 24.0, 32.0));
                let resp = ui.add(btn);
                if resp.clicked() {
                    self.open_version_picker(&sap, &name);
                }
            });
    }


    fn paint_loading_skeleton(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(self.tr("loading_catalog"));
        });
        ui.add_space(14.0);
        for _ in 0..2 {
            ui.horizontal(|ui| {
                for _ in 0..4 {
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(44, 48, 56))
                        .corner_radius(14.0)
                        .show(ui, |ui| {
                            ui.add_space(30.0);
                            ui.vertical_centered(|ui| {
                                ui.label(egui::RichText::new("···").color(egui::Color32::GRAY));
                            });
                        });
                }
            });
        }
    }

    fn paint_load_failed(&mut self, ui: &mut egui::Ui, err: &str) {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            ui.label(egui::RichText::new(self.tr("loading_failed")).strong().size(18.0));
            ui.add_space(10.0);
            ui.label(err);
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new("提示：检查网络连接，或在顶部切换 API 版本（v5 / v6）")
                    .small()
                    .color(egui::Color32::GRAY),
            );
            ui.add_space(12.0);
            if primary_button(ui, &self.tr("retry"), true) {
                self.refresh_catalog(true);
            }
        });
    }

    pub fn open_version_picker(&mut self, sap: &str, display_name: &str) {
        self.version.sap_code = sap.to_string();
        self.version.display_name = display_name.to_string();
        self.version.filter = 0;
        self.version.search.clear();
        self.version.selected_version = None;
        self.version.expanded.clear();
        self.version.app_json = None;
        self.version.app_json_key.clear();
        self.version.destination = self.settings.download_dir.clone();
        if self.settings.use_default_language {
            self.version.language = self.settings.default_language.clone();
        }
        self.page = Page::VersionPicker(sap.to_string());
    }
}
