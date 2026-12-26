use crate::catalog::ParsedCatalog;
use crate::cleanup::CleanupItem;
use crate::engine::{Command, Engine, Event};
use crate::i18n::{t, tf};
use crate::model::{
    format_bytes, format_speed, DownloadTask, Settings, TaskStatus, APP_NAME,
    APP_VERSION, GITHUB_URL,
};
use eframe::egui;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Receiver;

#[derive(Clone, PartialEq, Eq)]
pub enum Page {
    Home,
    VersionPicker(String),
    CustomDownload,
    Downloads,
    Settings,
    Cleanup,
    InstallProgress,
}

pub struct VersionState {
    pub sap_code: String,
    pub display_name: String,
    pub filter: usize,
    pub search: String,
    pub selected_version: Option<String>,
    pub language: String,
    pub show_language_picker: bool,
    pub lang_search: String,
    pub expanded: HashSet<String>,
    pub app_json: Option<Value>,
    pub app_json_key: String,
    pub destination: String,
}

impl VersionState {
    fn new() -> Self {
        Self {
            sap_code: String::new(),
            display_name: String::new(),
            filter: 0,
            search: String::new(),
            selected_version: None,
            language: "zh_CN".to_string(),
            show_language_picker: false,
            lang_search: String::new(),
            expanded: HashSet::new(),
            app_json: None,
            app_json_key: String::new(),
            destination: String::new(),
        }
    }
}

pub struct CustomState {
    pub sap: String,
    pub version: String,
    pub language: String,
    pub search: String,
    pub packages: Vec<crate::model::Package>,
    pub selected: HashSet<String>,
    pub loading: bool,
    pub error: String,
    pub build_guid: String,
    pub cdn: String,
}

impl CustomState {
    fn new() -> Self {
        Self {
            sap: "PHSP".into(),
            version: "latest".into(),
            language: "zh_CN".into(),
            search: String::new(),
            packages: Vec::new(),
            selected: HashSet::new(),
            loading: false,
            error: String::new(),
            build_guid: String::new(),
            cdn: String::new(),
        }
    }
}

#[derive(Default)]
pub struct DownloadsState {
    pub search: String,
    pub sort: usize,
    pub confirm_clear: bool,
}

pub struct SettingsState {
    pub section: usize,
    pub setup_found: bool,
}

impl SettingsState {
    fn new() -> Self {
        Self {
            section: 0,
            setup_found: std::path::Path::new(crate::engine::SETUP_EXE).is_file(),
        }
    }
}

#[derive(Default)]
pub struct CleanupState {
    pub items: Vec<CleanupItem>,
    pub selected: HashSet<String>,
    pub scanning: bool,
    pub confirm: bool,
    pub message: String,
}

#[derive(Default)]
pub struct InstallState {
    pub uninstall_args: String,
    /// 内置安装引擎进度（0.0~1.0）。
    pub percent: f32,
    /// 当前安装步骤说明。
    pub message: String,
    /// 是否有安装任务正在进行。
    pub active: bool,
    /// 是否已得到最终结果（成功或失败）。
    pub done: bool,
    /// 最终结果是否成功（仅 done 为真时有意义）。
    pub ok: bool,
    /// 最终结果或错误说明。
    pub summary: String,
}

impl InstallState {
    pub fn reset_for_new_install(&mut self) {
        self.percent = 0.0;
        self.message = "准备安装…".to_string();
        self.active = true;
        self.done = false;
        self.ok = false;
        self.summary.clear();
    }
}

