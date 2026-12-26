fn main() {
    // 仅 Windows 目标：把上游原版图标与版本信息编进 exe 资源（Explorer 里显示图标/属性）。
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    let mut res = winres::WindowsResource::new();
    // 若 PATH 里找不到 rc.exe，则尝试 Windows SDK 常见路径。
    if let Some(sdk) = find_rc_dir() {
        res.set_toolkit_path(&sdk);
    }
    res.set_icon("assets/app.ico");
    res.set("ProductName", "Adobe Downloader");
    res.set("FileDescription", "Adobe Downloader 3.2.0");
    res.set("FileVersion", "3.2.0.0");
    res.set("ProductVersion", "3.2.0");
    res.set("OriginalFilename", "Adobe-Downloader.exe");
    if let Err(e) = res.compile() {
        // 资源编译失败不阻断主构建（只是 exe 少图标/版本信息）。
        println!("cargo:warning=winres 跳过: {e}");
    }
}

fn find_rc_dir() -> Option<String> {
    // 资源只是锦上添花，找不到就算了。
    let kits = r"C:\Program Files (x86)\Windows Kits\10\bin";
    let mut versions: Vec<_> = std::fs::read_dir(kits)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.join("x64").join("rc.exe").is_file())
        .collect();
    versions.sort();
    versions.pop().map(|p| p.join("x64").to_string_lossy().to_string())
}
