//! Windows 原生安装引擎（不需要 Adobe 官方 Setup.exe / Creative Cloud 授权）。
//!
//! 设计移植自 GPLv3 的 Adobe-Downloader-For-Windows（fyu0h）的 WindowsInstaller /
//! PimxParser / InstallProperties，并改写为 Rust：读取本工具生成的 driver.xml，
//! 逐包解压 .pimx 清单，部署文件（Zip-Lzma2 内容解压）、写注册表、建快捷方式、
//! 设权限/文件夹图标并运行包内附带程序（如 VC++ 运行库）。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::{c_void, OsStr};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const LOG_FILE: &str = "install.log";
const STATUS_FILE: &str = "install.status.json";
const RESULT_FILE: &str = "install.result.txt";

#[derive(Serialize, Deserialize, Clone, Default)]
struct InstallStatus {
    percent: f32,
    message: String,
}

struct ChildLog {
    log_path: PathBuf,
    status_path: PathBuf,
    file: Option<File>,
    last_progress_at: Instant,
    last_percent: f32,
    last_message: String,
}

impl ChildLog {
    fn new(dir: &Path) -> Self {
        let log_path = dir.join(LOG_FILE);
        let status_path = dir.join(STATUS_FILE);
        let _ = fs::remove_file(dir.join(RESULT_FILE));
        let _ = fs::remove_file(&status_path);
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&log_path)
            .ok();
        Self {
            log_path,
            status_path,
            file,
            last_progress_at: Instant::now() - Duration::from_secs(10),
            last_percent: f32::NAN,
            last_message: String::new(),
        }
    }

    fn line(&mut self, msg: &str) {
        let ts = chrono::Local::now().format("%H:%M:%S");
        if let Some(f) = self.file.as_mut() {
            let _ = writeln!(f, "[{}] {}", ts, msg);
            let _ = f.flush();
        }
    }

    fn progress(&mut self, percent: f32, msg: &str) {
        let p = percent.clamp(0.0, 1.0);
        let changed = (p - self.last_percent).abs() > 0.002 || msg != self.last_message;
        if !changed && self.last_progress_at.elapsed() < Duration::from_millis(400) {
            return;
        }
        self.last_percent = p;
        self.last_message = msg.to_string();
        self.last_progress_at = Instant::now();
        if let Ok(json) = serde_json::to_vec(&InstallStatus {
            percent: p,
            message: msg.to_string(),
        }) {
            let _ = fs::write(&self.status_path, json);
        }
    }
}

fn write_result(dir: &Path, text: &str) {
    let _ = fs::write(dir.join(RESULT_FILE), text);
}

/// 提权子进程入口：`Adobe-Downloader.exe --install <安装包目录>`。
pub fn run_installer_cli(driver_dir: &Path) -> i32 {
    let dir = driver_dir.to_path_buf();
    let res = std::panic::catch_unwind(move || install_driver_dir(&dir));
    match res {
        Ok(Ok(())) => {
            write_result(driver_dir, "OK");
            0
        }
        Ok(Err(e)) => {
            write_result(driver_dir, &format!("ERR:{}", e.replace(['\r', '\n'], " ")));
            1
        }
        Err(_) => {
            write_result(driver_dir, "ERR:安装进程发生内部错误");
            1
        }
    }
}

/// 提权子进程入口：`Adobe-Downloader.exe --uninstall <安装包目录>`。
pub fn run_uninstaller_cli(driver_dir: &Path) -> i32 {
    let dir = driver_dir.to_path_buf();
    let res = std::panic::catch_unwind(move || uninstall_driver_dir(&dir));
    match res {
        Ok(Ok(())) => {
            write_result(driver_dir, "OK");
            0
        }
        Ok(Err(e)) => {
            write_result(driver_dir, &format!("ERR:{}", e.replace(['\r', '\n'], " ")));
            1
        }
        Err(_) => {
            write_result(driver_dir, "ERR:卸载进程发生内部错误");
            1
        }
    }
}

/// 由普通权限的 UI 进程调用：通过 UAC 启动提权子进程安装，并轮询日志/进度。
pub fn run_elevated_install(
    driver_dir: &Path,
    on_log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(f32, String),
) -> Result<(), String> {
    run_elevated_child(driver_dir, "--install", "安装", on_log, on_progress)
}

/// 由普通权限的 UI 进程调用：通过 UAC 启动提权子进程卸载，并轮询日志/进度。
pub fn run_elevated_uninstall(
    driver_dir: &Path,
    on_log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(f32, String),
) -> Result<(), String> {
    run_elevated_child(driver_dir, "--uninstall", "卸载", on_log, on_progress)
}

fn run_elevated_child(
    driver_dir: &Path,
    flag: &str,
    action: &str,
    on_log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(f32, String),
) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("无法定位程序路径：{}", e))?;
    let dir_str = driver_dir.to_string_lossy().to_string();
    let exe_s = exe.to_string_lossy().to_string();
    let ps_quote = |s: &str| s.replace('\'', "''");
    let script = format!(
        "try {{ $p = Start-Process -FilePath '{}' -ArgumentList '{}','\"{}\"' -Verb RunAs -Wait -PassThru; exit $p.ExitCode }} catch {{ exit 1223 }}",
        ps_quote(&exe_s),
        flag,
        ps_quote(&dir_str)
    );

    let log_path = driver_dir.join(LOG_FILE);
    let status_path = driver_dir.join(STATUS_FILE);
    let result_path = driver_dir.join(RESULT_FILE);
    let _ = fs::remove_file(&log_path);
    let _ = fs::remove_file(&status_path);
    let _ = fs::remove_file(&result_path);

    let mut child = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("无法启动提权{}进程：{}", action, e))?;

    let mut emitted_lines = 0usize;
    let mut last_status: Option<InstallStatus> = None;
    let mut exit_code: Option<i32> = None;

    loop {
        pump_output(
            &log_path,
            &status_path,
            &mut emitted_lines,
            &mut last_status,
            on_log,
            on_progress,
        );
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_code = Some(status.code().unwrap_or(-1));
                break;
            }
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                return Err(format!("等待{}进程失败：{}", action, e));
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    // 子进程已退出，再冲刷一次日志和进度
    pump_output(
        &log_path,
        &status_path,
        &mut emitted_lines,
        &mut last_status,
        on_log,
        on_progress,
    );

    let result = fs::read_to_string(&result_path).unwrap_or_default();
    if let Some(rest) = result.strip_prefix("OK") {
        let _ = rest;
        return Ok(());
    }
    if let Some(rest) = result.strip_prefix("ERR:") {
        return Err(rest.trim().to_string());
    }
    let code = exit_code.unwrap_or(-1);
    if code == 1223 {
        return Err(format!("已取消管理员授权（{}需要管理员权限）", action));
    }
    Err(format!(
        "{}进程未正常结束（退出代码 {}），请查看日志 {}",
        action,
        code,
        log_path.display()
    ))
}

fn pump_output(
    log_path: &Path,
    status_path: &Path,
    emitted_lines: &mut usize,
    last_status: &mut Option<InstallStatus>,
    on_log: &mut dyn FnMut(String),
    on_progress: &mut dyn FnMut(f32, String),
) {
    if let Ok(bytes) = fs::read(log_path) {
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.lines().collect();
        while *emitted_lines < lines.len() {
            on_log(lines[*emitted_lines].to_string());
            *emitted_lines += 1;
        }
    }
    if let Ok(bytes) = fs::read(status_path) {
        if let Ok(st) = serde_json::from_slice::<InstallStatus>(&bytes) {
            let changed = last_status
                .as_ref()
                .map(|s| (s.percent - st.percent).abs() > 0.001 || s.message != st.message)
                .unwrap_or(true);
            if changed {
                on_progress(st.percent, st.message.clone());
                *last_status = Some(st);
            }
        }
    }
}

// ============================================================================
// driver.xml 与 pimx 清单解析
// ============================================================================

#[derive(Default, Clone)]
struct DriverComponent {
    sap_code: String,
    codex_version: String,
    esd_directory: String,
    platform: String,
}

struct DriverInfo {
    product: DriverComponent,
    dependencies: Vec<DriverComponent>,
    install_dir: String,
    install_language: String,
    architecture: String,
}

fn node_child<'a, 'i>(
    node: roxmltree::Node<'a, 'i>,
    name: &str,
) -> Option<roxmltree::Node<'a, 'i>> {
    node.children()
        .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case(name))
}

fn node_children<'a, 'i>(
    node: roxmltree::Node<'a, 'i>,
    name: &str,
) -> Vec<roxmltree::Node<'a, 'i>> {
    node.children()
        .filter(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case(name))
        .collect()
}

fn node_text(node: Option<roxmltree::Node<'_, '_>>) -> String {
    node.and_then(|n| n.text()).unwrap_or("").trim().to_string()
}

fn child_text(node: roxmltree::Node<'_, '_>, name: &str) -> String {
    node_text(node_child(node, name))
}

