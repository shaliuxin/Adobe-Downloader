"""本工具自身的一键环境安装与卸载。

安装内容：本地配置/缓存目录、桌面与开始菜单启动快捷方式、Adobe HDBox 安装器检测，
可选按预设清单批量下载安装 Adobe Windows 软件。
卸载内容：仅移除本工具创建的快捷方式与配置文件，使用 Windows 回收站，不递归删除目录。
"""

from __future__ import annotations

import ctypes
import json
import os
import shutil
import sys
import time
from pathlib import Path
from typing import Any

from .batch import DEFAULT_DOWNLOAD_ROOT, run_batch
from .installer import find_setup_exe

APP_TITLE = 'Adobe Downloader (Windows)'
APP_DIR = Path(__file__).resolve().parent.parent
MAIN_SCRIPT = APP_DIR / 'adobe_downloader_win.py'
DATA_DIR = Path(os.environ.get('LOCALAPPDATA') or Path.home()) / 'AdobeDownloaderWin'
CONFIG_FILE = DATA_DIR / 'env.json'
DESKTOP_SHORTCUT = Path(os.environ.get('USERPROFILE') or Path.home()) / 'Desktop' / f'{APP_TITLE}.bat'
START_MENU_SHORTCUT = (
    Path(os.environ.get('APPDATA') or Path.home())
    / 'Microsoft' / 'Windows' / 'Start Menu' / 'Programs' / f'{APP_TITLE}.bat'
)
ADOBE_CC_DOWNLOAD_PAGE = (
    'https://helpx.adobe.com/cn/download-install/apps/download-install-apps/'
    'creative-cloud-apps/download-creative-cloud-desktop-app-using-direct-links.html'
)


def managed_paths() -> list[Path]:
    """返回本工具创建并可在卸载时清理的具体文件清单。"""
    return [DESKTOP_SHORTCUT, START_MENU_SHORTCUT, CONFIG_FILE]


def find_python() -> str | None:
    """定位可用的 Python 3 解释器。"""
    if sys.version_info >= (3, 8) and Path(sys.executable).is_file():
        return sys.executable
    candidates = [
        Path(os.environ.get('LOCALAPPDATA') or '') / 'Programs' / 'Python' / 'Python312' / 'python.exe',
        Path(os.environ.get('LOCALAPPDATA') or '') / 'Programs' / 'Python' / 'Python311' / 'python.exe',
        Path(os.environ.get('LOCALAPPDATA') or '') / 'Programs' / 'Python' / 'Python310' / 'python.exe',
    ]
    found = shutil.which('python')
    if found:
        return found
    for p in candidates:
        if p.is_file():
            return str(p)
    return None


def env_status() -> dict[str, Any]:
    """检查本机环境状态。"""
    setup = find_setup_exe()
    return {
        'python': find_python(),
        'pythonVersion': f'{sys.version_info.major}.{sys.version_info.minor}.{sys.version_info.micro}',
        'appDir': str(APP_DIR),
        'dataDir': str(DATA_DIR),
        'setupExe': setup,
        'shortcuts': [str(p) for p in managed_paths() if p.exists()],
        'adobeCcDownloadPage': ADOBE_CC_DOWNLOAD_PAGE,
    }


def _write_shortcut(path: Path, python_exe: str, port: int = 8765) -> bool:
    """创建一个只启动本工具的 .bat 快捷方式。"""
    if path.parent == DESKTOP_SHORTCUT.parent and not path.parent.is_dir():
        return False
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        content = (
            '@echo off\r\n'
            f'start "" "{python_exe}" "{MAIN_SCRIPT}" --gui --port {port}\r\n'
        )
        path.write_bytes(content.encode('utf-8'))
        return True
    except OSError:
        return False