pub struct App {
    pub engine: Engine,
    pub ev_rx: Receiver<Event>,
    pub settings: Settings,
    pub page: Page,
    pub catalog: Option<ParsedCatalog>,
    pub catalog_loading: bool,
    pub catalog_error: String,
    pub search: String,
    pub icons: HashMap<String, egui::TextureHandle>,
    pub icon_pending: HashSet<String>,
    pub tasks: Vec<DownloadTask>,
    pub logs: Vec<String>,
    pub toast: String,
    pub toast_at: Option<std::time::Instant>,
    pub version: VersionState,
    pub custom: CustomState,
    pub downloads: DownloadsState,
    pub settings_state: SettingsState,
    pub cleanup: CleanupState,
    pub install: InstallState,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let repaint_ctx = cc.egui_ctx.clone();
        let (engine, ev_rx) = Engine::start(move || repaint_ctx.request_repaint());
        let settings = Settings::load();
        let tasks = crate::model::load_tasks();
        let _ = engine.tx.send(Command::FetchCatalog {
            api_version: settings.api_version.clone(),
            platform: settings.platform.clone(),
            refresh: false,
        });
        Self {
            engine,
            ev_rx,
            catalog_loading: true,
            catalog_error: String::new(),
            catalog: None,
            settings,
            page: Page::Home,
            search: String::new(),
            icons: HashMap::new(),
            icon_pending: HashSet::new(),
            tasks,
            logs: Vec::new(),
            toast: String::new(),
            toast_at: None,
            version: VersionState::new(),
            custom: CustomState::new(),
            downloads: DownloadsState::default(),
            settings_state: SettingsState::new(),
            cleanup: CleanupState::default(),
            install: InstallState::default(),
        }
    }

    pub fn tr(&self, key: &str) -> String {
        t(&self.settings.ui_language, key)
    }

    pub fn trf(&self, key: &str, pairs: &[(&str, &str)]) -> String {
        tf(&self.settings.ui_language, key, pairs)
    }

    pub fn log(&mut self, line: impl Into<String>) {
        self.logs.push(line.into());
        if self.logs.len() > 400 {
            self.logs.drain(0..self.logs.len() - 400);
        }
    }

    pub fn notify(&mut self, msg: impl Into<String>) {
        self.toast = msg.into();
        self.toast_at = Some(std::time::Instant::now());
        self.log(self.toast.clone());
    }

    pub fn refresh_catalog(&mut self, refresh: bool) {
        self.catalog_loading = true;
        self.catalog_error.clear();
        let _ = self.engine.tx.send(Command::FetchCatalog {
            api_version: self.settings.api_version.clone(),
            platform: self.settings.platform.clone(),
            refresh,
        });
    }

    pub fn icon(&self, url: &str) -> Option<&egui::TextureHandle> {
        self.icons.get(url)
    }

    pub fn request_icon(&mut self, url: &str) {
        if url.is_empty() || self.icons.contains_key(url) || self.icon_pending.contains(url) {
            return;
        }
        if self.icon_pending.len() >= 80 {
            return;
        }
        self.icon_pending.insert(url.to_string());
        let _ = self
            .engine
            .tx
            .send(Command::FetchIcon { url: url.to_string() });
    }

    pub fn start_download(&mut self, download: DownloadRequestData) {
        let task = DownloadTask::new(
            &download.sap_code,
            &download.display_name,
            &download.version,
            &download.language,
            &self.settings.platform,
            download.install_after,
        );
        let req = crate::engine::DownloadRequest {
            id: task.id.clone(),
            sap_code: download.sap_code,
            display_name: download.display_name,
            version: download.version,
            language: download.language,
            platform: self.settings.platform.clone(),
            api_version: self.settings.api_version.clone(),
            destination: download.destination,
            install_dir: self.settings.install_dir.clone(),
            install_after: download.install_after,
            packages: download.packages,
            cancel: task.cancel.clone(),
            pause: task.pause.clone(),
        };
        self.tasks.insert(0, task);
        crate::model::save_tasks(&self.tasks);
        let _ = self.engine.tx.send(Command::Download(req));
        self.page = Page::Downloads;
    }

    fn receive_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.ev_rx.try_recv() {
            match ev {
                Event::CatalogLoaded {
                    api_version,
                    platform,
                    catalog,
                    elapsed_secs,
                } => {
                    if api_version == self.settings.api_version && platform == self.settings.platform {
                        let count = catalog.products.len();
                        self.catalog = Some(catalog);
                        self.catalog_loading = false;
                        self.catalog_error.clear();
                        self.notify(format!(
                            "目录已加载：{} 款产品（{:.1}s）",
                            count, elapsed_secs
                        ));
                    }
                }
                Event::CatalogFailed { error } => {
                    self.catalog_loading = false;
                    self.catalog_error = error.clone();
                    self.log(format!("目录加载失败：{}", error));
                }
                Event::IconLoaded { url, bytes } => {
                    self.icon_pending.remove(&url);
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let img = img.to_rgba8();
                        let (w, h) = img.dimensions();
                        if w > 0 && h > 0 {
                            let color = egui::ColorImage::from_rgba_unmultiplied(
                                [w as usize, h as usize],
                                &img.into_raw(),
                            );
                            let tex = ctx.load_texture(
                                format!("icon_{}", url),
                                color,
                                egui::TextureOptions::LINEAR,
                            );
                            self.icons.insert(url, tex);
                        }
                    }
                }
                Event::AppJsonLoaded { key, json } => {
                    if key == self.version.app_json_key {
                        self.version.app_json = Some(json.clone());
                    }
                    if key == self.custom.build_guid {
                        let langs = crate::api::supported_languages(&json);
                        let language = crate::api::normalize_language(&self.custom.language);
                        let actual = if langs.is_empty() || langs.contains(&language) {
                            language
                        } else {
                            "en_us".to_string()
                        };
                        self.custom.packages =
                            crate::api::select_packages(&json, &actual, &self.custom.cdn);
                        self.custom.selected = self
                            .custom
                            .packages
                            .iter()
                            .map(|p| p.name.clone())
                            .collect();
                        self.custom.loading = false;
                        self.custom.error.clear();
                    }
                }
                Event::TaskProgress {
                    id,
                    downloaded,
                    total,
                    speed,
                    files_done,
                    files_total,
                    message,
                } => {
                    let mut status_changed = false;
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.downloaded = downloaded;
                        task.total = total;
                        task.speed = speed;
                        task.files_done = files_done;
                        task.files_total = files_total;
                        task.message = message;
                        if task.status != TaskStatus::Paused && task.status != TaskStatus::Downloading {
                            task.status = TaskStatus::Downloading;
                            status_changed = true;
                        }
                    }
                    if status_changed {
                        crate::model::save_tasks(&self.tasks);
                    }
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                }
                Event::TaskFinished {
                    id,
                    ok,
                    error,
                    install_folder,
                    driver_xml,
                    install_message,
                } => {
                    let mut auto_install = false;
                    if let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) {
                        task.status = if ok {
                            TaskStatus::Completed
                        } else if error.contains("取消") {
                            TaskStatus::Cancelled
                        } else {
                            TaskStatus::Failed
                        };
                        task.install_folder = install_folder.clone();
                        task.driver_xml = driver_xml.clone();
                        task.message = if ok {
                            install_message.clone()
                        } else {
                            error.clone()
                        };
                        task.speed = 0.0;
                        auto_install = ok && task.install_after;
                    }
                    crate::model::save_tasks(&self.tasks);
                    if ok {
                        self.notify(format!("下载完成：{}", install_folder));
                    } else {
                        self.notify(format!("任务失败：{}", error));
                    }
                    // 勾选“下载后自动安装”的任务：下载完成立即跳到安装进度页，展示内置安装引擎的实时进度。
                    if auto_install {
                        self.install.reset_for_new_install();
                        self.page = Page::InstallProgress;
                        ctx.request_repaint();
                    }
                }
                Event::InstallProgress { percent, message } => {
                    self.install.percent = percent.clamp(0.0, 1.0);
                    self.install.message = message;
                    if !self.install.done {
                        self.install.active = true;
                    }
                    ctx.request_repaint();
                }
                Event::InstallDone {
                    ok,
                    message,
                    uninstall,
                } => {
                    self.install.active = false;
                    self.install.done = true;
                    self.install.ok = ok;
                    self.install.summary = message.clone();
                    let verb = if uninstall { "卸载" } else { "安装" };
                    if ok {
                        self.install.percent = 1.0;
                        self.install.message = message.clone();
                        self.notify(format!("{}完成：{}", verb, message));
                    } else {
                        self.install.message = format!("{}失败：{}", verb, message);
                        self.notify(format!("{}失败：{}", verb, message));
                    }
                    ctx.request_repaint();
                }
                Event::Log { line } => self.log(line),
                Event::CleanupScanned { items } => {
                    self.cleanup.items = items;
                    self.cleanup.scanning = false;
                    let count = self.cleanup.items.len();
                    self.notify(format!("扫描完成，发现 {} 项可清理内容", count));
                }
                Event::CleanupDone { message } => {
                    self.cleanup.confirm = false;
                    self.cleanup.message = message.clone();
                    self.notify(message);
                    let _ = self.engine.tx.send(Command::ScanCleanup);
                }
            }
        }
    }

    fn top_bar(&mut self, root_ui: &mut egui::Ui) {
        let t_settings = self.tr("settings");
        let t_refresh = self.tr("refresh");
        let t_refreshing = self.tr("refreshing");
        let t_downloads = self.tr("download_manager");
        let t_custom = self.tr("custom_download");
        let t_cleanup = self.tr("cleanup");
        let t_search = self.tr("search_apps");
        let t_clear = self.tr("clear");
        egui::Panel::top("top_bar").show(root_ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                // API 版本分段控件（对应上游工具栏 v4/v5/v6）
                ui.label(self.tr("api_version"));
                for (val, label) in [("4", "v4"), ("5", "v5"), ("6", "v6")] {
                    let selected = self.settings.api_version == val;
                    let btn = egui::Button::selectable(selected, label).small();
                    if ui.add(btn).clicked() && !selected {
                        self.settings.api_version = val.to_string();
                        self.settings.save();
                        self.refresh_catalog(false);
                    }
                }
                ui.separator();
                ui.label(self.tr("platform"));
                for plat in ["win64", "winarm64"] {
                    let selected = self.settings.platform == plat;
                    if ui.add(egui::Button::selectable(selected, plat).small()).clicked() && !selected {
                        self.settings.platform = plat.to_string();
                        self.settings.save();
                        self.refresh_catalog(false);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t_settings.as_str()).clicked() {
                        self.page = Page::Settings;
                    }
                    let refresh_text = if self.catalog_loading { t_refreshing.as_str() } else { t_refresh.as_str() };
                    if ui.add_enabled(!self.catalog_loading, egui::Button::new(refresh_text)).clicked() {
                        self.refresh_catalog(true);
                    }
                    let active = self.tasks.iter().filter(|t| t.status.is_active()).count();
                    let dl_text = if active > 0 {
                        format!("{} ({})", t_downloads, active)
                    } else {
                        t_downloads.clone()
                    };
                    if ui.button(dl_text).clicked() {
                        self.page = Page::Downloads;
                    }
                    if ui.button(t_custom.as_str()).clicked() {
                        self.page = Page::CustomDownload;
                    }
                    if ui.button(t_cleanup.as_str()).clicked() {
                        self.page = Page::Cleanup;
                        if self.cleanup.items.is_empty() && !self.cleanup.scanning {
                            self.cleanup.scanning = true;
                            let _ = self.engine.tx.send(Command::ScanCleanup);
                        }
                    }
                    ui.separator();
                    let search = egui::TextEdit::singleline(&mut self.search)
                        .hint_text(t_search.as_str())
                        .desired_width(220.0)
                        .show(ui);
                    if !self.search.is_empty() && search.response.clicked_by(egui::PointerButton::Secondary) {
                        self.search.clear();
                    }
                    if !self.search.is_empty() && ui.small_button(t_clear.as_str()).clicked() {
                        self.search.clear();
                    }
                });
            });
            ui.add_space(6.0);
        });
    }

    fn bottom_bar(&mut self, root_ui: &mut egui::Ui) {
        let count = self.catalog.as_ref().map(|c| c.products.len()).unwrap_or(0);
        let text = if self.search.trim().is_empty() {
            self.trf("total_products", &[("n", &count.to_string())])
        } else {
            self.trf(
                "matched_products",
                &[("q", self.search.trim()), ("n", &count.to_string())],
            )
        };
        let active = self.tasks.iter().filter(|t| t.status.is_active()).count();
        egui::Panel::bottom("bottom_bar").show(root_ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(
                    egui::RichText::new("●").color(egui::Color32::from_rgb(70, 200, 120)),
                ));
                ui.label(text);
                if active > 0 {
                    ui.label("·");
                    ui.label(
                        egui::RichText::new(self.trf("active_tasks", &[("n", &active.to_string())]))
                            .color(egui::Color32::from_rgb(90, 170, 255)),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(format!("{} {}", APP_NAME, APP_VERSION));
                    ui.hyperlink_to("GitHub", GITHUB_URL);
                });
            });
        });
    }

    fn draw(&mut self, ctx: &egui::Context, root_ui: &mut egui::Ui) {
        self.top_bar(root_ui);
        self.bottom_bar(root_ui);

        egui::CentralPanel::default().show(root_ui, |ui| {
            match self.page.clone() {
                Page::Home => self.paint_home(ui),
                Page::VersionPicker(sap) => self.paint_version_picker(ui, &sap),
                Page::CustomDownload => self.paint_custom_download(ui),
                Page::Downloads => self.paint_downloads(ui),
                Page::Settings => self.paint_settings(ui),
                Page::Cleanup => self.paint_cleanup(ui),
                Page::InstallProgress => self.paint_install_progress(ui),
            }
        });

        // 底部居中的浮动提示条，4 秒后自动消失（不挤占页面布局）
        if !self.toast.is_empty() {
            let expired = self
                .toast_at
                .map(|t| t.elapsed().as_secs_f32() > 4.0)
                .unwrap_or(false);
            if expired {
                self.toast.clear();
                self.toast_at = None;
            } else {
                let mut dismiss = false;
                egui::Area::new(egui::Id::new("toast_area"))
                    .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -48.0])
                    .order(egui::Order::Foreground)
                    .interactable(true)
                    .show(ctx, |ui| {
                        egui::Frame::default()
                            .fill(egui::Color32::from_rgb(38, 48, 62))
                            .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(70, 90, 120)))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(&self.toast);
                                    if ui.small_button("×").clicked() {
                                        dismiss = true;
                                    }
                                });
                            });
                    });
                if dismiss {
                    self.toast.clear();
                    self.toast_at = None;
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive_events(&ctx);
        self.draw(&ctx, ui);
    }
}

