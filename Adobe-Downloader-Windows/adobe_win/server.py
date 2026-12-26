"""本地图形界面服务：只监听 127.0.0.1，前端为纯静态 HTML/JS。"""

from __future__ import annotations

import json
import mimetypes
import os
import threading
import time
import urllib.parse
import uuid
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

from .api import (
    FALLBACK_LANGUAGES,
    PLATFORMS,
    application_json_cached,
    fetch_catalog_xml,
    parse_catalog_xml,
    resolve_dependencies,
    supported_languages,
)
from .core import DownloadTask, TaskCancelled
from .installer import DEFAULT_SETUP_CANDIDATES, find_setup_exe

WEB_DIR = Path(__file__).parent / 'web'
TASKS: dict[str, dict[str, Any]] = {}
TASKS_LOCK = threading.Lock()


def _catalog(platform: str, refresh: bool = False) -> tuple[dict[str, Any], str]:
    xml_bytes = fetch_catalog_xml(platform, refresh=refresh)
    return parse_catalog_xml(xml_bytes, platform)


def _task_snapshot(task_id: str) -> dict[str, Any]:
    with TASKS_LOCK:
        t = dict(TASKS[task_id])
        t.pop('cancel_event', None)
        t['logs'] = list(TASKS[task_id]['logs'][-120:])
        return t


def _start_task(payload: dict[str, Any]) -> str:
    task_id = uuid.uuid4().hex[:10]
    cancel_event = threading.Event()
    state: dict[str, Any] = {
        'id': task_id,
        'status': 'running',
        'sapCode': payload.get('sapCode'),
        'version': payload.get('version'),
        'language': payload.get('language'),
        'platform': payload.get('platform', 'win64'),
        'destination': payload.get('destination'),
        'progress': 0.0,
        'message': '准备中…',
        'filesDone': 0,
        'filesTotal': 0,
        'logs': [],
        'result': {},
        'error': '',
        'cancel_event': cancel_event,
    }
    with TASKS_LOCK:
        TASKS[task_id] = state

    def log(msg: str) -> None:
        with TASKS_LOCK:
            state['logs'].append(msg)
            state['message'] = msg

    def progress(info: dict[str, Any]) -> None:
        total = max(int(info.get('total') or 0), 1)
        done = int(info.get('done') or 0)
        with TASKS_LOCK:
            state['progress'] = round(min(100.0, done / total * 100.0), 1)
            state['filesDone'] = int(info.get('filesDone') or 0)
            state['filesTotal'] = int(info.get('filesTotal') or 0)
            if info.get('message'):
                state['message'] = info['message']

    def worker() -> None:
        try:
            task = DownloadTask(
                sap_code=payload['sapCode'],
                version=payload['version'],
                language=payload.get('language') or 'zh_CN',
                platform=payload.get('platform') or 'win64',
                destination=payload.get('destination') or r'D:\AdobePackages',
                install_dir=payload.get('installDir') or r'C:\Program Files\Adobe',
                install=bool(payload.get('install')),
                setup_exe=payload.get('setupExe') or None,
                jobs=int(payload.get('jobs') or 4),
                insecure=bool(payload.get('insecure')),
                refresh_catalog=bool(payload.get('refreshCatalog')),
                log=log,
                progress=progress,
                cancel_event=cancel_event,
            )
            result = task.run()
            with TASKS_LOCK:
                state['result'] = result
                state['status'] = 'done'
                state['progress'] = 100.0
                state['message'] = '任务完成'
        except TaskCancelled:
            with TASKS_LOCK:
                state['status'] = 'cancelled'
                state['message'] = '任务已取消'
        except Exception as exc:  # noqa: BLE001 - 需要在界面中显示所有异常
            with TASKS_LOCK:
                state['status'] = 'error'
                state['error'] = f'{type(exc).__name__}: {exc}'
                state['message'] = state['error']
                state['logs'].append(state['error'])

    threading.Thread(target=worker, daemon=True).start()
    return task_id


