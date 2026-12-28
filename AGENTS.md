# Folio 开发规范

接手 `daily233/folio` 时，先读本文件和 [HANDOFF_LOG.md](HANDOFF_LOG.md) 顶部两到三条记录。核对当前分支、版本、未提交修改和下一版计划。历史日志中的旧界面和旧发布流程仅供追溯。

## 架构与数据边界

Folio 是面向 Windows x64 的本地优先素材管理器。主客户端为纯 Rust + GPUI，独立运行，不依赖 WebView。

- `crates/folio-gpui/src/` 的 `main.rs` 管理窗口状态与输入，`ui.rs`、`drawer.rs`、`controls.rs`、`navigation.rs` 和 `shortcuts.rs` 负责界面、历史和快捷键。`backend.rs`、`cloud.rs` 连接后台任务、Drive 和剪藏。`media.rs`、`pdf.rs`、`video.rs`、`mf.rs`、`audio.rs` 负责预览。`board.rs` 与 `board/` 管理无限画布，`grade.rs` 处理调色数学，`discover_ui.rs` 管理探索。
- `crates/folio-core/src/` 承载模型、SQLite、扫描、监听、导入、Drive、文档、缩略图、探索及剪藏。复用现有配置和库内 `.folio/folio.db`。数据库升级须保留旧数据，新增序列化字段要能读取旧记录。大图解码、文件与网络任务离开 UI 线程。
- `extensions/folio-clipper/` 为浏览器扩展，随桌面端内嵌。冻结 `src/`。只维护 `src-tauri/` 兼容编译和版本同步，禁止向兼容层引入 GPUI。
- 本地多级文件夹和 Google Drive 保持 1:1 镜像，新建、重命名、移动和删除都要处理同步。默认使用回收站，永久删除需确认。云盘优先时，网络素材须在内存上传成功后才落盘，失败即中止。不得提交 OAuth 凭据、本机令牌或带凭据的插件目录。

## 已定稿交互，严禁回退

1. 保持克制的深色界面。左抽屉展开时顶栏左区总宽 **228px**，只留 Logo，隐藏分类说明和计数。紧接右边界放 ← 返回与 → 前进。右区对齐 **268px** 右抽屉，搜索框、筛选、纯图标三合一循环视图按钮紧靠抽屉左边界。无独立加减按钮。筛选默认折叠。顶栏空白支持原生拖拽和双击最大化或还原，保留顶部缩放边缘和控件点击区。
2. 「全部」只列未归档文件，文件夹只列直属文件。搜索和筛选可穿透子目录。大图、小图、列表都先排文件，**所有文件夹卡片永远在文件最底下**。侧栏文件夹树也在底部。保留自定义图标、颜色、菜单和拖放。置顶用暖金边框和徽标，选中仍可见蓝框。非图像类型沿用轻量线框卡片。
3. 卡片直接拖入文件夹或通过 `drag_out::native` 拖出无损源文件，卡片和抽屉不增设专用拖出按钮。右键菜单保留实时检索、视频截帧、定位、归档、封面、置顶、重命名、复制和删除。高度适配视口，靠底边时向上移动，只有超长菜单滚动。
4. 单击打开中央预览，图片再次点击预览，保留左右抽屉与双屏对比。右抽屉保留小图、五色条、文件名、目录、持久化彩色标签分类、规格、镜像路径和删除。标题、作者、来源在备注上方只读显示。多行备注只显示关键信息，保存不得覆盖元信息。「原图链接」独立成行，无链接隐藏。
5. Windows 视频和音频使用 Media Foundation，独立 MTA 线程避免 COM 冲突，保留多格式 PCM/Float 协商、MP3/WAV 等内置播放、进度、音量、倍速、循环和默认应用兜底。文档按原排布利用中心宽度，支持正文划选复制和复制全文。
6. 画布侧栏不显示「参考画布」标题。新建、重命名、删除画布保留居中阻塞弹窗。添加素材浮层直接呈现输入框与分类、文件夹，无「搜索」标题与 ×。推荐先图片后视频，排除音频，`@` 强制检索全类型。
7. PureRef 风格便签原地多行编辑并保留样式。矢量标注使用世界坐标。图片右键打开达芬奇风格三色轮和一级调色。每次手势合为一次撤销，写入画布，绝不写回源文件。原分辨率复制从原图解码，按裁切、水平翻转、调色、灰度顺序输出 RGBA，禁止复制屏幕缩略图。
8. CG 探索为全宽 3–6 列视觉卡片流，支持分页、☑ 自动英译及明确状态。默认仅 Wallhaven、Pinterest、Bilibili、Sketchfab、Artic、Civitai。材质球源只保留外站链接和旧剪藏路径。详情全高左右分栏，可缩放平移，展示介绍、标签和提示词。
9. 设置支持快捷键录制、持久化和恢复默认。Google 账号以 `****` 脱敏。保留剪藏 403 双层回退、MidLibrary 真实提示词、固定目录自动同步与热重载。缩略图存放在安装或配置目录，禁止依赖 C 盘浏览器媒体缓存。

## 验证、发布与交接

使用 stable Rust 和 Node.js。在本工作区先执行 `. /workspace/.folio-dev/env.sh`。从仓库根目录执行以下命令，要求零错误、零警告。

```bash
cargo check --manifest-path crates/folio-core/Cargo.toml
cargo test --manifest-path crates/folio-core/Cargo.toml
cargo check --manifest-path crates/folio-gpui/Cargo.toml
cargo test --manifest-path crates/folio-gpui/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml
node tests/clipper.mjs
git diff --check
```

检查扩展 JavaScript 语法，使用 actionlint 检查工作流，不可用时至少解析 YAML。Windows 专属变更须区分 Linux 验证、Windows CI 和实机结果。

- 按 SemVer 同步 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`crates/folio-core/Cargo.toml`、`crates/folio-gpui/Cargo.toml`、`extensions/folio-clipper/manifest.json` 及对应锁文件与 UA。
- 默认推功能分支供 PR 审核。只有明确授权发版才从确认的提交推送版本标签。唯一主发布工作流为 [gpui-windows.yml](.github/workflows/gpui-windows.yml)。版本标签或与提交匹配的手动 tag 才发布，手动无 tag 仅构建。仅打包 `Folio_X.Y.Z_x64-setup.exe` 和 `Folio-Clipper-Extension_X.Y.Z.zip`，不再打包便携版。发布后核对资产与安装包 SHA-256。
- 每轮在交接日志顶部记录日期、版本、提交或分支链接、变更、关键文件、测试、打包状态、限制和下一步。回复用户时说明更新和验证范围，正式发布后附 Release 和安装包链接。
