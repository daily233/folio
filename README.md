<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="88" height="88" alt="Folio" />

<h1>Folio</h1>

<p><strong>本地优先的 GPU 加速视觉素材库 · 无限情绪画布 · 多模态 AI 与导演分镜工作台</strong></p>

<p>
  <a href="https://github.com/daily233/folio/releases/latest">
    <img src="https://img.shields.io/github/v/release/daily233/folio?color=38bdf8&label=Latest%20Release&style=flat-square" alt="Latest Release" />
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%20x64-0ea5e9?style=flat-square" alt="Windows x64" />
  <img src="https://img.shields.io/badge/Engine-Pure%20Rust%20%2B%20GPUI-f97316?style=flat-square" alt="Pure Rust + GPUI" />
  <img src="https://img.shields.io/badge/Storage-Local--First%20SQLite-22c55e?style=flat-square" alt="Local-First" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-MITNC--1.1-ef4444?style=flat-square" alt="License: MITNC-1.1" />
  </a>
</p>

<p>
  <a href="#快速安装">立即下载</a> ·
  <a href="#核心亮点">核心亮点</a> ·
  <a href="#ai-画布与故事板工作流">AI 与故事板</a> ·
  <a href="#本地-comfyui-与深度贴图">ComfyUI 与深度</a> ·
  <a href="#架构与本地开发">本地开发</a>
</p>

</div>

---

## 为什么选择 Folio？

Folio 是专为**视觉设计师、概念美术、影视分镜师与 AI 创作者**打造的 Windows x64 原生桌面创作工具，用**纯 Rust + GPUI** 硬件渲染构建，将**素材管理、参考板排版、专业调色深度、AI 生图放大与故事板导出**整合进同一个极速工作台。

- **原生 GPU 渲染，告别卡顿与内存焦虑**：无 Electron / WebView 壳子负担，大图秒开、万级素材库丝滑检索、无限画布 20%–800% 缩放跟手顺滑。
- **本地优先，原文件零侵入**：你的图片、视频、工程文件原封不动保存在你自己的文件夹中，不加密、不打包黑盒；索引集中存于库内 `.folio/folio.db`，随时原生拖出到 Photoshop / Premiere / After Effects / Blender 等任意软件。
- **从灵感到成片的一站式闭环**：网页一键剪藏直投画布 → 无限画布排布调色与便签批注 → 多模态 Agent 读图/读视频/读文档生成分镜 → 节点式生图与本地 ComfyUI 超分放大 → 一键导出 8K 拼图、画布全景或专业多页分镜 PDF。

---

## 核心亮点

### 1. 极速本地素材库与智能整理

| 能力 | 亮点说明 |
| --- | --- |
| **全媒介统一预览** | 覆盖图片、视频（支持快捷键抓取当前帧）、音频、文档（PDF / DOCX / XLSX / PPTX / Markdown 精确视觉折行划选复制）、3D 模型与设计工程文件。 |
| **以色彩搜图** | 右侧详情抽屉 5 色主色板支持左键即筛，按视觉感知色距全库检索并排序近似色调参考图，右键复制十六进制色值。 |
| **感知哈希查重清理** | 内置本地 64 位 dHash 相似图/重复图扫描，三档相似度分组、自动推荐保留最高分辨率原图，具备画布引用全量保护，安全移入系统回收站。 |
| **AI 批量打标与摘要** | 多选素材一键调用视觉模型自动补充标签与中文摘要，实时进度可取消，严格保留手写备注与原始只读元信息。 |
| **原生拖出与可选同步** | 支持原文件直接拖入外部软件、彩色标签、置顶、文件夹归档、自定义全局快捷键，并支持可选 Google Drive 同步。 |

### 2. GPU 加速无限画布 & 专业视觉工具