pub struct DownloadRequestData {
    pub sap_code: String,
    pub display_name: String,
    pub version: String,
    pub language: String,
    pub destination: String,
    pub install_after: bool,
    pub packages: Option<Vec<crate::model::Package>>,
}

pub fn status_label(app: &App, status: TaskStatus) -> String {
    match status {
        TaskStatus::Queued => app.tr("waiting"),
        TaskStatus::Downloading => app.tr("downloading"),
        TaskStatus::Paused => app.tr("paused"),
        TaskStatus::Validating => app.tr("validating"),
        TaskStatus::Completed => app.tr("completed"),
        TaskStatus::Failed => app.tr("failed"),
        TaskStatus::Cancelled => app.tr("cancelled"),
        TaskStatus::Installing => app.tr("installing"),
    }
}

pub fn status_color(status: TaskStatus) -> egui::Color32 {
    match status {
        TaskStatus::Completed => egui::Color32::from_rgb(70, 200, 120),
        TaskStatus::Failed => egui::Color32::from_rgb(235, 90, 90),
        TaskStatus::Paused => egui::Color32::from_rgb(240, 180, 70),
        TaskStatus::Cancelled => egui::Color32::from_rgb(150, 150, 150),
        _ => egui::Color32::from_rgb(90, 170, 255),
    }
}

