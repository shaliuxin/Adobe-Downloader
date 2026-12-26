use crate::api::{
    application_json_cached, build_driver_xml, download_file, fetch_catalog_xml, fetch_icon,
    normalize_language, select_packages, supported_languages,
};
use crate::catalog::{parse_catalog, ParsedCatalog};
use crate::cleanup::{delete_to_recycle_bin, scan_candidates, CleanupItem};
use crate::model::{format_bytes, resolve_dependencies, Package};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{mpsc, Arc, RwLock};
use std::thread;
use std::time::Instant;

pub const SETUP_EXE: &str =
    r"C:\Program Files (x86)\Common Files\Adobe\Adobe Desktop Common\HDBox\Setup.exe";
pub const UNINSTALLER_EXE: &str =
    r"C:\Program Files (x86)\Common Files\Adobe\Adobe Desktop Common\HDBox\AdobeUninstaller.exe";

pub struct DownloadRequest {
    pub id: String,
    pub sap_code: String,
    pub display_name: String,
    pub version: String,
    pub language: String,
    pub platform: String,
    pub api_version: String,
    pub destination: String,
    pub install_dir: String,
    pub install_after: bool,
    pub packages: Option<Vec<crate::model::Package>>,
    pub cancel: Arc<AtomicBool>,
    pub pause: Arc<AtomicBool>,
}

pub enum Command {
    FetchCatalog {
        api_version: String,
        platform: String,
        refresh: bool,
    },
    FetchIcon {
        url: String,
    },
    FetchAppJson {
        key: String,
        build_guid: String,
    },
    Download(DownloadRequest),
    LaunchInstall {
        driver_xml: String,
    },
    LaunchUninstall {
        args: String,
    },
    /// 内置卸载：根据已下载的安装包目录反向清理（不依赖 AdobeUninstaller.exe）。
    UninstallBuiltin {
        install_folder: String,
    },
    ScanCleanup,
    ExecuteCleanup {
        paths: Vec<String>,
    },
    OpenFolder {
        path: String,
    },
}

pub enum Event {
    CatalogLoaded {
        api_version: String,
        platform: String,
        catalog: ParsedCatalog,
        elapsed_secs: f64,
    },
    CatalogFailed {
        error: String,
    },
    IconLoaded {
        url: String,
        bytes: Vec<u8>,
    },
    AppJsonLoaded {
        key: String,
        json: Value,
    },
    TaskProgress {
        id: String,
        downloaded: u64,
        total: u64,
        speed: f64,
        files_done: usize,
        files_total: usize,
        message: String,
    },
    TaskFinished {
        id: String,
        ok: bool,
        error: String,
        install_folder: String,
        driver_xml: String,
        install_message: String,
    },
    Log {
        line: String,
    },
    /// 内置安装引擎的进度（0.0~1.0）与当前步骤说明。
    InstallProgress {
        percent: f32,
        message: String,
    },
    /// 内置安装/卸载引擎结束：成功或失败信息。
    InstallDone {
        ok: bool,
        message: String,
        /// true 表示卸载任务（内置卸载），false 表示安装任务。
        uninstall: bool,
    },
    CleanupScanned {
        items: Vec<CleanupItem>,
    },
    CleanupDone {
        message: String,
    },
}

type CatalogCache = Arc<RwLock<Option<(String, String, Vec<u8>)>>>;

pub struct Engine {
    pub tx: mpsc::Sender<Command>,
    catalog_cache: CatalogCache,
}