- **智能排版与导出**
  - 拖拽自动吸附对齐参考线（按住 `Alt` 临时关闭）、组合分组与精确边缘/角点缩放。
  - **1080p / 2K / 4K / 8K 拼图导出**（原位布局 & 紧贴布局），支持直接保存或 **Windows 原生无损 PNG + DIB 双格式剪贴板复制**（完整保留透明通道，8K 超大拼图也能稳定复制不报错）。
  - **画布高清全景图 PNG 导出**（长边最高 8192px），完整保留每张图的调色、裁切、翻转、深度效果、便签与矢量画笔。
- **非破坏性专业调色与对比**
  - 右键打开**达芬奇式三色轮调色盘**，并集成快捷工具栏：**聚焦 / 裁切 / 水平翻转 / 垂直翻转 / 黑白灰度 / 卷帘对比画面**；全部处理均以无损方式实时生效并可按原分辨率复制，绝不修改磁盘原件。
- **自适应便签 & 抗锯齿矢量标注**
  - 按 `T` 随手在选区或光标处新建透明便签，自动记忆字体、字号与对齐样式，随文字双向自适应宽高；配套 SDF 圆头抗锯齿画笔、箭头、矩形与橡皮擦。

---

## AI 画布与故事板工作流

### 3. 全媒介右侧 AI Agent 与专业故事板

- **直接读懂你的全部参考素材**：支持将画布上的**图片、本地视频（后台按时间轴多帧采样，FFmpeg / Windows Media Foundation 双引擎）、PDF 与 Office 文档（扫描件自动页面渲染）以及画布便签**混合附加给 Agent 分析讨论。
- **左便签 + 右镜头故事板工作流**：
  - 用自然语言即可在画布生成整齐排布的分镜便签并自动打组——**默认只出便签不消耗生图额度**，确认脚本后按需点击补图即可在每个镜头右侧精准生成对应画面。
  - 支持将新图、贴图、画笔标注或补充便签直接叠放在镜头画面上方，导出时按画布真实层级（`z_index`）完整合成。
  - 全仓统一收口为单一 **「导出故事板」** 入口（Agent 卡片、分组右键、多选右键一致），导出时自由选择 **高清 PNG 长图** 或 **多页 A4 专业分镜 PDF**（纯 Rust 生成，零外部依赖）。
- **克制清爽的长对话体验**：对话记录、折叠状态、故事板映射与用量统计**按画布独立持久化**；旧消息默认折叠为紧凑单行、支持局部划选复制、左侧拖拽顺滑调宽（`280–680px`）、单图标悬停查看上下文与多模型消耗明细。

### 4. 画布节点式 AI 生图与多接口扩展

- 在画布中直接拖线引用参考图进行文生图 / 图生图；支持精简连线隐藏模式、成图暗态只读提示词与模型标识回溯、一键复现配方重新生成。
- 统一接入并管理多种模型接口：**Gemini**、**OpenAI 兼容接口**、**DeepSeek**、**本地 Codex CLI**、**自定义 CLI** 与 **本地 ComfyUI**，支持原生**模型思考等级滑块**与品牌小图标识别。

---

## 本地 ComfyUI 与深度贴图

- **本地 ComfyUI 静默托管**：在设置中配置一次本地 ComfyUI 目录与端口后，Folio 即可在后台按需静默拉起服务（无黑框、不自动弹浏览器），支持一键释放显存并在软件退出时自动清理进程树。
- **模型自适应超分放大 UI**：针对 `SeedVR2 3B` / `VOSR2 1.4B` 等超分工作流提供独立清爽界面（支持放大倍数与 `1080p / 2K / 4K / 8K` 目标分辨率、实时像素估算、网页版工作流 JSON 自动转换与真实队列中断取消）。
- **本地 AI 深度贴图（Depth Anything）**：内置高精 **`Large`**（图片默认）与极速 **`Small FP16`**（视频默认），支持 DirectML GPU 硬件加速、实时视频深度预览与深度视频/图片导出。

---

## 灵感探索与浏览器剪藏

