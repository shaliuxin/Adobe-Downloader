// release 构建使用 Windows 图形子系统：双击 exe 不再弹出终端黑框（debug 构建保留控制台便于看日志）。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod catalog;
mod cleanup;
mod engine;
mod i18n;
mod installer;
mod model;
mod ui;
mod ui_custom;
mod ui_downloads;
mod ui_home;
mod ui_settings;
mod ui_tools;
mod ui_version;

use eframe::egui;

fn main() -> eframe::Result<()> {
    // 提权子进程入口：`Adobe-Downloader.exe --install <安装包目录>`。
    // UAC 提权后由同一 exe 以管理员身份执行内置安装引擎，安装完成后进程退出，不再启动 GUI。
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--install") {
        let dir = args
            .get(pos + 1)
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        if dir.as_os_str().is_empty() {
            std::process::exit(2);
        }
        let code = installer::run_installer_cli(&dir);
        std::process::exit(code);
    }
    // 提权子进程入口：`Adobe-Downloader.exe --uninstall <安装包目录>`（内置卸载引擎）。
    if let Some(pos) = args.iter().position(|a| a == "--uninstall") {
        let dir = args
            .get(pos + 1)
            .map(std::path::PathBuf::from)
            .unwrap_or_default();
        if dir.as_os_str().is_empty() {
            std::process::exit(2);
        }
        let code = installer::run_uninstaller_cli(&dir);
        std::process::exit(code);
    }

    // 把 panic 信息落盘到数据目录 crash.log，便于排查 GUI 闪退（release 下黑窗不可见）。
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = format!(
            "[{}] {}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            info
        );
        let dir = model::data_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("crash.log"))
        {
            use std::io::Write;
            let _ = f.write_all(msg.as_bytes());
        }
        default_hook(info);
    }));

    // 图标字节编译期嵌入 exe（不再依赖运行时的源码目录路径），拷走 exe 也能正常显示窗口图标。
    // 注意：上游原始图标文件虽是 .png 扩展名，实际内容是 TIFF，`image`（仅启用 png 特性）解码会失败并
    // 静默退化成空图标（窗口左上角变成 Windows 默认图标），因此 assets/app_icon.png 已转存为真正的 PNG。
    let icon_bytes = {
        let bytes: &[u8] = include_bytes!("../assets/app_icon.png");
        image::load_from_memory(bytes).ok().map(|img| {
            let img = img.into_rgba8();
            let (w, h) = img.dimensions();
            egui::IconData {
                rgba: img.into_raw(),
                width: w,
                height: h,
            }
        })
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("{} {}", model::APP_NAME, model::APP_VERSION))
            // 初始窗口尺寸适中（默认 1180×760 逻辑像素），避免一打开就占满整个屏幕
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([880.0, 580.0])
            .with_icon(icon_bytes.unwrap_or(egui::IconData::default())),
        ..Default::default()
    };
    eframe::run_native(
        model::APP_NAME,
        options,
        Box::new(|cc| {
            configure_fonts(&cc.egui_ctx);
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            apply_dark_titlebar(cc);
            Ok(Box::new(ui::App::new(cc)))
        }),
    )
}

/// 把系统标题栏改成与界面一致的深色，避免「浅色标题栏 + 白色标题文字」看不清。
/// 通过 DWM 属性实现：先开沉浸式深色模式（Win10 1903+），再在 Win11 上直接指定标题栏底色、
/// 标题文字色和边框色；对应系统不支持某属性时 DwmSetWindowAttribute 返回失败，忽略即可。
#[cfg(windows)]
fn apply_dark_titlebar(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            attr: u32,
            value: *const core::ffi::c_void,
            size: u32,
        ) -> i32;
    }

    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as *mut core::ffi::c_void;
    let set = |attr: u32, value: u32| {
        // SAFETY: hwnd 来自刚创建的本窗口；value 为栈上 u32，大小与传入长度一致。
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attr,
                (&value as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    };
    // 20 = DWMWA_USE_IMMERSIVE_DARK_MODE：让系统按深色模式绘制标题栏（文字自动变浅色）
    set(20, 1);
    // 35 = DWMWA_CAPTION_COLOR：标题栏底色 = 界面背景色 rgb(27,27,27)（COLORREF 为 0x00BBGGRR）
    set(35, 0x001B_1B1B);
    // 36 = DWMWA_TEXT_COLOR：标题文字 rgb(232,236,242)
    set(36, 232 | (236 << 8) | (242 << 16));
    // 34 = DWMWA_BORDER_COLOR：标题栏细边框 rgb(48,52,60)
    set(34, 48 | (52 << 8) | (60 << 16));
}

#[cfg(not(windows))]
fn apply_dark_titlebar(_cc: &eframe::CreationContext<'_>) {}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let candidates = [
        ("cjk", r"C:\Windows\Fonts\Deng.ttf"),
        ("cjk_alt", r"C:\Windows\Fonts\simhei.ttf"),
    ];
    for (name, path) in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), egui::FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .push(name.to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .push(name.to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

#[cfg(windows)]
#[allow(dead_code)]
fn is_chinese_windows() -> bool {
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let lang = unsafe { GetUserDefaultUILanguage() };
    matches!(lang, 0x0804 | 0x0404 | 0x0C04 | 0x1004)
}
