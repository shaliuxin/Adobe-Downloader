/// 界面文案表：简体中文 / English（参照上游 Localizable.xcstrings 的主要键）
const ENTRIES: &[(&str, &str, &str)] = &[
    ("app_title", "Adobe Downloader", "Adobe Downloader"),
    ("banner", "Adobe Downloader 完全开源免费 GitHub", "Adobe Downloader is open source and free GitHub"),
    ("all_products", "全部产品", "All Products"),
    ("search_results", "搜索结果", "Search Results"),
    ("search_apps", "搜索应用或产品 ID", "Search apps or product ID"),
    ("total_products", "共 {n} 款产品", "{n} products in total"),
    ("matched_products", "搜索 \"{q}\" 命中 {n} 款产品", "{n} products matched \"{q}\""),
    ("active_tasks", "{n} 个下载任务进行中", "{n} downloads in progress"),
    ("open_download_manager", "打开下载管理", "Open Download Manager"),
    ("download_manager", "下载管理", "Downloads"),
    ("refresh", "刷新", "Refresh"),
    ("refreshing", "刷新中", "Refreshing"),
    ("settings", "设置", "Settings"),
    ("search", "搜索", "Search"),
    ("clear", "清空", "Clear"),
    ("cancel", "取消", "Cancel"),
    ("confirm", "确定", "OK"),
    ("retry", "重试", "Retry"),
    ("close", "关闭", "Close"),
    ("download", "下载", "Download"),
    ("download_and_install", "下载并安装", "Download & Install"),
    ("install", "安装", "Install"),
    ("uninstall", "卸载", "Uninstall"),
    ("manage", "管理", "Manage"),
    ("downloading", "下载中", "Downloading"),
    ("paused", "已暂停", "Paused"),
    ("waiting", "等待中", "Waiting"),
    ("completed", "已完成", "Completed"),
    ("failed", "失败", "Failed"),
    ("cancelled", "已取消", "Cancelled"),
    ("validating", "正在校验", "Validating"),
    ("installing", "安装中", "Installing"),
    ("select_version", "选择版本", "Select Version"),
    ("select_language", "选择安装语言", "Select Install Language"),
    ("custom_download", "自定义下载", "Custom Download"),
    ("cleanup", "清理工具", "Cleanup"),
    ("about", "关于", "About"),
    ("general", "通用", "General"),
    ("downloads_settings", "下载与安装", "Downloads & Install"),
    ("interface_language", "界面语言", "Interface Language"),
    ("appearance", "外观", "Appearance"),
    ("dark_theme", "深色", "Dark"),
    ("light_theme", "浅色", "Light"),
    ("api_version", "API 版本", "API Version"),
    ("platform", "平台", "Platform"),
    ("default_language", "默认安装语言", "Default Install Language"),
    ("use_default_language", "使用默认语言", "Use default language"),
    ("download_dir", "下载目录", "Download Folder"),
    ("install_dir", "安装目录", "Install Folder"),
    ("browse", "浏览…", "Browse…"),
    ("concurrency", "并发下载数", "Concurrent Downloads"),
    ("loading_catalog", "正在加载产品列表", "Loading products"),
    ("loading_failed", "加载失败", "Loading Failed"),
    ("no_products", "暂无产品", "No Products"),
    ("empty_search", "未找到 \"{q}\" 相关产品", "No products found for \"{q}\""),
    ("empty_search_hint", "尝试换一个关键词，或清空搜索查看全部", "Try another keyword or clear search"),
    ("version_search", "搜索版本号 / buildGuid", "Search version / buildGuid"),
    ("versions_count", "{n} 版本", "{n} versions"),
    ("installed", "已安装", "Installed"),
    ("downloaded", "已下载", "Downloaded"),
    ("latest_available", "最新版本可用", "Latest version available"),
    ("dependencies_count", "{n} 个依赖组件", "{n} dependencies"),
    ("build_info", "构建信息", "Build Info"),
    ("full_version", "完整版本", "Full Version"),
    ("build_guid", "构建 GUID", "Build GUID"),
    ("dependencies", "依赖组件", "Dependencies"),
    ("languages", "语言", "Languages"),
    ("filter_all", "全部", "All"),
    ("filter_latest", "各代最新", "Latest per Major"),
    ("filter_downloaded", "已下载", "Downloaded"),
    ("filter_deps", "有依赖", "Has Dependencies"),
    ("save_location", "保存位置", "Save Location"),
    ("all_pause", "全部暂停", "Pause All"),
    ("all_resume", "全部继续", "Resume All"),
    ("clear_finished", "清除已完成", "Clear Finished"),
    ("pause", "暂停", "Pause"),
    ("resume", "继续", "Resume"),
    ("open_folder", "打开目录", "Open Folder"),
    ("remove_task", "移除任务", "Remove Task"),
    ("running", "运行中", "Running"),
    ("size", "大小", "Size"),
    ("progress", "进度", "Progress"),
    ("status", "状态", "Status"),
    ("speed", "速度", "Speed"),
    ("remaining", "剩余", "Remaining"),
    ("sap_code", "产品代码 (sapCode)", "Product Code (sapCode)"),
    ("custom_hint", "输入 Adobe 官方 SAP 代码与版本，手动选择包并下载", "Enter Adobe SAP code and version to pick packages manually"),
    ("load_packages", "获取包清单", "Load Packages"),
    ("package_list", "安装包列表", "Package List"),
    ("select_all", "全选", "Select All"),
    ("cleanup_hint", "扫描本机 Adobe 缓存与日志并选择性清理；不会删除已安装的软件或本工具的下载包", "Scan local Adobe cache and logs; installed apps and downloads are untouched"),
    ("scan", "扫描", "Scan"),
    ("clean_selected", "清理所选", "Clean Selected"),
    ("cleanup_confirm", "确认删除所选项目？此操作不可撤销。", "Delete selected items? This cannot be undone."),
    ("install_progress", "安装进度", "Install Progress"),
    ("install_log", "安装日志", "Install Log"),
    ("copy_log", "复制日志", "Copy Log"),
    ("setup_found", "已检测到 Adobe 官方安装器", "Adobe official installer detected"),
    ("setup_missing", "未检测到 Adobe Creative Cloud 安装器，请安装 Creative Cloud 桌面应用", "Adobe HDBox Setup.exe not found; install Creative Cloud desktop app first"),
    ("no_logs", "暂无日志", "No logs yet"),
    ("warning_unverified", "Windows 的 --driverXML 安装参数由 macOS 原版命令推断，Adobe 官方文档未逐字给出", "Windows --driverXML arguments are inferred from macOS; not documented verbatim by Adobe"),
    ("theme", "主题", "Theme"),
    ("system_language", "跟随系统", "Follow System"),
    ("refresh_catalog", "刷新产品目录", "Refresh Catalog"),
    ("current_filter_empty", "当前筛选下暂无版本", "No versions match this filter"),
];

pub fn t(lang: &str, key: &str) -> String {
    let use_zh = lang.starts_with("zh") || (lang == "system" && is_chinese_system());
    for (k, zh, en) in ENTRIES {
        if *k == key {
            return if use_zh { (*zh).to_string() } else { (*en).to_string() };
        }
    }
    key.to_string()
}

pub fn tf(lang: &str, key: &str, pairs: &[(&str, &str)]) -> String {
    let mut text = t(lang, key);
    for (k, v) in pairs {
        text = text.replace(&format!("{{{}}}", k), v);
    }
    text
}

pub fn is_chinese_system() -> bool {
    std::env::var("LANG")
        .or_else(|_| std::env::var("LC_ALL"))
        .map(|v| v.to_lowercase().contains("zh"))
        .unwrap_or(false)
        || std::env::var("USERLOCALE")
            .map(|v| v.to_lowercase().starts_with("zh"))
            .unwrap_or(false)
}
