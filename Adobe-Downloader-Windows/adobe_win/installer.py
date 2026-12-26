"""生成 Fectxd 格式的 driver.xml，并调用 Windows 上的 Adobe 官方 HDBox 安装器。

事实依据：
1. driver.xml 模板来自 Fectxd/Adobe-Package-Downloader。
2. macOS 原版 ayyybe/ccdl.command 使用命令：
   /Library/Application Support/Adobe/Adobe Desktop Common/HDBox/Setup --install=1 --driverXML=<path>
3. Adobe 官方文档列出 Windows 对应组件位置：
   C:\\Program Files (x86)\\Common Files\\Adobe\\Adobe Desktop Common\\HDBox\\Setup.exe
   本机该 Setup.exe 二进制中确实含有 UTF-16LE 字符串 'driverXML' 与
   "Invalid driverXML '%s' parameter specified. Please check the path is valid..."。
4. Windows 上 --install=1 --driverXML=<path> 的完整写法是依据上述 2、3 对应推断，
   Adobe 官方文档未逐字给出该命令行，本工具保留 command 返回以便手动核对。
"""

from __future__ import annotations

import ctypes
import os
import sys
from pathlib import Path
from typing import Any
from xml.sax.saxutils import escape

DEFAULT_SETUP_CANDIDATES = [
    r'C:\Program Files (x86)\Common Files\Adobe\Adobe Desktop Common\HDBox\Setup.exe',
    r'C:\Program Files\Common Files\Adobe\Adobe Desktop Common\HDBox\Setup.exe',
]


def build_driver_xml(
    display_name: str,
    sap_code: str,
    version: str,
    platform: str,
    language: str,
    dependencies: list[dict[str, str]],
    install_dir: str = r'C:\Program Files\Adobe',
) -> str:
    """按 Fectxd 模板生成 driver.xml。"""
    lines = []
    for dep in dependencies:
        lines.append(
            '            <Dependency>\n'
            f"                <SAPCode>{escape(dep['sapCode'])}</SAPCode>\n"
            f"                <BaseVersion>{escape(dep['version'])}</BaseVersion>\n"
            f"                <EsdDirectory>./{escape(dep['sapCode'])}</EsdDirectory>\n"
            '            </Dependency>'
        )
    dependencies_xml = '\n'.join(lines)
    return (
        '<DriverInfo>\n'
        '    <ProductInfo>\n'
        f'        <Name>Adobe {escape(display_name)}</Name>\n'
        f'        <SAPCode>{escape(sap_code)}</SAPCode>\n'
        f'        <CodexVersion>{escape(version)}</CodexVersion>\n'
        f'        <Platform>{escape(platform)}</Platform>\n'
        f'        <EsdDirectory>./{escape(sap_code)}</EsdDirectory>\n'
        '        <Dependencies>\n'
        f'{dependencies_xml}\n'
        '        </Dependencies>\n'
        '    </ProductInfo>\n'
        '    <RequestInfo>\n'
        f'        <InstallDir>{escape(install_dir)}</InstallDir>\n'
        f'        <InstallLanguage>{escape(language)}</InstallLanguage>\n'
        '    </RequestInfo>\n'
        '</DriverInfo>\n'
    )


def write_driver_xml(
    install_folder: Path,
    display_name: str,
    sap_code: str,
    version: str,
    platform: str,
    language: str,
    dependencies: list[dict[str, str]],
    install_dir: str = r'C:\Program Files\Adobe',
) -> Path:
    """把 driver.xml 写入下载包根目录。"""
    install_folder.mkdir(parents=True, exist_ok=True)
    driver_path = install_folder / 'driver.xml'
    driver_path.write_text(
        build_driver_xml(
            display_name, sap_code, version, platform, language, dependencies, install_dir
        ),
        encoding='utf-8',
    )
    return driver_path


def find_setup_exe(explicit: str | None = None) -> str | None:
    """定位 Windows 上的 Adobe HDBox Setup.exe。"""
    if explicit:
        candidate = Path(explicit)
        return str(candidate) if candidate.is_file() else None
    for candidate in DEFAULT_SETUP_CANDIDATES:
        if os.path.isfile(candidate):
            return candidate
    return None


def install_command(setup_exe: str, driver_xml: Path) -> str:
    """生成等价的命令行字符串，便于手动执行或排错。"""
    return f'"{setup_exe}" --install=1 --driverXML="{driver_xml}"'


def launch_installer(
    setup_exe: str,
    driver_xml: Path,
    as_admin: bool = True,
) -> tuple[bool, str]:
    """启动 Adobe 官方安装器。

    返回 (是否成功发起, 说明/命令)。管理员权限通过 ShellExecuteW('runas') 请求，
    会触发 Windows UAC 提示；用户批准后安装器才开始运行。
    """
    cmd = install_command(setup_exe, driver_xml)
    workdir = str(Path(setup_exe).parent)
    args = f'--install=1 --driverXML="{driver_xml}"'
    if os.name != 'nt':
        return False, f'仅支持 Windows 安装器。手动命令：{cmd}'
    if as_admin:
        rc = ctypes.windll.shell32.ShellExecuteW(None, 'runas', setup_exe, args, workdir, 1)
        if int(rc) > 32:
            return True, f'已请求管理员权限并启动安装器：{cmd}'
        return False, f'启动失败（ShellExecuteW 返回 {rc}），可手动以管理员身份运行：{cmd}'
    import subprocess
    try:
        subprocess.Popen(cmd, cwd=workdir, shell=True)
        return True, f'已启动安装器：{cmd}'
    except OSError as exc:
        return False, f'启动失败：{exc}；可手动运行：{cmd}'
