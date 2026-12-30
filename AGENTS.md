# Folio 开发规范

接手 `daily233/folio` 时，先读本文件和 [HANDOFF_LOG.md](HANDOFF_LOG.md) 顶部两到三条记录。核对当前分支、版本、未提交修改和下一版计划。历史日志中的旧界面和旧发布流程仅供追溯。

## 架构与数据边界

Folio 是面向 Windows x64 的本地优先素材管理器。主客户端为纯 Rust + GPUI，独立运行，不依赖 WebView。

- `crates/folio-gpui/src/` 的 `main.rs` 管理窗口状态与输入，`ui.rs`、`drawer.rs`、`controls.rs`、`navigation.rs` 和 `shortcuts.rs` 负责界面、历史和快捷键。`backend.rs`、`cloud.rs` 连接后台任务、Drive 和剪藏。`media.rs`、`pdf.rs`、`video.rs`、`mf.rs`、`audio.rs` 负责预览。`board.rs` 与 `board/` 管理无限画布，`grade.rs` 处理调色数学，`discover_ui.rs` 管理探索。
- `crates/folio-core/src/` 承载模型、SQLite、扫描、监听、导入、Drive、文档、缩略图、探索及剪藏。复用现有配置和库内 `.folio/folio.db`。数据库升级须保留旧数据，新增序列化字段要能读取旧记录。大图解码、文件与网络任务离开 UI 线程。
- `extensions/folio-clipper/` 为浏览器扩展，随桌面端内嵌。冻结 `src/`。只维护 `src-tauri/` 兼容编译和版本同步，禁止向兼容层引入 GPUI。
- 本地多级文件夹和 Google Drive 保持 1:1 镜像，新建、重命名、移动和删除都要处理同步。默认使用回收站，永久删除需确认。云盘优先时，网络素材须在内存上传成功后才落盘，失败即中止。不得提交 OAuth 凭据、本机令牌或带凭据的插件目录。

## 新功能前端交互准则（按维护者习惯约束，新增 UI 必须先自查）

凡新增页面、弹窗、浮层、卡片、节点或侧栏控件，**禁止按通用粗糙表单堆砌**，开发与提交前必须逐条满足以下 5 项准则：

1. **克制极简、零冗余入口**：保持深色专业工具质感。右键已有高频操作不在顶栏重复放按钮；去掉多余标题字、多余 `×`、无意义文件大小条与独立 `+-`；多状态切换优先做成**单图标循环按钮**（配清晰状态图标与中文 Tooltip）。窄侧栏（如 268px 抽屉、336px Agent 栏）必须单独压缩缩略图与内边距，绝不直接照搬宽面板的厚重尺寸。
2. **浮层与滚动铁律（零溢出、零穿透）**：所有浮层、弹窗、下拉菜单与滚动列表外框和视口**必须**带 `.overflow_hidden().min_h_0().min_w_0()`，严禁列表项画出边框；**必须**拦截滚轮冒泡（`.on_scroll_wheel(|_, _, cx| cx.stop_propagation())`）防止穿透缩放背后画布；拦截点击冒泡，支持 `Esc` 与点击外部收起并自动避让窗口边缘；常用右键选项一屏可见，避免短菜单出现滚动条。
3. **选图与预览体验**：窄浮层内选图/选素材一律采用**单列列表（左完整比例 `ObjectFit::Contain` 缩略图 + 中文件名 + 右格式/尺寸，hover 高亮）+ 悬停等比大图预览**，禁止在窄框内硬塞多列网格；每个页签都须支持实时搜索过滤，准确区分不同入口的标题与空态文案。
4. **画布空间感、焦点礼仪与防死锁**：
   - 依附于画布对象的附属卡片（如生图输入框）必须纯按世界坐标锚定在对象附近，随画布平移缩放自然跟随与裁切，**禁止**强行 clamp 黏在窗口边缘。
   - **只读查看不抢键盘焦点**：浏览已生成结果或普通选中时默认暗态只读预览（不自动激活 `Input` 抢焦点，避免吞掉快捷键），由明确按钮或双击再进入编辑态；常用文本（如提示词）随手提供一键复制与轻反馈。
   - 辅助元素（如连线、参考线）须可精简/隐藏或仅在操作时出现；画布内草稿/生成结果默认暂存本机不静默污染素材库与云盘；所有高影响开关（如先传云盘再写本地）必须独立于登录态始终可见可关，严禁形成状态死锁。
