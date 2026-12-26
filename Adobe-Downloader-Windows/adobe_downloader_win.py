#!/usr/bin/env python3
"""Windows 版 Adobe Downloader 主入口。

无参数运行：启动本地图形界面（浏览器打开）。
命令行运行：兼容 Fectxd/Adobe-Package-Downloader 的 -p/-s/-v/-l/-d 参数。
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from adobe_win.cli import main  # noqa: E402

if __name__ == '__main__':
    raise SystemExit(main())