pub fn primary_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let btn = egui::Button::new(egui::RichText::new(label).color(egui::Color32::WHITE).strong())
        .fill(egui::Color32::from_rgb(0, 122, 255))
        .corner_radius(8.0)
        .min_size(egui::vec2(80.0, 32.0));
    ui.add_enabled(enabled, btn).clicked()
}

pub fn section_header(ui: &mut egui::Ui, title: &str, right: Option<&str>) {
    ui.horizontal(|ui| {
        ui.heading(title);
        if let Some(r) = right {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(r);
            });
        }
    });
    ui.add_space(6.0);
}

pub fn format_task_progress(task: &DownloadTask) -> String {
    if task.total > 0 {
        format!(
            "{} / {} ({:.1}%) · {}",
            format_bytes(task.downloaded),
            format_bytes(task.total),
            task.progress_ratio() * 100.0,
            format_speed(task.speed)
        )
    } else {
        task.message.clone()
    }
}

pub fn language_name(code: &str) -> String {
    // 目录里的语言代码大小写不统一（如 zh_cn / de_de），这里做大小写无关的匹配
    if let Some((c, n)) = crate::model::SUPPORTED_LANGUAGES
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(code))
    {
        return format!("{} ({})", n, c);
    }
    code.to_string()
}

// ======================= 通用视觉组件（下载管理 / 设置等页面共用） =======================

