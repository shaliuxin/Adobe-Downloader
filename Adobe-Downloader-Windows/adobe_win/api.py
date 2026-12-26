"""Adobe 官方产品目录与包描述接口封装。

接口与请求头沿用 Fectxd/Adobe-Package-Downloader 的实现：
- https://github.com/Fectxd/Adobe-Package-Downloader/blob/main/Adobe-Package-Downloader.py
- 原始思路来自 ayyybe/ccdl.command：
  https://gist.github.com/ayyybe/a5f01c6f40020f9a7bc4939beeb2df1d
"""

from __future__ import annotations

import gzip
import json
import os
import ssl
import time
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any, Callable

# Fectxd 脚本使用的 Adobe 请求头
ADOBE_REQ_HEADERS = {
    'X-Adobe-App-Id': 'accc-hdcore-desktop',
    'User-Agent': 'Adobe Application Manager 2.0',
    'X-Api-Key': 'CC_HD_ESD_1_0',
}

PRODUCTS_URL = (
    'https://cdn-ffc.oobesaas.adobe.com/core/v5/products/all'
    '?_type=xml&channel=ccm,sti&platform={platform}&productType=Desktop'
)
APPLICATION_JSON_URL = 'https://cdn-ffc.oobesaas.adobe.com/core/v3/applications'

PLATFORMS = ('win64', 'winarm64')

# Fectxd 脚本给出的语言代码表，作为界面默认值；实际可用语言以 application.json 为准
FALLBACK_LANGUAGES = [
    'en_US', 'en_GB', 'en_IL', 'en_AE', 'es_ES', 'es_MX', 'pt_BR',
    'fr_FR', 'fr_CA', 'fr_MA', 'it_IT', 'de_DE', 'nl_NL', 'ru_RU',
    'uk_UA', 'zh_TW', 'zh_CN', 'ja_JP', 'ko_KR', 'pl_PL', 'hu_HU',
    'cs_CZ', 'tr_TR', 'sv_SE', 'nb_NO', 'fi_FI', 'da_DK',
]


def cache_dir() -> Path:
    """返回本工具的用户级缓存目录。"""
    base = os.environ.get('LOCALAPPDATA') or str(Path.home())
    path = Path(base) / 'AdobeDownloaderWin' / 'cache'
    path.mkdir(parents=True, exist_ok=True)
    return path


def http_get(
    url: str,
    headers: dict[str, str] | None = None,
    timeout: float = 120.0,
    insecure: bool = False,
) -> bytes:
    """发送 GET 请求并返回原始字节；只使用 Python 标准库，支持系统代理。"""
    req = urllib.request.Request(url, headers=headers or ADOBE_REQ_HEADERS)
    ctx = ssl._create_unverified_context() if insecure else None
    with urllib.request.urlopen(req, timeout=timeout, context=ctx) as resp:
        data = resp.read()
        if resp.headers.get('Content-Encoding', '').lower() == 'gzip':
            data = gzip.decompress(data)
        return data


def fetch_catalog_xml(
    platform: str = 'win64',
    refresh: bool = False,
    insecure: bool = False,
    progress: Callable[[str], None] | None = None,
) -> bytes:
    """获取并缓存 v5/products/all 目录 XML（约 9 MB）。"""
    if platform not in PLATFORMS:
        raise ValueError(f'不支持的平台：{platform}，可选值：{", ".join(PLATFORMS)}')
    cache_file = cache_dir() / f'products_{platform}.xml'
    if not refresh and cache_file.exists():
        # 目录缓存 6 小时，避免每次运行都重新传输约 9 MB
        if time.time() - cache_file.stat().st_mtime < 6 * 3600:
            if progress:
                progress(f'使用本地目录缓存：{cache_file}')
            return cache_file.read_bytes()
    url = PRODUCTS_URL.format(platform=platform)
    if progress:
        progress(f'正在获取产品目录：{url}')
    data = http_get(url, timeout=180.0, insecure=insecure)
    cache_file.write_bytes(data)
    return data


