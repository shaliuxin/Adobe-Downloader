"""命令行入口：参数与 Fectxd/Adobe-Package-Downloader 保持兼容并做 Windows 扩展。"""

from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

from .api import FALLBACK_LANGUAGES, PLATFORMS, fetch_catalog_xml, parse_catalog_xml
from .core import DownloadTask


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog='adobe_downloader_win.py',
        description='Windows 版 Adobe Downloader：自由选择并下载/安装 Adobe Windows 官方软件包',
    )
    # 以下五个参数名与 Fectxd/Adobe-Package-Downloader 一致
    parser.add_argument('-p', '--platform', choices=PLATFORMS, default='win64',
                        help='目标平台：win64（默认）或 winarm64')
    parser.add_argument('-s', '--sapCode', help='产品 SAP 代码，例如 PHSP')
    parser.add_argument('-v', '--version', help='产品版本，例如 28.1')
    parser.add_argument('-l', '--installLanguage', help='安装语言代码，例如 zh_CN')
    parser.add_argument('-d', '--destination', help='下载文件保存目录')

    parser.add_argument('--install-dir', default=r'C:\Program Files\Adobe',
                        help='写入 driver.xml 的 InstallDir（默认 C:\\Program Files\\Adobe）')
    parser.add_argument('--install', nargs='?', const='__preset__', default=None,
                        help='安装：不传值且带 -s 时安装该产品；不传值且无 -s 时按预设清单批量安装；'
                             '也可传逗号分隔清单如 PHSP,ILST#30.0')
    parser.add_argument('--installer', help='显式指定 Setup.exe 路径')
    parser.add_argument('--preset', help='自定义预设清单 JSON 路径（默认 presets/default.json）')
    parser.add_argument('--download-only', action='store_true', help='批量模式只下载并生成 driver.xml，不发起安装器')
    parser.add_argument('--uninstall', nargs='?', const='__selected__', default=None,
                        help='卸载：传清单如 PHSP#28.0,ILST#30.0；'
                             '不传值时配合 -s/-v 卸载指定产品，或配合 --all-products 卸载全部')
    parser.add_argument('--all-products', action='store_true', help='配合 --uninstall 卸载全部 Creative Cloud 应用（含桌面版）')
    parser.add_argument('--uninstaller', help='显式指定 Adobe 官方卸载工具 AdobeUninstaller.exe 路径')
    parser.add_argument('--fallback-uninstaller', action='store_true',
                        help='使用 Adobe 社区流传的 Set-up.exe 卸载命令（非官方文档，未验证）')
    parser.add_argument('--uninstall-env', action='store_true', help='卸载本工具创建的快捷方式与本地配置')
    parser.add_argument('--yes', action='store_true', help='跳过环境卸载的交互确认')
    parser.add_argument('-j', '--jobs', type=int, default=4, help='并发下载线程数（默认 4）')
    parser.add_argument('--insecure', action='store_true', help='跳过 SSL 证书校验（仅排错用）')
    parser.add_argument('--refresh', action='store_true', help='强制刷新本地产品目录缓存')
    parser.add_argument('--list', action='store_true', help='列出可用产品（配合 -s 列出该产品的版本）')
    parser.add_argument('--show-components', action='store_true', help='列表中同时显示 sti 依赖组件')
    parser.add_argument('--cli', action='store_true', help='强制使用命令行交互模式，不启动图形界面')
    parser.add_argument('--gui', action='store_true', help='启动本地图形界面（浏览器界面）')
    parser.add_argument('--port', type=int, default=8765, help='图形界面本地端口（默认 8765）')
    return parser