pub const C_CARD: egui::Color32 = egui::Color32::from_rgb(38, 42, 50);
pub const C_CARD_HOVER: egui::Color32 = egui::Color32::from_rgb(46, 52, 62);
pub const C_INNER: egui::Color32 = egui::Color32::from_rgb(31, 35, 42);
pub const C_STROKE: egui::Color32 = egui::Color32::from_rgb(60, 66, 78);
pub const C_ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 122, 255);
pub const C_ACCENT_SOFT: egui::Color32 = egui::Color32::from_rgb(92, 170, 255);
pub const C_TEXT: egui::Color32 = egui::Color32::from_rgb(232, 236, 242);
pub const C_MUTED: egui::Color32 = egui::Color32::from_rgb(148, 156, 168);
pub const C_GREEN: egui::Color32 = egui::Color32::from_rgb(70, 200, 120);
pub const C_AMBER: egui::Color32 = egui::Color32::from_rgb(240, 180, 70);
pub const C_RED: egui::Color32 = egui::Color32::from_rgb(235, 96, 96);

/// 标准卡片外框（与首页产品卡片同一套配色）
pub fn card_frame() -> egui::Frame {
    egui::Frame::default()
        .fill(C_CARD)
        .stroke(egui::Stroke::new(1.0, C_STROKE))
        .corner_radius(14.0)
        .inner_margin(egui::Margin::same(18))
}

