# Adobe Downloader · Windows 版

本项目把 X1a0He/Adobe-Downloader 的「自由选择 Adobe 软件、版本与语言并下载安装」体验改写到 Windows，底层下载命令沿用 Fectxd/Adobe-Package-Downloader 调用的 Adobe 官方接口 (Fectxd; X1a0He)。

## 已核实的事实与出处

- Fectxd 脚本通过 `https://cdn-ffc.oobesaas.adobe.com/core/v5/products/all?_type=xml&channel=ccm,sti&platform={platform}&productType=Desktop` 拉取产品目录，通过 `https://cdn-ffc.oobesaas.adobe.com/core/v3/applications` 配合 `x-adobe-build-guid` 拉取包描述，请求头为 `X-Adobe-App-Id: accc-hdcore-desktop`、`User-Agent: Adobe Application Manager 2.0`、`X-Api-Key: CC_HD_ESD_1_0`，并生成 `driver.xml` (Fectxd)。本工具沿用了这套接口、请求头、包筛选规则和 `driver.xml` 模板。
- Fectxd 脚本的原始版本来自 ayyybe 的 `ccdl.command`，其中 macOS 安装命令为 `/Library/Application Support/Adobe/Adobe Desktop Common/HDBox/Setup --install=1 --driverXML=<driver.xml>` (ayybe)。
- Adobe 官方文档列出 Windows 上对应的组件路径：`C:\Program Files (x86)\Common Files\Adobe\Adobe Desktop Common\HDBox\Setup.exe` 与 `Set-up.exe` (Adobe, "Adobe XD"; Adobe, "Security updates")。
- Adobe 官方手动部署文档给出的 Windows 命令行安装示例为 `setup.exe --silent --ADOBEINSTALLDIR="C:\InstallDir" --INSTALLLANGUAGE=fr_CA`，适用对象是 Admin Console 生成并下载的软件包 (Adobe, "Deploy packages manually")。
- Adobe 官方卸载文档给出了 `AdobeUninstaller.exe` 的命令行：`--list`、`--list --format=XML`、`--products=PHSP#22.0,ILST#25.0`、`--all`、`--skipNotInstalled`；该工具需从 Admin Console（Packages > Tools）下载，且需要管理员权限，`--all` 是卸载 Creative Cloud 桌面版应用的唯一选项 (Adobe, "Uninstall Creative Cloud apps")。
- 本机 `HDBox\Uninstaller.exe` 二进制中查到 `--uninstall=1`、`--sapCode=`、`--appMode=Uninstall`；`HDBox\Setup.exe` 中查到 UTF-16LE 字符串 `driverXML` 以及提示 `Invalid driverXML '%s' parameter specified. Please check the path is valid...`。

## 明确标注的推断

- Windows 上 `--install=1 --driverXML=<path>` 的完整参数写法，是依据 macOS 原版命令与 Windows 同目录同名安装器的对应关系推断，**Adobe 官方文档未逐字给出该命令行**。本工具把等价命令打印在终端中，用户可自行核对或手动执行。
- 社区回答给出的 `Set-up.exe --silent=1 --uninstall=1 --sapCode=<SAP> --productPlatform=win64 --codexVersion=<版本> --deleteUserPreferences=true` 仅在显式传入 `--fallback-uninstaller` 时使用；该写法来自 Adobe 社区而非官方文档，本工具不宣称其已验证 (Adobe Community)。
- 递归展开依赖并全部写入 `driver.xml` 的 `<Dependencies>` 是对 Fectxd 一层依赖解析的扩展；该行为尚未通过真实安装完整验证。
- 下载完整性校验使用包描述中的 `DownloadSize` 比对文件大小以及 ZIP 结构检查；`ValidationURL` 返回的分段哈希算法标注为 `TYPE1`，本工具没有实现该分段算法，因此不宣称完成逐段哈希校验。

## 运行环境

- Windows 10/11，Python 3.8+（仅用标准库，不需要 `pip install`）。`install_all.bat` 与 `run_gui.bat` 会自动探测 `py -3`、常见 Python 安装目录及 WorkBuddy 内置 Python，并排除 Microsoft Store 占位符（该占位符直接运行会返回 9009）。
- 安装阶段需要本机已安装 Adobe Creative Cloud（提供 HDBox `Setup.exe`），并以管理员身份确认 UAC。
- 软件使用授权需用户自行具备；本工具只下载 Adobe 官方渠道的软件包。
- 任务显示“完成”仅表示官方包下载完成、`driver.xml` 已生成且安装器已发起；实际安装结果以 Adobe 安装器窗口与日志为准。
- 本工具是独立 Python 实现，没有复制 X1a0He/Adobe-Downloader 的 Swift 源码；接口与模板沿用 Fectxd/Adobe-Package-Downloader。

## 启动方式

### 一键安装/卸载整个环境

双击 `install_all.bat` 一次装完工具环境并按 `presets/default.json` 批量下载安装预设的 Adobe 软件；也可以按需执行：

```
python setup_env.py --install                         # 只装工具环境、目录与快捷方式
python setup_env.py --install --with-adobe            # 环境 + 预设 Adobe 软件一次装完
python setup_env.py --install --with-adobe --download-only
python setup_env.py --uninstall                       # 卸载本工具快捷方式与配置（需确认）
python setup_env.py --uninstall --yes                 # 跳过确认
```

