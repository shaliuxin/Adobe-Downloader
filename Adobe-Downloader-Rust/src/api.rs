use crate::model::{cache_dir, Package};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const ADOBE_HEADERS: &[(&str, &str)] = &[
    ("X-Adobe-App-Id", "accc-hdcore-desktop"),
    ("User-Agent", "Adobe Application Manager 2.0"),
    ("X-Api-Key", "CC_HD_ESD_1_0"),
];
const APP_JSON_URL: &str = "https://cdn-ffc.oobesaas.adobe.com/core/v3/applications";

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn make_agent(timeout_secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_per_read(Some(Duration::from_secs(timeout_secs)))
        .build()
        .into()
}

pub fn http_get(url: &str, headers: &[(&str, &str)], timeout_secs: u64) -> Result<Vec<u8>, String> {
    let mut req = make_agent(timeout_secs).get(url);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let resp = req.call().map_err(|e| format!("请求失败：{}", e))?;
    resp.into_body()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| format!("读取响应失败：{}", e))
}

pub fn catalog_url(api_version: &str, platform: &str) -> String {
    format!(
        "https://prod-rel-ffc-ccm.oobesaas.adobe.com/adobe-ffc-external/core/v{}/products/all\
         ?channel=ccm&channel=sti&channel=nocc&platform={}&payload=true&productType=Desktop&_type=xml",
        api_version, platform
    )
}

pub fn catalog_headers(api_version: &str) -> Vec<(String, String)> {
    vec![
        ("x-adobe-app-id".into(), "accc-hdcore-desktop".into()),
        ("x-api-key".into(), format!("Creative Cloud_v{}_4", api_version)),
        (
            "User-Agent".into(),
            "Creative Cloud/6.8.1.856/Windows-10.0".into(),
        ),
        ("x-adobe-app-version".into(), "6.8.1.856".into()),
    ]
}

pub fn fetch_catalog_xml(
    api_version: &str,
    platform: &str,
    refresh: bool,
) -> Result<Vec<u8>, String> {
    let cache_file: PathBuf = cache_dir().join(format!("products_{}_{}.xml", api_version, platform));
    if !refresh && cache_file.is_file() {
        if let Ok(meta) = std::fs::metadata(&cache_file) {
            if let Ok(modified) = meta.modified() {
                if let Ok(age) = SystemTime::now().duration_since(modified) {
                    if age < Duration::from_secs(6 * 3600) {
                        if let Ok(data) = std::fs::read(&cache_file) {
                            if !data.is_empty() {
                                return Ok(data);
                            }
                        }
                    }
                }
            }
        }
    }
    let url = catalog_url(api_version, platform);
    let headers = catalog_headers(api_version);
    let refs: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let data = http_get(&url, &refs, 90)?;
    if data.len() < 1024 {
        return Err(format!(
            "目录响应过短（{} 字节）：{}；可尝试在工具栏切换 API 版本",
            data.len(),
            String::from_utf8_lossy(&data).trim()
        ));
    }
    let _ = std::fs::create_dir_all(cache_file.parent().unwrap());
    let _ = std::fs::write(&cache_file, &data);
    Ok(data)
}

pub fn fetch_icon(url: &str) -> Result<Vec<u8>, String> {
    let key = icon_cache_key(url);
    let path = cache_dir().join("icons").join(key);
    if path.is_file() {
        if let Ok(data) = std::fs::read(&path) {
            return Ok(data);
        }
    }
    let data = http_get(url, ADOBE_HEADERS, 30)?;
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    let _ = std::fs::write(&path, &data);
    Ok(data)
}

fn icon_cache_key(url: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    format!("{:016x}.png", h.finish())
}

pub fn get_application_json(build_guid: &str) -> Result<Value, String> {
    let headers: Vec<(String, String)> = ADOBE_HEADERS
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .chain(std::iter::once((
            "x-adobe-build-guid".to_string(),
            build_guid.to_string(),
        )))
        .collect();
    let refs: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let bytes = http_get(APP_JSON_URL, &refs, 120)?;
    serde_json::from_slice(&bytes).map_err(|e| format!("解析 application.json 失败：{}", e))
}

