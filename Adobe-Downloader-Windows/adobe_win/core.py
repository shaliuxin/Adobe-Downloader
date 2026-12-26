"""下载与安装主流程编排，供命令行与图形界面共用。"""

from __future__ import annotations

import json
import threading
from pathlib import Path
from typing import Any, Callable

from .api import (
    application_json_cached,
    fetch_catalog_xml,
    parse_catalog_xml,
    resolve_dependencies,
    select_packages,
    supported_languages,
)
from .download import download_packages
from .installer import find_setup_exe, launch_installer, write_driver_xml


class TaskCancelled(Exception):
    """任务被用户取消。"""


class DownloadTask:
    """一次完整的“选择 -> 下载 -> 生成 driver.xml -> 可选安装”任务。"""

    def __init__(
        self,
        sap_code: str,
        version: str,
        language: str = 'zh_CN',
        platform: str = 'win64',
        destination: str | Path = r'D:\AdobePackages',
        install_dir: str = r'C:\Program Files\Adobe',
        install: bool = False,
        setup_exe: str | None = None,
        jobs: int = 4,
        insecure: bool = False,
        refresh_catalog: bool = False,
        log: Callable[[str], None] | None = None,
        progress: Callable[[dict[str, Any]], None] | None = None,
        cancel_event: threading.Event | None = None,
    ) -> None:
        self.sap_code = sap_code
        self.version = version
        self.language = language
        self.platform = platform
        self.destination = Path(destination)
        self.install_dir = install_dir
        self.install = install
        self.setup_exe = setup_exe
        self.jobs = jobs
        self.insecure = insecure
        self.refresh_catalog = refresh_catalog
        self.log = log or (lambda msg: None)
        self.progress = progress or (lambda info: None)
        self.cancel_event = cancel_event or threading.Event()
        self.result: dict[str, Any] = {}

    def _check_cancel(self) -> None:
        if self.cancel_event.is_set():
            raise TaskCancelled('任务已取消')

    def run(self) -> dict[str, Any]:
        """执行任务并返回结果字典。"""
        xml_bytes = fetch_catalog_xml(
            self.platform,
            refresh=self.refresh_catalog,
            insecure=self.insecure,
            progress=self.log,
        )
        self._check_cancel()
        products, cdn = parse_catalog_xml(xml_bytes, self.platform)
        prod = products.get(self.sap_code)
        if not prod:
            raise ValueError(f'产品目录中未找到 SAP 代码：{self.sap_code}')
        ver_info = prod['versions'].get(self.version)
        if not ver_info:
            available = ', '.join(sorted(prod['versions'], reverse=True)[:10])
            raise ValueError(f'{self.sap_code} 没有版本 {self.version}；可用版本示例：{available}')

        # 依赖清单（含主产品本身）
        plan = resolve_dependencies(products, self.sap_code, self.version)
        if not plan:
            raise ValueError(f'无法解析 {self.sap_code} {self.version} 的 buildGuid')
        self.log(f'共需处理 {len(plan)} 个产品/组件（含主产品与依赖）')

        install_folder = self.destination / f'{self.sap_code}_{self.version}_{self.language}'
        install_folder.mkdir(parents=True, exist_ok=True)

        total_packages = 0
        total_bytes = 0
        for idx, item in enumerate(plan, start=1):
            self._check_cancel()
            sap, ver, guid = item['sapCode'], item['version'], item['buildGuid']
            product_dir = install_folder / sap
            self.log(f'[{idx}/{len(plan)}] {sap} {ver}：读取 application.json')
            app_json_path = product_dir / 'application.json'
            app_json = application_json_cached(
                guid,
                app_json_path,
                insecure=self.insecure,
                progress=self.log,
            )
            langs = supported_languages(app_json)
            lang = self.language if self.language in langs else 'en_US'
            if lang != self.language:
                self.log(f'[{sap}] {self.language} 不在支持列表中，回退到 en_US')
            packages = select_packages(app_json, lang, cdn_fallback=cdn)
            self.log(f'[{sap} {ver}] 选中 {len(packages)} 个安装包')
            total_packages += len(packages)
            total_bytes += sum(int(p.get('size') or 0) for p in packages)

            def on_progress(msg: str, done: int, total: int, files_done: int, files_total: int,
                            _sap: str = sap) -> None:
                self.progress({
                    'stage': 'download',
                    'message': f'[{_sap}] {msg}',
                    'done': done,
                    'total': total,
                    'filesDone': files_done,
                    'filesTotal': files_total,
                })

            download_packages(
                packages,
                product_dir,
                jobs=self.jobs,
                insecure=self.insecure,
                progress=on_progress,
                cancel=self.cancel_event.is_set,
            )

        self._check_cancel()
        # driver.xml 中的 Dependencies 列出全部依赖组件（不含主产品）
        deps = [{'sapCode': item['sapCode'], 'version': item['version']} for item in plan[1:]]
        driver_path = write_driver_xml(
            install_folder,
            display_name=prod['displayName'],
            sap_code=self.sap_code,
            version=self.version,
            platform=self.platform,
            language=self.language,
            dependencies=deps,
            install_dir=self.install_dir,
        )
        self.log(f'已生成安装描述文件：{driver_path}')

        install_message = ''
        if self.install:
            setup = find_setup_exe(self.setup_exe)
            if not setup:
                install_message = (
                    '未找到 Adobe 官方 HDBox Setup.exe；下载已完成，请以管理员身份手动运行：'
                    f'"{driver_path}" 对应的 Setup.exe --install=1 --driverXML="{driver_path}"'
                )
                self.log(install_message)
            else:
                ok, msg = launch_installer(setup, driver_path, as_admin=True)
                install_message = msg
                self.log(('安装器已发起。' if ok else '安装器启动未成功。') + msg)

        self.result = {
            'installFolder': str(install_folder),
            'driverXml': str(driver_path),
            'componentCount': len(plan),
            'packageCount': total_packages,
            'totalBytes': total_bytes,
            'installMessage': install_message,
        }
        self.progress({
            'stage': 'done',
            'message': f'完成：{install_folder}',
            'done': total_bytes,
            'total': total_bytes,
            'filesDone': total_packages,
            'filesTotal': total_packages,
        })
        return self.result
