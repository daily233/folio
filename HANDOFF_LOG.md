# HANDOFF_LOG.md — 跨会话 / 跨模型更新交接日志

## [2026-12-27] v0.2.0 — 拖入导入、内置文档阅读、资产库迁移与 Google 账号登录
- **Commit / Release**：[3757970](https://github.com/daily233/folio/commit/375797045d05a5929630f6db105b6bcefbd21920) · [7281c13](https://github.com/daily233/folio/commit/7281c1391caaf5b7bd7dacaaa8fab1239d4a4ad3) · 分支 `codex/v0.2.0-release` · 尚未打 Tag 或发布。
- **本次更新说明（同步至 Release Notes）**
  - 支持从资源管理器直接拖入多个文件和多级文件夹。按系统缩放定位侧栏目标，未命中则导入当前目录或根目录。跳过库内路径、包含当前库的上级目录、链接及扫描器忽略的隐藏项，重名自动避让。扫描后镜像本次新增目录与文件，Drive 出错时保留本地副本并记录待同步状态。
  - 文档在三种布局下均可单击在中间画布阅读。离线 PDF.js 通过本地字节加载，支持翻页、缩放、适宽、提取正文和复制。Vite 随包提供 worker、CMap 及标准字体。保留左右栏、默认应用入口与原有直拖交互。
  - 支持 DOCX 标题、段落和表格文字，PPTX 分页要点，XLSX/XLS/ODS/CSV 多表阅读，中文文本编码回退、JSON 排版、基础 RTF 文本、搜索高亮、复制及右侧摘要。旧 DOC/PPT 仅展示基础信息。
  - 从侧栏或 Drive 设置更改存储路径，支持手动输入、选择文件夹、最近 8 个目录与恢复默认。配置原子写入应用配置目录的 `app_config.json`，启动时不可用则回退到 Documents/FolioVault。
  - 可复制整库到空目录，释放监听与 SQLite 连接后复制多级素材及 .folio，在新库重映射素材、封面并扫描。原库保留。
  - Google 登录支持切换账号、退出及折叠的高级配置。凭据按自定义、运行期、编译期顺序选择。发布工作流读取同名 Secrets，缺省时可用自定义 Desktop 凭据。
  - 通过 opener 修复 Windows 授权参数截断，增加 PKCE S256、state 与取消授权提示。令牌提前 60 秒刷新，401 最多重试一次，刷新结果写回 SQLite。
- **修改文件**：`package.json`、`package-lock.json`、`.github/workflows/release-windows.yml`、`src-tauri/{Cargo.toml,Cargo.lock,tauri.conf.json}`、`src-tauri/src/{lib,storage,commands,db,models,drive_sync,updater,scanner,documents}.rs`、`src/App.tsx`、`src/components/{Sidebar,DriveSyncModal,VaultSettingsModal,AssetCard,InCanvasViewer,DocumentViewer,InspectorDrawer}.tsx`、`src/lib/{tauri,fileTypes}.ts`、`vite.config.ts`、`src/index.css`、`src/types/vault.ts`、`HANDOFF_LOG.md`。
- **验证与打包状态**：Linux Cloud 按顺序通过 npm run typecheck、npm run build、cargo check、cargo test，14 项测试全部通过，零错误、零警告。已核对 dist 离线 PDF 资源。含递归导入、重名与自拖过滤、DOCX/XLSX/PPTX/CSV/TXT/PDF 样本、迁移、PKCE、回调与本地 HTTP 401 重试持久化。分支推送不触发 main CI，Windows NSIS 尚未构建。
- **已知限制**：PDF 上限 50 MiB，正文视图最多 300 页、约 50 万字符。Office 上限 24 MiB，CSV 上限 8 MiB，表格最多 32 张、每张 200 行 × 50 列，文本读取 512 KiB。Office 以内容为主，未复刻原版式。批量导入中断会保留已完成文件。迁移拒绝非空目标、符号链接和特殊文件，失败可能留下部分副本。浏览器使用内存演示。尚未实测 Windows、真实 Google 账号和安装包。桌面程序内置凭据可被提取，令牌仍保存在库内 SQLite，迁移副本须妥善保管。
- **下一步修改方向**
  1. 配置 FOLIO_GOOGLE_CLIENT_ID 与按需配置 FOLIO_GOOGLE_CLIENT_SECRET，在 Windows 验证高 DPI 拖入和拖出、WebView2 离线 PDF 阅读、真实登录、换号、重启和跨盘迁移。
  2. 合入 main 并确认 CI 后推送 v0.2.0 标签，核验 NSIS 安装包和中文 Release Notes。
  3. 补充迁移进度、失败清理及系统凭据保管，继续推进 Drive 增量同步。

---

> **规则**：最新记录始终追加在最顶部（倒序）。任何模型在开始开发前先读顶部记录；每次代码修改或发版后，必须按下方模板补充新条目并推送到 `main`，以确保后续窗口和其他模型能准确读取本次更新内容、打包状态与修改方向。

### 条目模板
```markdown
## [YYYY-MM-DD] vX.Y.Z — 一句话标题
- **Commit / Release**：`commit-hash` / Release 链接（如已发版）
- **本次更新说明（同步至 Release Notes）**：
  - 新增 / 优化 / 修复要点
- **修改文件**：列出关键文件路径
- **验证与打包状态**：typecheck / build / cargo check & test / Windows NSIS 安装包
- **已知限制 / 注意事项**：不可破坏的约定或待补齐点
- **下一步修改方向（供后续会话接续）**：按优先级列出 2–4 项
```

---

## [2026-12-27] v0.1.0 — 初始版本落地 + 检查更新 + Windows x64 安装包发布
- **Commit / Release**：`d44bddc` → `db3e3fe` · Tag `v0.1.0` · https://github.com/daily233/folio/releases/tag/v0.1.0
- **本次更新说明（已同步至 Release Notes）**：
  - **新增**：Eagle 风格三栏桌面工作台（Tauri v2 + Rust + React 19 + TS + Tailwind v4），支持瀑布流 / 网格 / 轻量列表视图与可折叠筛选条。
  - **新增**：左侧「文件类型」分类 + 1.65px 彩色线性图标多级文件夹树；新建/移动/删除分类与文件均与本地磁盘目录及 Google Drive 1:1 镜像同步。
  - **新增**：零按钮界面直拖——窗内拖至左侧文件夹完成物理归类，拖至窗口边缘自动交接 Rust 原生 `drag`（Windows OLE）向外部软件交付无损原文件。
  - **新增**：单击视频/文档/3D/音频直接在**中间画布原地展开**，左侧分类栏与右侧信息/备注抽屉全程常驻；不兼容编码提供 `在默认应用打开` 兜底。
  - **新增**：可搜索右键菜单（顶部实时搜索过滤），支持视频帧设封面/拷贝/保存、打开/定位、添加至文件夹、置顶、设文件夹封面、重命名、复制原文件/路径与云端同步删除。
  - **新增**：非图/视频文件的轻量架构线框卡片 UI（PDF / XLSX / PPTX / TXT / BLEND / WAV / PSD）。
  - **新增**：内置「检查更新」功能（`src-tauri/src/updater.rs` + `src/components/UpdateModal.tsx`），启动静默检测 + 手动检查 GitHub Releases 最新版本，支持流式下载 `.exe` 安装包（带进度条）并自动拉起 NSIS 覆盖安装。
- **核心文件**：
  - Rust 后端：`src-tauri/src/{lib.rs,models.rs,db.rs,scanner.rs,watcher.rs,drag.rs,drive_sync.rs,commands.rs,updater.rs}`
  - React 前端：`src/{App.tsx,index.css,types/vault.ts,lib/{fileTypes.ts,folderTree.ts,tauri.ts},components/{Icons.tsx,Sidebar.tsx,AssetCard.tsx,InCanvasViewer.tsx,InspectorDrawer.tsx,ContextMenu.tsx,NewFolderModal.tsx,DriveSyncModal.tsx,UpdateModal.tsx}}`
  - CI 与发布：`.github/workflows/{ci.yml,release-windows.yml}`、`src-tauri/tauri.conf.json`
- **验证与打包状态**：
  - `npm run typecheck` & `npm run build`：通过
  - `cargo check` & `cargo test`（含 `db::tests::folder_tree_and_asset_crud` 与 `updater::tests::semver_comparison`）：0 警告通过
  - GitHub Actions `CI`（Windows x64 Rust Check + Frontend Build）：通过
  - GitHub Actions `Build Windows Release`（`v0.1.0`）：通过，已发布 `Folio_0.1.0_x64-setup.exe`（4.5 MB）
- **已知限制 / 注意事项**：
  - 视频缩略图与悬停划动目前依赖 WebView2 `<video>` 原生解码；对于 ProRes `.mov` / `.mkv` 等 WebView 不支持的编码，尚未集成 FFmpeg 后台抽帧/雪碧图（Sprite Sheet）生成。
  - Google Drive 同步目前实现了 OAuth2 授权、目录镜像、上传/移动/重命名/删除（本地 → 云端）；云端到本机的增量双向拉取（`changes.list` 后台轮询与冲突合并）尚未开启。
  - Excel / PPT 卡片与中间画布目前为轻量骨架占位，尚未解析真实表格单元格或首页缩略图。
  - 文件夹右键菜单（重命名/改图标颜色/删除分类）尚未在左侧树节点上绑定。
- **下一步修改方向（供后续会话优先接续，建议下一版 `v0.1.1` / `v0.2.0`）**：
  1. **视频缩略图与 FFmpeg 抽帧管线（高优先级）**：检测本机或随包可选 FFmpeg，为所有视频（含 ProRes/MKV）后台生成静态封面与横向雪碧图，实现零延迟悬停划动抽帧（Hover Scrub）并自动读取真实时长/FPS/分辨率。
  2. **左侧文件夹右键菜单 + 拖拽排序**：支持右键文件夹修改图标/颜色、重命名（同步本地磁盘 + Google Drive）、删除文件夹、在资源管理器打开目录。
  3. **Google Drive 双向增量同步 & 后台队列**：增加 `changes.list`（`pageToken`）定时拉取云端新增/删除变更、上传进度队列与断网重试机制，并把标签/备注/评分元数据也同步到云端 `.folio/meta.json`。
  4. **全局快捷搜索（`Ctrl+K`）与多维检索增强**：支持按色相相似度检索（结合已提取的 5 色主色板）、标签页集中管理、以及 PDF 首页缩略图 / Excel 真实表格预览。