fn parse_driver(xml: &str) -> Result<DriverInfo, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("解析 driver.xml 失败：{}", e))?;
    let root = doc.root_element();
    let pi = node_child(root, "ProductInfo").ok_or("driver.xml 缺少 ProductInfo")?;
    let parse_comp = |n: roxmltree::Node<'_, '_>| DriverComponent {
        sap_code: child_text(n, "SapCode"),
        codex_version: child_text(n, "CodexVersion"),
        esd_directory: child_text(n, "EsdDirectory"),
        platform: child_text(n, "Platform"),
    };
    let product = parse_comp(pi);
    let mut dependencies = Vec::new();
    if let Some(deps) = node_child(pi, "Dependencies") {
        for d in node_children(deps, "Dependency") {
            dependencies.push(parse_comp(d));
        }
    }
    let request = node_child(root, "RequestInfo");
    let install_dir = request
        .map(|r| child_text(r, "InstallDir"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| r"C:\Program Files\Adobe".to_string());
    let install_language = request
        .map(|r| child_text(r, "InstallLanguage"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "en_US".to_string());
    let mut architecture = request
        .map(|r| child_text(r, "TargetArchitecture"))
        .unwrap_or_default();
    if architecture.is_empty() {
        architecture = if product.platform.to_ascii_lowercase().contains("arm64") {
            "arm64".to_string()
        } else {
            "x64".to_string()
        };
    }
    Ok(DriverInfo {
        product,
        dependencies,
        install_dir,
        install_language,
        architecture,
    })
}

#[derive(Default, Clone)]
struct PimxAsset {
    source: String,
    target: String,
    ignore_asset: bool,
}

#[derive(Default, Clone)]
struct PimxRegistry {
    path: String,
    name: String,
    value_type: String,
    value: String,
}

#[derive(Default, Clone)]
struct PimxPermission {
    path: String,
    user: String,
    value: String,
}

#[derive(Default, Clone)]
struct PimxShortcut {
    target: String,
    directory: String,
    name: String,
    arguments: String,
    working_directory: String,
    icon_path: String,
}

#[derive(Default, Clone)]
struct PimxFolderIcon {
    folder_path: String,
    icon_path: String,
}

#[derive(Default, Clone)]
struct PimxRunProgram {
    path: String,
    arguments: Vec<String>,
}

#[derive(Default, Clone)]
struct PimxPackage {
    package_name: String,
    condition: String,
    assets: Vec<PimxAsset>,
    registries: Vec<PimxRegistry>,
    permissions: Vec<PimxPermission>,
    shortcuts: Vec<PimxShortcut>,
    folder_icons: Vec<PimxFolderIcon>,
    run_programs: Vec<PimxRunProgram>,
}

fn all_text(node: roxmltree::Node<'_, '_>) -> String {
    let mut s = String::new();
    for d in node.descendants() {
        if d.is_text() {
            if let Some(t) = d.text() {
                s.push_str(t);
            }
        }
    }
    s.trim().to_string()
}

fn localized_text(node: Option<roxmltree::Node<'_, '_>>, lang: &str) -> String {
    let Some(node) = node else {
        return String::new();
    };
    let mut found = false;
    let mut pick_lang: Option<String> = None;
    let mut pick_en: Option<String> = None;
    let mut first: Option<String> = None;
    for c in node.children().filter(|c| {
        c.is_element() && c.tag_name().name().eq_ignore_ascii_case("Language")
    }) {
        found = true;
        let loc = c.attribute("locale").unwrap_or("");
        let val = all_text(c);
        if first.is_none() {
            first = Some(val.clone());
        }
        if loc.eq_ignore_ascii_case(lang) {
            pick_lang = Some(val.clone());
        }
        if loc.eq_ignore_ascii_case("en_US") {
            pick_en = Some(val);
        }
    }
    if !found {
        return all_text(node);
    }
    pick_lang.or(pick_en).or(first).unwrap_or_default()
}

fn split_pipe(value: &str) -> (String, String) {
    match value.find('|') {
        Some(i) => (
            value[..i].trim().to_string(),
            value[i + 1..].trim().to_string(),
        ),
        None => (value.trim().to_string(), String::new()),
    }
}

fn parse_pimx(xml: &str, install_language: &str) -> Result<PimxPackage, String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| format!("解析 pimx 失败：{}", e))?;
    let root = doc.root_element();
    let mut pkg = PimxPackage {
        package_name: child_text(root, "PackageName"),
        condition: child_text(root, "Condition"),
        ..Default::default()
    };
    let lang = install_language
        .split(',')
        .next()
        .unwrap_or(install_language)
        .trim();
    let lang = if lang.is_empty() || lang.eq_ignore_ascii_case("ALL") {
        "en_US"
    } else {
        lang
    };

    if let Some(assets) = node_child(root, "Assets") {
        for a in node_children(assets, "Asset") {
            pkg.assets.push(PimxAsset {
                source: a.attribute("source").unwrap_or("").to_string(),
                target: a.attribute("target").unwrap_or("").to_string(),
                ignore_asset: a
                    .attribute("ignoreAsset")
                    .map(|v| v.eq_ignore_ascii_case("true"))
                    .unwrap_or(false),
            });
        }
    }

    if let Some(commands) = node_child(root, "Commands") {
        for r in node_children(commands, "Registry") {
            pkg.registries.push(PimxRegistry {
                path: child_text(r, "Path"),
                name: localized_text(node_child(r, "Name"), lang),
                value_type: {
                    let t = child_text(r, "Type");
                    if t.is_empty() {
                        "REG_SZ".to_string()
                    } else {
                        t
                    }
                },
                value: localized_text(node_child(r, "Value"), lang),
            });
        }
        for p in node_children(commands, "Permission") {
            pkg.permissions.push(PimxPermission {
                path: child_text(p, "Path"),
                user: child_text(p, "User"),
                value: child_text(p, "PermissionValue"),
            });
        }
        for s in node_children(commands, "Shortcut") {
            let (target, target_args) = split_pipe(&child_text(s, "Target"));
            let (directory, dir_args) = split_pipe(&child_text(s, "Directory"));
            let mut parts = Vec::new();
            let base_args = child_text(s, "Arguments");
            if !base_args.is_empty() {
                parts.push(base_args);
            }
            if !target_args.is_empty() {
                parts.push(target_args);
            }
            if !dir_args.is_empty() {
                parts.push(dir_args);
            }
            pkg.shortcuts.push(PimxShortcut {
                target,
                directory,
                name: localized_text(node_child(s, "Name"), lang),
                arguments: parts.join(" "),
                working_directory: child_text(s, "WorkingDirectory"),
                icon_path: child_text(s, "IconPath"),
            });
        }
        for f in node_children(commands, "FolderIcon") {
            pkg.folder_icons.push(PimxFolderIcon {
                folder_path: child_text(f, "FolderPath"),
                icon_path: child_text(f, "IconPath"),
            });
        }
        for rp in node_children(commands, "RunProgram") {
            let Some(cmd) = node_child(rp, "InstallCommand") else {
                continue;
            };
            let path = child_text(cmd, "Path");
            if path.is_empty() {
                continue;
            }
            let mut args = Vec::new();
            if let Some(a) = node_child(cmd, "Arguments") {
                for arg in node_children(a, "Argument") {
                    let v = all_text(arg);
                    if !v.is_empty() {
                        args.push(v);
                    }
                }
            }
            pkg.run_programs.push(PimxRunProgram {
                path,
                arguments: args,
            });
        }
    }
    Ok(pkg)
}

// ============================================================================
// 变量表与条件表达式
// ============================================================================

#[derive(Clone)]
struct Props {
    vars: HashMap<String, String>,
}

impl Props {
    fn get(&self, key: &str) -> String {
        self.vars
            .get(&key.to_ascii_lowercase())
            .cloned()
            .unwrap_or_default()
    }
    fn set(&mut self, key: &str, val: impl Into<String>) {
        self.vars.insert(key.to_ascii_lowercase(), val.into());
    }
    fn resolve(&self, template: &str) -> String {
        if template.is_empty() {
            return String::new();
        }
        let mut current = template.to_string();
        for _ in 0..10 {
            let mut out = String::with_capacity(current.len() + 16);
            let bytes = current.as_bytes();
            let mut i = 0;
            let mut changed = false;
            while i < bytes.len() {
                if bytes[i] == b'[' {
                    if let Some(end_rel) = current[i + 1..].find(']') {
                        let name = &current[i + 1..i + 1 + end_rel];
                        if !name.is_empty()
                            && name
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '_')
                            && name.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false)
                        {
                            if let Some(v) = self.vars.get(&name.to_ascii_lowercase()) {
                                out.push_str(v);
                                i += end_rel + 2;
                                changed = true;
                                continue;
                            }
                        }
                    }
                }
                // 非变量：按 UTF-8 字符原样拷贝
                let ch = current[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
            current = out;
            if !changed {
                break;
            }
        }
        current
    }

    fn evaluate(&self, condition: &str) -> bool {
        let cond = condition.trim();
        if cond.is_empty() {
            return true;
        }
        let normalized = cond.replace("&amp;&amp;", "&&").replace("&amp;||", "||");
        let tokens = tokenize(&normalized);
        let mut p = CondParser {
            tokens,
            pos: 0,
            vars: &self.vars,
        };
        p.parse_or()
    }
}

#[derive(PartialEq, Clone, Debug)]
enum CondTok {
    LParen,
    RParen,
    And,
    Or,
    Not,
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Var(String),
    Lit(String),
    End,
}

