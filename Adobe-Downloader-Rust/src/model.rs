use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const APP_NAME: &str = "Adobe Downloader";
pub const APP_VERSION: &str = "3.2.0";
pub const GITHUB_URL: &str = "https://github.com/shaliuxin/Adobe-Downloader";
pub const ADOBE_CC_DOWNLOAD_PAGE: &str =
    "https://helpx.adobe.com/cn/download-install/apps/download-install-apps/creative-cloud-apps/download-creative-cloud-desktop-app-using-direct-links.html";
pub const SETUP_EXE_PATH: &str =
    r"C:\Program Files (x86)\Common Files\Adobe\Adobe Desktop Common\HDBox\Setup.exe";

pub fn data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base).join("AdobeDownloaderWin")
}

pub fn cache_dir() -> PathBuf {
    data_dir().join("cache")
}

pub fn icon_cache_dir() -> PathBuf {
    cache_dir().join("icons")
}

pub fn default_download_dir() -> PathBuf {
    data_dir().join("Downloads")
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Dependency {
    pub sap_code: String,
    pub version: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VersionInfo {
    pub version: String,
    pub build_guid: String,
    pub base_version: String,
    pub product_version: String,
    pub platform: String,
    pub channel: String,
    pub disabled: bool,
    pub dependencies: Vec<Dependency>,
    pub locales: Vec<String>,
    pub install_size: String,
    #[serde(default)]
    pub icon_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UniqueProduct {
    pub sap_code: String,
    pub display_name: String,
    pub family: String,
    pub categories: Vec<String>,
    pub icon_url: String,
    pub channel: String,
    pub versions: BTreeMap<String, VersionInfo>,
}

impl UniqueProduct {
    pub fn sorted_versions(&self) -> Vec<&VersionInfo> {
        let mut items: Vec<&VersionInfo> = self.versions.values().collect();
        items.sort_by(|a, b| version_cmp(&b.version, &a.version));
        items
    }

    pub fn latest_version(&self) -> Option<&VersionInfo> {
        self.sorted_versions().into_iter().find(|v| !v.disabled)
    }
}

pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let pa: Vec<u64> = a.split('.').filter_map(|x| x.parse::<u64>().ok()).collect();
    let pb: Vec<u64> = b.split('.').filter_map(|x| x.parse::<u64>().ok()).collect();
    let n = pa.len().max(pb.len());
    for i in 0..n {
        let x = *pa.get(i).unwrap_or(&0);
        let y = *pb.get(i).unwrap_or(&0);
        if x != y {
            return x.cmp(&y);
        }
    }
    a.cmp(b)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Package {
    pub name: String,
    pub url: String,
    pub kind: String,
    pub size: u64,
    pub hash: String,
    pub validation_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub api_version: String,
    pub platform: String,
    pub language: String,
    pub ui_language: String,
    pub download_dir: String,
    pub install_dir: String,
    pub default_language: String,
    pub use_default_language: bool,
    pub concurrency: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            api_version: "6".to_string(),
            platform: "win64".to_string(),
            language: "zh_CN".to_string(),
            ui_language: "zh_CN".to_string(),
            download_dir: default_download_dir().to_string_lossy().to_string(),
            install_dir: r"C:\Program Files\Adobe".to_string(),
            default_language: "zh_CN".to_string(),
            use_default_language: false,
            concurrency: 3,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let path = data_dir().join("settings.json");
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = data_dir().join("settings.json");
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStatus {
    Queued,
    Downloading,
    Paused,
    Validating,
    Completed,
    Failed,
    Cancelled,
    Installing,
}

impl TaskStatus {
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Queued | Self::Downloading | Self::Validating | Self::Installing)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadTask {
    pub id: String,
    pub sap_code: String,
    pub display_name: String,
    pub version: String,
    pub language: String,
    pub platform: String,
    pub status: TaskStatus,
    pub downloaded: u64,
    pub total: u64,
    pub speed: f64,
    pub files_done: usize,
    pub files_total: usize,
    pub message: String,
    pub install_folder: String,
    pub driver_xml: String,
    pub created_at: i64,
    pub install_after: bool,
    #[serde(skip)]
    pub pause: Arc<AtomicBool>,
    #[serde(skip)]
    pub cancel: Arc<AtomicBool>,
}

impl DownloadTask {
    pub fn new(
        sap_code: &str,
        display_name: &str,
        version: &str,
        language: &str,
        platform: &str,
        install_after: bool,
    ) -> Self {
        use std::time::{SystemTime, UNIX_EPOCH};
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        Self {
            id: format!("{}_{}_{}_{}", sap_code, version, language, ts),
            sap_code: sap_code.to_string(),
            display_name: display_name.to_string(),
            version: version.to_string(),
            language: language.to_string(),
            platform: platform.to_string(),
            status: TaskStatus::Queued,
            downloaded: 0,
            total: 0,
            speed: 0.0,
            files_done: 0,
            files_total: 0,
            message: String::new(),
            install_folder: String::new(),
            driver_xml: String::new(),
            created_at: ts,
            install_after,
            pause: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.pause.store(paused, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.pause.load(Ordering::SeqCst)
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.pause.store(false, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn progress_ratio(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.downloaded as f64 / self.total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

pub fn load_tasks() -> Vec<DownloadTask> {
    let path = data_dir().join("tasks.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_tasks(tasks: &[DownloadTask]) {
    let path = data_dir().join("tasks.json");
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    if let Ok(text) = serde_json::to_string_pretty(tasks) {
        let _ = std::fs::write(path, text);
    }
}

pub const SUPPORTED_LANGUAGES: &[(&str, &str)] = &[
    ("zh_CN", "简体中文"),
    ("en_US", "English (US)"),
    ("zh_TW", "繁體中文"),
    ("nl_NL", "Nederlands"),
    ("fr_CA", "Français (Canada)"),
    ("es_MX", "Español (Mexico)"),
    ("da_DK", "Dansk"),
    ("de_DE", "Deutsch"),
    ("pl_PL", "Polski"),
    ("es_ES", "Español"),
    ("en_AE", "English (UAE)"),
    ("fr_MA", "Français (Maroc)"),
    ("uk_UA", "Українська"),
    ("en_GB", "English (UK)"),
    ("it_IT", "Italiano"),
    ("ja_JP", "日本語"),
    ("sv_SE", "Svenska"),
    ("fr_FR", "Français"),
    ("tr_TR", "Türkçe"),
    ("ko_KR", "한국어"),
    ("nb_NO", "Norsk"),
    ("en_IL", "English (Israel)"),
    ("pt_BR", "Português (Brasil)"),
    ("fi_FI", "Suomi"),
    ("hu_HU", "Magyar"),
    ("cs_CZ", "Čeština"),
    ("ru_RU", "Русский"),
];

pub fn language_display(code: &str) -> String {
    SUPPORTED_LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| format!("{} ({})", n, code))
        .unwrap_or_else(|| code.to_string())
}

pub fn resolve_dependencies(
    products: &HashMap<String, UniqueProduct>,
    sap_code: &str,
    version: &str,
    max_depth: usize,
) -> Vec<(String, String, String, String)> {
    let mut ordered: Vec<(String, String, String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    fn visit(
        products: &HashMap<String, UniqueProduct>,
        sap: &str,
        ver: &str,
        depth: usize,
        max_depth: usize,
        ordered: &mut Vec<(String, String, String, String)>,
        seen: &mut std::collections::HashSet<(String, String)>,
    ) {
        if depth > max_depth || !seen.insert((sap.to_string(), ver.to_string())) {
            return;
        }
        if let Some(prod) = products.get(sap) {
            if let Some(info) = prod.versions.get(ver) {
                ordered.push((
                    sap.to_string(),
                    ver.to_string(),
                    info.build_guid.clone(),
                    prod.display_name.clone(),
                ));
                for dep in &info.dependencies {
                    visit(products, &dep.sap_code, &dep.version, depth + 1, max_depth, ordered, seen);
                }
            }
        }
    }

    visit(products, sap_code, version, 0, max_depth, &mut ordered, &mut seen);
    ordered
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit + 1 < UNITS.len() {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes, UNITS[unit])
    } else {
        format!("{:.2} {}", v, UNITS[unit])
    }
}

pub fn format_speed(bytes_per_sec: f64) -> String {
    if bytes_per_sec <= 0.0 {
        return "0 B/s".to_string();
    }
    format!("{}/s", format_bytes(bytes_per_sec as u64))
}

pub fn format_remaining(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return String::new();
    }
    let s = seconds as u64;
    let (h, m, sec) = (s / 3600, (s % 3600) / 60, s % 60);
    if h > 0 {
        format!("{}h {}m", h, m)
    } else if m > 0 {
        format!("{}m {}s", m, sec)
    } else {
        format!("{}s", sec)
    }
}