class Handler(BaseHTTPRequestHandler):
    server_version = 'AdobeDownloaderWin/1.0'

    def log_message(self, fmt: str, *args: Any) -> None:
        # 只把非静态资源请求写到控制台，减少刷屏
        if '/api/' in self.path:
            print(f'[{time.strftime("%H:%M:%S")}] {fmt % args}', flush=True)

    def _send(self, status: int, body: bytes, content_type: str) -> None:
        self.send_response(status)
        self.send_header('Content-Type', content_type)
        self.send_header('Content-Length', str(len(body)))
        self.send_header('Cache-Control', 'no-store')
        self.end_headers()
        self.wfile.write(body)

    def _json(self, status: int, obj: Any) -> None:
        self._send(status, json.dumps(obj, ensure_ascii=False).encode('utf-8'),
                   'application/json; charset=utf-8')

    def _read_json(self) -> dict[str, Any]:
        length = int(self.headers.get('Content-Length') or 0)
        if length <= 0 or length > 1024 * 1024:
            return {}
        return json.loads(self.rfile.read(length).decode('utf-8'))

    def do_GET(self) -> None:
        parsed = urllib.parse.urlparse(self.path)
        qs = urllib.parse.parse_qs(parsed.query)
        path = parsed.path

        try:
            if path == '/' or path == '/index.html':
                self._send(200, (WEB_DIR / 'index.html').read_bytes(), 'text/html; charset=utf-8')
                return
            if path.startswith('/static/'):
                name = path[len('/static/'):]
                if '/' in name or '\\' in name:
                    self._json(400, {'error': '非法路径'})
                    return
                target = WEB_DIR / name
                if not target.is_file():
                    self._json(404, {'error': '文件不存在'})
                    return
                ctype = mimetypes.guess_type(name)[0] or 'application/octet-stream'
                self._send(200, target.read_bytes(), ctype + '; charset=utf-8')
                return

            if path == '/api/setup':
                setup = find_setup_exe()
                self._json(200, {
                    'setupExe': setup,
                    'candidates': DEFAULT_SETUP_CANDIDATES,
                    'languages': FALLBACK_LANGUAGES,
                })
                return

            if path == '/api/catalog':
                platform = (qs.get('platform', ['win64'])[0] or 'win64')
                if platform not in PLATFORMS:
                    self._json(400, {'error': f'不支持的平台：{platform}'})
                    return
                include_components = qs.get('components', ['0'])[0] == '1'
                refresh = qs.get('refresh', ['0'])[0] == '1'
                sap_filter = qs.get('sap', [''])[0]
                products, cdn = _catalog(platform, refresh=refresh)
                items = []
                for sap, prod in products.items():
                    if not include_components and prod['channel'] != 'ccm':
                        continue
                    if sap_filter and sap_filter != sap:
                        continue
                    versions = [prod['versions'][v] for v in sorted(prod['versions'], reverse=True)]
                    items.append({
                        'sapCode': sap,
                        'displayName': prod['displayName'],
                        'family': prod['family'],
                        'categories': prod['categories'],
                        'icon': prod['icon'],
                        'channel': prod['channel'],
                        'productInfoPage': prod['productInfoPage'],
                        'versions': [
                            {
                                'version': v['version'],
                                'buildGuid': v['buildGuid'],
                                'baseVersion': v['baseVersion'],
                                'productVersion': v['productVersion'],
                                'disabled': v['disabled'],
                                'dependencies': v['dependencies'],
                                'locales': v['locales'],
                            }
                            for v in (versions if sap_filter else versions[:20])
                        ],
                    })
                self._json(200, {'platform': platform, 'cdn': cdn, 'products': items})
                return

            if path == '/api/dependencies':
                platform = qs.get('platform', ['win64'])[0]
                sap = qs.get('sap', [''])[0]
                version = qs.get('version', [''])[0]
                products, _ = _catalog(platform)
                plan = resolve_dependencies(products, sap, version)
                self._json(200, {'plan': plan})
                return

            if path == '/api/languages':
                platform = qs.get('platform', ['win64'])[0]
                sap = qs.get('sap', [''])[0]
                version = qs.get('version', [''])[0]
                products, _ = _catalog(platform)
                prod = products.get(sap, {})
                info = prod.get('versions', {}).get(version)
                if not info:
                    self._json(404, {'error': '版本不存在'})
                    return
                dest = Path(os.environ.get('LOCALAPPDATA') or Path.home()) / 'AdobeDownloaderWin' / 'meta'
                app_json = application_json_cached(info['buildGuid'], dest / f'{sap}_{version}.json')
                self._json(200, {'languages': supported_languages(app_json)})
                return

            if path == '/api/tasks':
                with TASKS_LOCK:
                    ids = list(TASKS.keys())
                self._json(200, {'tasks': [_task_snapshot(tid) for tid in ids][-30:]})
                return

            self._json(404, {'error': '未找到接口'})
        except Exception as exc:  # noqa: BLE001
            self._json(500, {'error': f'{type(exc).__name__}: {exc}'})

    def do_POST(self) -> None:
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        try:
            if path == '/api/tasks':
                payload = self._read_json()
                required = ('sapCode', 'version', 'destination')
                missing = [k for k in required if not payload.get(k)]
                if missing:
                    self._json(400, {'error': f'缺少参数：{", ".join(missing)}'})
                    return
                tid = _start_task(payload)
                self._json(200, {'taskId': tid})
                return

            if path.startswith('/api/tasks/') and path.endswith('/cancel'):
                tid = path.split('/')[3]
                with TASKS_LOCK:
                    ev = TASKS.get(tid, {}).get('cancel_event')
                if ev is None:
                    self._json(404, {'error': '任务不存在'})
                    return
                ev.set()
                self._json(200, {'ok': True})
                return

            if path == '/api/open-folder':
                payload = self._read_json()
                folder = Path(payload.get('path') or '')
                if not folder.is_dir():
                    self._json(404, {'error': '目录不存在'})
                    return
                # 只允许打开用户下载目录或其子目录，防止任意路径触发
                allowed_root = Path(payload.get('root') or '')
                resolved = folder.resolve()
                if allowed_root and not str(resolved).lower().startswith(str(allowed_root.resolve()).lower()):
                    self._json(403, {'error': '目录不在允许的下载根目录下'})
                    return
                os.startfile(str(resolved))  # type: ignore[attr-defined]
                self._json(200, {'ok': True})
                return

            self._json(404, {'error': '未找到接口'})
        except Exception as exc:  # noqa: BLE001
            self._json(500, {'error': f'{type(exc).__name__}: {exc}'})


def run_gui(port: int = 8765, open_browser: bool = True) -> None:
    """启动本地服务并打开浏览器界面。"""
    server = ThreadingHTTPServer(('127.0.0.1', port), Handler)
    url = f'http://127.0.0.1:{port}/'
    print(f'Adobe Downloader (Windows) 已启动：{url}')
    print('按 Ctrl+C 关闭服务。')
    if open_browser:
        threading.Timer(0.6, lambda: webbrowser.open(url)).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()