fn tokenize(s: &str) -> Vec<CondTok> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '(' => {
                out.push(CondTok::LParen);
                i += 1;
            }
            ')' => {
                out.push(CondTok::RParen);
                i += 1;
            }
            '[' => {
                i += 1;
                let mut name = String::new();
                while i < chars.len() && chars[i] != ']' {
                    name.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    i += 1;
                }
                out.push(CondTok::Var(name.trim().to_string()));
            }
            '"' | '\'' => {
                let quote = c;
                i += 1;
                let mut lit = String::new();
                while i < chars.len() && chars[i] != quote {
                    lit.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() {
                    i += 1;
                }
                out.push(CondTok::Lit(lit));
            }
            '&' if i + 1 < chars.len() && chars[i + 1] == '&' => {
                out.push(CondTok::And);
                i += 2;
            }
            '|' if i + 1 < chars.len() && chars[i + 1] == '|' => {
                out.push(CondTok::Or);
                i += 2;
            }
            '!' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                out.push(CondTok::Ne);
                i += 2;
            }
            '!' => {
                out.push(CondTok::Not);
                i += 1;
            }
            '=' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                out.push(CondTok::Eq);
                i += 2;
            }
            '>' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                out.push(CondTok::Ge);
                i += 2;
            }
            '<' if i + 1 < chars.len() && chars[i + 1] == '=' => {
                out.push(CondTok::Le);
                i += 2;
            }
            '>' => {
                out.push(CondTok::Gt);
                i += 1;
            }
            '<' => {
                out.push(CondTok::Lt);
                i += 1;
            }
            _ => {
                let mut lit = String::new();
                while i < chars.len() {
                    let c = chars[i];
                    if c.is_whitespace() || "()!&|<>=".contains(c) {
                        break;
                    }
                    lit.push(c);
                    i += 1;
                }
                if lit.is_empty() {
                    i += 1;
                } else {
                    out.push(CondTok::Lit(lit));
                }
            }
        }
    }
    out.push(CondTok::End);
    out
}

struct CondParser<'a> {
    tokens: Vec<CondTok>,
    pos: usize,
    vars: &'a HashMap<String, String>,
}

impl<'a> CondParser<'a> {
    fn cur(&self) -> &CondTok {
        self.tokens.get(self.pos).unwrap_or(&CondTok::End)
    }
    fn advance(&mut self) {
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
    }
    fn parse_or(&mut self) -> bool {
        let mut r = self.parse_and();
        while *self.cur() == CondTok::Or {
            self.advance();
            let rhs = self.parse_and();
            r = r || rhs;
        }
        r
    }
    fn parse_and(&mut self) -> bool {
        let mut r = self.parse_unary();
        while *self.cur() == CondTok::And {
            self.advance();
            let rhs = self.parse_unary();
            r = r && rhs;
        }
        r
    }
    fn parse_unary(&mut self) -> bool {
        if *self.cur() == CondTok::Not {
            self.advance();
            return !self.parse_unary();
        }
        self.parse_primary()
    }
    fn parse_primary(&mut self) -> bool {
        if *self.cur() == CondTok::LParen {
            self.advance();
            let v = self.parse_or();
            if *self.cur() == CondTok::RParen {
                self.advance();
            }
            return v;
        }
        let left = self.parse_operand();
        let cmp = self.cur().clone();
        match cmp {
            CondTok::Eq | CondTok::Ne | CondTok::Gt | CondTok::Ge | CondTok::Lt | CondTok::Le => {
                self.advance();
                let right = self.parse_operand();
                compare_values(&left, &cmp, &right)
            }
            _ => {
                let n = left.trim().replace('"', "").replace('\'', "");
                let nl = n.to_ascii_lowercase();
                !(nl.is_empty() || nl == "false" || nl == "0" || nl == "no")
            }
        }
    }
    fn parse_operand(&mut self) -> String {
        match self.cur().clone() {
            CondTok::Var(name) => {
                self.advance();
                self.vars
                    .get(&name.to_ascii_lowercase())
                    .cloned()
                    .unwrap_or_default()
            }
            CondTok::Lit(lit) => {
                self.advance();
                lit
            }
            _ => String::new(),
        }
    }
}

fn normalize_operand(s: &str) -> String {
    s.trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string()
}

fn is_version_like(s: &str) -> bool {
    s.contains('.')
        && s.chars().all(|c| c.is_ascii_digit() || c == '.')
        && s.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
}

fn compare_versions(a: &str, b: &str) -> i32 {
    let av: Vec<i64> = a
        .split('.')
        .map(|x| x.trim().parse::<i64>().unwrap_or(0))
        .collect();
    let bv: Vec<i64> = b
        .split('.')
        .map(|x| x.trim().parse::<i64>().unwrap_or(0))
        .collect();
    let len = av.len().max(bv.len());
    for i in 0..len {
        let x = *av.get(i).unwrap_or(&0);
        let y = *bv.get(i).unwrap_or(&0);
        if x != y {
            return if x > y { 1 } else { -1 };
        }
    }
    0
}

fn compare_values(left_raw: &str, cmp: &CondTok, right_raw: &str) -> bool {
    let left = normalize_operand(left_raw);
    let right = normalize_operand(right_raw);
    if is_version_like(&left) || is_version_like(&right) {
        let c = compare_versions(&left, &right);
        return match cmp {
            CondTok::Eq => c == 0,
            CondTok::Ne => c != 0,
            CondTok::Gt => c > 0,
            CondTok::Ge => c >= 0,
            CondTok::Lt => c < 0,
            CondTok::Le => c <= 0,
            _ => false,
        };
    }
    if let (Ok(nl), Ok(nr)) = (left.parse::<f64>(), right.parse::<f64>()) {
        return match cmp {
            CondTok::Eq => nl == nr,
            CondTok::Ne => nl != nr,
            CondTok::Gt => nl > nr,
            CondTok::Ge => nl >= nr,
            CondTok::Lt => nl < nr,
            CondTok::Le => nl <= nr,
            _ => false,
        };
    }
    let split_list = |s: &str| -> Vec<String> {
        s.split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect()
    };
    let lv = split_list(&left);
    let rv = split_list(&right);
    let l_all = lv.iter().any(|x| x.eq_ignore_ascii_case("ALL"));
    let r_all = rv.iter().any(|x| x.eq_ignore_ascii_case("ALL"));
    let overlaps = lv
        .iter()
        .any(|a| rv.iter().any(|b| a.eq_ignore_ascii_case(b)));
    match cmp {
        CondTok::Eq => {
            if l_all || r_all {
                true
            } else {
                overlaps
            }
        }
        CondTok::Ne => {
            if l_all || r_all {
                false
            } else {
                !overlaps
            }
        }
        CondTok::Gt | CondTok::Ge | CondTok::Lt | CondTok::Le => {
            let c = left
                .to_ascii_lowercase()
                .cmp(&right.to_ascii_lowercase());
            match cmp {
                CondTok::Gt => c.is_gt(),
                CondTok::Ge => c.is_ge(),
                CondTok::Lt => c.is_lt(),
                CondTok::Le => c.is_le(),
                _ => false,
            }
        }
        _ => false,
    }
}

// ============================================================================
// Windows 系统调用与特殊目录
// ============================================================================

type Hkey = *mut c_void;

const HKEY_CLASSES_ROOT: Hkey = 0x8000_0000usize as Hkey;
const HKEY_CURRENT_USER: Hkey = 0x8000_0001usize as Hkey;
const HKEY_LOCAL_MACHINE: Hkey = 0x8000_0002usize as Hkey;
const HKEY_USERS: Hkey = 0x8000_0003usize as Hkey;
const HKEY_CURRENT_CONFIG: Hkey = 0x8000_0005usize as Hkey;

extern "system" {
    fn RegCreateKeyExW(
        hkey: Hkey,
        sub_key: *const u16,
        reserved: u32,
        class: *mut u16,
        options: u32,
        sam: u32,
        sd: *mut c_void,
        result: *mut Hkey,
        disposition: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        hkey: Hkey,
        value_name: *const u16,
        reserved: u32,
        value_type: u32,
        data: *const u8,
        data_len: u32,
    ) -> i32;
    fn RegCloseKey(hkey: Hkey) -> i32;
    fn RegDeleteTreeW(hkey: Hkey, sub_key: *const u16) -> i32;
    fn RegOpenKeyExW(
        hkey: Hkey,
        sub_key: *const u16,
        options: u32,
        sam: u32,
        result: *mut Hkey,
    ) -> i32;
    fn RegDeleteValueW(hkey: Hkey, value_name: *const u16) -> i32;
    fn RegDeleteKeyW(hkey: Hkey, sub_key: *const u16) -> i32;
    fn SHGetFolderPathW(
        hwnd: *mut c_void,
        csidl: i32,
        token: *mut c_void,
        flags: u32,
        path: *mut u16,
    ) -> i32;
    fn SetFileAttributesW(name: *const u16, attrs: u32) -> i32;
    fn GetFileAttributesW(name: *const u16) -> u32;
}

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn known_folder(csidl: i32, fallback: &str) -> String {
    let mut buf = [0u16; 260];
    let rc = unsafe { SHGetFolderPathW(std::ptr::null_mut(), csidl, std::ptr::null_mut(), 0, buf.as_mut_ptr()) };
    if rc == 0 {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        if len > 0 {
            return String::from_utf16_lossy(&buf[..len]);
        }
    }
    fallback.to_string()
}

