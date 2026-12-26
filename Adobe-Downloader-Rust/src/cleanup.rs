use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CleanupItem {
    pub path: String,
    pub size_bytes: u64,
    pub file_count: usize,
    pub category: String,
}

pub fn scan_candidates() -> Vec<CleanupItem> {
    let mut roots: Vec<(PathBuf, &str)> = Vec::new();
    for (var, cat) in [
        ("LOCALAPPDATA", "Adobe 本地缓存"),
        ("APPDATA", "Adobe 用户配置"),
    ] {
        if let Ok(val) = std::env::var(var) {
            let p = PathBuf::from(val).join("Adobe");
            if p.is_dir() {
                roots.push((p, cat));
            }
        }
    }
    if let Ok(temp) = std::env::var("TEMP") {
        let dir = PathBuf::from(temp);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.to_lowercase().starts_with("adobe") {
                    let p = entry.path();
                    if p.is_dir() {
                        roots.push((p, "临时文件"));
                    }
                }
            }
        }
    }

    roots
        .into_iter()
        .map(|(path, category)| {
            let (size_bytes, file_count) = dir_stats(&path, 3000);
            CleanupItem {
                path: path.to_string_lossy().to_string(),
                size_bytes,
                file_count,
                category: category.to_string(),
            }
        })
        .filter(|item| item.file_count > 0 || item.size_bytes > 0)
        .collect()
}

fn dir_stats(root: &PathBuf, limit: usize) -> (u64, usize) {
    let mut size = 0u64;
    let mut count = 0usize;
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        if count >= limit {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if count >= limit {
                break;
            }
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(meta) = entry.metadata() {
                size += meta.len();
                count += 1;
            }
        }
    }
    (size, count)
}

/// 把单个路径移入 Windows 回收站；非 Windows 返回错误。
pub fn delete_to_recycle_bin(path: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        #[repr(C)]
        struct ShFileOpStructW {
            hwnd: *mut std::ffi::c_void,
            w_func: u32,
            p_from: *const u16,
            p_to: *const u16,
            f_flags: u16,
            f_any_operations_aborted: i32,
            h_name_mappings: *mut std::ffi::c_void,
            lpsz_progress_title: *const u16,
        }
        extern "system" {
            fn SHFileOperationW(pop: *const ShFileOpStructW) -> i32;
        }
        let wide: Vec<u16> = OsStr::new(path)
            .encode_wide()
            .chain(std::iter::once(0))
            .chain(std::iter::once(0))
            .collect();
        const FO_DELETE: u32 = 3;
        const FOF_ALLOWUNDO: u16 = 0x0040;
        const FOF_NOCONFIRMATION: u16 = 0x0010;
        const FOF_SILENT: u16 = 0x0004;
        let op = ShFileOpStructW {
            hwnd: std::ptr::null_mut(),
            w_func: FO_DELETE,
            p_from: wide.as_ptr(),
            p_to: std::ptr::null(),
            f_flags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT,
            f_any_operations_aborted: 0,
            h_name_mappings: std::ptr::null_mut(),
            lpsz_progress_title: std::ptr::null(),
        };
        let rc = unsafe { SHFileOperationW(&op) };
        if rc == 0 && op.f_any_operations_aborted == 0 {
            return Ok(());
        }
        return Err(format!("移入回收站失败（SHFileOperationW 返回 {}）", rc));
    }
    #[cfg(not(windows))]
    {
        Err("清理功能仅支持 Windows 回收站".to_string())
    }
}