`--install` 会创建 `%LOCALAPPDATA%\AdobeDownloaderWin\` 配置与缓存目录、桌面和开始菜单快捷方式，并检测本机 Adobe HDBox `Setup.exe`；若未安装 Creative Cloud，脚本打印 Adobe 官方直链页面。`--uninstall` 只把本工具创建的快捷方式与 `env.json` 移入 Windows 回收站，不递归删除目录，也不删除已下载的 Adobe 安装包和已安装的软件。

预设清单 `presets/default.json` 可自由编辑：包含 PHSP、ILST、PPRO、AEFT、AUDT、IDSN、LRCC、AME、KBRG 共 9 款，版本填 `latest` 表示取官方目录中的最新版本，也可以写具体版本；还可用 `--preset` 指定自己的清单。

### 图形界面

双击 `run_gui.bat`（或一键安装生成的桌面快捷方式），或运行：

```
python adobe_downloader_win.py --gui
```

程序只监听 `127.0.0.1:8765` 并自动打开浏览器。界面支持平台切换、产品搜索、版本与语言选择、依赖预览、下载目录与安装目录设置、并发下载、任务进度、取消与日志查看。可用 `--port 9000` 修改端口。

### 命令行（兼容 Fectxd 参数，含 --install / --uninstall）

```
python adobe_downloader_win.py --list
python adobe_downloader_win.py --list -s PHSP
python adobe_downloader_win.py -p win64 -s PHSP -v 28.1 -l zh_CN -d D:\AdobePackages
python adobe_downloader_win.py -p win64 -s PHSP -v 28.1 -l zh_CN -d D:\AdobePackages --install
python adobe_downloader_win.py --install                          # 按预设清单批量安装
python adobe_downloader_win.py --install "PHSP,ILST#30.0"        # 批量安装指定产品
python adobe_downloader_win.py --install "UAM#1.50,SEPS#0.9.2" --download-only
python adobe_downloader_win.py --uninstall "PHSP#28.0,ILST#30.0" --uninstaller <AdobeUninstaller.exe 路径>
python adobe_downloader_win.py --uninstall -s PHSP -v 28.1 --uninstaller <路径>
python adobe_downloader_win.py --uninstall --all-products --uninstaller <路径>
python adobe_downloader_win.py --cli
```

参数说明：`-p/--platform`、`-s/--sapCode`、`-v/--version`、`-l/--installLanguage`、`-d/--destination` 与 Fectxd 一致；另有 `--install-dir`、`--install`、`--installer`、`--preset`、`--download-only`、`--uninstall`、`--all-products`、`--uninstaller`、`--fallback-uninstaller`、`--uninstall-env`、`--yes`、`-j/--jobs`、`--insecure`、`--refresh`、`--list`、`--show-components`、`--gui`、`--port`。

卸载流程采用 Adobe 官方 `AdobeUninstaller.exe`：未找到时会打印官方下载说明与命令示例，不会擅自调用未经官方文档确认的卸载参数。批量安装按顺序逐个发起安装器，避免多个 UAC 窗口同时弹出。

## 目录结构

下载结果保存在 `<destination>\<SAP>_<版本>_<语言>\` 下，每个产品/依赖一个以 SAP 代码命名的子目录，内含 `application.json` 与全部 ZIP 包；根目录生成 `driver.xml`。这与 Fectxd 脚本的目录组织一致。新增文件包括 `install_all.bat`、`setup_env.py`、`presets/default.json`、`adobe_win/env_setup.py`、`adobe_win/batch.py`、`adobe_win/uninstaller.py`。

## 与 X1a0He 原版的能力对照

| 原版 macOS 功能 | Windows 版实现 |
| --- | --- |
| 全部 Adobe 应用选择 | ccm 频道 win64/winarm64 产品，可切换显示 sti 依赖组件 |
| 版本选择与搜索 | 全部可用版本下拉 + 产品搜索；选版本后展示真实语言与依赖 |
| 多语言 | 从 `application.json` 的 `SupportedLanguages` 读取 |
| 多任务下载、断点续传、进度 | 并发下载、Range 断点续传、失败重试、任务队列与进度条 |
| 安装 | 生成 `driver.xml` + 调用本机 Adobe HDBox `Setup.exe`；支持预设批量安装 |
| 清理功能 | 未移植原版 macOS 清理；新增官方 `AdobeUninstaller.exe` 卸载与工具自身环境卸载 |

## Works Cited

Adobe. "Deploy packages manually." *Adobe Help Center*, https://helpx.adobe.com/content/help/en/business/enterprise/deploy-apps-updates/deploy-packages/deploy-packages-manually.html.

Adobe. "Uninstall Creative Cloud apps." *Adobe Help Center*, https://helpx.adobe.com/cn/business/enterprise/deploy-apps-updates/deploy-packages/uninstall-cc-apps.html.

Adobe. "Adobe XD appears as not compatible on Creative Cloud desktop app." *Adobe Help Center*, https://helpx.adobe.com/be_nl/xd/kb/adobe-xd-not-compatible-on-windows-machine.html.

Adobe. "Security updates available for Adobe Photoshop Elements." *Adobe Security Bulletin APSB21-46*, https://helpx.adobe.com/si/security/products/photoshop_elements/apsb21-46.html.

Adobe Community. "Uninstalling Photoshop Elements 2019 failing." *Adobe Community*, https://community.adobe.com/questions-716/uninstalling-photoshop-elements-2019-failing-1197093.

ayybe. "ccdl.command (Adobe Offline Package Builder)." *GitHub Gist*, https://gist.github.com/ayyybe/a5f01c6f40020f9a7bc4939beeb2df1d.

Fectxd. "Adobe-Package-Downloader." *GitHub*, https://github.com/Fectxd/Adobe-Package-Downloader.

X1a0He. "Adobe-Downloader." *GitHub*, https://github.com/X1a0He/Adobe-Downloader.
