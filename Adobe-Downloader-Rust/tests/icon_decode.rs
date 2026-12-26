#[test]
fn decode_cached_icon() {
    let dir = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("AdobeDownloaderWin/cache/icons");
    let mut checked = 0;
    let mut ok = 0;
    for entry in std::fs::read_dir(dir).unwrap().flatten().take(10) {
        let bytes = std::fs::read(entry.path()).unwrap();
        checked += 1;
        match image::load_from_memory(&bytes) {
            Ok(img) => { ok += 1; println!("OK {:?} {}x{}", entry.file_name(), img.width(), img.height()); }
            Err(e) => println!("ERR {:?}: {}", entry.file_name(), e),
        }
    }
    println!("checked {} ok {}", checked, ok);
    assert!(ok > 0);
}