fn env_or(name: &str, fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn base_props(driver: &DriverInfo, staging: &Path) -> Props {
    let mut p = Props {
        vars: HashMap::new(),
    };
    let program_files = known_folder(0x0026, &env_or("ProgramFiles", r"C:\Program Files"));
    let program_files_x86 = known_folder(
        0x002a,
        &env_or("ProgramFiles(x86)", r"C:\Program Files (x86)"),
    );
    let common_program_files = known_folder(0x002b, &env_or("CommonProgramFiles", r"C:\Program Files\Common Files"));
    let common_program_files_x86 = known_folder(
        0x002c,
        &env_or("CommonProgramFiles(x86)", r"C:\Program Files (x86)\Common Files"),
    );
    let common_appdata = known_folder(0x0023, &env_or("ProgramData", r"C:\ProgramData"));
    let appdata = known_folder(0x001a, &env_or("APPDATA", r"C:\Users\Default\AppData\Roaming"));
    let local_appdata = known_folder(0x001c, &env_or("LOCALAPPDATA", r"C:\Users\Default\AppData\Local"));
    let profile = known_folder(0x0028, &env_or("USERPROFILE", r"C:\Users\Default"));
    let my_docs = known_folder(0x0005, &format!("{}\\Documents", profile));
    let common_docs = known_folder(0x002e, &format!("{}\\Documents", env_or("PUBLIC", r"C:\Users\Public")));
    let common_start_menu = known_folder(
        0x0016,
        &format!(
            "{}\\Microsoft\\Windows\\Start Menu",
            common_appdata
        ),
    );
    let common_programs = known_folder(
        0x0017,
        &format!("{}\\Programs", common_start_menu),
    );
    let common_desktop = known_folder(0x0019, &format!("{}\\Desktop", env_or("PUBLIC", r"C:\Users\Public")));
    let user_start_menu = known_folder(0x000b, &format!("{}\\Microsoft\\Windows\\Start Menu", appdata));
    let user_programs = known_folder(0x0002, &format!("{}\\Programs", user_start_menu));
    let user_desktop = known_folder(0x0010, &format!("{}\\Desktop", profile));
    let windows = known_folder(0x0024, &env_or("SystemRoot", r"C:\Windows"));

    p.set("AdobeProgramFiles", &driver.install_dir);
    p.set("ProgramFiles", &program_files);
    p.set("ProgramFilesX86", &program_files_x86);
    p.set("CommonProgramFiles", &common_program_files);
    p.set("CommonProgramFilesX86", &common_program_files_x86);
    p.set("AdobeCommon", format!("{}\\Adobe", common_program_files));
    p.set("StartMenuSubFolder", &common_programs);
    p.set("StartMenu", &common_programs);
    p.set("Programs", &common_programs);
    p.set("CommonPrograms", &common_programs);
    p.set("CommonStartMenu", &common_start_menu);
    p.set("Desktop", &common_desktop);
    p.set("DesktopFolder", &common_desktop);
    p.set("CommonDesktop", &common_desktop);
    p.set("UserDesktop", &user_desktop);
    p.set("UserStartMenu", &user_programs);
    p.set("StagingFolder", staging.to_string_lossy().to_string());
    p.set("installLanguage", &driver.install_language);
    p.set("AdobeCode", "");
    p.set("SharedDocuments", &common_docs);
    p.set("CommonDocuments", &common_docs);
    p.set("UserRoamingAppData", &appdata);
    p.set("UserLocalAppData", &local_appdata);
    p.set("CommonAppData", &common_appdata);
    p.set("SystemRoot", &windows);
    p.set("Windows", &windows);
    p.set("UserProfile", &profile);
    p.set("UserDocuments", &my_docs);
    p.set("MyDocuments", &my_docs);
    p.set("OSProcessorFamily", "64-bit");
    p.set(
        "OSArchitecture",
        if driver.architecture.eq_ignore_ascii_case("arm64") {
            "arm64"
        } else {
            "x64"
        },
    );
    p.set("prefMigration", "0");
    p
}

// ============================================================================
// 安装主流程
// ============================================================================

struct CompPlan {
    comp: DriverComponent,
    dir: PathBuf,
    zip_files: Vec<PathBuf>,
    install_dir_template: String,
    zip_lzma2: bool,
}

fn read_application_json(dir: &Path) -> (String, bool) {
    let path = dir.join("application.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return (String::new(), false);
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) else {
        return (String::new(), false);
    };
    let compression = val
        .get("CompressionType")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let install_dir = val
        .get("InstallDir")
        .and_then(|v| v.get("value").and_then(|s| s.as_str()).or_else(|| v.as_str()))
        .unwrap_or("")
        .to_string();
    (install_dir, compression.eq_ignore_ascii_case("zip-lzma2"))
}

fn install_driver_dir(dir: &Path) -> Result<(), String> {
    let mut log = ChildLog::new(dir);
    let started = Instant::now();
    log.line("========================================");
    log.line("Adobe Downloader 内置安装引擎启动");
    log.line(&format!("安装包目录：{}", dir.display()));
    log.progress(0.0, "准备安装…");

    let driver_path = dir.join("driver.xml");
    let xml = fs::read_to_string(&driver_path)
        .map_err(|e| format!("读取 driver.xml 失败：{}", e))?;
    let driver = parse_driver(&xml)?;
    log.line(&format!(
        "主产品：{} {} 语言：{} 安装根目录：{}",
        driver.product.sap_code,
        driver.product.codex_version,
        driver.install_language,
        driver.install_dir
    ));

    let mut comps: Vec<DriverComponent> = driver.dependencies.clone();
    comps.push(driver.product.clone());
    let plans = build_plans(dir, &comps, &mut log)?;

    let total_bytes: u64 = plans
        .iter()
        .flat_map(|p| p.zip_files.iter())
        .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
        .sum::<u64>()
        .max(1);
    let mut done_bytes: u64 = 0;
    let mut created_shortcuts: Vec<(PathBuf, bool)> = Vec::new();

    for plan in plans.iter() {
        let is_main = plan
            .comp
            .sap_code
            .eq_ignore_ascii_case(&driver.product.sap_code);
        for zip_path in &plan.zip_files {
            let zip_size = fs::metadata(zip_path).map(|m| m.len()).unwrap_or(0);
            let zip_name = zip_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let base = done_bytes as f32 / total_bytes as f32;
            let span = zip_size as f32 / total_bytes as f32;
            log.progress(
                base,
                &format!("[{}] 检查 {}", plan.comp.sap_code, zip_name),
            );

            // 先从 zip 中读取 pimx，判断条件；条件不满足时无需解压整个包
            let pimx_xml = match read_pimx_from_zip(zip_path) {
                Ok(Some(x)) => x,
                Ok(None) => {
                    log.line(&format!("[警告] {} 中没有 .pimx，跳过", zip_name));
                    done_bytes += zip_size;
                    continue;
                }
                Err(e) => {
                    return Err(format!("读取 {} 的安装清单失败：{}", zip_name, e));
                }
            };
            let pkg = parse_pimx(&pimx_xml, &driver.install_language)?;
            let staging_placeholder = PathBuf::from("[StagingFolder]");
            let mut props = base_props(&driver, &staging_placeholder);
            let tpl = if plan.install_dir_template.is_empty() {
                format!("[AdobeProgramFiles]\\{}", plan.comp.sap_code)
            } else {
                plan.install_dir_template.clone()
            };
            let install_dir = props.resolve(&tpl).replace('/', "\\");
            props.set("INSTALLDIR", &install_dir);
            if !props.evaluate(&pkg.condition) {
                log.line(&format!(
                    "[{}] 跳过 {}（条件不满足：{}）",
                    plan.comp.sap_code, zip_name, pkg.condition
                ));
                done_bytes += zip_size;
                log.progress(
                    done_bytes as f32 / total_bytes as f32,
                    &format!("[{}] 跳过 {}", plan.comp.sap_code, zip_name),
                );
                continue;
            }

            log.line(&format!(
                "[{}] 安装 {}（{}）",
                plan.comp.sap_code, pkg.package_name, zip_name
            ));
            log.progress(
                base,
                &format!("[{}] 解压 {}", plan.comp.sap_code, zip_name),
            );

            let extract_root = std::env::temp_dir()
                .join("AdobeDownloaderInstall")
                .join(format!(
                    "{}_{}",
                    plan.comp.sap_code,
                    zip_path
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "pkg".into())
                ));
            let _ = fs::remove_dir_all(&extract_root);
            fs::create_dir_all(&extract_root)
                .map_err(|e| format!("创建临时目录失败：{}", e))?;
            extract_zip(zip_path, &extract_root)?;
            let staging = find_staging_folder(&extract_root);
            props.set("StagingFolder", staging.to_string_lossy().to_string());

            let result = execute_package(
                &pkg,
                &props,
                plan.zip_lzma2,
                is_main,
                &mut log,
                &mut created_shortcuts,
                base,
                span,
            );
            let _ = fs::remove_dir_all(&extract_root);
            result?;

            done_bytes += zip_size;
            log.progress(
                done_bytes as f32 / total_bytes as f32,
                &format!("[{}] 完成 {}", plan.comp.sap_code, zip_name),
            );
        }
    }

    log.progress(0.99, "写入安装登记信息…");
    if created_shortcuts.is_empty() {
        log.line("提示：本次安装没有创建快捷方式");
    } else {
        for (p, _) in &created_shortcuts {
            log.line(&format!("快捷方式：{}", p.display()));
        }
    }
    log.progress(1.0, "安装完成");
    log.line(&format!(
        "安装完成，用时 {:.1} 秒",
        started.elapsed().as_secs_f32()
    ));
    Ok(())
}

fn find_staging_folder(extract_root: &Path) -> PathBuf {
    if let Ok(rd) = fs::read_dir(extract_root) {
        let mut dirs: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for d in &dirs {
            if let Some(name) = d.file_name().and_then(|n| n.to_str()) {
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()) {
                    return d.clone();
                }
            }
        }
    }
    extract_root.to_path_buf()
}