def parse_catalog_xml(xml_bytes: bytes, platform: str) -> tuple[dict[str, dict[str, Any]], str]:
    """解析产品目录，返回 (产品字典, CDN 根地址)。

    产品字典的键为 SAP 代码，每个条目包含 display_name、channel、versions 等。
    版本条目包含 build_guid、dependencies、locales 与禁用状态；
    这样既保留 ccm 主应用，也保留 sti 频道中的依赖组件（UAM/UXPW/VC14win64 等），
    便于递归解析依赖的 buildGuid。
    """
    root = ET.fromstring(xml_bytes)
    cdn = ''
    channel_nodes = root.findall('channel')
    for node in channel_nodes:
        secure = node.find('cdn/secure')
        if secure is not None and secure.text:
            cdn = secure.text.strip()
            break

    parent_map = {child: parent for parent in root.iter() for child in parent}
    products: dict[str, dict[str, Any]] = {}

    for channel in channel_nodes:
        channel_name = channel.get('name') or ''
        if channel_name not in ('ccm', 'sti'):
            continue
        for prod in channel.findall('products/product'):
            sap = prod.get('id')
            version = prod.get('version')
            if not sap or not version:
                continue
            display_name = (prod.findtext('displayName') or sap).strip()
            families = [c.text.strip() for c in prod.findall('categories/category') if c.text]
            icon_url = ''
            icon = prod.find('productIcons/icon[@size="96x96"]')
            if icon is not None and icon.text:
                icon_url = icon.text.strip()

            for plat in prod.findall('platforms/platform'):
                if plat.get('id') != platform:
                    continue
                for ls in plat.findall('languageSet'):
                    if ls.get('packageType') != 'hdPackage':
                        continue
                    build_guid = ls.get('buildGuid') or ''
                    if not build_guid:
                        continue
                    availability = ls.find('availability')
                    disabled = False
                    if availability is not None:
                        disabled = (availability.findtext('isVersionDisabled') or '').lower() == 'true'
                    deps = []
                    dep_node = ls.find('dependencies')
                    if dep_node is not None:
                        for d in dep_node.findall('dependency'):
                            dep_sap = d.findtext('sapCode')
                            dep_ver = d.findtext('baseVersion')
                            if dep_sap and dep_ver:
                                deps.append({'sapCode': dep_sap.strip(), 'version': dep_ver.strip()})
                    locales = []
                    locale_node = ls.find('locales')
                    if locale_node is not None:
                        for loc in locale_node.findall('locale'):
                            code = (loc.get('name') or loc.get('id') or (loc.text or '')).strip()
                            if code:
                                locales.append(code.replace('-', '_').lower())

                    entry = products.setdefault(sap, {
                        'sapCode': sap,
                        'displayName': display_name,
                        'family': (prod.findtext('family') or '').strip(),
                        'categories': families,
                        'icon': icon_url,
                        'productInfoPage': (prod.findtext('productInfoPage') or '').strip(),
                        'channel': channel_name,
                        'parentChannel': (
                            parent_map[parent_map[prod]].get('name')
                            if prod in parent_map and parent_map[prod] in parent_map else ''
                        ),
                        'versions': {},
                    })
                    key = (version, build_guid)
                    if key not in entry['versions']:
                        entry['versions'][version] = {
                            'version': version,
                            'buildGuid': build_guid,
                            'baseVersion': ls.get('baseVersion') or '',
                            'productVersion': ls.get('productVersion') or '',
                            'platform': platform,
                            'channel': channel_name,
                            'disabled': disabled,
                            'dependencies': deps,
                            'locales': locales,
                            'installSize': ls.get('installSize') or '',
                        }
                    else:
                        # 同一版本若出现在多个语言组，合并依赖与语言集合
                        existing = entry['versions'][version]
                        for d in deps:
                            if d not in existing['dependencies']:
                                existing['dependencies'].append(d)
                        for loc in locales:
                            if loc not in existing['locales']:
                                existing['locales'].append(loc)

    return products, cdn


