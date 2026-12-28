# AGENTS.md — Folio 开发与跨模型交接规范

> 本文件是 **`daily233/folio`** 仓库的权威开发规范。任何 AI 模型或新会话窗口在接手本仓库前，**必须先阅读本文件与 `HANDOFF_LOG.md` 顶部最新条目**。

---

## 1. 项目定位与技术栈

**Folio** 是一款 Local-first 视觉与多媒体资产管理桌面软件，目标平台以 **Windows x64** 为主：

- 桌面主端为纯 Rust + GPUI（`crates/folio-gpui`）。共享业务逻辑放在 `crates/folio-core`，独立运行不依赖 WebView 或 Tauri 进程。
- 冻结 React 界面 `src/`。保留 `src-tauri` 兼容层，不引入 GPUI。沿用同一份配置与 `.folio/folio.db`。云盘优先开启时，网络素材必须先在内存中上传成功才允许写入本地，失败时中止。
- **Rust 核心能力**：
  - `rusqlite`（bundled SQLite）：资产索引、目录树、标签、备注、评分、Google Drive 映射表
  - `notify`：实时监听本地目录变更
  - `drag`（v2.2）：原生操作系统拖出无损原文件（Windows OLE `CF_HDROP`）
  - `image`：图片尺寸读取、5 色主色板提取、拖拽缩略图生成
  - `reqwest`（rustls）：Google Drive API v3 同步 + GitHub Releases 检查更新与流式下载

---

## 2. UI 与交互红线（Design Invariants，严禁回退）

所有后续改版与新增功能必须严格遵守以下已定稿的设计约定：

1. **视觉风格（参考 Eagle，克制极简）**
   - 保持深色高对比、低噪声界面；**不要**在界面里塞入大段说明文字、引导横幅或冗余角标。
   - 筛选栏（格式/评分等）默认折叠，点击顶栏 `筛选` 才展开。
2. **零按钮界面直拖（严禁加独立的「拖出/复制原图」按钮）**
   - 不在卡片表面或右侧抽屉放置专门的拖拽按钮。
   - 窗内拖动卡片 → 高亮并拖入左侧文件夹完成分类与物理移动；拖至窗口边缘 → 自动移交 GPUI `drag_out::native` 向外部软件（PS / Figma / 剪映 / 微信 / 资源管理器）交付本地无损原文件。
3. **单击放大仅占中间画布（左右两栏必须常驻）**
   - 单击视频 / 文档 / 3D / 音频（或再次点击已选图片 / 按空格）直接在**中间画布原地展开预览**，不要要求双击，也不要用全屏遮罩挡住左侧栏与右侧抽屉。
   - 无法被原生视频引擎 解码的视频编码（如 ProRes `.mov`）必须保留优雅兜底与 `在默认应用打开` 按钮。
4. **右侧抽屉专注元信息与备注**
   - 保留预览小图、5 色光谱条、可编辑文件名、文件夹选择、行内标签、**多行备注**、文件规格、Local ↔ Google Drive 镜像路径与删除按钮。
5. **多级目录 1:1 镜像同步（本地系统 ↔ Google Drive）**
   - 左侧支持 1.65px 彩色线性图标的多级子文件夹树（参考 Eagle 侧栏视觉）。
   - 新建/重命名/移动/删除分类或文件时，必须在**本地操作系统磁盘**与 **Google Drive** 保持 1:1 目录结构同步；删除文件支持实时同步至 Drive（默认移入云端回收站，可切彻底删除）。
6. **轻量文件类型 UI 体系**
   - 左侧提供按类型分类入口（`图片 / 视频 / 文档 / 3D 模型 / 工程 / 音频`），顶栏支持 `瀑布流 / 网格 / 轻量列表`。
   - 非图片/视频格式（PDF / XLSX / PPTX / TXT / BLEND / WAV / PSD 等）使用统一的轻量架构线框卡片（顶部 2px 语义色细线 + 极简结构骨架），禁止使用笨重突兀的旧式大图标。
7. **可搜索右键菜单**
   - 右键菜单顶部必须保留实时 `搜索...` 过滤框，覆盖视频画面截帧操作（设封面/拷贝/保存）、打开/定位、添加至文件夹、置顶、设文件夹封面、重命名、复制文件/路径与同步删除。

---

## 3. 每次迭代的标准递进流程（开发 → 校验 → 打包 → 发版）

### 第一步：接手前先读交接日志
- 阅读 [`HANDOFF_LOG.md`](./HANDOFF_LOG.md) 顶部最近 2–3 条记录，确认当前版本号、已完成功能、已知问题与既定下一阶段方向。

### 第二步：开发与本地强制校验
任何代码改动提交前，必须全部通过以下检查且 **0 错误、0 警告**：

```bash
. /workspace/.folio-dev/env.sh
cargo check --manifest-path crates/folio-core/Cargo.toml
cargo test --manifest-path crates/folio-core/Cargo.toml
cargo check --manifest-path crates/folio-gpui/Cargo.toml
cargo test --manifest-path crates/folio-gpui/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml
actionlint .github/workflows/gpui-windows.yml .github/workflows/release-windows.yml
```

无 actionlint 时至少用 YAML 解析器检查语法。Windows API 变更须在 windows-latest 验证，并区分编译、自动测试和实机结果。

### 第三步 版本管理

按 SemVer 管理版本。保持 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`crates/folio-core/Cargo.toml` 与 `crates/folio-gpui/Cargo.toml` 五处一致。

### 第四步 Windows 发布

默认提交功能分支并走 PR。仅在用户明确授权发版后，从已确认的提交推送版本标签。Windows 本地构建与授权发布命令如下。

```bash
cargo build --release --manifest-path crates/folio-gpui/Cargo.toml
version=$(node -p "require('./package.json').version")
git tag "v$version"
git push origin "refs/tags/v$version"
```

`gpui-windows.yml` 在 v 标签或手动指定匹配的 tag 时创建或更新 Release，上传 GPUI x64 便携版和剪藏扩展 ZIP。手动不填 tag 仅构建。仅在可信构建传入 Google OAuth 凭据，禁止写入仓库或日志。旧 NSIS 工作流仅手动启用。发布后核实两项资产及 EXE 的 SHA-256 摘要。

## 4. 强制交接记录与返回规范（多模型协作核心）

为了保证切换会话窗口或切换不同 AI 模型时上下文不丢失，**每次完成功能更新或发版后必须执行两件事**：

1. **在 [`HANDOFF_LOG.md`](./HANDOFF_LOG.md) 最顶部（倒序）追加一条记录**，包含：
   - 日期、版本号（及 Commit / Tag / Release 链接）
   - **本次更新说明**（面向用户 + 面向开发者的具体改动与原因）
   - **关键修改文件**（准确路径）
   - **校验与打包状态**（TS / Vite / Rust check & test / CI / Windows NSIS 安装包产出）
   - **已知限制 & 下一步修改方向**（明确留给下一个模型接续的优先级列表）
2. **在最终回复用户时，必须返回**：
   - 本次清晰可读的 **更新说明**（同步写入 Release Notes 与 `HANDOFF_LOG.md`）
   - 若已发版：版本号、Windows `.exe` 下载链接与编译状态
   - 明确的 **下一步可迭代方向**，方便用户直接在新窗口复制或继续推进