fn execute_package(
    pkg: &PimxPackage,
    props: &Props,
    zip_lzma2: bool,
    is_main: bool,
    log: &mut ChildLog,
    created_shortcuts: &mut Vec<(PathBuf, bool)>,
    base: f32,
    span: f32,
) -> Result<(), String> {
    // 1) 部署文件
    let asset_count = pkg.assets.iter().filter(|a| !a.ignore_asset).count().max(1);
    for (i, a) in pkg.assets.iter().enumerate() {
        if a.ignore_asset {
            continue;
        }
        let src = props.resolve(&a.source).replace('/', "\\");
        let dst_raw = props.resolve(&a.target).replace('/', "\\");
        if src.is_empty() || src.contains('[') {
            log.line(&format!("[警告] 资源源路径未解析，跳过：{}", a.source));
            continue;
        }
        if dst_raw.is_empty() || dst_raw.contains('[') || !Path::new(&dst_raw).is_absolute() {
            log.line(&format!(
                "[警告] 资源目标路径无效（含未解析变量），跳过：{}",
                dst_raw
            ));
            continue;
        }
        let src_path = PathBuf::from(&src);
        let dst_path = PathBuf::from(&dst_raw);
        let asset_base = base + span * (0.05 + 0.70 * i as f32 / asset_count as f32);
        let asset_span = span * 0.70 / asset_count as f32;
        log.progress(asset_base, &format!("部署 {}  →  {}", src, dst_raw));
        log.line(&format!("部署：{}  →  {}", src, dst_raw));
        if src_path.is_dir() {
            let total_files = count_files(&src_path).max(1);
            let asset_label = src_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let mut copied: u64 = 0;
            let mut last_emit = Instant::now() - Duration::from_secs(1);
            let mut tick = |_p: &Path| {
                copied += 1;
                if last_emit.elapsed() >= Duration::from_millis(250) || copied >= total_files {
                    last_emit = Instant::now();
                    log.progress(
                        asset_base + asset_span * (copied as f32 / total_files as f32),
                        &format!("部署 {}（{}/{} 文件）", asset_label, copied, total_files),
                    );
                }
            };
            copy_dir_decompress(&src_path, &dst_path, zip_lzma2, &mut tick)
                .map_err(|e| format!("部署目录失败 {}：{}", src, e))?;
            log.progress(
                asset_base + asset_span,
                &format!("部署 {} 完成（{} 个文件）", asset_label, total_files),
            );
        } else if src_path.is_file() {
            let dest = file_asset_destination(&src_path, &dst_path);
            deploy_file(&src_path, &dest, zip_lzma2)
                .map_err(|e| format!("部署文件失败 {}：{}", src, e))?;
            log.progress(asset_base + asset_span, &format!("部署 {} 完成", src));
        } else {
            log.line(&format!("[警告] 资源不存在，跳过：{}", src));
        }
    }

    // 2) 注册表
    let mut reg_ok = 0usize;
    let mut reg_fail = 0usize;
    for r in &pkg.registries {
        let path = props.resolve(&r.path).replace('/', "\\");
        let name = props.resolve(&r.name);
        let value = props.resolve(&r.value);
        match write_registry(&path, &name, &r.value_type, &value) {
            Ok(()) => reg_ok += 1,
            Err(e) => {
                reg_fail += 1;
                if reg_fail <= 10 {
                    log.line(&format!("[警告] 写注册表失败 {}：{}", path, e));
                }
            }
        }
    }
    if reg_ok + reg_fail > 0 {
        log.line(&format!(
            "注册表：成功 {} 条，失败 {} 条",
            reg_ok, reg_fail
        ));
    }

    // 3) 权限（文件系统用 icacls，注册表 ACL 跳过）
    for p in &pkg.permissions {
        let path = props.resolve(&p.path).replace('/', "\\");
        if path.to_ascii_uppercase().starts_with("HKEY_") || path.to_ascii_uppercase().starts_with("HK") {
            continue;
        }
        if path.contains('[') || !Path::new(&path).is_absolute() {
            continue;
        }
        let _ = apply_fs_permission(&path, &p.user, &p.value);
    }

    // 4) 快捷方式
    for s in &pkg.shortcuts {
        let target = props.resolve(&s.target).replace('/', "\\");
        let dir_raw = props.resolve(&s.directory).replace('/', "\\");
        let name = props.resolve(&s.name);
        if target.is_empty() || dir_raw.is_empty() || name.is_empty() {
            continue;
        }
        if target.contains('[') || dir_raw.contains('[') {
            log.line(&format!(
                "[警告] 快捷方式含未解析变量，跳过：{} → {}",
                name, target
            ));
            continue;
        }
        let args = props.resolve(&s.arguments);
        let workdir = if s.working_directory.is_empty() {
            Path::new(&target)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        } else {
            props.resolve(&s.working_directory).replace('/', "\\")
        };
        let icon = if s.icon_path.is_empty() {
            String::new()
        } else {
            props.resolve(&s.icon_path).replace('/', "\\")
        };
        let lnk = create_shortcut(&dir_raw, &name, &target, &args, &workdir, &icon);
        match lnk {
            Ok(path) => {
                log.line(&format!("创建快捷方式：{}", path.display()));
                created_shortcuts.push((path, is_main));
            }
            Err(e) => log.line(&format!("[警告] 创建快捷方式 {} 失败：{}", name, e)),
        }
    }

    // 5) 文件夹图标
    for f in &pkg.folder_icons {
        let folder = props.resolve(&f.folder_path).replace('/', "\\");
        let icon = props.resolve(&f.icon_path).replace('/', "\\");
        if folder.is_empty() || icon.is_empty() || folder.contains('[') || !Path::new(&folder).is_dir() {
            continue;
        }
        let _ = set_folder_icon(&folder, &icon);
    }

    // 6) 运行外部程序（VC++ 运行库等）
    for rp in &pkg.run_programs {
        let exe = props.resolve(&rp.path).replace('/', "\\");
        if !Path::new(&exe).is_file() {
            log.line(&format!("[警告] 外部程序不存在，跳过：{}", exe));
            continue;
        }
        let args: Vec<String> = rp
            .arguments
            .iter()
            .map(|a| props.resolve(a))
            .collect();
        log.line(&format!(
            "运行外部程序：{} {}",
            Path::new(&exe)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            args.join(" ")
        ));
        match Command::new(&exe)
            .args(&args)
            .current_dir(Path::new(&exe).parent().unwrap_or(Path::new(".")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status()
        {
            Ok(st) => {
                let code = st.code().unwrap_or(-1);
                if matches!(code, 0 | 3010 | 1641 | 1638) {
                    log.line(&format!("外部程序完成（退出代码 {}）", code));
                } else {
                    log.line(&format!(
                        "[警告] 外部程序退出代码 {}，可能未成功安装",
                        code
                    ));
                }
            }
            Err(e) => log.line(&format!("[警告] 无法运行外部程序 {}：{}", exe, e)),
        }
    }
    let _ = base;
    Ok(())
}

// ============================================================================
// 文件部署与 Zip-Lzma2 解压
// ============================================================================

fn read_pimx_from_zip(zip_path: &Path) -> Result<Option<String>, String> {
    let file = File::open(zip_path).map_err(|e| format!("打开 zip 失败：{}", e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析 zip 失败：{}", e))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("读取 zip 条目失败：{}", e))?;
        if entry.name().to_ascii_lowercase().ends_with(".pimx") {
            let mut data = Vec::new();
            entry
                .read_to_end(&mut data)
                .map_err(|e| format!("读取 pimx 失败：{}", e))?;
            return Ok(Some(decompress_pimx(&data)?));
        }
    }
    Ok(None)
}

fn starts_with_xml(data: &[u8]) -> bool {
    let mut i = 0usize;
    if data.len() >= 3 && data[0] == 0xEF && data[1] == 0xBB && data[2] == 0xBF {
        i = 3;
    }
    while i < data.len() && matches!(data[i], b' ' | b'\t' | b'\n' | b'\r') {
        i += 1;
    }
    i < data.len() && data[i] == b'<'
}

fn decompress_pimx(data: &[u8]) -> Result<String, String> {
    if data.is_empty() {
        return Err("pimx 为空".to_string());
    }
    if starts_with_xml(data) {
        return Ok(String::from_utf8_lossy(data).to_string());
    }
    let mut out = Vec::new();
    let mut reader = BufReader::new(&data[1..]);
    lzma_rs::lzma2_decompress(&mut reader, &mut out)
        .map_err(|e| format!("LZMA2 解压 pimx 失败：{}", e))?;
    let xml = String::from_utf8_lossy(&out).to_string();
    if !xml.trim_start().starts_with('<') {
        return Err("pimx 解压结果不是有效 XML".to_string());
    }
    Ok(xml)
}

fn extract_zip(zip_path: &Path, dest_root: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| format!("打开 zip 失败：{}", e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析 zip 失败：{}", e))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("读取 zip 条目失败：{}", e))?;
        let name = entry.name().to_string();
        let Some(rel) = safe_relative_path(&name) else {
            continue;
        };
        let out_path = dest_root.join(rel);
        if entry.is_dir() || name.ends_with('/') || name.ends_with('\\') {
            fs::create_dir_all(&out_path).map_err(|e| format!("创建目录失败：{}", e))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{}", e))?;
        }
        let mut out = BufWriter::with_capacity(1024 * 1024, File::create(&out_path).map_err(|e| format!("创建文件失败 {}：{}", out_path.display(), e))?);
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("解压写入失败：{}", e))?;
        out.flush().map_err(|e| format!("刷新文件失败：{}", e))?;
    }
    Ok(())
}

fn safe_relative_path(name: &str) -> Option<PathBuf> {
    let normalized = name.replace('\\', "/");
    let mut p = PathBuf::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains(':') {
            return None;
        }
        p.push(seg);
    }
    if p.as_os_str().is_empty() {
        None
    } else {
        Some(p)
    }
}

fn deploy_file(src: &Path, dst: &Path, decompress: bool) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目标目录失败：{}", e))?;
    }
    if dst.exists() {
        clear_readonly(dst);
    }
    if decompress
        && !src
            .extension()
            .map(|e| e.eq_ignore_ascii_case("pimx"))
            .unwrap_or(false)
    {
        let mut f = File::open(src).map_err(|e| format!("打开源文件失败：{}", e))?;
        let mut first = [0u8; 1];
        let n = f.read(&mut first).map_err(|e| format!("读取源文件失败：{}", e))?;
        let out = File::create(dst).map_err(|e| format!("创建目标文件失败：{}", e))?;
        let mut writer = BufWriter::with_capacity(1024 * 1024, out);
        if n == 0 {
            writer.flush().map_err(|e| e.to_string())?;
            return Ok(());
        }
        let mut reader = BufReader::with_capacity(1024 * 1024, f);
        lzma_rs::lzma2_decompress(&mut reader, &mut writer)
            .map_err(|e| format!("Zip-Lzma2 解压失败（{}）：{}", src.display(), e))?;
        writer.flush().map_err(|e| format!("刷新目标文件失败：{}", e))?;
    } else {
        fs::copy(src, dst).map_err(|e| format!("复制文件失败：{}", e))?;
    }
    Ok(())
}