- **全网灵感探索**：内置 Wallhaven、Pinterest、Bilibili、Sketchfab、Artic 与 Civitai 聚合检索，一键大图查看或剪藏入库（实际访问受目标站点登录与网络环境影响）。
- **Chrome / Edge 浏览器剪藏扩展**：支持一键入库或**直投当前打开的 Folio 画布**（按统一画布基准尺寸自动避让落位，并完整保留来源链接与提示词）；未打开画布时自动平滑回退保存到素材库。

---

## 快速安装

前往 [GitHub Releases](https://github.com/daily233/folio/releases/latest) 下载最新版本（Windows 10 / 11 x64）：

1. **桌面客户端**：下载 `Folio_X.Y.Z_x64-setup.exe`，双击安装或直接覆盖升级（完整保留原有素材库、接口设置、快捷键与缓存）。
2. **浏览器剪藏扩展**：
   - **推荐方式**：安装并打开 Folio 后，在「设置」中一键释放扩展到固定目录，再在 Chrome / Edge 的 `chrome://extensions` 开启开发者模式并加载该目录，后续升级桌面端即可自动同步扩展。
   - **手动方式**：也可直接下载同版本的 `Folio-Clipper-Extension_X.Y.Z.zip` 解压加载。
   - > ⚠️ 释放后的固定扩展目录包含本机回环鉴权令牌，请勿分享给他人。

---

## 架构与本地开发

| 目录 | 职责 |
| --- | --- |
| [`crates/folio-gpui`](crates/folio-gpui/README.md) | 纯 Rust + GPUI Windows 桌面客户端（窗口、无限画布、AI 节点、Agent、调色/深度/视频/导出引擎） |
| [`crates/folio-core`](crates/folio-core/) | 共享核心引擎（SQLite 数据库、素材扫描、dHash 查重、文档提取、AI 协议、探索、剪藏服务与云同步） |
| [`extensions/folio-clipper`](extensions/folio-clipper/) | Chrome / Edge 浏览器剪藏扩展（经本地回环服务与桌面端通信，支持入库与直投当前画布） |
| `src-tauri/` | 兼容层（仅保留构建与版本同步，不引入 GPUI） |
| `src/` | 历史前端代码（已冻结，禁止修改） |

### 构建与校验

准备 `stable` Rust 工具链与 Node.js（Windows 需 MSVC 及包含 `fxc.exe` 的 Windows SDK；Linux 需 `libxkbcommon-x11`、`X11` 与 `ALSA` 开发库）。使用云开发环境时先执行 `. /workspace/.folio-dev/env.sh`：

```bash
# 运行 GPUI 桌面端
cargo run --locked --manifest-path crates/folio-gpui/Cargo.toml

# 全量静态检查与单元测试
cargo check --manifest-path crates/folio-core/Cargo.toml
cargo test  --manifest-path crates/folio-core/Cargo.toml
cargo check --manifest-path crates/folio-gpui/Cargo.toml
cargo test  --manifest-path crates/folio-gpui/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml
node tests/clipper.mjs
```

Windows 正式版由 [`.github/workflows/gpui-windows.yml`](.github/workflows/gpui-windows.yml) 自动构建并发布。参与开发前请先阅读 [`AGENTS.md`](AGENTS.md) 与 [`HANDOFF_LOG.md`](HANDOFF_LOG.md)。

---

## 许可协议

本项目采用 **[MIT + No Capture License (MITNC-1.1)](LICENSE)**（`LicenseRef-MITNC-1.1`，源码可用协议）：

- **个人、团队与商业用户完全免费自由使用**：允许自由使用、复制、修改、分发与商业化（`NC` 指 *No Capture*，并非禁止商用）。
- **排除不对称封锁的 AI 实验室**：保留对任何利用公开知识训练通用大模型、却对公众施加不对称研究限制或 VIP 门控的受控实体的全部权利（含文本与数据挖掘权利保留）。
- **不影响普通用户的正常 AI 工具使用**：非受限用户可自由在任意 AI 工具中使用本项目代码。