5. **统一比例尺与高清解码**：画布各入口（素材库、外部拖放/粘贴、生图、Agent、参考图）必须复用统一的等面积初始尺寸与按实际宽高计算的防叠压间距，禁止各处硬编码不同固定宽或固定步长；画布与预览图禁止写死 480px `Thumb` 档，必须按屏幕物理尺寸走 `Tier::screen` 多级高清解码。

## 已定稿交互，严禁回退

1. 保持克制的深色界面。左抽屉展开时顶栏左区总宽 **228px**，只留 Logo，隐藏分类说明和计数。紧接右边界放 ← 返回与 → 前进。右区对齐 **268px** 右抽屉，搜索框、筛选、纯图标三合一循环视图按钮紧靠抽屉左边界。无独立加减按钮。筛选默认折叠。顶栏空白支持原生拖拽和双击最大化或还原，保留顶部缩放边缘和控件点击区。
2. 「全部」只列未归档文件，文件夹只列直属文件。搜索和筛选可穿透子目录。大图、小图、列表都先排文件，**所有文件夹卡片永远在文件最底下**，且三种视图的文件夹卡片与素材卡片统一内框、名称底栏与计数对齐。侧栏文件夹树也在底部。保留自定义图标、颜色、菜单和拖放。置顶用暖金边框和徽标，选中仍可见蓝框。非图像类型沿用轻量线框卡片。
3. 卡片直接拖入文件夹或通过 `drag_out::native` 拖出无损源文件，卡片和抽屉不增设专用拖出按钮。右键菜单保留实时检索、视频截帧、定位、归档、封面、置顶、重命名、复制和删除。高度适配视口，靠底边时向上移动，只有超长菜单滚动。
4. 单击打开中央预览，图片再次点击预览，保留左右抽屉与双屏对比。文档与单媒预览底部不显示多余的文件大小条。右抽屉保留小图、五色条、文件名、目录、持久化彩色标签分类、规格、镜像路径（Google Drive 路径支持点击直达云盘）和删除。标题、作者、来源在备注上方只读显示。多行备注只显示关键信息，保存不得覆盖元信息。「原图链接」独立成行，无链接隐藏。
5. Windows 视频和音频使用 Media Foundation，独立 MTA 线程避免 COM 冲突，保留多格式 PCM/Float 协商、MP3/WAV 等内置播放、进度、音量、倍速、循环和默认应用兜底；视频解码须按 `MF_MT_MINIMUM_DISPLAY_APERTURE` / `MF_MT_GEOMETRIC_APERTURE` 裁剪以消除底边绿色乱码。文档按原排布利用中心宽度，支持正文划选复制和复制全文。
6. 画布侧栏不显示「参考画布」标题。新建、重命名、删除画布保留居中阻塞弹窗。添加素材浮层直接呈现输入框与分类、文件夹，无「搜索」标题与 ×。推荐先图片后视频，排除音频，`@` 强制检索全类型。
7. PureRef 风格便签原地多行编辑并保留样式。矢量标注使用世界坐标，画布实时画笔、箭头与拼图导出共用平滑路径与解析距离场（SDF）圆头抗锯齿渲染。图片右键打开达芬奇风格三色轮、一级调色、调色遮罩与可调参数的深度贴图（Depth Anything V2）。每次手势合为一次撤销，写入画布，绝不写回源文件。原分辨率复制从原图解码，按裁切、水平翻转、调色、灰度顺序输出 RGBA，禁止复制屏幕缩略图。
8. CG 探索为全宽 3–6 列视觉卡片流，支持分页、☑ 自动英译及明确状态。默认仅 Wallhaven、Pinterest、Bilibili、Sketchfab、Artic、Civitai。材质球源只保留外站链接和旧剪藏路径。详情全高左右分栏，可缩放平移，展示介绍、标签和提示词。探索视频保持零落盘 HTTP Range 流式播放，Bilibili 默认匿名 1080p DASH 音画双流回环代理（MP4 兜底）并回填详情分辨率。
9. 设置支持快捷键录制、持久化和恢复默认。Google 账号以 `****` 脱敏。保留剪藏 403 双层回退、MidLibrary 真实提示词、按网页原标题清洗命名与 `(2)` 去重、开放 Shadow DOM 视频抓取、腾讯视频识别、`Alt+Shift+F` 抓帧快捷键、固定目录自动同步与热重载。缩略图存放在安装或配置目录，禁止依赖 C 盘浏览器媒体缓存。应用内更新日志须保留段落换行、中文小标题与 `· ` 项目符号。