impl Engine {
    /// 启动后台引擎。`repaint` 会在每个后台事件到达时被调用（通常是
    /// `egui::Context::request_repaint`），保证窗口空闲时也能即时刷新进度。
    pub fn start(repaint: impl Fn() + Send + Sync + 'static) -> (Self, mpsc::Receiver<Event>) {
        let (tx, rx_cmd) = mpsc::channel::<Command>();
        let (ev_tx, rx_internal) = mpsc::channel::<Event>();
        let (ui_tx, rx_ev) = mpsc::channel::<Event>();
        let repaint: Arc<dyn Fn() + Send + Sync> = Arc::new(repaint);
        let repaint_relay = Arc::clone(&repaint);
        thread::spawn(move || {
            while let Ok(event) = rx_internal.recv() {
                repaint_relay();
                if ui_tx.send(event).is_err() {
                    break;
                }
            }
        });
        let cache: CatalogCache = Arc::new(RwLock::new(None));
        let cache_clone = Arc::clone(&cache);
        let tx_clone = tx.clone();

        thread::spawn(move || {
            while let Ok(cmd) = rx_cmd.recv() {
                let ev = ev_tx.clone();
                let cache = Arc::clone(&cache_clone);
                let tx = tx_clone.clone();
                thread::spawn(move || match cmd {
                    Command::FetchCatalog {
                        api_version,
                        platform,
                        refresh,
                    } => {
                        let started = Instant::now();
                        match fetch_catalog_xml(&api_version, &platform, refresh) {
                            Ok(xml) => match parse_catalog(&xml, &platform) {
                                Ok(catalog) => {
                                    if let Ok(mut guard) = cache.write() {
                                        *guard = Some((api_version.clone(), platform.clone(), xml));
                                    }
                                    let _ = ev.send(Event::CatalogLoaded {
                                        api_version,
                                        platform,
                                        catalog,
                                        elapsed_secs: started.elapsed().as_secs_f64(),
                                    });
                                }
                                Err(e) => {
                                    let _ = ev.send(Event::CatalogFailed { error: e });
                                }
                            },
                            Err(e) => {
                                let _ = ev.send(Event::CatalogFailed { error: e });
                            }
                        }
                    }
                    Command::FetchIcon { url } => {
                        if let Ok(bytes) = fetch_icon(&url) {
                            let _ = ev.send(Event::IconLoaded { url, bytes });
                        }
                    }
                    Command::FetchAppJson { key, build_guid } => {
                        match application_json_cached(
                            &build_guid,
                            &crate::model::cache_dir()
                                .join(format!("app_{}.json", build_guid)),
                        ) {
                            Ok(json) => {
                                let _ = ev.send(Event::AppJsonLoaded { key, json });
                            }
                            Err(e) => {
                                let _ = ev.send(Event::Log {
                                    line: format!("读取包描述失败：{}", e),
                                });
                            }
                        }
                    }
                    Command::Download(req) => {
                        run_download(req, cache, &ev, &tx);
                    }
                    Command::LaunchInstall { driver_xml } => {
                        // 内置安装引擎（替代被 Adobe 官方 Setup.exe 授权墙拒绝的 --driverXML 直连）
                        let dir = std::path::Path::new(&driver_xml)
                            .parent()
                            .map(|p| p.to_path_buf())
                            .unwrap_or_default();
                        run_install_job(&dir, &ev);
                    }
                    Command::LaunchUninstall { args } => {
                        let (ok, msg) = launch_uninstaller(&args);
                        let _ = ev.send(Event::Log {
                            line: format!("{}{}", if ok { "卸载器已发起。" } else { "卸载器启动失败。" }, msg),
                        });
                    }
                    Command::UninstallBuiltin { install_folder } => {
                        let dir = std::path::PathBuf::from(&install_folder);
                        run_uninstall_job(&dir, &ev);
                    }
                    Command::ScanCleanup => {
                        let items = scan_candidates();
                        let _ = ev.send(Event::CleanupScanned { items });
                    }
                    Command::ExecuteCleanup { paths } => {
                        let mut ok_count = 0usize;
                        let mut failures = Vec::new();
                        for p in paths {
                            match delete_to_recycle_bin(&p) {
                                Ok(()) => {
                                    ok_count += 1;
                                    let _ = ev.send(Event::Log {
                                        line: format!("已移入回收站：{}", p),
                                    });
                                }
                                Err(e) => failures.push(format!("{}：{}", p, e)),
                            }
                        }
                        let message = if failures.is_empty() {
                            format!("清理完成，{} 项已移入回收站。", ok_count)
                        } else {
                            format!(
                                "清理完成，{} 项成功；{} 项失败：{}",
                                ok_count,
                                failures.len(),
                                failures.join("；")
                            )
                        };
                        let _ = ev.send(Event::CleanupDone { message });
                    }
                    Command::OpenFolder { path } => {
                        let _ = open::that(&path);
                    }
                });
            }
        });

        (
            Self {
                tx,
                catalog_cache: cache,
            },
            rx_ev,
        )
    }

    pub fn cached_catalog_xml(&self, api_version: &str, platform: &str) -> Option<Vec<u8>> {
        self.catalog_cache
            .read()
            .ok()
            .and_then(|guard| {
                guard
                    .as_ref()
                    .filter(|(v, p, _)| v == api_version && p == platform)
                    .map(|(_, _, xml)| xml.clone())
            })
    }
}

fn is_cancelled(cancel: &Arc<AtomicBool>) -> bool {
    cancel.load(std::sync::atomic::Ordering::SeqCst)
}

