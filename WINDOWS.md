# Windows 移植（本 fork 新增）

本仓库 fork 自 [X1a0He/Adobe-Downloader](https://github.com/X1a0He/Adobe-Downloader)（上游 `main` 停在 `4e458b8 release: 3.2.0`）。在保留上游 macOS Swift 版本原样的基础上，把「自由选择 Adobe 官方产品、版本、语言并下载/安装」的能力带到了 Windows，包含两套实现：

| 目录 | 实现 | 状态 |
|---|---|---|
| [`Adobe-Downloader-Rust/`](Adobe-Downloader-Rust/README.md) | Rust + egui/eframe 桌面程序（`dist/Adobe-Downloader.exe`，单文件、无黑框） | 推荐使用，完整复刻上游 3.2.0 的页面与功能 |
| [`Adobe-Downloader-Windows/`](Adobe-Downloader-Windows/README.md) | Python 标准库实现（`install_all.bat` 一键环境 + CLI + 本地 Web UI） | 早期实现，保留作备选 |

两版都只从 Adobe 官方接口取目录与安装包，不修改安装包内容，不做破解。

## Rust + egui 版（推荐）

- **直接运行**：双击 `Adobe-Downloader-Rust/dist/Adobe-Downloader.exe`（Windows 10/11 x64，无需 Python 或其它运行库）。
- **启动不会自动下载**：打开后停在首页；点产品卡片「↓ 下载」进入版本选择页，选好版本、安装语言、保存位置后才开始任务。
- **页面**：首页产品网格、版本选择页（筛选/搜索/展开依赖/语言选择/保存位置/「下载」「下载并安装」）、下载管理（进度、暂停/继续/取消、完成/失败状态、清空、确认弹窗）、自定义下载（按 SAP 代码 + 版本 + 语言拉取完整包清单后勾选）、清理工具（扫描 Adobe 缓存/配置/临时目录并移入回收站）、设置（API 版本与平台、下载与安装目录、安装语言、并发数、界面语言、关于）、安装进度（内置安装/卸载进度与日志、内置卸载按钮、官方卸载器命令）。
- **数据目录**：`%LOCALAPPDATA%\AdobeDownloaderWin\`（`settings.json`、`tasks.json`、`cache\`、`crash.log`）。
- **从源码构建**：

  ```bash
  cd Adobe-Downloader-Rust
  cargo build --release --offline     # 产物 target/release/Adobe-Downloader.exe
  ```

- **界面预览**：`Adobe-Downloader-Rust/screenshots/` 收录了首页、版本选择、下载管理、设置四个分区、自定义下载、清理工具、安装进度等成品截图。

## Python 版（早期实现）

- 双击 `Adobe-Downloader-Windows/install_all.bat` 一键装好环境（含 `--install` / `--uninstall` 参数），或 `python setup_env.py --install --with-adobe` 一次装完并批量下载预设软件；`run_gui.bat` 启动本地 Web 界面。
- 仅用 Python 标准库，不需要 `pip install`。

## 关于 API 版本（v4 / v5 / v6）

界面顶栏与设置「通用」里都能切换目录接口版本。2026-12-26 对 win64 目录的实测结论：

- **v6（默认）**：62 款产品、773 条产品×版本记录，Photoshop 18 个版本（27.0–28.1），目录约 12 MB。
- **v5**：与 v6 在构建 GUID、依赖、语言、版本集合上逐条相同，目前等价于 v6。
- **v4**：v6 的超集——68 款产品、2295 条记录，Photoshop 170 个版本（最早 17.0），能列出并下载历史版本；代价是目录约 46 MB、首次拉取约需 40–60 秒。

## 已知限制（与上游的差异）

- 仅支持 Windows；**安装由程序内置安装引擎完成**（`Adobe-Downloader-Rust/src/installer.rs`，UAC 提权子进程，解析 `driver.xml` / `.pimx` 清单、解压 Zip-Lzma2、部署文件、写注册表、建快捷方式并运行附带程序）。新版 Adobe 官方 `HDBox\Setup.exe`（实测 6.10.0.252）会以 `Adobe Setup is not Authorized` 拒绝第三方 `--driverXML` 调用，因此不再调用官方 Setup.exe。
- 内置安装引擎未写入 Windows「应用和功能」卸载登记（ARP）；卸载可用安装进度页的「内置卸载」（解析安装包清单反向清理，需下载目录仍在），不依赖 `AdobeUninstaller.exe`。
- 新版 Adobe 应用（实测 Photoshop 2027 / 28.1）启动需要 **Creative Cloud 桌面版**在运行且已登录有效订阅，否则报「无法完成请求，因为 Photoshop 无法与 Creative Cloud 桌面版通信」。内置引擎只部署文件，不安装 Creative Cloud 桌面版、不处理登录；未检测到 CC 桌面版时安装进度页会显示提示与官方下载链接。
- 官方卸载器 `AdobeUninstaller.exe` 是 Admin Console 企业工具，需自行下载（本机 HDBox 只有 `Uninstaller.exe`，只认 Adobe 安装数据库内登记的产品）。程序另提供「内置卸载」：合成 Zip-Lzma2 测试包已验证安装→卸载能完整清理文件、目录、注册表值/空键、快捷方式与文件夹图标；真实 PHSP 28.1 仅做清单干跑（10974 个文件条目全部匹配），未实际执行整包卸载。
- 下载任务不会跨重启自动续传；重启后任务记录仍在，重新开始可复用已有 `.part` 继续断点续传。

## 许可

上游与本 fork 的代码均按 GPL-3.0 发布，见 [`LICENSE`](LICENSE)。