/// 小号胶囊标签（版本号 / 语言 / 平台等）
pub fn pill(ui: &mut egui::Ui, text: &str, fg: egui::Color32, bg: egui::Color32) {
    let font = egui::FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, fg);
    let size = galley.size() + egui::vec2(16.0, 6.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let radius = (size.y / 2.0).round() as u8;
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(radius), bg);
    ui.painter()
        .galley(rect.min + egui::vec2(8.0, 3.0), galley, fg);
}

/// 次级按钮（深灰填充 + 细描边）
pub fn soft_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .color(if enabled {
                egui::Color32::from_rgb(214, 220, 230)
            } else {
                egui::Color32::from_rgb(110, 116, 128)
            })
            .size(13.5),
    )
    .fill(if enabled {
        egui::Color32::from_rgb(50, 56, 68)
    } else {
        egui::Color32::from_rgb(42, 46, 54)
    })
    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(72, 80, 96)))
    .corner_radius(8.0)
    .min_size(egui::vec2(68.0, 30.0));
    ui.add_enabled(enabled, btn).clicked()
}

/// 主按钮（蓝色填充）
pub fn accent_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    primary_button(ui, label, enabled)
}

/// 危险操作按钮（暗红底，用于取消 / 删除 / 卸载）
pub fn danger_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .color(if enabled {
                egui::Color32::from_rgb(255, 170, 170)
            } else {
                egui::Color32::from_rgb(120, 96, 96)
            })
            .size(13.5),
    )
    .fill(egui::Color32::from_rgb(56, 36, 40))
    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(104, 56, 60)))
    .corner_radius(8.0)
    .min_size(egui::vec2(68.0, 30.0));
    ui.add_enabled(enabled, btn).clicked()
}

