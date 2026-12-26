"""按预设清单或命令行列表批量下载与安装 Adobe Windows 软件。"""

from __future__ import annotations

import json
import os
import re
import threading
from pathlib import Path
from typing import Any, Callable

from .api import fetch_catalog_xml, parse_catalog_xml
from .core import DownloadTask

DEFAULT_PRESET = Path(__file__).resolve().parent.parent / 'presets' / 'default.json'
DEFAULT_DOWNLOAD_ROOT = Path(os.environ.get('LOCALAPPDATA') or Path.home()) / 'AdobeDownloaderWin' / 'Downloads'


def load_preset(path: str | Path | None = None) -> dict[str, Any]:
    """读取预设清单，默认使用 presets/default.json。"""
    target = Path(path) if path else DEFAULT_PRESET
    if not target.is_file():
        raise FileNotFoundError(f'预设文件不存在：{target}')
    data = json.loads(target.read_text(encoding='utf-8'))
    if not isinstance(data.get('products'), list) or not data['products']:
        raise ValueError(f'预设文件缺少 products 列表：{target}')
    return data


def parse_product_specs(text: str) -> list[tuple[str, str]]:
    """解析逗号分隔的产品列表，支持 PHSP、PHSP#28.1、PHSP@28.1。"""
    result: list[tuple[str, str]] = []
    for raw in text.split(','):
        item = raw.strip()
        if not item:
            continue
        m = re.split(r'[#@]', item, maxsplit=1)
        sap = m[0].strip().upper()
        ver = (m[1].strip() if len(m) > 1 else 'latest')
        if not sap:
            continue
        result.append((sap, ver))
    return result


def version_sort_key(version: str) -> tuple[int, ...]:
    """把 '28.1'、'28.0.1' 等版本转成便于比较的数值元组。"""
    return tuple(int(x) for x in re.findall(r'\d+', version)) or (0,)


def resolve_version(catalog: dict[str, Any], sap: str, requested: str) -> str:
    """把 latest 解析为官方目录中的最高版本；指定版本则校验是否存在。"""
    prod = catalog.get(sap)
    if not prod:
        raise ValueError(f'官方目录中不存在 SAP 代码：{sap}')
    versions = [v for v, info in prod['versions'].items() if not info.get('disabled')]
    if not versions:
        versions = list(prod['versions'])
    if not requested or requested.lower() == 'latest':
        return sorted(versions, key=version_sort_key, reverse=True)[0]
    if requested not in prod['versions']:
        raise ValueError(f'{sap} 没有版本 {requested}；最新版本为 {sorted(versions, key=version_sort_key, reverse=True)[0]}')
    return requested


def run_batch(
    preset_path: str | Path | None = None,
    specs: list[tuple[str, str]] | None = None,
    platform: str = 'win64',
    language: str | None = None,
    destination: str | Path | None = None,
    install_dir: str | None = None,
    install: bool = True,
    setup_exe: str | None = None,
    jobs: int = 4,
    insecure: bool = False,
    refresh_catalog: bool = False,
    log: Callable[[str], None] | None = None,
    progress: Callable[[dict[str, Any]], None] | None = None,
    cancel_event: threading.Event | None = None,
) -> dict[str, Any]:
    """顺序处理多个产品，单个失败不中断其余产品，最后统一汇总。"""
    log = log or (lambda msg: None)
    progress = progress or (lambda info: None)
    cancel_event = cancel_event or threading.Event()
    preset = load_preset(preset_path)
    if specs is None:
        specs = [(p['sapCode'], p.get('version', 'latest')) for p in preset['products']]
    platform = platform or preset.get('platform') or 'win64'
    language = language or preset.get('language') or 'zh_CN'
    destination = Path(destination or preset.get('destination') or DEFAULT_DOWNLOAD_ROOT)
    install_dir = install_dir or preset.get('installDir') or r'C:\Program Files\Adobe'
    destination.mkdir(parents=True, exist_ok=True)

    xml_bytes = fetch_catalog_xml(platform, refresh=refresh_catalog, insecure=insecure, progress=log)
    catalog, _ = parse_catalog_xml(xml_bytes, platform)

    summary: dict[str, Any] = {
        'platform': platform,
        'language': language,
        'destination': str(destination),
        'total': len(specs),
        'succeeded': [],
        'failed': [],
        'details': [],
    }

    for idx, (sap, requested_ver) in enumerate(specs, start=1):
        if cancel_event.is_set():
            log('批量任务已取消')
            break
        prefix = f'[{idx}/{len(specs)}] {sap}'
        try:
            ver = resolve_version(catalog, sap, requested_ver)
            log(f'{prefix} 选定版本 {ver}')
            task = DownloadTask(
                sap_code=sap,
                version=ver,
                language=language,
                platform=platform,
                destination=destination,
                install_dir=install_dir,
                install=install,
                setup_exe=setup_exe,
                jobs=jobs,
                insecure=insecure,
                refresh_catalog=False,
                log=lambda msg, _p=prefix: log(f'{_p} {msg}'),
                progress=lambda info, _p=prefix, _i=idx: progress({
                    **info,
                    'batchIndex': _i,
                    'batchTotal': len(specs),
                    'prefix': _p,
                }),
                cancel_event=cancel_event,
            )
            result = task.run()
            summary['succeeded'].append({'sapCode': sap, 'version': ver})
            summary['details'].append({'sapCode': sap, 'version': ver, 'ok': True, **result})
        except Exception as exc:  # noqa: BLE001 - 批量流程需要逐项记录失败
            log(f'{prefix} 失败：{type(exc).__name__}: {exc}')
            summary['failed'].append({'sapCode': sap, 'version': requested_ver,
                                      'error': f'{type(exc).__name__}: {exc}'})
            summary['details'].append({'sapCode': sap, 'version': requested_ver, 'ok': False,
                                       'error': f'{type(exc).__name__}: {exc}'})
    return summary
