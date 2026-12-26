# Adobe Downloader（Windows · Rust + egui 图形界面版）

参考 `https://github.com/X1a0He/Adobe-Downloader` 的图形界面与功能，用 Rust + egui/eframe 重写的 Windows 桌面版。
启动后只加载产品目录，**不会自动下载任何软件**；由用户在界面上自行选择产品、版本、语言后才开始下载。

## 直接使用

- 可执行文件：`dist/Adobe-Downloader.exe`（单文件，图标与版本信息已编入 exe，直接双击即可运行，无需安装 Python 或其它运行库）。
- **双击启动不会弹出终端黑框**：release 构建使用 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`，PE 头子系统为 Windows GUI（2），不是 Console（3）。
- 需要 Windows 10/11 x64，并能访问 Adobe 官方接口与 CDN。
- 数据目录：`%LOCALAPPDATA%\AdobeDownloaderWin\`
  - `settings.json`（设置：API 版本、平台、语言、下载/安装目录、并发数等）
  - `tasks.json`（下载任务记录，重启后可见，不会自动续传）
  - `cache\`（产品目录 XML 缓存 6 小时、`app_*.json` 缓存、产品图标缓存）
  - `crash.log`（若发生 panic，写入时间与位置，便于排查）

## 界面功能（对照上游 X1a0He/Adobe-Downloader）

| 页面 / 入口 | 说明 |
|---|---|
| 顶部栏 | API 版本切换 v4/v5/v6（默认 v6）、平台 win64 / winarm64、产品搜索框、清理工具、自定义下载、下载管理、刷新、设置 |
| 首页产品网格 | 展示 62 款 Adobe 桌面产品卡片（上游原版图标从 Adobe CDN 拉取并本地缓存）；卡片显示已下载/版本数/依赖组件数等徽章与「↓ 下载」按钮；**点击只进入版本选择页** |
| 版本选择页 | 列出该产品的全部版本（如 Photoshop 18 个版本）及依赖组件版本；可按「全部 / 各代最新 / 已下载 / 有依赖」筛选、搜索版本号/版本代号；可展开依赖、切换安装语言、选择目标目录、选择下载后直接启动安装器；点「下载」才开始任务 |
| 下载管理 | 卡片式任务列表：顶部统计块（运行中/等待/已暂停/已完成/失败/已取消/速度）、搜索与批量操作（全部暂停/全部继续/清空已完成）；每张任务卡显示状态点、名称、版本/语言/平台胶囊、状态胶囊、圆角进度条、已下/总量/百分比/速度/文件计数、当前文件、结果消息与目录路径；操作按钮按状态切换（暂停/继续/取消/安装/打开目录/移除任务，暂停中的任务可取消但不能直接移除） |
| 下载管理（空状态） | 居中图标 + 说明 + 「浏览全部产品」按钮引导回首页 |
| 自定义下载 | 输入 Adobe 官方 SAP 代码（如 `PHSP`、`ILST`、`PPRO`、`AEFT`、`UAM`）+ 版本（`latest` 或具体版本）+ 安装语言，拉取该版本完整包清单后手动勾选要下载的包，再开始下载 |
| 清理工具 | 扫描本机 Adobe 缓存/日志/临时目录候选，逐项勾选，删除走系统回收站（`SHFileOperationW` + `FOF_ALLOWUNDO`） |
| 设置 | 左侧导航卡片（通用 / 下载与安装 / 界面语言 / 关于，每项带说明副标题与选中高亮条）+ 右侧内容卡片：通用＝API 版本与平台分段选择器、安装器检测状态卡、卸载命令；下载与安装＝存储位置（路径输入+浏览）、安装语言（复选框+下拉）、并发数滑块；界面语言＝双语言选择卡 + 提示框；关于＝品牌头卡、信息行与免责声明框；导航底部常驻安装器状态与「查看安装/卸载日志」入口 |
| 安装进度 | 使用程序内置安装/卸载引擎（UAC 提权子进程）实时显示进度条、百分比与日志；可对已下载任务使用「内置卸载」；也可调用 `AdobeUninstaller.exe --list/--products/--all`（需自行下载） |

## 下载与安装流程（与上游一致的思路）

1. 产品目录：`https://prod-rel-ffc-ccm.oobesaas.adobe.com/adobe-ffc-external/core/v6/products/all?channel=ccm&channel=sti&channel=nocc&platform=win64&payload=true&productType=Desktop&_type=xml`（v5/v4 同理），解析 `hdPackage` 的 `buildGuid`、依赖 `sapCode/baseVersion`、语言 `locales`、`isVersionDisabled` 等。
2. 包清单：`https://cdn-ffc.oobesaas.adobe.com/core/v3/applications`（请求头带 `x-adobe-build-guid`），按版本号选包：核心包（core）全选，其它包仅选 `Condition` 含当前语言的包。
3. 下载到 `<下载目录>\<SAP>_<版本>_<语言>\<SAP>\`：`.part` 文件支持 Range 断点续传、暂停/继续/取消、ZIP 完整性校验，并写入 `application.json`。
4. 生成 `driver.xml`（按 Fectxd/Adobe-Package-Downloader 的模板，ADOBE 官方未公开该 XML 规范，属社区逆向结构，界面中有提示）后，可选由**内置安装引擎**（`src/installer.rs`，UAC 提权子进程）直接安装：
   解析 `driver.xml` 与各安装包的 `.pimx` 清单 → 解压 Zip-Lzma2 安装包 → 部署文件 → 写入注册表 → 设置权限 / 创建快捷方式 / 文件夹图标 → 运行包内附带程序（如 `PhotoshopPrefsManager.exe`）。
   说明：新版 Adobe 官方 `HDBox\Setup.exe`（实测 6.10.0.252）对第三方 `--install=1 --driverXML=...` 调用会拒绝并记录 `FATAL: Adobe Setup is not Authorized`，因此不再调用官方 Setup.exe。

## 从源码构建

环境：Rust stable（本机 1.99.1，依赖已离线缓存，可用 `--offline`）。

```bash
cd Adobe-Downloader-Rust
cargo build --release --offline
# 产物：target/release/Adobe-Downloader.exe
```

- 资源编译（`build.rs` + winres）：把 `assets/app.ico`（由上游 `Adobe Downloader/Assets.xcassets/AppIcon.appiconset/1024pt-1.png` 转出）与版本信息写入 exe；需要 Windows SDK 的 `rc.exe`（找不到时自动跳过，不影响编译）。
- 窗口图标字节用 `include_bytes!` 编入程序，exe 拷到任何目录都能正常显示。
- **图标格式坑**：上游原始图标文件虽以 `.png` 命名，实际内容是 TIFF（文件头 `MM\0*`）。`image` crate 只启用了 `png` 特性，按 `load_from_memory` 解码会静默失败，导致 `with_icon` 拿到空图标、窗口左上角退化成 Windows 默认图标。因此 `assets/app_icon.png` 已转存为真正的 PNG（256×256 RGBA），`assets/app.ico` 也已按 16/24/32/48/64/128/256 重新生成；以后替换图标请确认文件头是 `89 50 4E 47`。
- 初始窗口尺寸 1180×760 逻辑像素（最小 880×580），版本选择页的「下载 / 下载并安装」固定在右列底部操作卡片里，信息区独立滚动，窗口较矮时也不用来回滚动找按钮。
- 系统标题栏改为深色（`src/main.rs` 的 `apply_dark_titlebar`）：用 `DwmSetWindowAttribute` 依次设置 `DWMWA_USE_IMMERSIVE_DARK_MODE(20)=1`、`DWMWA_CAPTION_COLOR(35)=0x1B1B1B`（与界面背景 rgb 27,27,27 一致）、`DWMWA_TEXT_COLOR(36)` 浅色文字 rgb(232,236,242)、`DWMWA_BORDER_COLOR(34)` 细边框；需要依赖 `raw-window-handle 0.6`（离线缓存已有）从 `CreationContext` 取 HWND；旧系统不支持某属性时调用自然失败，不影响运行。

## 代码结构

| 文件 | 职责 |
|---|---|
| `src/main.rs` | 入口：panic 落盘日志、嵌入图标、字体（`Deng.ttf`）、窗口参数 |
| `src/model.rs` | 数据模型与持久化（Settings / DownloadTask / 产品与依赖解析 / 语言表） |
| `src/api.rs` | Adobe 接口请求、目录与包清单缓存、断点续传下载（含暂停/取消）、图标下载、driver.xml 生成 |
| `src/catalog.rs` | 目录 XML 解析（ccm/sti/nocc 频道、hdPackage、依赖、图标、语言规范化） |
| `src/engine.rs` | 后台命令调度线程：抓目录、抓图标/包清单、下载任务、调用内置安装/卸载引擎与官方卸载器、清理 |
| `src/installer.rs` | 内置安装引擎：driver.xml / .pimx 解析、条件求值、Zip-Lzma2 解压部署、注册表/权限/快捷方式/文件夹图标/附带程序、UAC 提权子进程与进度日志 |
| `src/i18n.rs` | 中英文界面文案 |
| `src/cleanup.rs` | 清理候选扫描与回收站删除 |
| `src/ui*.rs` | egui 各页面：首页网格、版本选择、下载管理、自定义下载、设置、清理工具、安装进度 |

## 已实测验证（Windows 11 x64，本机）

- 启动后停在首页且 `tasks.json` 为空，**不会自动开始下载**。
- 完整下载并校验通过 2 个产品（`tasks.json` 中状态 `Completed`、字节数与官方清单一致）：Adobe Captivate 13.2（1,100,352,522 字节，9 个包）、Character Animator 1.0.4（324,542,040 字节），均生成 `driver.xml` 与 `application.json`；另完成了 Photoshop 28.1 目录包的主体下载（37 个 zip 共 1.3 GB+）。
- 暂停 / 继续 / 取消：暂停后文件大小停止增长，继续后从已有大小续传增长，取消后状态为 `Cancelled`、消息「已取消」。
- 移除任务：修复过一次索引越界闪退（遍历任务列表时按旧下标再次访问已收缩的 `Vec`），现连续移除全部任务到空状态均正常。
- 无黑框与新版界面（2026-12-26）：PE 子系统校验为 Windows GUI(2)；下载管理页实测了空状态、下载中（蓝框+进度条+暂停/取消）、已暂停（琥珀色进度条+继续/取消，不再显示暂停前旧速度）、已取消、已完成、清空确认弹窗；设置页四个分区与导航切换均正常渲染。
- 设置四个分区、清空/扫描清理工具、自定义下载拉取 Photoshop 28.1 包清单（勾选列表正常）均正常渲染与交互。
- 全页面统一美化重排（2026-12-26 第二轮，版本选择页 / 自定义下载 / 清理工具 / 安装进度）：
  - 版本选择页：页头 + 筛选/搜索工具条卡片（分段筛选、固定占位的清空按钮、版本计数胶囊）；左列自绘版本行（单选圆点、版本号、完整版本、最新/已下载/已停用/依赖数徽章、展开箭头与详情）；右列详情卡片（产品图标标题、构建信息键值行、依赖胶囊、安装语言下拉（弹窗列表显示本地化语言名、当前选中置顶打勾）、保存位置、主按钮「下载 / 下载并安装」与参数提示）。实测筛选「各代最新」变为 4 条、搜索 13.1 正常输入并清空、展开依赖、语言切换为 English (US) 生效、从该页发起下载成功（任务完成后移除）。
  - 自定义下载：查询条件卡片（三个带标签输入框 + 获取包清单按钮 + 常用 SAP 快捷胶囊）、加载/空状态卡片、汇总胶囊行、工具栏（搜索 + 全选/取消全选）、可选中的安装包卡片列表、底部已选汇总与操作栏；实测 PHSP 拉取 37 个包（7.88 GB）、取消勾选后计数变化、搜索无结果提示、全选按钮文案切换。
  - 清理工具：操作条（扫描 + 全选 + 计数胶囊）、上次结果提示条、未扫描/无残留空状态、按类别分组的可勾选路径卡片、底部汇总与危险按钮、确认弹窗（移入回收站）；实测扫描发现 2 项、全选、确认弹窗弹出并取消（未实际删除）。
  - 安装进度：状态卡（安装状态胶囊 + 内置安装引擎胶囊 + 百分比 + 进度条 + 当前步骤/结果）、日志工具条（复制/清空 + 日志行数）、终端风格日志框、内置卸载卡片（列出可卸载的已下载任务，一键按安装包清单反向删除文件/注册表/快捷方式）、官方卸载器卡片（参数输入 + 快捷填入胶囊--list/--all/--products= + 官方参数说明）。勾选「下载并安装」的任务下载完成后会自动跳到该页显示内置安装引擎进度与日志。
- 内置安装引擎验证（2026-12-26）：用合成测试包（Zip-Lzma2 压缩文件、目录/单文件资产、REG_SZ/REG_DWORD、快捷方式、条件 `[installLanguage]==zh_CN`）在本机跑通 `Adobe-Downloader.exe --install <目录>` 全流程，文件解压内容、嵌套目录、注册表值与桌面快捷方式均校验正确；对真实 PHSP 28.1 全部 37 个安装包的 9229 个文件头与 48 个资产源路径、29 条语言条件做了离线核验（全部为 `0x18` 字典字节 + 裸 LZMA2 流，资产源路径全部存在）；`lzma-rs` 实测解压真实 `Photoshop.exe`（59.7MB → 266.7MB，约 68MB/s）等文件成功。
  - 顺带修复：语言名大小写无关匹配（catalog 里 `de_de`/`zh_cn` 等小写代码此前直接显示原始代码）；输入框首字输入不再因清空按钮出现而偏移。
- 标题栏图标与初始窗口尺寸（2026-12-26 第三轮）：修好窗口左上角图标（见上文 TIFF→PNG 说明），实测标题栏显示上游 CC 图标、exe 图标组可被系统 `LoadImageW` 加载；初始窗口由 1460×900 缩小为 1180×760 逻辑像素（在 2560×1440@125% 屏幕上窗口 1493×997 物理像素，约占屏宽 58%），并逐页复查了首页（5 列卡片）、版本选择（选中态 + 底部固定操作栏）、下载管理、自定义下载、清理工具、设置各分区在此尺寸下的排版。

## 已知限制

- 仅支持 Windows（win64 / winarm64 平台参数），未做 macOS 版。
- 下载任务的暂停状态不跨重启：重启后任务记录仍在，但需要手动重新开始（与断点续传配合可复用已下载的 `.part`）。
- 安装由内置引擎完成，未写入 Windows「应用和功能」卸载登记项（ARP）。卸载可用安装进度页的「内置卸载」（按安装包清单反向清理文件、注册表值与快捷方式，需保留下载的安装包目录），也可用 `AdobeUninstaller.exe`（Admin Console 企业工具，本机通常没有）或手动删除目录。
- 官方 `Setup.exe` 授权墙问题：新版（6.10+）会以 `Adobe Setup is not Authorized` 拒绝第三方 `--driverXML` 调用，故本工具不再使用官方 Setup.exe。
- 新版 Photoshop（实测 2027 / 28.1）等 Adobe 应用启动时必须与 **Creative Cloud 桌面版**通信并登录有效订阅，否则报「无法完成请求，因为 Photoshop 无法与 Creative Cloud 桌面版通信」。内置引擎只负责部署文件，不安装 Creative Cloud 桌面版、不处理账号登录；安装成功后若未检测到 Creative Cloud 桌面版，安装进度页会给出提示与官方下载入口。
- 产品图标与包清单依赖 Adobe 官方 CDN 可达。

## 出处

- 上游界面与交互参考：X1a0He, *Adobe-Downloader*（GitHub，GPLv3）。
- 安装命令参考：Fectxd, *Adobe-Package-Downloader*（GitHub）。
- 卸载器命令来自 Adobe 官方文档（`AdobeUninstaller.exe --list / --products=... / --all`）；该工具需从 Adobe Admin Console 下载，未随 Creative Cloud / HDBox 分发（本机 HDBox 只有 `Uninstaller.exe`，且只认 Adobe 安装数据库内已登记的产品，不识别内置引擎安装的产品）。