fn count_files(dir: &Path) -> u64 {
    let mut n = 0u64;
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_dir() {
                n += count_files(&p);
            } else if p.is_file() {
                n += 1;
            }
        }
    }
    n
}

fn copy_dir_decompress(
    src: &Path,
    dst: &Path,
    decompress: bool,
    tick: &mut dyn FnMut(&Path),
) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("创建目录失败 {}：{}", dst.display(), e))?;
    let rd = fs::read_dir(src).map_err(|e| format!("读取目录失败 {}：{}", src.display(), e))?;
    for ent in rd {
        let ent = ent.map_err(|e| format!("遍历目录失败：{}", e))?;
        let p = ent.path();
        let target = dst.join(ent.file_name());
        if p.is_dir() {
            copy_dir_decompress(&p, &target, decompress, tick)?;
        } else if p.is_file() {
            deploy_file(&p, &target, decompress)?;
            tick(&p);
        }
    }
    Ok(())
}

fn file_asset_destination(source: &Path, target: &Path) -> PathBuf {
    let src_name = source
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let t = target
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_string();
    let target_path = PathBuf::from(&t);
    let target_name = target_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let src_ext = source
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let tgt_ext = Path::new(&target_name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let is_file_path = target_name.eq_ignore_ascii_case(&src_name)
        || (!src_ext.is_empty() && src_ext == tgt_ext);
    if is_file_path {
        target_path
    } else {
        target_path.join(src_name)
    }
}

// ============================================================================
// 注册表、权限、快捷方式、文件夹图标
// ============================================================================

fn split_registry_path(path: &str) -> (Hkey, String) {
    let path = path.trim().replace('/', "\\");
    let (hive_name, sub) = match path.find('\\') {
        Some(i) => (&path[..i], path[i + 1..].to_string()),
        None => (path.as_str(), String::new()),
    };
    let hive = match hive_name.to_ascii_uppercase().as_str() {
        "HKEY_CLASSES_ROOT" | "HKCR" => HKEY_CLASSES_ROOT,
        "HKEY_CURRENT_USER" | "HKCU" => HKEY_CURRENT_USER,
        "HKEY_LOCAL_MACHINE" | "HKLM" => HKEY_LOCAL_MACHINE,
        "HKEY_USERS" | "HKU" => HKEY_USERS,
        "HKEY_CURRENT_CONFIG" | "HKCC" => HKEY_CURRENT_CONFIG,
        _ => HKEY_LOCAL_MACHINE,
    };
    (hive, sub)
}

const KEY_WRITE: u32 = 0x20006;
const REG_SZ: u32 = 1;
const REG_EXPAND_SZ: u32 = 2;
const REG_BINARY: u32 = 3;
const REG_DWORD: u32 = 4;

fn write_registry(path: &str, name: &str, value_type: &str, value: &str) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("路径为空".to_string());
    }
    let (hive, sub) = split_registry_path(path);
    let sub_w = wide(&sub);
    let mut key: Hkey = std::ptr::null_mut();
    let mut disp: u32 = 0;
    let rc = unsafe {
        RegCreateKeyExW(
            hive,
            sub_w.as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            KEY_WRITE,
            std::ptr::null_mut(),
            &mut key,
            &mut disp,
        )
    };
    if rc != 0 {
        return Err(format!("RegCreateKeyExW 错误码 {}", rc));
    }
    let vname = if name.eq_ignore_ascii_case("Default") || name.is_empty() {
        String::new()
    } else {
        name.to_string()
    };
    let vname_w = wide(&vname);
    let ty_upper = value_type.trim().to_ascii_uppercase();
    let result = (|| -> Result<(), String> {
        match ty_upper.as_str() {
            "REG_BINARY" => {
                let bytes = hex_to_bytes(value);
                let rc = unsafe {
                    RegSetValueExW(
                        key,
                        vname_w.as_ptr(),
                        0,
                        REG_BINARY,
                        if bytes.is_empty() { std::ptr::null() } else { bytes.as_ptr() },
                        bytes.len() as u32,
                    )
                };
                if rc != 0 {
                    return Err(format!("RegSetValueExW 错误码 {}", rc));
                }
            }
            "REG_DWORD" => {
                let v = value.trim();
                let d = if let Some(hex) = v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) {
                    u32::from_str_radix(hex, 16).unwrap_or(0)
                } else {
                    v.parse::<u32>().unwrap_or(0)
                };
                let bytes = d.to_le_bytes();
                let rc = unsafe {
                    RegSetValueExW(key, vname_w.as_ptr(), 0, REG_DWORD, bytes.as_ptr(), 4)
                };
                if rc != 0 {
                    return Err(format!("RegSetValueExW 错误码 {}", rc));
                }
            }
            _ => {
                let ty = if ty_upper == "REG_EXPAND_SZ" {
                    REG_EXPAND_SZ
                } else {
                    REG_SZ
                };
                let w = wide(value);
                let byte_len = (w.len().saturating_sub(1) * 2) as u32;
                let rc = unsafe {
                    RegSetValueExW(key, vname_w.as_ptr(), 0, ty, w.as_ptr() as *const u8, byte_len)
                };
                if rc != 0 {
                    return Err(format!("RegSetValueExW 错误码 {}", rc));
                }
            }
        }
        Ok(())
    })();
    unsafe {
        RegCloseKey(key);
    }
    result
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    let clean: Vec<u8> = hex
        .bytes()
        .filter(|b| b.is_ascii_hexdigit())
        .collect();
    let mut out = Vec::with_capacity(clean.len() / 2);
    let mut i = 0;
    while i + 1 < clean.len() {
        let s = [clean[i], clean[i + 1]];
        let st = std::str::from_utf8(&s).unwrap_or("00");
        out.push(u8::from_str_radix(st, 16).unwrap_or(0));
        i += 2;
    }
    out
}

fn apply_fs_permission(path: &str, user: &str, perm: &str) -> Result<(), String> {
    let sid = match user.to_ascii_lowercase().as_str() {
        "everyone" => "*S-1-1-0",
        "builtinusers" | "users" => "*S-1-5-32-545",
        "builtinguests" | "guests" => "*S-1-5-32-546",
        "administrators" => "*S-1-5-32-544",
        "system" => "*S-1-5-18",
        "all application packages" => "*S-1-15-2-1",
        _ => return Ok(()),
    };
    let is_dir = Path::new(path).is_dir();
    let inherit = if is_dir { "(OI)(CI)" } else { "" };
    let right = match perm.trim().to_ascii_uppercase().as_str() {
        "GENERIC_ALL" | "FULLCONTROL" => "F",
        "GENERIC_WRITE" | "MODIFY" => "M",
        _ => "R",
    };
    let grant = format!("{}:{}{}", sid, inherit, right);
    let status = Command::new("icacls.exe")
        .arg(path)
        .arg("/grant")
        .arg(&grant)
        .arg("/Q")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("icacls 退出代码 {:?}", s.code())),
        Err(e) => Err(e.to_string()),
    }
}

fn ps_quote(s: &str) -> String {
    s.replace('\'', "''")
}

