# AirSnip 本机推理组件

在项目根目录使用 x64 MSVC 构建。主程序和推理程序有独立的锁文件。运行时无需 Python。开发检查脚本可以用 Python 运行。

```powershell
cargo build --release --locked
cargo build --manifest-path native/Cargo.toml --release --locked --target-dir target
```

将 target/release/airsnip.exe 命名为 AirSnip-OCR.exe，并与 airsnip-engine.exe 放在同一目录。保留现有 licenses。当前安装使用以下资源。

- ONNX Runtime 1.32.0 CPU 版的 onnxruntime.dll 和 onnxruntime_providers_shared.dll 放在程序旁。模型路径按程序所在文件夹解析。
- models/ocr 下的检测、识别模型来自 rapidocr-onnxruntime 1.4.4 的 rapidocr_onnxruntime/models。原始 wheel 的 SHA-256 为 971d7d5f223a7a808662229df1ef69893809d8457d834e6373d3854bc1782cbf。将识别模型元数据 character 原文写入 UTF-8 的 keys.txt，保留顺序和空行。程序补 CTC 空白及末尾空格。当前只做水平文本检测和识别。
- models/formula 使用 rapid-latex-ocr 0.0.9 的 image_resizer.onnx、encoder.onnx、decoder.onnx 和 tokenizer.json。
- models 下保留原有 translate-en_zh-1_9 和 translate-zh_en-1_9 的 sentencepiece.model 和 model 子目录。使用 CTranslate2 4.9.4 Windows x64 的 ctranslate2.dll、libiomp5md.dll 和 cudnn64_9.dll。用完全匹配的 v4.9.4 源码 include 目录和 MSVC 编译 translate.dll。进入空白构建目录，调用 native/bridge.ps1，参数 -Headers 指向 include，-Runtime 指向含 ctranslate2.dll 的目录。把生成的 translate.dll 放在程序旁。如更新库，须同步重编接口。
- 仓库中的 studio/check.py 可生成独立测试图片。将 AIRSNIP_TEST_RUNTIME 设为待测安装目录，AIRSNIP_NATIVE_FIXTURES 与 AIRSNIP_OCR_SAMPLE 设为样例目录，AIRSNIP_BENCH 设为混排样例路径。只单独运行需要的集成测试，避免其他交互测试操作真实剪贴板。

```powershell
cargo test --locked
cargo test --locked -- --ignored studio::backend::tests overlay::annotate::ocr:: --test-threads=1
cargo test --locked -- --ignored overlay::annotate::paddle::idle_release
```

历史沿用当前用户的 airsnip-ocr 目录。回退时退出托盘进程，将整个旧安装目录恢复到原位置。不要覆盖用户配置或历史库。