pub fn application_json_cached(build_guid: &str, cache_path: &Path) -> Result<Value, String> {
    if cache_path.is_file() {
        if let Ok(text) = std::fs::read_to_string(cache_path) {
            if let Ok(v) = serde_json::from_str(&text) {
                return Ok(v);
            }
        }
    }
    let data = get_application_json(build_guid)?;
    let _ = std::fs::create_dir_all(cache_path.parent().unwrap());
    if let Ok(text) = serde_json::to_string(&data) {
        let _ = std::fs::write(cache_path, text);
    }
    Ok(data)
}

pub fn supported_languages(app_json: &Value) -> Vec<String> {
    let mut langs = Vec::new();
    if let Some(items) = app_json
        .get("SupportedLanguages")
        .and_then(|v| v.get("Language"))
        .and_then(|v| v.as_array())
    {
        for item in items {
            if let Some(loc) = item.get("locale").and_then(|v| v.as_str()) {
                let code = loc.trim().replace('-', "_");
                if !code.is_empty() && !langs.contains(&code) {
                    langs.push(code);
                }
            }
        }
    }
    langs
}

pub fn select_packages(app_json: &Value, language: &str, cdn_fallback: &str) -> Vec<Package> {
    let mut cdn = app_json
        .get("Cdn")
        .and_then(|v| v.get("Secure"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if cdn.is_empty() {
        cdn = cdn_fallback.to_string();
    }
    let cdn = cdn.trim_end_matches('/').to_string();
    let mut result = Vec::new();
    let Some(packages) = app_json
        .get("Packages")
        .and_then(|v| v.get("Package"))
        .and_then(|v| v.as_array())
    else {
        return result;
    };
    for pkg in packages {
        let kind = pkg.get("Type").and_then(|v| v.as_str()).unwrap_or("");
        let condition = pkg.get("Condition").and_then(|v| v.as_str()).unwrap_or("");
        if kind != "core" && !condition.is_empty() && !condition.contains(language) {
            continue;
        }
        let Some(path) = pkg.get("Path").and_then(|v| v.as_str()) else {
            continue;
        };
        let url = format!("{}{}", cdn, path);
        let name = url
            .split('?')
            .next()
            .unwrap_or(&url)
            .rsplit('/')
            .next()
            .unwrap_or("package.zip")
            .to_string();
        let name = percent_decode(&name);
        result.push(Package {
            name,
            url,
            kind: kind.to_string(),
            size: pkg
                .get("DownloadSize")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<u64>().ok())
                .or_else(|| pkg.get("DownloadSize").and_then(|v| v.as_u64()))
                .unwrap_or(0),
            hash: pkg
                .get("packageHashKey")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            validation_url: pkg
                .get("ValidationURL")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        });
    }
    result
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(b) = u8::from_str_radix(hex, 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

pub type ProgressFn = dyn Fn(u64, u64, f64) + Send + Sync;

/// 断点续传下载单个包；完成后校验大小与 ZIP 结构。
pub fn download_file(
    url: &str,
    dest: &Path,
    expected_size: u64,
    progress: &ProgressFn,
    cancel: &Arc<AtomicBool>,
    pause: &Arc<AtomicBool>,
) -> Result<u64, String> {
    if cancel.load(Ordering::SeqCst) {
        return Err("已取消".into());
    }
    let _ = std::fs::create_dir_all(dest.parent().unwrap());
    let part = PathBuf::from(format!("{}.part", dest.display()));
    let existing = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let mut resume = 0u64;
    if dest.is_file() {
        let len = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
        if expected_size == 0 || len == expected_size {
            return Ok(len);
        }
        let _ = std::fs::remove_file(dest);
    }
    if expected_size > 0 && existing > 0 && existing <= expected_size {
        resume = existing;
    } else if existing > 0 {
        let _ = std::fs::remove_file(&part);
    }

    let mut headers: Vec<(String, String)> = ADOBE_HEADERS
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    if resume > 0 {
        headers.push(("Range".into(), format!("bytes={}-", resume)));
    }
    let refs: Vec<(&str, &str)> = headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let mut req = make_agent(90).get(url);
    for (k, v) in refs {
        req = req.header(k, v);
    }
    let resp = req.call().map_err(|e| format!("下载请求失败：{}", e))?;
    let mut reader = resp.into_body().into_reader();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(resume > 0)
        .truncate(resume == 0)
        .open(&part)
        .map_err(|e| format!("无法写入文件：{}", e))?;
    if resume > 0 {
        file.seek(SeekFrom::End(0))
            .map_err(|e| format!("无法定位续传位置：{}", e))?;
    }

    let total = expected_size.max(resume);
    let mut written = resume;
    let mut buf = vec![0u8; 256 * 1024];
    let mut started = Instant::now();
    let mut seg_start = resume;
    let mut last_report = Instant::now();
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = file.flush();
            return Err("已取消".into());
        }
        // 暂停：先把已收到数据落盘，再原地等待恢复或取消
        if pause.load(Ordering::SeqCst) {
            let _ = file.flush();
            while pause.load(Ordering::SeqCst) {
                if cancel.load(Ordering::SeqCst) {
                    return Err("已取消".into());
                }
                thread::sleep(Duration::from_millis(120));
            }
            if cancel.load(Ordering::SeqCst) {
                return Err("已取消".into());
            }
            started = Instant::now();
            seg_start = written;
            last_report = Instant::now();
        }
        let n = reader.read(&mut buf).map_err(|e| format!("读取下载流失败：{}", e))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("写入文件失败：{}", e))?;
        written += n as u64;
        if last_report.elapsed() >= Duration::from_millis(200) {
            let elapsed = started.elapsed().as_secs_f64().max(0.001);
            let speed = written.saturating_sub(seg_start) as f64 / elapsed;
            progress(written, total, speed);
            last_report = Instant::now();
        }
    }
    file.flush().map_err(|e| format!("刷新文件失败：{}", e))?;
    drop(file);
    let actual = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(written);
    if expected_size > 0 && actual != expected_size {
        return Err(format!("文件大小不符：期望 {}，实际 {}", expected_size, actual));
    }
    if actual > 22 && std::fs::metadata(&part).is_ok() {
        if let Ok(f) = File::open(&part) {
            if zip::ZipArchive::new(f).is_err() {
                return Err(format!("ZIP 结构校验失败：{}", dest.display()));
            }
        }
    }
    std::fs::rename(&part, dest).map_err(|e| format!("重命名文件失败：{}", e))?;
    progress(actual, total.max(actual), 0.0);
    Ok(actual)
}