## 验证、发布与交接

使用 stable Rust 和 Node.js。在本工作区先执行 `. /workspace/.folio-dev/env.sh`（已统一配置共享 `CARGO_TARGET_DIR` 与 `libasound2-dev`、`libxkbcommon-x11-dev` 等 Linux 依赖，避免多 crate 重复冷编译）。从仓库根目录执行以下命令，要求零错误、零警告。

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
- **Codex Cloud 线程与缓存规则（禁止跨版本复用热线程）**：每个新版本必须**新开一条干净的 Codex Cloud 线程**，**严禁**跨版本 `resume` 复用上一版本的旧线程（长历史上下文会按轮重复消耗大量模型额度，且容易受旧需求干扰）；仅在同一版本内做小幅修补或修复 CI 报错时，才允许临时 `resume` 当次线程。编译提速统一依靠 Codex 环境 Setup Script 的共享 `CARGO_TARGET_DIR` 与容器缓存；若缓存命中则正常跑增量验证保证一次过，若偶发缓存过期且仅为小改动，经维护者确认可直接跳过冷编、推分支交给带 `rust-cache` 的 GitHub Actions 编译验证。
- **单次快速发布规则**：Codex 等代理仍默认只推送功能分支（禁止在代理内直接 push `main` 或打 tag）。维护者审核 diff 通过后，**直接将功能分支合并到 `main`**，取消多余的 `push: main` 自动构建，仅触发**单次** [gpui-windows.yml](.github/workflows/gpui-windows.yml) 的 `workflow_dispatch`（`-f tag=vX.Y.Z`）完成 `--release` 复用测试、OAuth 凭据注入、打包与发版，不再先开 PR 重复跑两轮 Windows 编译。
- **打包与校验**：唯一主发布工作流为 [gpui-windows.yml](.github/workflows/gpui-windows.yml)（测试与构建共用 `--release` 产物）。版本标签或与提交匹配的手动 tag 才发布，手动无 tag 仅构建。仅打包 `Folio_X.Y.Z_x64-setup.exe` 和 `Folio-Clipper-Extension_X.Y.Z.zip`，不再打包便携版。发布后核对资产与安装包 SHA-256。
- **Release Notes 格式**：GitHub Release 说明统一使用清爽纯中文段落，**不得包含 `#`、`**`、`` ` ``、`-` 等原始 Markdown 符号**，统一用 `一、二、三` 小标题与 `· ` 项目符号，确保应用内检查更新弹窗直接分段清晰展示。
- 每轮在交接日志顶部记录日期、版本、提交或分支链接、变更、关键文件、测试、打包状态、限制和下一步。回复用户时说明更新和验证范围，正式发布后附 Release 和安装包链接。
