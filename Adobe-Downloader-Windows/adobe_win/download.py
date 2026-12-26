"""Adobe CDN 包下载器：断点续传、并发、重试与完整性检查。"""

from __future__ import annotations

import os
import ssl
import threading
import time
import urllib.error
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path
from typing import Any, Callable

from .api import ADOBE_REQ_HEADERS


class DownloadCancelled(Exception):
    """用户主动取消下载任务。"""


class DownloadError(Exception):
    """下载失败。"""


def download_file(
    url: str,
    path: Path,
    expected_size: int = 0,
    headers: dict[str, str] | None = None,
    retries: int = 4,
    chunk_size: int = 256 * 1024,
    insecure: bool = False,
    progress: Callable[[int, int], None] | None = None,
    cancel: Callable[[], bool] | None = None,
) -> str:
    """下载单个文件，返回 'cached'（已完整）或 'downloaded'（本次下载完成）。"""
    path.parent.mkdir(parents=True, exist_ok=True)
    local_size = path.stat().st_size if path.exists() else 0

    # 已有文件且大小一致且是有效 zip，直接复用
    if expected_size and local_size == expected_size and zipfile.is_zipfile(path):
        if progress:
            progress(local_size, expected_size)
        return 'cached'

    base_headers = dict(headers or ADOBE_REQ_HEADERS)
    ctx = ssl._create_unverified_context() if insecure else None
    last_error: Exception | None = None

    for attempt in range(1, retries + 1):
        if cancel and cancel():
            raise DownloadCancelled()
        try:
            req_headers = dict(base_headers)
            resume_from = local_size if local_size > 0 else 0
            if resume_from > 0:
                req_headers['Range'] = f'bytes={resume_from}-'
            req = urllib.request.Request(url, headers=req_headers)
            with urllib.request.urlopen(req, timeout=180, context=ctx) as resp:
                status = resp.status
                if status == 416:
                    # 服务端判定 Range 无法满足，通常说明文件已下载完整
                    if expected_size and local_size == expected_size and zipfile.is_zipfile(path):
                        if progress:
                            progress(local_size, expected_size)
                        return 'cached'
                    path.unlink(missing_ok=True)
                    local_size = 0
                    continue
                if status not in (200, 206):
                    raise DownloadError(f'HTTP {status}: {url}')

                append = status == 206 and local_size > 0
                if not append:
                    resume_from = 0
                content_length = int(resp.headers.get('Content-Length') or 0)
                total = max(content_length + resume_from, expected_size)
                written = resume_from

                with open(path, 'ab' if append else 'wb') as f:
                    while True:
                        if cancel and cancel():
                            raise DownloadCancelled()
                        block = resp.read(chunk_size)
                        if not block:
                            break
                        f.write(block)
                        written += len(block)
                        if progress:
                            progress(written, total)
                    f.flush()
                    os.fsync(f.fileno())

                if expected_size and written != expected_size:
                    raise DownloadError(f'文件大小不符：期望 {expected_size}，实际 {written}：{path.name}')
                if path.suffix.lower() == '.zip' and not zipfile.is_zipfile(path):
                    raise DownloadError(f'ZIP 结构损坏：{path.name}')
                return 'downloaded'

        except DownloadCancelled:
            raise
        except (urllib.error.HTTPError, urllib.error.URLError, OSError, DownloadError) as exc:
            last_error = exc
            local_size = path.stat().st_size if path.exists() else 0
            if attempt < retries:
                time.sleep(min(2 * attempt, 6))
            else:
                break

    raise DownloadError(f'下载失败（已重试 {retries} 次）：{url}；原因：{last_error}')


def download_packages(
    packages: list[dict[str, Any]],
    dest_dir: Path,
    jobs: int = 4,
    insecure: bool = False,
    progress: Callable[[str, int, int, int, int], None] | None = None,
    cancel: Callable[[], bool] | None = None,
) -> dict[str, Any]:
    """并发下载包集合。

    progress 回调参数：(阶段消息, 已完成字节, 总字节, 已完成文件数, 总文件数)
    """
    dest_dir.mkdir(parents=True, exist_ok=True)
    total_files = len(packages)
    total_bytes = sum(int(p.get('size') or 0) for p in packages) or 1
    per_file: dict[str, int] = {}
    for p in packages:
        per_file[p['name']] = int(p.get('size') or 0)

    lock = threading.Lock()
    done_bytes = 0
    done_files = 0
    cached_count = 0
    results: list[str] = []

    # 按 +1 字节初始化，避免总字节为 0 时除零
    total_progress = max(total_bytes, 1)

    def run_one(pkg: dict[str, Any]) -> str:
        nonlocal done_bytes, done_files, cached_count
        name = pkg['name']
        path = dest_dir / name
        expected = int(pkg.get('size') or 0)
        last_written = 0
        last_report = 0.0

        def one_progress(now: int, total: int) -> None:
            nonlocal last_written, last_report, done_bytes
            # 节流回调，避免频繁刷新界面
            if time.time() - last_report < 0.15 and now < total:
                return
            last_report = time.time()
            with lock:
                delta = max(0, now - last_written)
                last_written = max(last_written, now)
                done_bytes += delta
                if progress:
                    progress(f'下载 {name}', min(done_bytes, total_progress), total_progress, done_files, total_files)

        status = download_file(
            pkg['url'],
            path,
            expected_size=expected,
            insecure=insecure,
            progress=one_progress,
            cancel=cancel,
        )
        with lock:
            # 用实际文件大小补齐最后一个 reporting 窗口的差值
            actual = path.stat().st_size if path.exists() else expected
            done_bytes += max(0, actual - last_written)
            per_file[name] = actual
            done_files += 1
            if status == 'cached':
                cached_count += 1
            results.append(name)
            if progress:
                progress(
                    f'完成 {name}（{status}）',
                    min(done_bytes, total_progress),
                    total_progress,
                    done_files,
                    total_files,
                )
        return status

    with ThreadPoolExecutor(max_workers=max(1, jobs)) as pool:
        futures = [pool.submit(run_one, pkg) for pkg in packages]
        for fut in as_completed(futures):
            fut.result()

    return {
        'files': results,
        'count': len(results),
        'cached': cached_count,
        'total_bytes': sum(per_file.values()),
    }