pub fn build_driver_xml(
    display_name: &str,
    sap_code: &str,
    version: &str,
    platform: &str,
    language: &str,
    dependencies: &[(String, String)],
    install_dir: &str,
) -> String {
    // 上游模板写的是 "Adobe {name}"，而目录里的 displayName 本身已带 "Adobe"（如 "Adobe Captivate"），
    // 直接拼接会出现 "Adobe Adobe Captivate"；这里只在缺少前缀时才补。
    let product_name = if display_name.to_ascii_lowercase().starts_with("adobe") {
        display_name.to_string()
    } else {
        format!("Adobe {}", display_name)
    };
    let mut deps_xml = String::new();
    for (sap, base_version) in dependencies {
        deps_xml.push_str(&format!(
            "            <Dependency>\n\
                            <SAPCode>{}</SAPCode>\n\
                            <BaseVersion>{}</BaseVersion>\n\
                            <EsdDirectory>./{}</EsdDirectory>\n\
                        </Dependency>\n",
            xml_escape(sap),
            xml_escape(base_version),
            xml_escape(sap)
        ));
    }
    format!(
        "<DriverInfo>\n\
         \x20   <ProductInfo>\n\
         \x20       <Name>{}</Name>\n\
         \x20       <SAPCode>{}</SAPCode>\n\
         \x20       <CodexVersion>{}</CodexVersion>\n\
         \x20       <Platform>{}</Platform>\n\
         \x20       <EsdDirectory>./{}</EsdDirectory>\n\
         \x20       <Dependencies>\n{}\x20       </Dependencies>\n\
         \x20   </ProductInfo>\n\
         \x20   <RequestInfo>\n\
         \x20       <InstallDir>{}</InstallDir>\n\
         \x20       <InstallLanguage>{}</InstallLanguage>\n\
         \x20   </RequestInfo>\n\
         </DriverInfo>\n",
        xml_escape(&product_name),
        xml_escape(sap_code),
        xml_escape(version),
        xml_escape(platform),
        xml_escape(sap_code),
        deps_xml,
        xml_escape(install_dir),
        xml_escape(language),
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn normalize_language(code: &str) -> String {
    code.trim().replace('-', "_").to_lowercase()
}

pub fn cdn_from_json_or_fallback(app_json: &Value, fallback: &str) -> String {
    app_json
        .get("Cdn")
        .and_then(|v| v.get("Secure"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .trim_end_matches('/')
        .to_string()
}

pub fn hashmap_of_headers(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}