def print_catalog(platform: str, sap: str | None, show_components: bool,
                  insecure: bool, refresh: bool) -> None:
    xml_bytes = fetch_catalog_xml(platform, refresh=refresh, insecure=insecure,
                                  progress=lambda m: print(m, file=sys.stderr))
    products, cdn = parse_catalog_xml(xml_bytes, platform)
    print(f'平台：{platform}；CDN：{cdn}')
    if sap:
        prod = products.get(sap)
        if not prod:
            print(f'未找到 SAP 代码：{sap}')
            return
        print(f'{prod["displayName"]} [{sap}] 的版本：')
        for ver in sorted(prod['versions'], reverse=True):
            info = prod['versions'][ver]
            flag = '（已禁用）' if info['disabled'] else ''
            print(f'  {ver:<12} buildGuid={info["buildGuid"]} 依赖={len(info["dependencies"])} {flag}')
        return
    count = 0
    for sap_code, prod in sorted(products.items()):
        if not show_components and prod['channel'] != 'ccm':
            continue
        versions = sorted(prod['versions'], reverse=True)
        latest = versions[0] if versions else '-'
        print(f'[{sap_code:<10}] {prod["displayName"]:<40} 最新版本 {latest:<12} 渠道 {prod["channel"]}')
        count += 1
    print(f'\n共 {count} 个条目。使用 -s <SAP> 查看版本；--show-components 可显示 sti 依赖组件。')


def interactive_select(products: dict, args: argparse.Namespace) -> tuple[str, str, str, str]:
    """当参数不全时按 Fectxd 风格逐步交互询问。"""
    sap = args.sapCode
    if not sap or sap not in products:
        print('\n请选择产品（输入 SAP 代码）：')
        for code, prod in sorted(products.items()):
            if not args.show_components and prod['channel'] != 'ccm':
                continue
            print(f'  [{code}] {prod["displayName"]}')
        while True:
            val = input('\nSAP Code: ').strip()
            if val in products:
                sap = val
                break
            print('无效 SAP 代码，请从上方列表中选择。')

    prod = products[sap]
    versions = prod['versions']
    version = args.version
    if not version or version not in versions:
        print(f'\n{prod["displayName"]} 可用版本（最新在前，最多显示 30 个）：')
        for ver in sorted(versions, reverse=True)[:30]:
            print(f'  {ver}')
        while True:
            val = input('\nVersion: ').strip()
            if val in versions:
                version = val
                break
            print('无效版本，请从上方列表中选择。')

    language = args.installLanguage
    if not language:
        print(f'\n语言代码可用范围示例：{", ".join(FALLBACK_LANGUAGES)}')
        language = input('InstallLanguage（直接回车使用 zh_CN）：').strip() or 'zh_CN'

    dest = args.destination
    if not dest:
        dest = input('下载目录（例如 D:\\AdobePackages）：').strip()
        if not dest:
            raise ValueError('必须指定下载目录')
    return sap, version, language, dest


def _log(msg: str) -> None:
    print(msg, flush=True)


def _progress(info: dict) -> None:
    if info['stage'] == 'done' or info['message'].startswith('完成 '):
        print(
            f'{info["message"]} | {info["done"] / max(info["total"], 1) * 100:.1f}% '
            f'| 文件 {info["filesDone"]}/{info["filesTotal"]}',
            flush=True,
        )