fn create_shortcut(
    dir: &str,
    name: &str,
    target: &str,
    args: &str,
    workdir: &str,
    icon: &str,
) -> Result<PathBuf, String> {
    let dir_path = PathBuf::from(dir);
    fs::create_dir_all(&dir_path).map_err(|e| format!("创建快捷方式目录失败：{}", e))?;
    let lnk = dir_path.join(format!("{}.lnk", name));
    let mut script = format!(
        "$ErrorActionPreference='Stop';$w=New-Object -ComObject WScript.Shell;$s=$w.CreateShortcut('{}');$s.TargetPath='{}';$s.Arguments='{}';$s.WorkingDirectory='{}';",
        ps_quote(&lnk.to_string_lossy()),
        ps_quote(target),
        ps_quote(args),
        ps_quote(workdir),
    );
    if !icon.is_empty() {
        script.push_str(&format!(
            "$s.IconLocation='{}';",
            ps_quote(&format!("{},0", icon))
        ));
    }
    script.push_str("$s.Save();");
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("启动 PowerShell 失败：{}", e))?;
    if !out.status.success() {
        return Err(format!(
            "PowerShell 创建快捷方式失败：{}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    if lnk.is_file() {
        Ok(lnk)
    } else {
        Err("快捷方式文件未生成".to_string())
    }
}

fn clear_readonly(path: &Path) {
    let attrs = unsafe { GetFileAttributesW(wide(&path.to_string_lossy()).as_ptr()) };
    if attrs != u32::MAX && (attrs & 0x1) != 0 {
        let w = wide(&path.to_string_lossy());
        unsafe {
            SetFileAttributesW(w.as_ptr(), attrs & !0x1);
        }
    }
}

fn set_folder_icon(folder: &str, icon: &str) -> Result<(), String> {
    let ini = Path::new(folder).join("desktop.ini");
    if ini.exists() {
        clear_readonly(&ini);
    }
    let content = format!(
        "[.ShellClassInfo]\r\nIconResource={},0\r\nIconFile={}\r\nIconIndex=0\r\n",
        icon, icon
    );
    fs::write(&ini, content).map_err(|e| e.to_string())?;
    let ini_w = wide(&ini.to_string_lossy());
    unsafe {
        SetFileAttributesW(ini_w.as_ptr(), 0x2 | 0x4);
    }
    let folder_w = wide(folder);
    let attrs = unsafe { GetFileAttributesW(folder_w.as_ptr()) };
    if attrs != u32::MAX {
        unsafe {
            SetFileAttributesW(folder_w.as_ptr(), attrs | 0x1);
        }
    }
    Ok(())
}

// 保留未使用提示（后续扩展用）
#[allow(dead_code)]
fn _unused(_: Hkey) {
    let _ = RegDeleteTreeW;
}

// ============================================================================
// 内置卸载引擎（按 driver.xml + 各包 .pimx 反向清理，不依赖 AdobeUninstaller.exe）
// ============================================================================

#[derive(Default)]
struct UninstallStats {
    files: usize,
    dirs: usize,
    reg_values: usize,
    reg_keys: usize,
    shortcuts: usize,
    icons: usize,
    errors: usize,
}

struct ZipEntryInfo {
    /// zip 内路径（统一为正斜杠）。
    name: String,
    /// 小写路径，供大小写不敏感匹配。
    lower: String,
    is_dir: bool,
}

fn build_plans(
    dir: &Path,
    comps: &[DriverComponent],
    log: &mut ChildLog,
) -> Result<Vec<CompPlan>, String> {
    let mut plans: Vec<CompPlan> = Vec::new();
    for comp in comps {
        let esd = comp.esd_directory.trim();
        let esd = esd.trim_start_matches("./").trim_start_matches(".\\");
        let comp_dir = if esd.is_empty() {
            dir.join(&comp.sap_code)
        } else {
            dir.join(esd)
        };
        if !comp_dir.is_dir() {
            log.line(&format!(
                "[警告] 跳过 {}：找不到目录 {}",
                comp.sap_code,
                comp_dir.display()
            ));
            continue;
        }
        let (install_dir_template, zip_lzma2) = read_application_json(&comp_dir);
        let mut zip_files: Vec<PathBuf> = fs::read_dir(&comp_dir)
            .map_err(|e| format!("读取目录失败 {}：{}", comp_dir.display(), e))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .map(|e| e.eq_ignore_ascii_case("zip"))
                        .unwrap_or(false)
            })
            .collect();
        zip_files.sort();
        if zip_files.is_empty() {
            log.line(&format!(
                "[警告] 跳过 {}：{} 下没有 zip 安装包",
                comp.sap_code,
                comp_dir.display()
            ));
            continue;
        }
        log.line(&format!(
            "组件 {} {}：{} 个安装包，Zip-Lzma2={}，安装目录模板={}",
            comp.sap_code,
            comp.codex_version,
            zip_files.len(),
            zip_lzma2,
            if install_dir_template.is_empty() {
                "[AdobeProgramFiles]\\<SAP>"
            } else {
                &install_dir_template
            }
        ));
        plans.push(CompPlan {
            comp: comp.clone(),
            dir: comp_dir,
            zip_files,
            install_dir_template,
            zip_lzma2,
        });
    }
    Ok(plans)
}

fn list_zip_entries(zip_path: &Path) -> Result<Vec<ZipEntryInfo>, String> {
    let file = File::open(zip_path).map_err(|e| format!("打开 zip 失败：{}", e))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析 zip 失败：{}", e))?;
    let mut out = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("读取 zip 条目失败：{}", e))?;
        let raw = entry.name().replace('\\', "/");
        let is_dir = raw.ends_with('/');
        out.push(ZipEntryInfo {
            lower: raw.to_ascii_lowercase(),
            name: raw,
            is_dir,
        });
    }
    Ok(out)
}

fn clear_file_attrs(path: &Path) {
    let s = path.to_string_lossy().to_string();
    let attrs = unsafe { GetFileAttributesW(wide(&s).as_ptr()) };
    if attrs != u32::MAX && (attrs & (0x1 | 0x2 | 0x4)) != 0 {
        unsafe {
            SetFileAttributesW(wide(&s).as_ptr(), 0x80); // FILE_ATTRIBUTE_NORMAL
        }
    }
}

fn remove_file_force(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.is_dir() {
        return false;
    }
    clear_file_attrs(path);
    fs::remove_file(path).is_ok()
}

/// 规范化路径字符串用于比较：反斜杠统一、折叠重复分隔符、去尾部斜杠、转小写。
fn norm_path_str(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    let mut out = String::with_capacity(s.len());
    let mut last_sep = false;
    for ch in s.chars() {
        if ch == '\\' {
            if last_sep {
                continue;
            }
            last_sep = true;
        } else {
            last_sep = false;
        }
        out.push(ch);
    }
    out.trim_end_matches('\\').to_string()
}

fn is_within(path: &Path, container: &Path) -> bool {
    let p = norm_path_str(path);
    let c = norm_path_str(container);
    p == c || p.starts_with(&format!("{}\\", c))
}

/// 从 `start` 逐级向上删除空目录，最远删除到 `stop`（含）为止。
fn prune_empty_dirs(start: &Path, stop: &Path, stats: &mut UninstallStats) {
    let stop_norm = norm_path_str(stop);
    let mut cur = start.to_path_buf();
    loop {
        if !is_within(&cur, stop) {
            break;
        }
        let cur_norm = norm_path_str(&cur);
        if fs::remove_dir(&cur).is_err() {
            break;
        }
        stats.dirs += 1;
        if cur_norm == stop_norm {
            break;
        }
        match cur.parent() {
            Some(p) => cur = p.to_path_buf(),
            None => break,
        }
    }
}

