# AirSnip OCR

Windows x64 截图工具。按 **Win + Shift + S** 框选屏幕，点扫描文字图标复制文字，点旁边的小箭头选择翻译、公式、表格或以图搜图。

![截图工具栏](assets/ocr-toolbar.png)

[下载安装版](https://github.com/yunyouren/airsnip/releases/download/v1.2.3/AirSnip-OCR-1.2.3-Setup-x64.exe) · [下载便携版](https://github.com/yunyouren/airsnip/releases/download/v1.2.3/AirSnip-OCR-1.2.3-Portable-x64.zip) · [全部版本](https://github.com/yunyouren/airsnip/releases)

## 第一次使用

1. 安装版可选择当前用户有写入权限的目录，按需勾选登录自启。便携版请先完整解压。退出其他 AirSnip 实例后再启动。
2. 只截图可跳过模型下载。要识别文字，请在开始菜单选 **Download models** 或双击程序目录里的 **Models.cmd**，输入 **1**，等待出现 Models ready。文字识别从 PyPI 下载，公式还需访问 RapidAI 的 GitHub Releases，翻译还需访问 Argos 和本仓库。无需安装 Python。
3. 运行 **AirSnip-OCR.exe**。按 Win + Shift + S 框选，双击复制图片，Esc 取消。右键托盘图标进入设置，在「识别与翻译」里调整自动复制、浮窗和识别引擎。

| 下载选项 | 用途 |
| --- | --- |
| 1 OCR | 中英文横排文字、表格识别，含运行库约 32 MB |
| 2 Formula | 数学公式转 LaTeX 和预览 |
| 3 OCR + Translation | 文字识别和中英双向翻译 |
| 4 All | 完整模型 |

![公式识别与预览](assets/ocr-formula.png)

## 与原版的区别

本项目基于 [bd-dxg/airsnip](https://github.com/bd-dxg/airsnip)，保留截图、标注、贴图和长截图。定制版默认只启用一个全局截图快捷键，加入本地识别、翻译、二维码、图片拼接与对比、表格导出和可选历史记录。

- 下载模型后可离线识别。文字引擎按需启动，默认空闲 60 秒后退出。Windows OCR 可作为备用引擎。
- 以图搜图默认使用必应。点搜图浮窗左下角的网站名可编辑自定义 HTTPS 链接。上传前会确认，网页粘贴模式会覆盖剪贴板。链接以明文保存，请勿填写密钥。
- 定制版默认关闭自动更新。检查更新使用本仓库签名清单，应用内更新只替换主程序。推理引擎或模型工具有变化时，请下载完整新版。
- 安装版可从 Windows「已安装的应用」卸载。便携版先关闭登录自启并退出，再移除程序目录。配置与历史保存在用户目录，另行下载的模型可能在卸载后保留。

## 构建与许可

Windows x64、Rust stable MSVC、Visual Studio C++ 工具和 Inno Setup 6。使用干净工作区运行 `pwsh -File packaging/build.ps1`，在 dist 取得安装包和便携包。[Windows 工作流](.github/workflows/release.yml) 在推送 local-ocr、版本标签或手动触发时自动构建，并验证安装和卸载。

下载工具从[锁定的上游地址](packaging/models.json)获取资源并核验 SHA-256。只从本仓库下载自编译的 translate.dll。OCR 字典从 PP-OCRv4 识别模型元数据提取，附 Apache 2.0 许可。详见[推理引擎说明](native/README.md)。更新清单由维护者在本地运行 scripts/gen-latest-json.ps1 签名，私钥不进入仓库。

[GPL-3.0-only](LICENSE) · [第三方组件](THIRD-PARTY.md) · [推理组件](packaging/engine.txt)。PP-OCRv4 来自 PaddleOCR / RapidAI，翻译使用 OPUS-MT 英中、中文到英文模型（Jörg Tiedemann 和 Santhosh Thottingal，[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)）。模型与运行库遵循各自上游许可。