def handle_uninstall(args: argparse.Namespace) -> int:
    """处理 --uninstall / --all-products / --fallback-uninstaller。"""
    from .batch import resolve_version
    from .uninstaller import (
        ADOBE_UNINSTALL_HELP,
        build_fallback_uninstall_command,
        build_uninstall_args,
        find_adobe_uninstaller,
        launch_uninstall,
    )

    xml_bytes = fetch_catalog_xml(args.platform, refresh=args.refresh, insecure=args.insecure,
                                  progress=lambda m: print(m, file=sys.stderr))
    products, _ = parse_catalog_xml(xml_bytes, args.platform)

    if args.fallback_uninstaller:
        sap = (args.sapCode or '').upper()
        ver = args.version
        if not sap or not ver:
            print('回退卸载需要 -s <SAP> 与 -v <版本>。')
            return 2
        setup, cmd = build_fallback_uninstall_command(sap, ver, platform=args.platform,
                                                      setup_exe=args.installer)
        print('注意：该命令来自 Adobe 社区回答，Adobe 官方文档未收录，未验证其可用性。')
        print('等价命令：', cmd)
        ok, msg = launch_uninstall(setup, ['--silent=1', f'--uninstall=1', f'--sapCode={sap}',
                                           f'--productPlatform={args.platform}', f'--codexVersion={ver}'])
        print(msg)
        return 0 if ok else 2

    uninstaller = find_adobe_uninstaller(args.uninstaller)
    if not uninstaller:
        print('未找到 Adobe 官方卸载工具 AdobeUninstaller.exe。')
        print('请从 Adobe Admin Console（Packages > Tools）下载该工具，放到项目 tools/ 目录，或用 --uninstaller 指定路径。')
        print('官方说明：', ADOBE_UNINSTALL_HELP)
        print('官方命令示例：AdobeUninstaller.exe --list --format=XML')
        print('             AdobeUninstaller.exe --products=PHSP#28.0,ILST#30.0')
        print('             AdobeUninstaller.exe --all')
        return 2

    if args.all_products:
        flags = ['--all']
    else:
        specs = []
        if args.uninstall and args.uninstall != '__selected__':
            from .batch import parse_product_specs
            specs = parse_product_specs(args.uninstall)
        elif args.sapCode:
            sap = args.sapCode.upper()
            ver = args.version or resolve_version(products, sap, 'latest')
            base = products[sap]['versions'][ver]['baseVersion'] or ver
            specs = [(sap, base)]
        if not specs:
            print('请提供 --uninstall <SAP#基础版本,...>、-s <SAP>，或使用 --all-products。')
            return 2
        flags = build_uninstall_args([f'{s}#{v}' for s, v in specs], skip_not_installed=True)
    ok, msg = launch_uninstall(uninstaller, flags)
    print(msg)
    return 0 if ok else 2


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    if args.gui or (argv is None and len(sys.argv) == 1 and not args.cli):
        from .server import run_gui
        run_gui(port=args.port)
        return 0

    if args.list:
        print_catalog(args.platform, args.sapCode, args.show_components, args.insecure, args.refresh)
        return 0

    if args.uninstall_env:
        from .env_setup import uninstall_env
        ok, msg = uninstall_env(yes=args.yes)
        print(msg)
        if not ok:
            return 2
        if not (args.uninstall or args.all_products):
            return 0

    if args.uninstall is not None or args.all_products:
        return handle_uninstall(args)

    batch_requested = args.install is not None and (args.install != '__preset__' or not args.sapCode)
    if batch_requested:
        from .batch import parse_product_specs, run_batch
        specs = parse_product_specs(args.install) if args.install != '__preset__' else None
        summary = run_batch(
            preset_path=args.preset,
            specs=specs,
            platform=args.platform,
            language=args.installLanguage,
            destination=args.destination,
            install_dir=args.install_dir,
            install=not args.download_only,
            setup_exe=args.installer,
            jobs=args.jobs,
            insecure=args.insecure,
            refresh_catalog=args.refresh,
            log=_log,
            progress=_progress,
        )
        print('\n批量处理完成：成功', len(summary['succeeded']), '项，失败', len(summary['failed']), '项')
        for item in summary['failed']:
            print('  失败：', item['sapCode'], item['version'], item['error'])
        return 0 if not summary['failed'] else 1

    xml_bytes = fetch_catalog_xml(args.platform, refresh=args.refresh, insecure=args.insecure,
                                  progress=lambda m: print(m, file=sys.stderr))
    products, _ = parse_catalog_xml(xml_bytes, args.platform)
    sap, version, language, dest = interactive_select(products, args)

    task = DownloadTask(
        sap_code=sap,
        version=version,
        language=language,
        platform=args.platform,
        destination=dest,
        install_dir=args.install_dir,
        install=bool(args.install),
        setup_exe=args.installer,
        jobs=args.jobs,
        insecure=args.insecure,
        refresh_catalog=False,
        log=_log,
        progress=_progress,
    )
    result = task.run()
    print('\n下载目录：', result['installFolder'])
    print('driver.xml：', result['driverXml'])
    if result['installMessage']:
        print('安装器：', result['installMessage'])
    return 0