fn wait_if_paused(pause: &Arc<AtomicBool>, cancel: &Arc<AtomicBool>) -> bool {
    while pause.load(std::sync::atomic::Ordering::SeqCst) {
        if is_cancelled(cancel) {
            return false;
        }
        thread::sleep(std::time::Duration::from_millis(150));
    }
    !is_cancelled(cancel)
}

fn run_download(
    req: DownloadRequest,
    cache: CatalogCache,
    ev: &mpsc::Sender<Event>,
    _tx: &mpsc::Sender<Command>,
) {
    let task_id = req.id.clone();
    let log = |line: &str| {
        let _ = ev.send(Event::Log {
            line: line.to_string(),
        });
    };
    let progress = |downloaded: u64,
                    total: u64,
                    speed: f64,
                    files_done: usize,
                    files_total: usize,
                    message: &str| {
        let _ = ev.send(Event::TaskProgress {
            id: task_id.clone(),
            downloaded,
            total,
            speed,
            files_done,
            files_total,
            message: message.to_string(),
        });
    };
    let finish = |ok: bool,
                  error: &str,
                  install_folder: &str,
                  driver_xml: &str,
                  install_message: &str| {
        let _ = ev.send(Event::TaskFinished {
            id: task_id.clone(),
            ok,
            error: error.to_string(),
            install_folder: install_folder.to_string(),
            driver_xml: driver_xml.to_string(),
            install_message: install_message.to_string(),
        });
    };

    if is_cancelled(&req.cancel) {
        finish(false, "已取消", "", "", "");
        return;
    }
    let xml = cache
        .read()
        .ok()
        .and_then(|g| {
            g.as_ref()
                .filter(|(v, p, _)| *v == req.api_version && *p == req.platform)
                .map(|(_, _, x)| x.clone())
        })
        .or_else(|| {
            fetch_catalog_xml(&req.api_version, &req.platform, false).ok()
        });
    let Some(xml) = xml else {
        finish(false, "产品目录不可用，请先在界面刷新目录", "", "", "");
        return;
    };
    let Ok(parsed) = parse_catalog(&xml, &req.platform) else {
        finish(false, "解析产品目录失败", "", "", "");
        return;
    };
    let Some(prod) = parsed.products.get(&req.sap_code) else {
        finish(false, &format!("目录中未找到 SAP 代码 {}", req.sap_code), "", "", "");
        return;
    };
    if !prod.versions.contains_key(&req.version) {
        finish(
            false,
            &format!("{} 没有版本 {}", req.sap_code, req.version),
            "",
            "",
            "",
        );
        return;
    }
    let plan = resolve_dependencies(
        &parsed.products,
        &req.sap_code,
        &req.version,
        4,
    );
    if plan.is_empty() {
        finish(false, "无法解析构建 GUID", "", "", "");
        return;
    }
    log(&format!("共需处理 {} 个产品/组件（含依赖）", plan.len()));
    let install_folder = PathBuf::from(&req.destination)
        .join(format!("{}_{}_{}", req.sap_code, req.version, req.language));
    if let Err(e) = std::fs::create_dir_all(&install_folder) {
        finish(false, &format!("创建目录失败：{}", e), "", "", "");
        return;
    }

    // 第一遍：收集所有包，算出总大小，保证进度条准确
    let mut jobs: Vec<(String, String, PathBuf, Vec<Package>)> = Vec::new();
    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    if let Some(packages) = req.packages.clone().filter(|p| !p.is_empty()) {
        total_bytes = packages.iter().map(|p| p.size).sum();
        total_files = packages.len();
        let dir = install_folder.join(&req.sap_code);
        log(&format!("自定义下载：{} 个包", total_files));
        jobs.push((req.sap_code.clone(), req.version.clone(), dir, packages));
    } else {
        for (idx, (sap, ver, guid, _name)) in plan.iter().enumerate() {
            if !wait_if_paused(&req.pause, &req.cancel) {
                finish(false, "已取消", "", "", "");
                return;
            }
            let product_dir = install_folder.join(sap);
            let app_json_path = product_dir.join("application.json");
            log(&format!("[{}/{}] {} {}：读取 application.json", idx + 1, plan.len(), sap, ver));
            let Ok(app_json) = application_json_cached(guid, &app_json_path) else {
                finish(false, &format!("{} 获取包描述失败", sap), "", "", "");
                return;
            };
            let langs = supported_languages(&app_json);
            let language = normalize_language(&req.language);
            let actual_lang = if langs.is_empty() || langs.contains(&language) {
                language.clone()
            } else {
                log(&format!("[{}] {} 不在支持列表中，回退到 en_US", sap, language));
                "en_us".to_string()
            };
            let packages = select_packages(&app_json, &actual_lang, &parsed.cdn);
            log(&format!("[{} {}] 选中 {} 个安装包", sap, ver, packages.len()));
            total_bytes += packages.iter().map(|p| p.size).sum::<u64>();
            total_files += packages.len();
            jobs.push((sap.clone(), ver.clone(), product_dir, packages));
        }
    }

    // 第二遍：下载
    let mut done_bytes = 0u64;
    let mut done_files = 0usize;
    for (sap, _ver, product_dir, packages) in jobs {
        for pkg in &packages {
            if !wait_if_paused(&req.pause, &req.cancel) {
                finish(false, "已取消", "", "", "");
                return;
            }
            let dest = product_dir.join(&pkg.name);
            let once_bytes = done_bytes;
            let once_files = done_files;
            let pkg_name = pkg.name.clone();
            let sap_tag = sap.clone();
            let ev = ev.clone();
            let cancel = Arc::clone(&req.cancel);
            let pause = Arc::clone(&req.pause);
            let total_snapshot = total_bytes;
            let total_files_snapshot = total_files;
            let url = pkg.url.clone();
            let size = pkg.size;
            let cb_id = task_id.clone();
            let progress_cb = move |written: u64, _t: u64, speed: f64| {
                let _ = ev.send(Event::TaskProgress {
                    id: cb_id.clone(),
                    downloaded: once_bytes + written,
                    total: total_snapshot,
                    speed,
                    files_done: once_files,
                    files_total: total_files_snapshot,
                    message: format!("[{}] {}", sap_tag, pkg_name),
                });
            };
            match download_file(&url, &dest, size, &progress_cb, &cancel, &pause) {
                Ok(actual) => {
                    done_bytes += actual;
                    done_files += 1;
                    progress(
                        done_bytes,
                        total_bytes,
                        0.0,
                        done_files,
                        total_files,
                        &format!("完成 {}", pkg.name),
                    );
                }
                Err(e) => {
                    if is_cancelled(&cancel) || pause.load(std::sync::atomic::Ordering::SeqCst) {
                        finish(false, "已取消", "", "", "");
                    } else {
                        finish(false, &format!("{} 下载失败：{}", pkg.name, e), "", "", "");
                    }
                    return;
                }
            }
        }
    }
    if is_cancelled(&req.cancel) {
        finish(false, "已取消", "", "", "");
        return;
    }
    let deps: Vec<(String, String)> = plan
        .iter()
        .skip(1)
        .map(|(s, v, _, _)| (s.clone(), v.clone()))
        .collect();
    let driver_xml = build_driver_xml(
        &prod.display_name,
        &req.sap_code,
        &req.version,
        &req.platform,
        &req.language,
        &deps,
        &req.install_dir,
    );
    let driver_path = install_folder.join("driver.xml");
    if let Err(e) = std::fs::write(&driver_path, &driver_xml) {
        finish(false, &format!("写入 driver.xml 失败：{}", e), "", "", "");
        return;
    }
    log(&format!("已生成安装描述文件：{}", driver_path.display()));
    log(&format!(
        "下载完成：{} 个包，{}",
        done_files,
        format_bytes(done_bytes)
    ));

    // 先上报下载完成（任务卡片变为“已完成”），若用户勾选了“下载后自动安装”，
    // 紧接着在当前后台线程里执行内置安装引擎把进度/日志推给界面。
    progress(
        done_bytes,
        total_bytes.max(done_bytes),
        0.0,
        done_files,
        total_files,
        &format!("完成：{}", install_folder.display()),
    );
    finish(
        true,
        "",
        &install_folder.to_string_lossy(),
        &driver_path.to_string_lossy(),
        "",
    );
    if req.install_after {
        run_install_job(&install_folder, ev);
    }
}

