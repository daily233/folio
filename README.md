# Folio 0.4.5

Folio 是面向 Windows x64 的本地优先视觉素材管理器。使用纯 Rust 与 GPUI 管理图片、视频、文档、音频、3D 模型和工程文件。素材保留在本地文件夹中，索引存放于库内的 `.folio/folio.db`。

## 使用

从 [Releases](https://github.com/daily233/folio/releases) 获取已发布的 Windows 安装包。每版只提供 `Folio_X.Y.Z_x64-setup.exe` 和 `Folio-Clipper-Extension_X.Y.Z.zip`。如需剪藏自动更新，在设置中释放插件，再由 Chrome 或 Edge 以开发者模式加载固定目录。该目录包含本机令牌，请勿分享。

- **整理素材**　「全部」只显示根目录文件，文件夹集中排在末尾。用搜索或筛选查找已归档文件。支持彩色标签、备注、置顶、拖入文件夹和原文件拖出，可选 Google Drive 同步。
- **浏览与对比**　在中央区域预览、双屏对比或播放视频和音频。文档支持划选复制。可在设置中修改快捷键。
- **收集参考**　从 Wallhaven、Pinterest、Bilibili、Sketchfab、Artic 和 Civitai 检索，放大查看详情或剪藏入库。网站登录、地域和访问限制可能影响结果。
- **无限画布**　按分类挑选素材，双击便签原地编辑，使用画笔、箭头、矩形和橡皮擦做标注。右键图片打开三色轮调色盘，按原分辨率复制处理后的像素，保留磁盘原件。图片与视频支持 Base / Large 深度贴图。多选后右键可导出 1080p 或 2K 拼图 PNG。

## 开发

[桌面客户端](crates/folio-gpui/README.md) 负责窗口、交互和本地媒体处理。[共享核心](crates/folio-core/) 负责数据库、扫描、同步、探索和剪藏。[浏览器扩展](extensions/folio-clipper/) 通过回环服务与客户端通信。`src/` 已冻结，`src-tauri/` 仅作兼容层。

准备 stable Rust、Node.js 和平台构建依赖。Windows 需要 MSVC 与包含 fxc.exe 的 Windows SDK。Linux 需要 XKB Common、X11 和 ALSA 开发库。使用项目云工作区时先加载 `. /workspace/.folio-dev/env.sh`。在仓库根目录运行

```bash
cargo run --locked --manifest-path crates/folio-gpui/Cargo.toml
cargo check --manifest-path crates/folio-core/Cargo.toml
cargo test --manifest-path crates/folio-core/Cargo.toml
cargo check --manifest-path crates/folio-gpui/Cargo.toml
cargo test --manifest-path crates/folio-gpui/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml
node tests/clipper.mjs
```

Windows 发布由 [GPUI 工作流](.github/workflows/gpui-windows.yml) 构建。开发前阅读 [开发规范](AGENTS.md) 和 [交接记录](HANDOFF_LOG.md)。