/// 页面顶部：返回按钮 + 标题 + 副标题。返回 true 表示点了返回。
pub fn page_header(ui: &mut egui::Ui, back_label: &str, title: &str, subtitle: &str) -> bool {
    let mut back = false;
    ui.horizontal(|ui| {
        let btn = egui::Button::new(
            egui::RichText::new(format!("←  {}", back_label))
                .color(egui::Color32::from_rgb(210, 218, 228))
                .size(13.5),
        )
        .fill(egui::Color32::from_rgb(44, 49, 60))
        .stroke(egui::Stroke::new(1.0, C_STROKE))
        .corner_radius(9.0)
        .min_size(egui::vec2(0.0, 34.0));
        if ui.add(btn).clicked() {
            back = true;
        }
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(title).strong().size(22.0).color(C_TEXT));
            if !subtitle.is_empty() {
                ui.add_space(1.0);
                ui.label(egui::RichText::new(subtitle).size(12.5).color(C_MUTED));
            }
        });
    });
    ui.add_space(14.0);
    back
}

/// 自定义圆角进度条（比默认 ProgressBar 更细、更贴近现代桌面应用）
pub fn draw_progress(ui: &mut egui::Ui, ratio: f32, fill: egui::Color32, height: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let r = (height / 2.0).round() as u8;
    let p = ui.painter();
    p.rect_filled(rect, egui::CornerRadius::same(r), egui::Color32::from_rgb(52, 58, 70));
    let ratio = ratio.clamp(0.0, 1.0);
    if ratio > 0.001 {
        let w = (width * ratio).max(height).min(width);
        let fr = egui::Rect::from_min_size(rect.min, egui::vec2(w, height));
        p.rect_filled(fr, egui::CornerRadius::same(r), fill);
        // 顶部细高光，让进度条更有质感
        if w > 6.0 {
            let hl = egui::Rect::from_min_size(
                fr.min + egui::vec2(2.0, 1.5),
                egui::vec2(w - 4.0, (height * 0.34).max(1.0)),
            );
            p.rect_filled(
                hl,
                egui::CornerRadius::same((hl.height() / 2.0).round() as u8),
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            );
        }
    }
}

/// 分段选择器（v4 / v5 / v6 这种互斥选项）。返回被点击的新下标。
pub fn segmented(ui: &mut egui::Ui, options: &[&str], selected: usize) -> Option<usize> {
    let mut clicked = None;
    egui::Frame::default()
        .fill(C_INNER)
        .stroke(egui::Stroke::new(1.0, C_STROKE))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, opt) in options.iter().enumerate() {
                    let sel = i == selected;
                    let btn = egui::Button::new(
                        egui::RichText::new(*opt)
                            .color(if sel { egui::Color32::WHITE } else { C_MUTED })
                            .size(13.0)
                            .strong(),
                    )
                    .fill(if sel { C_ACCENT } else { egui::Color32::TRANSPARENT })
                    .stroke(egui::Stroke::NONE)
                    .corner_radius(7.0)
                    .min_size(egui::vec2(62.0, 26.0));
                    if ui.add(btn).clicked() && !sel {
                        clicked = Some(i);
                    }
                }
            });
        });
    clicked
}

/// 给状态色生成一个协调的深色胶囊底色
pub fn tint_bg(c: egui::Color32) -> egui::Color32 {
    egui::Color32::from_rgb(
        (c.r() as u16 * 22 / 100 + 22) as u8,
        (c.g() as u16 * 22 / 100 + 22) as u8,
        (c.b() as u16 * 22 / 100 + 22) as u8,
    )
}

// ======================= 页面通用小组件（版本选择 / 自定义下载 / 清理工具等共用） =======================

/// 输入框内底色（比 C_INNER 再深一层，放在任何卡片上都清晰可辨）
pub const C_FIELD: egui::Color32 = egui::Color32::from_rgb(25, 28, 34);

