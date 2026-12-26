#!/usr/bin/env python3
"""一键安装/卸载本工具运行环境，可选同时批量安装 Adobe Windows 软件。

用法：
  python setup_env.py --install                     # 一键装好工具环境与快捷方式
  python setup_env.py --install --with-adobe        # 环境 + 预设清单里的 Adobe 软件一次装完
  python setup_env.py --install --with-adobe --download-only
  python setup_env.py --uninstall                   # 卸载本工具快捷方式与配置（需确认）
"""

from __future__ import annotations

import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from adobe_win.env_setup import install_env, uninstall_env  # noqa: E402


def main() -> int:
    parser = argparse.ArgumentParser(description='Adobe Downloader (Windows) 一键环境安装与卸载')
    parser.add_argument('--install', action='store_true', help='安装工具运行环境（默认动作）')
    parser.add_argument('--uninstall', action='store_true', help='卸载本工具创建的快捷方式与配置')
    parser.add_argument('--with-adobe', action='store_true', help='环境安装完成后按预设清单批量安装 Adobe 软件')
    parser.add_argument('--preset', help='自定义预设清单 JSON 路径')
    parser.add_argument('--destination', help='批量下载目录')
    parser.add_argument('--language', help='批量安装语言，例如 zh_CN')
    parser.add_argument('--download-only', action='store_true', help='批量模式只下载并生成 driver.xml')
    parser.add_argument('--port', type=int, default=8765, help='图形界面端口（默认 8765）')
    parser.add_argument('--no-gui', action='store_true', help='安装完成后不自动启动图形界面')
    parser.add_argument('--yes', action='store_true', help='卸载时跳过确认')
    args = parser.parse_args()

    if args.uninstall:
        ok, msg = uninstall_env(yes=args.yes)
        print(msg)
        return 0 if ok else 2

    result = install_env(
        yes=args.yes,
        with_adobe=args.with_adobe,
        preset=args.preset,
        destination=args.destination,
        language=args.language,
        download_only=args.download_only,
        port=args.port,
        log=lambda msg: print(msg, flush=True),
    )
    batch = result.get('batch')
    if batch and batch['failed']:
        print('\n环境已就绪，但部分 Adobe 软件处理失败：', len(batch['failed']), '项')
        return 1
    if not args.no_gui:
        print('\n正在启动图形界面…')
        from adobe_win.server import run_gui
        run_gui(port=args.port)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
