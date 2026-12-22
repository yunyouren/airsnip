# AirSnip OCR

Windows x64 截图工具。按 **Win + Shift + S** 框选屏幕，点扫描文字图标复制文字，点旁边的小箭头选择翻译、公式、表格或以图搜图。

![截图工具栏](assets/ocr-toolbar.png)

**[下载 Windows x64 单文件版 · 约 8 MB](https://github.com/yunyouren/airsnip/releases/download/v1.2.4/airsnip-v1.2.4-win-x64.exe)** · [全部版本](https://github.com/yunyouren/airsnip/releases)

## 第一次使用

1. 将 EXE 放到固定目录，双击运行。无需解压、安装 Python 或手动运行下载脚本。退出其他 AirSnip 实例后再启动。
2. 按 Win + Shift + S 框选，双击复制图片，Esc 取消。只截图无需下载模型。
3. 点工具栏的扫描文字图标。第一次使用 PaddleOCR 时确认下载，安装完成会接着识别。取消时尝试系统 Windows OCR，识别语言取决于已安装的系统语言包。
4. 在托盘设置的「识别与翻译 → 本地识别引擎 → 模型管理…」中查看各组件占用、下载、重新下载或删除。开机自启可在设置中开启，开启后请勿移动 EXE。

| 功能 | 首次下载量（约） | 来源 |
| --- | --- | --- |
| PaddleOCR | 32 MB | PyPI |
| 公式识别 | 196 MB | PyPI、RapidAI |
| 中英翻译 | 180 MB | Argos、PyPI、本仓库 |

OCR 和公式共用 ONNX Runtime，已安装的共享库不重复下载。截图翻译还需先识别文字。下载时可取消，失败可重试，上游站点需要网络可达。新用户的推理程序和模型保存在 `%LOCALAPPDATA%\AirSnip-OCR`。从旧版原地升级时，仍带有 Models.cmd 和推理引擎的目录沿用原有资源。模型管理中显示当前路径。

![公式识别与预览](assets/ocr-formula.png)

## 与原版的区别

本项目基于 [bd-dxg/airsnip](https://github.com/bd-dxg/airsnip)，保留截图、标注、贴图和长截图。定制版默认只启用一个全局截图快捷键，加入本地识别、翻译、二维码、图片拼接与对比、表格导出和可选历史记录。

- 下载模型后可离线识别。文字引擎按需启动，默认空闲 60 秒后退出。Windows OCR 可作为备用引擎。
- 以图搜图默认使用必应。点搜图浮窗左下角的网站名可编辑自定义 HTTPS 链接。上传前会确认，网页粘贴模式会覆盖剪贴板。链接以明文保存，请勿填写密钥。
- 定制版默认关闭自动更新。检查更新使用本仓库签名清单，主程序内含推理引擎和模型管理器。升级保留已下载的模型。
- 安装版可从 Windows「已安装的应用」卸载。便携版先关闭登录自启并退出，再移除程序目录。配置与历史保存在用户目录，另行下载的模型可能在卸载后保留。

## 构建与许可

Windows x64、Rust stable MSVC、Visual Studio C++ 工具和 Inno Setup 6。使用干净工作区运行 `pwsh -File packaging/build.ps1`，在 dist 取得单文件版和可选安装包。[Windows 工作流](.github/workflows/release.yml) 在推送 local-ocr、版本标签或手动触发时自动构建，并验证安装和卸载。

下载工具从[锁定的上游地址](packaging/models.json)获取资源并核验 SHA-256。只从本仓库下载自编译的 translate.dll。OCR 字典从 PP-OCRv4 识别模型元数据提取，附 Apache 2.0 许可。详见[推理引擎说明](native/README.md)。更新清单由维护者在本地运行 scripts/gen-latest-json.ps1 签名，私钥不进入仓库。

[GPL-3.0-only](LICENSE) · [第三方组件](THIRD-PARTY.md) · [推理组件](packaging/engine.txt)。PP-OCRv4 来自 PaddleOCR / RapidAI，翻译使用 OPUS-MT 英中、中文到英文模型（Jörg Tiedemann 和 Santhosh Thottingal，[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)）。模型与运行库遵循各自上游许可。