/// 单文件资产的落盘目标（与安装端 `file_asset_destination` 一致）。
fn single_asset_destination(target: &Path, entry_name: &str) -> PathBuf {
    let src_name = entry_name.rsplit('/').next().unwrap_or(entry_name);
    let t = target
        .to_string_lossy()
        .trim_end_matches(['\\', '/'])
        .to_string();
    let target_path = PathBuf::from(&t);
    let target_name = target_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let src_ext = Path::new(src_name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let tgt_ext = Path::new(&target_name)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let is_file_path = target_name.eq_ignore_ascii_case(src_name)
        || (!src_ext.is_empty() && src_ext == tgt_ext);
    if is_file_path {
        target_path
    } else {
        target_path.join(src_name)
    }
}

fn delete_registry_value(path: &str, name: &str) -> Result<bool, String> {
    const KEY_SET_VALUE: u32 = 0x0002;
    let (hive, sub) = split_registry_path(path);
    if sub.is_empty() {
        return Ok(false);
    }
    let mut key: Hkey = std::ptr::null_mut();
    let rc = unsafe { RegOpenKeyExW(hive, wide(&sub).as_ptr(), 0, KEY_SET_VALUE, &mut key) };
    if rc == 2 {
        return Ok(false); // ERROR_FILE_NOT_FOUND
    }
    if rc != 0 {
        return Err(format!("RegOpenKeyExW 错误码 {}", rc));
    }
    let rc = unsafe { RegDeleteValueW(key, wide(name).as_ptr()) };
    unsafe {
        RegCloseKey(key);
    }
    if rc == 0 {
        Ok(true)
    } else if rc == 2 {
        Ok(false)
    } else {
        Err(format!("RegDeleteValueW 错误码 {}", rc))
    }
}

fn delete_registry_key(hive: Hkey, sub: &str) -> bool {
    if sub.is_empty() {
        return false;
    }
    unsafe { RegDeleteKeyW(hive, wide(sub).as_ptr()) == 0 }
}

fn uninstall_package(
    pkg: &PimxPackage,
    props: &Props,
    entries: &[ZipEntryInfo],
    log: &mut ChildLog,
    stats: &mut UninstallStats,
    base: f32,
    span: f32,
) -> Result<(), String> {
    // 0) 先清除文件夹图标（desktop.ini + 目录只读属性），否则目录非空无法在下面回收
    for f in &pkg.folder_icons {
        let folder = props.resolve(&f.folder_path).replace('/', "\\");
        if folder.is_empty() || folder.contains('[') {
            continue;
        }
        let ini = Path::new(&folder).join("desktop.ini");
        if ini.is_file() {
            clear_file_attrs(&ini);
            if fs::remove_file(&ini).is_ok() {
                stats.icons += 1;
            }
        }
        let folder_w = wide(&folder);
        let attrs = unsafe { GetFileAttributesW(folder_w.as_ptr()) };
        if attrs != u32::MAX && (attrs & 0x1) != 0 {
            unsafe {
                SetFileAttributesW(folder_w.as_ptr(), attrs & !0x1);
            }
        }
    }

    // 1) 删除资产对应的已部署文件（按 zip 内条目精确映射，不整目录盲删）
    let staging = entries
        .iter()
        .filter_map(|e| e.name.split('/').next())
        .find(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
        .unwrap_or("")
        .to_string();
    let asset_count = pkg.assets.iter().filter(|a| !a.ignore_asset).count().max(1);
    // 记录需要回收的空目录：(起始目录, 向上清理的边界)
    let mut prune_targets: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (i, a) in pkg.assets.iter().enumerate() {
        if a.ignore_asset {
            continue;
        }
        let target_raw = props.resolve(&a.target).replace('/', "\\");
        if target_raw.is_empty()
            || target_raw.contains('[')
            || !Path::new(&target_raw).is_absolute()
        {
            log.line(&format!("[警告] 资源目标路径无效，跳过清理：{}", a.target));
            continue;
        }
        let src_norm = a.source.replace('/', "\\");
        let src_lower = src_norm.to_ascii_lowercase();
        let rel_src = if src_lower.starts_with("[stagingfolder]") {
            src_norm["[StagingFolder]".len()..]
                .trim_matches('\\')
                .to_string()
        } else {
            log.line(&format!(
                "[警告] 无法识别的资源源路径，跳过清理：{}",
                a.source
            ));
            continue;
        };
        let prefix = match (staging.is_empty(), rel_src.is_empty()) {
            (true, true) => String::new(),
            (true, false) => rel_src.clone(),
            (false, true) => staging.clone(),
            (false, false) => format!("{}/{}", staging, rel_src),
        };
        if prefix.is_empty() {
            continue;
        }
        let prefix_lc = prefix.to_ascii_lowercase();
        let dir_prefix_lc = format!("{}/", prefix_lc);
        let is_dir_asset = entries.iter().any(|e| e.lower.starts_with(&dir_prefix_lc));
        let mut removed = 0usize;
        if is_dir_asset {
            for e in entries.iter().filter(|e| e.lower.starts_with(&dir_prefix_lc)) {
                if e.is_dir {
                    continue;
                }
                let Some(rel) = e.name.get(prefix.len() + 1..) else {
                    continue;
                };
                let dest = Path::new(&target_raw).join(rel.replace('/', "\\"));
                if remove_file_force(&dest) {
                    removed += 1;
                    if let Some(p) = dest.parent() {
                        prune_targets.push((p.to_path_buf(), PathBuf::from(&target_raw)));
                    }
                }
            }
        } else {
            let matched: Vec<&ZipEntryInfo> =
                entries.iter().filter(|e| e.lower == prefix_lc).collect();
            if matched.is_empty() {
                log.line(&format!(
                    "[警告] 安装包内未找到资源条目，跳过清理：{}",
                    a.source
                ));
            }
            for e in matched {
                let dest = single_asset_destination(Path::new(&target_raw), &e.name);
                if remove_file_force(&dest) {
                    removed += 1;
                    if let Some(p) = dest.parent() {
                        // 单文件资产只回收该文件所在目录（不向上越界）
                        prune_targets.push((p.to_path_buf(), p.to_path_buf()));
                    }
                }
            }
        }
        stats.files += removed;
        log.line(&format!(
            "清理文件：{} → {}（{} 个文件）",
            a.source, target_raw, removed
        ));
        log.progress(
            base + span * (i as f32 / asset_count as f32) * 0.5,
            &format!("清理 {}", target_raw),
        );
    }

    // 所有资产文件删完后统一回收空目录（最深的先处理）
    prune_targets.sort_by_key(|(d, _)| std::cmp::Reverse(d.components().count()));
    for (d, stop) in &prune_targets {
        prune_empty_dirs(d, stop, stats);
    }

    // 2) 删除写入的注册表值，并回收空键
    let mut reg_paths: Vec<String> = Vec::new();
    for r in &pkg.registries {
        let path = props.resolve(&r.path).replace('/', "\\");
        if path.is_empty() || path.contains('[') {
            continue;
        }
        let name = props.resolve(&r.name);
        let vname = if name.is_empty() || name.eq_ignore_ascii_case("Default") {
            String::new()
        } else {
            name
        };
        match delete_registry_value(&path, &vname) {
            Ok(true) => stats.reg_values += 1,
            Ok(false) => {}
            Err(e) => {
                stats.errors += 1;
                if stats.errors <= 10 {
                    log.line(&format!("[警告] 删除注册表值失败 {}：{}", path, e));
                }
            }
        }
        reg_paths.push(path);
    }
    // 由深到浅：仅当键内已无子键时 RegDeleteKeyW 才成功，因此不会误删仍被使用的键
    reg_paths.sort_by_key(|p| std::cmp::Reverse(p.len()));
    reg_paths.dedup();
    for p in &reg_paths {
        let mut cur = p.clone();
        loop {
            let (hive, sub) = split_registry_path(&cur);
            if sub.is_empty() {
                break;
            }
            if !delete_registry_key(hive, &sub) {
                break;
            }
            stats.reg_keys += 1;
            match cur.rfind('\\') {
                Some(idx) => cur.truncate(idx),
                None => break,
            }
        }
    }

    // 3) 删除快捷方式
    for s in &pkg.shortcuts {
        let dir_raw = props.resolve(&s.directory).replace('/', "\\");
        let name = props.resolve(&s.name).trim().to_string();
        if dir_raw.is_empty()
            || name.is_empty()
            || dir_raw.contains('[')
            || name.contains('[')
        {
            continue;
        }
        let lnk = Path::new(&dir_raw).join(format!("{}.lnk", name));
        if remove_file_force(&lnk) {
            stats.shortcuts += 1;
            log.line(&format!("删除快捷方式：{}", lnk.display()));
        }
    }

    // 4) 清理剩余的 desktop.ini（如用户已有自定义文件夹图标，安装时不会覆盖）—— 由步骤 0 处理
    log.progress(
        base + span * 0.9,
        &format!("清理 {} 完成", pkg.package_name),
    );
    Ok(())
}

fn uninstall_driver_dir(dir: &Path) -> Result<(), String> {
    let mut log = ChildLog::new(dir);
    let started = Instant::now();
    log.line("========================================");
    log.line("Adobe Downloader 内置卸载引擎启动");
    log.line(&format!("安装包目录：{}", dir.display()));
    log.progress(0.0, "准备卸载…");

    let driver_path = dir.join("driver.xml");
    let xml = fs::read_to_string(&driver_path)
        .map_err(|e| format!("读取 driver.xml 失败：{}", e))?;
    let driver = parse_driver(&xml)?;
    log.line(&format!(
        "主产品：{} {} 语言：{} 安装根目录：{}",
        driver.product.sap_code,
        driver.product.codex_version,
        driver.install_language,
        driver.install_dir
    ));

    // 先卸载主产品，再卸载依赖组件
    let mut comps: Vec<DriverComponent> = vec![driver.product.clone()];
    comps.extend(driver.dependencies.iter().cloned());
    let plans = build_plans(dir, &comps, &mut log)?;

    let total_bytes: u64 = plans
        .iter()
        .flat_map(|p| p.zip_files.iter())
        .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
        .sum::<u64>()
        .max(1);
    let mut done_bytes: u64 = 0;
    let mut stats = UninstallStats::default();

    for plan in plans.iter() {
        for zip_path in &plan.zip_files {
            let zip_size = fs::metadata(zip_path).map(|m| m.len()).unwrap_or(0);
            let zip_name = zip_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let base = done_bytes as f32 / total_bytes as f32;
            let span = zip_size as f32 / total_bytes as f32;
            log.progress(
                base,
                &format!("[{}] 检查 {}", plan.comp.sap_code, zip_name),
            );

            let pimx_xml = match read_pimx_from_zip(zip_path) {
                Ok(Some(x)) => x,
                Ok(None) => {
                    done_bytes += zip_size;
                    continue;
                }
                Err(e) => {
                    log.line(&format!(
                        "[警告] 读取 {} 的安装清单失败，跳过：{}",
                        zip_name, e
                    ));
                    done_bytes += zip_size;
                    continue;
                }
            };
            let pkg = parse_pimx(&pimx_xml, &driver.install_language)?;
            let staging_placeholder = PathBuf::from("[StagingFolder]");
            let mut props = base_props(&driver, &staging_placeholder);
            let tpl = if plan.install_dir_template.is_empty() {
                format!("[AdobeProgramFiles]\\{}", plan.comp.sap_code)
            } else {
                plan.install_dir_template.clone()
            };
            let install_dir = props.resolve(&tpl).replace('/', "\\");
            props.set("INSTALLDIR", &install_dir);
            if !props.evaluate(&pkg.condition) {
                done_bytes += zip_size;
                log.progress(
                    done_bytes as f32 / total_bytes as f32,
                    &format!("[{}] 跳过 {}", plan.comp.sap_code, zip_name),
                );
                continue;
            }

            log.line(&format!(
                "[{}] 卸载 {}（{}）",
                plan.comp.sap_code, pkg.package_name, zip_name
            ));
            let entries = match list_zip_entries(zip_path) {
                Ok(v) => v,
                Err(e) => {
                    stats.errors += 1;
                    log.line(&format!("[警告] {}：{}", zip_name, e));
                    done_bytes += zip_size;
                    continue;
                }
            };
            let res = uninstall_package(&pkg, &props, &entries, &mut log, &mut stats, base, span);
            if let Err(e) = res {
                stats.errors += 1;
                log.line(&format!("[警告] 清理 {} 失败：{}", zip_name, e));
            }
            done_bytes += zip_size;
            log.progress(
                done_bytes as f32 / total_bytes as f32,
                &format!("[{}] 完成 {}", plan.comp.sap_code, zip_name),
            );
        }
    }

    log.line(&format!(
        "卸载汇总：删除文件 {} 个、目录 {} 个、注册表值 {} 条、空键 {} 个、快捷方式 {} 个、文件夹图标 {} 个",
        stats.files, stats.dirs, stats.reg_values, stats.reg_keys, stats.shortcuts, stats.icons
    ));
    if stats.errors > 0 {
        log.line(&format!("[警告] 有 {} 条清理操作失败", stats.errors));
    }
    log.progress(1.0, "卸载完成");
    log.line(&format!(
        "卸载完成，用时 {:.1} 秒",
        started.elapsed().as_secs_f32()
    ));
    Ok(())
}