def get_application_json(
    build_guid: str,
    insecure: bool = False,
    progress: Callable[[str], None] | None = None,
) -> dict[str, Any]:
    """按 buildGuid 获取 v3/applications 包描述 JSON。"""
    headers = dict(ADOBE_REQ_HEADERS)
    headers['x-adobe-build-guid'] = build_guid
    if progress:
        progress(f'正在读取包描述：{build_guid}')
    return json.loads(http_get(APPLICATION_JSON_URL, headers=headers, timeout=120.0, insecure=insecure).decode('utf-8'))


def application_json_cached(
    build_guid: str,
    cache_path: Path,
    insecure: bool = False,
    refresh: bool = False,
    progress: Callable[[str], None] | None = None,
) -> dict[str, Any]:
    """优先复用下载目录里已有的 application.json，减少重复请求。"""
    if not refresh and cache_path.exists():
        try:
            if progress:
                progress(f'复用已有包描述：{cache_path}')
            return json.loads(cache_path.read_text(encoding='utf-8'))
        except (OSError, ValueError):
            pass
    data = get_application_json(build_guid, insecure=insecure, progress=progress)
    cache_path.parent.mkdir(parents=True, exist_ok=True)
    cache_path.write_text(json.dumps(data, separators=(',', ':')), encoding='utf-8')
    return data


def select_packages(app_json: dict[str, Any], language: str, cdn_fallback: str = '') -> list[dict[str, Any]]:
    """按 Fectxd 的规则筛选 core 包与匹配安装语言的 non-core 包。"""
    cdn = ''
    cdn_obj = app_json.get('Cdn')
    if isinstance(cdn_obj, dict):
        cdn = cdn_obj.get('Secure') or ''
    if not cdn:
        cdn = cdn_fallback
    cdn = cdn.rstrip('/')

    packages = app_json.get('Packages', {}).get('Package', [])
    selected: list[dict[str, Any]] = []
    for pkg in packages:
        pkg_type = pkg.get('Type') or ''
        condition = pkg.get('Condition') or ''
        if pkg_type == 'core':
            pass
        elif condition and language not in condition:
            continue
        path = pkg.get('Path') or ''
        if not path:
            continue
        url = cdn + path
        filename = urllib.parse.unquote(url.split('/')[-1].split('?')[0])
        selected.append({
            'name': filename,
            'url': url,
            'type': pkg_type,
            'size': int(pkg.get('DownloadSize') or 0),
            'hash': pkg.get('packageHashKey') or '',
            'validation_url': pkg.get('ValidationURL') or '',
        })
    return selected


def supported_languages(app_json: dict[str, Any]) -> list[str]:
    """从 application.json 读取真实支持的语言代码。"""
    node = app_json.get('SupportedLanguages', {})
    langs = []
    for item in node.get('Language', []) if isinstance(node, dict) else []:
        loc = (item.get('locale') or '').strip().replace('-', '_')
        if loc and loc not in langs:
            langs.append(loc)
    return langs or list(FALLBACK_LANGUAGES)


def resolve_dependencies(
    products: dict[str, dict[str, Any]],
    sap_code: str,
    version: str,
    max_depth: int = 4,
) -> list[dict[str, str]]:
    """递归解析产品依赖，返回去重后的下载清单（主产品在第一位）。

    Fectxd 原脚本只展开一层依赖；这里做有限深度的递归，尽量避免漏下共享组件。
    """
    ordered: list[dict[str, str]] = []
    seen: set[tuple[str, str]] = set()

    def visit(sap: str, ver: str, depth: int) -> None:
        key = (sap, ver)
        if key in seen or depth > max_depth:
            return
        seen.add(key)
        prod = products.get(sap)
        if not prod:
            return
        ver_info = prod['versions'].get(ver)
        if not ver_info:
            return
        ordered.append({
            'sapCode': sap,
            'version': ver,
            'buildGuid': ver_info['buildGuid'],
            'displayName': prod['displayName'],
        })
        for dep in ver_info['dependencies']:
            visit(dep['sapCode'], dep['version'], depth + 1)

    visit(sap_code, version, 0)
    return ordered