def install_env(
    yes: bool = False,
    with_adobe: bool = False,
    preset: str | None = None,
    destination: str | None = None,
    language: str | None = None,
    download_only: bool = False,
    port: int = 8765,
    log=lambda msg: None,
) -> dict[str, Any]:
    """一次装完工具运行环境，可按预设继续批量安装 Adobe 软件。"""
    status = env_status()
    python_exe = status['python']
    if not python_exe:
        raise RuntimeError('未找到 Python 3.8+，请先从 https://www.python.org/downloads/ 安装并加入 PATH')
    if not MAIN_SCRIPT.is_file():
        raise FileNotFoundError(f'主程序不存在：{MAIN_SCRIPT}')

    DATA_DIR.mkdir(parents=True, exist_ok=True)
    (DATA_DIR / 'cache').mkdir(parents=True, exist_ok=True)
    (DATA_DIR / 'Downloads').mkdir(parents=True, exist_ok=True)

    shortcut_desktop = _write_shortcut(DESKTOP_SHORTCUT, python_exe, port)
    shortcut_menu = _write_shortcut(START_MENU_SHORTCUT, python_exe, port)
    CONFIG_FILE.write_text(json.dumps({
        'installedAt': time.strftime('%Y-%m-%d %H:%M:%S'),
        'python': python_exe,
        'appDir': str(APP_DIR),
        'mainScript': str(MAIN_SCRIPT),
        'dataDir': str(DATA_DIR),
        'downloadsDir': str(DEFAULT_DOWNLOAD_ROOT),
        'desktopShortcut': str(DESKTOP_SHORTCUT),
        'startMenuShortcut': str(START_MENU_SHORTCUT),
    }, ensure_ascii=False, indent=2), encoding='utf-8')

    log(f'Python：{python_exe}（{status["pythonVersion"]}）')
    log(f'数据与缓存目录：{DATA_DIR}')
    log(f'默认下载目录：{DEFAULT_DOWNLOAD_ROOT}')
    log(f'桌面快捷方式：{"已创建" if shortcut_desktop else "未创建"} {DESKTOP_SHORTCUT}')
    log(f'开始菜单快捷方式：{"已创建" if shortcut_menu else "未创建"} {START_MENU_SHORTCUT}')

    setup = status['setupExe']
    if setup:
        log(f'已检测到 Adobe 官方安装器：{setup}')
    else:
        log('未检测到 Adobe Creative Cloud 的 HDBox Setup.exe。')
        log('请先安装 Adobe Creative Cloud 桌面应用（官方直链页面）：' + ADOBE_CC_DOWNLOAD_PAGE)
        log('安装完成后，本工具的“下载并安装”即可使用；仅下载安装包不依赖 Creative Cloud。')

    result: dict[str, Any] = {
        'status': status,
        'desktopShortcut': shortcut_desktop,
        'startMenuShortcut': shortcut_menu,
        'batch': None,
    }
    if with_adobe:
        log('开始按预设清单批量处理 Adobe 软件…')
        result['batch'] = run_batch(
            preset_path=preset,
            destination=destination,
            language=language,
            install=not download_only,
            log=log,
        )
    return result


def _delete_to_recycle_bin(path: Path) -> tuple[bool, str]:
    """通过 Windows 回收站删除单个文件（可回收，不做永久删除）。"""
    if not path.exists():
        return True, '不存在'
    if os.name != 'nt':
        return False, '仅支持 Windows 回收站'
    fileop = ctypes.windll.shell32.SHFileOperationW
    buf = ctypes.create_unicode_buffer(str(path) + '\0\0')

    class SHFILEOPSTRUCTW(ctypes.Structure):
        _fields_ = [
            ('hwnd', ctypes.c_void_p),
            ('wFunc', ctypes.c_uint),
            ('pFrom', ctypes.c_wchar_p),
            ('pTo', ctypes.c_wchar_p),
            ('fFlags', ctypes.c_ushort),
            ('fAnyOperationsAborted', ctypes.c_int),
            ('hNameMappings', ctypes.c_void_p),
            ('lpszProgressTitle', ctypes.c_wchar_p),
        ]

    FO_DELETE = 3
    FOF_ALLOWUNDO = 0x0040
    FOF_NOCONFIRMATION = 0x0010
    FOF_SILENT = 0x0004
    op = SHFILEOPSTRUCTW(
        None, FO_DELETE, ctypes.cast(buf, ctypes.c_wchar_p), None,
        FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT, 0, None, None
    )
    rc = fileop(ctypes.byref(op))
    if rc == 0 and not op.fAnyOperationsAborted:
        return True, '已移入回收站'
    return False, f'删除失败（SHFileOperationW 返回 {rc}）'


def uninstall_env(yes: bool = False) -> tuple[bool, str]:
    """卸载本工具创建的快捷方式与配置文件；需要显式确认。"""
    targets = [p for p in managed_paths() if p.exists()]
    if not targets:
        return True, '没有需要清理的本工具快捷方式或配置文件。'
    lines = ['以下文件将被移入 Windows 回收站（不会递归删除任何目录）：']
    for p in targets:
        lines.append('  - ' + str(p))
    if not yes:
        lines.append('确认继续吗？输入 y 确认：')
        print('\n'.join(lines), flush=True)
        if input().strip().lower() != 'y':
            return False, '用户已取消环境卸载。'
    else:
        lines.append('--yes 已指定，执行清理。')
        print('\n'.join(lines), flush=True)

    results = []
    for p in targets:
        ok, msg = _delete_to_recycle_bin(p)
        results.append(f'{p.name}: {msg}')
        if not ok:
            return False, '；'.join(results)
    return True, '环境卸载完成（' + '；'.join(results) + '）。下载包与 Adobe 软件未删除。'