/// 调用内置安装引擎：通过 UAC 自提权子进程安装 `driver_dir` 下的产品，
/// 把日志、进度、最终结果转成引擎事件发给界面。
fn run_install_job(dir: &std::path::Path, ev: &mpsc::Sender<Event>) {
    // 提权子进程以 System32 为工作目录启动，这里先转成绝对路径避免相对路径失效。
    let dir_buf = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let dir = dir_buf.as_path();
    let _ = ev.send(Event::Log {
        line: format!("========== 开始安装：{} ==========", dir.display()),
    });
    let _ = ev.send(Event::InstallProgress {
        percent: 0.0,
        message: "等待管理员授权（请在 UAC 弹窗点击“是”）…".to_string(),
    });
    let ev_log = ev.clone();
    let ev_prog = ev.clone();
    let mut on_log = move |line: String| {
        let _ = ev_log.send(Event::Log { line });
    };
    let mut on_progress = move |percent: f32, message: String| {
        let _ = ev_prog.send(Event::InstallProgress { percent, message });
    };
    let result = crate::installer::run_elevated_install(dir, &mut on_log, &mut on_progress);
    let (ok, message) = match result {
        Ok(()) => (true, "安装完成".to_string()),
        Err(e) => (false, e),
    };
    if ok {
        let _ = ev.send(Event::InstallProgress {
            percent: 1.0,
            message: message.clone(),
        });
    }
    let _ = ev.send(Event::Log {
        line: format!(
            "{}：{}",
            if ok { "安装成功" } else { "安装失败" },
            message
        ),
    });
    let _ = ev.send(Event::InstallDone {
        ok,
        message,
        uninstall: false,
    });
}