/// 小节标题 + 说明
pub fn block_title(ui: &mut egui::Ui, title: &str, desc: &str) {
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

/// 统一风格的单行输入框：深色内嵌底 + 圆角描边，返回内部输入框的响应
pub fn text_field(ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32) -> egui::Response {
    let inner_w = (width - 20.0).max(24.0);
    let mut resp: Option<egui::Response> = None;
    egui::Frame::default()
        .fill(C_FIELD)
        .stroke(egui::Stroke::new(1.0, C_STROKE))
        .corner_radius(9.0)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            resp = Some(ui.add(
                egui::TextEdit::singleline(value)
                    .hint_text(
                        egui::RichText::new(hint)
                            .size(13.0)
                            .color(egui::Color32::from_rgb(106, 114, 128)),
                    )
                    .frame(egui::Frame::NONE)
                    .desired_width(inner_w)
                    .text_color(C_TEXT),
            ));
        });
    resp.expect("text_field 应已创建输入框")
}

/// 大号主按钮（页面底部主操作，38px 高）
pub fn accent_button_lg(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .color(if enabled {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_rgb(168, 176, 190)
            })
            .strong()
            .size(14.0),
    )
    .fill(if enabled {
        C_ACCENT
    } else {
        egui::Color32::from_rgb(46, 60, 82)
    })
    .stroke(egui::Stroke::NONE)
    .corner_radius(9.0)
    .min_size(egui::vec2(112.0, 38.0));
    ui.add_enabled(enabled, btn).clicked()
}

/// 大号次级按钮（与 accent_button_lg 等高，用于「下载并安装」等并列操作）
pub fn soft_button_lg(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .color(if enabled {
                egui::Color32::from_rgb(220, 226, 236)
            } else {
                egui::Color32::from_rgb(110, 116, 128)
            })
            .size(14.0),
    )
    .fill(if enabled {
        egui::Color32::from_rgb(50, 56, 68)
    } else {
        egui::Color32::from_rgb(42, 46, 54)
    })
    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(72, 80, 96)))
    .corner_radius(9.0)
    .min_size(egui::vec2(112.0, 38.0));
    ui.add_enabled(enabled, btn).clicked()
}

/// 自绘复选框（18px 圆角方框，选中时蓝底白勾），返回是否被点击
pub fn check_box(ui: &mut egui::Ui, checked: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
    let hovered = resp.hovered();
    let p = ui.painter();
    if checked {
        p.rect_filled(rect, egui::CornerRadius::same(5), C_ACCENT);
        p.text(
            rect.center() + egui::vec2(0.0, -0.5),
            egui::Align2::CENTER_CENTER,
            "✓",
            egui::FontId::proportional(12.0),
            egui::Color32::WHITE,
        );
    } else {
        p.rect_filled(rect, egui::CornerRadius::same(5), C_FIELD);
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(5),
            egui::Stroke::new(
                1.2,
                if hovered {
                    C_MUTED
                } else {
                    egui::Color32::from_rgb(88, 96, 110)
                },
            ),
            egui::StrokeKind::Inside,
        );
    }
    resp.clicked()
}

/// 提示 / 声明条：带底色与边框的圆角说明框，accent 控制左侧图标颜色
pub fn notice_box(ui: &mut egui::Ui, icon: &str, text: &str, accent: egui::Color32) {
    egui::Frame::default()
        .fill(egui::Color32::from_rgb(34, 40, 50))
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(56, 66, 84)))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(icon).strong().size(13.0).color(accent));
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(text)
                            .size(12.0)
                            .color(egui::Color32::from_rgb(176, 188, 204)),
                    )
                    .wrap(),
                );
            });
        });
}

/// 小号胶囊按钮（用于快捷填充、一键预设等辅助操作），返回是否被点击
pub fn chip_button(ui: &mut egui::Ui, text: &str) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(text)
            .size(12.0)
            .color(egui::Color32::from_rgb(196, 208, 224)),
    )
    .fill(egui::Color32::from_rgb(46, 52, 64))
    .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(72, 82, 98)))
    .corner_radius(12.0)
    .min_size(egui::vec2(0.0, 24.0));
    ui.add(btn).clicked()
}

impl App {
    /// 简单双语小工具：新加的说明性文案未收录进 i18n 表时使用。
    pub fn bi(&self, zh: &str, en: &str) -> String {
        if self.settings.ui_language.to_lowercase().starts_with("zh") {
            zh.to_string()
        } else {
            en.to_string()
        }
    }
}
