"""Windows 上卸载 Adobe 应用的命令封装。

可验证事实：
- Adobe 官方《卸载 Creative Cloud 应用程序》给出了 AdobeUninstaller.exe 的命令行：
  --list、--list --format=XML、--products=PHSP#22.0,ILST#25.0、--all、--skipNotInstalled。
  该工具需从 Admin Console 下载，且需要管理员权限 (Adobe 2026)。
- 本机 HDBox\\Uninstaller.exe 二进制含 '--uninstall=1'、'--sapCode='、'--appMode=Uninstall' 字符串；
  HDBox\\Setup.exe 含 'driverXML'、'install'、'uninstall'、'sapCode' 字符串。
- Adobe 社区回答中给出 Set-up.exe 静默卸载写法，但 Adobe 官方文档未收录该命令，
  因此本模块只在用户显式指定 --fallback-uninstaller 时才生成它 (Adobe Community 2019)。
"""

from __future__ import annotations

import ctypes
import os
import subprocess
from pathlib import Path
from typing import Any

from .installer import DEFAULT_SETUP_CANDIDATES, find_setup_exe

ADOBE_UNINSTALL_HELP = (
    'https://helpx.adobe.com/cn/business/enterprise/deploy-apps-updates/'
    'deploy-packages/uninstall-cc-apps.html'
)

OFFICIAL_UNINSTALLER_CANDIDATES = [
    Path(__file__).resolve().parent.parent / 'tools' / 'AdobeUninstaller.exe',
    Path(os.environ.get('LOCALAPPDATA') or Path.home()) / 'AdobeDownloaderWin' / 'tools' / 'AdobeUninstaller.exe',
    Path.cwd() / 'AdobeUninstaller.exe',
]


def find_adobe_uninstaller(explicit: str | None = None) -> str | None:
    """定位 Adobe 官方卸载工具 AdobeUninstaller.exe。"""
    if explicit:
        p = Path(explicit)
        return str(p) if p.is_file() else None
    for candidate in OFFICIAL_UNINSTALLER_CANDIDATES:
        if candidate.is_file():
            return str(candidate)
    return None


def build_uninstall_args(
    products: list[str] | None = None,
    all_products: bool = False,
    skip_not_installed: bool = True,
) -> list[str]:
    """按 Adobe 官方文档构造卸载参数。

    products 格式：['PHSP#28.0', 'ILST#30.0']，即 SAP 代码加基础版本号。
    """
    args: list[str] = []
    if all_products:
        args.append('--all')
    elif products:
        args.append('--products=' + ','.join(products))
    else:
        raise ValueError('请提供 --products 或 --all-products')
    if skip_not_installed and not all_products:
        args.append('--skipNotInstalled')
    return args


def uninstall_command(uninstaller: str, args: list[str]) -> str:
    """生成可直接复制执行的命令行。"""
    return f'"{uninstaller}" ' + ' '.join(args)


def launch_uninstall(
    uninstaller: str,
    args: list[str],
    as_admin: bool = True,
) -> tuple[bool, str]:
    """以管理员权限启动 Adobe 官方卸载工具。"""
    cmd = uninstall_command(uninstaller, args)
    arg_string = subprocess.list2cmdline(args)
    if os.name != 'nt':
        return False, f'仅支持 Windows。手动命令：{cmd}'
    if as_admin:
        rc = ctypes.windll.shell32.ShellExecuteW(
            None, 'runas', uninstaller, arg_string, str(Path(uninstaller).parent), 1
        )
        if int(rc) > 32:
            return True, f'已请求管理员权限并启动卸载工具：{cmd}'
        return False, f'启动失败（ShellExecuteW 返回 {rc}），可手动运行：{cmd}'
    try:
        subprocess.Popen(cmd, cwd=str(Path(uninstaller).parent), shell=True)
        return True, f'已启动卸载工具：{cmd}'
    except OSError as exc:
        return False, f'启动失败：{exc}；手动命令：{cmd}'


def list_installed(uninstaller: str, xml: bool = True) -> tuple[int, str]:
    """调用 AdobeUninstaller.exe --list 获取已安装应用清单。"""
    args = ['--list']
    if xml:
        args.append('--format=XML')
    cmd = uninstall_command(uninstaller, args)
    proc = subprocess.run(cmd, cwd=str(Path(uninstaller).parent), shell=True,
                          capture_output=True, text=True, errors='replace', timeout=180)
    output = (proc.stdout or '') + (proc.stderr or '')
    return proc.returncode, output


def build_fallback_uninstall_command(
    sap_code: str,
    version: str,
    platform: str = 'win64',
    setup_exe: str | None = None,
    delete_user_preferences: bool = False,
) -> tuple[str, str]:
    """生成 Adobe 社区流传的 Set-up.exe 卸载命令（非官方文档，未验证）。"""
    setup = find_setup_exe(setup_exe) or DEFAULT_SETUP_CANDIDATES[0]
    args = [
        '--silent=1',
        '--uninstall=1',
        f'--sapCode={sap_code}',
        f'--productPlatform={platform}',
        f'--codexVersion={version}',
        f'--deleteUserPreferences={"true" if delete_user_preferences else "false"}',
    ]
    return setup, uninstall_command(setup, args)


def describe_settings(uninstaller: str | None, candidate_dirs: list[str]) -> dict[str, Any]:
    """供界面/命令行展示卸载工具状态。"""
    return {
        'uninstaller': uninstaller,
        'candidates': candidate_dirs,
        'helpUrl': ADOBE_UNINSTALL_HELP,
        'officialFlags': ['--list', '--list --format=XML', '--products=SAP#BaseVersion', '--all', '--skipNotInstalled'],
    }