/// 调用内置卸载引擎：通过 UAC 自提权子进程清理 `dir` 对应产品的文件与注册表。
fn run_uninstall_job(dir: &std::path::Path, ev: &mpsc::Sender<Event>) {
    let dir_buf = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let dir = dir_buf.as_path();
    let _ = ev.send(Event::Log {
        line: format!("========== 开始内置卸载：{} ==========", dir.display()),
    });
    let _ = ev.send(Event::InstallProgress {
        percent: 0.0,
        message: "等待管理员授权卸载（请在 UAC 弹窗点击“是”）…".to_string(),
    });
    let ev_log = ev.clone();
    let ev_prog = ev.clone();
    let mut on_log = move |line: String| {
        let _ = ev_log.send(Event::Log { line });
    };
    let mut on_progress = move |percent: f32, message: String| {
        let _ = ev_prog.send(Event::InstallProgress { percent, message });
    };
    let result = crate::installer::run_elevated_uninstall(dir, &mut on_log, &mut on_progress);
    let (ok, message) = match result {
        Ok(()) => (true, "卸载完成".to_string()),
        Err(e) => (false, e),
    };
    if ok {
        let _ = ev.send(Event::InstallProgress {
            percent: 1.0,
            message: message.clone(),
        });
    }
    let _ = ev.send(Event::Log {
        line: format!(
            "{}：{}",
            if ok { "卸载成功" } else { "卸载失败" },
            message
        ),
    });
    let _ = ev.send(Event::InstallDone {
        ok,
        message,
        uninstall: true,
    });
}

#[cfg(windows)]
fn shell_execute(verb: &str, exe: &str, args: &str, dir: &str) -> Result<i32, String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            lpoperation: *const u16,
            lpfile: *const u16,
            lpparameters: *const u16,
            lpdirectory: *const u16,
            ncmdshow: i32,
        ) -> *mut std::ffi::c_void;
    }
    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide(verb).as_ptr(),
            wide(exe).as_ptr(),
            wide(args).as_ptr(),
            wide(dir).as_ptr(),
            1,
        )
    };
    Ok(rc as usize as i32)
}

// 说明：Adobe 官方 Setup.exe 6.10 起对第三方 --driverXML 调用返回
// “Adobe Setup is not Authorized”，因此安装改用 src/installer.rs 内置安装引擎。

pub fn launch_uninstaller(args: &str) -> (bool, String) {
    let cmd = format!("\"{}\" {}", UNINSTALLER_EXE, args);
    #[cfg(windows)]
    {
        if !std::path::Path::new(UNINSTALLER_EXE).is_file() {
            return (
                false,
                format!(
                    "未找到 AdobeUninstaller.exe（Adobe 官方企业卸载工具，需从 Admin Console 下载）；官方命令示例：{}。可通过安装进度页的“内置卸载”清理本工具安装的产品。",
                    cmd
                ),
            );
        }
        let dir = std::path::Path::new(UNINSTALLER_EXE)
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_string_lossy()
            .to_string();
        match shell_execute("runas", UNINSTALLER_EXE, args, &dir) {
            Ok(rc) if rc > 32 => return (true, format!("已请求管理员权限：{}", cmd)),
            Ok(rc) => return (false, format!("ShellExecuteW 返回 {}；手动命令：{}", rc, cmd)),
            Err(e) => return (false, format!("{}；手动命令：{}", e, cmd)),
        }
    }
    #[cfg(not(windows))]
    {
        (false, cmd)
    }
}
