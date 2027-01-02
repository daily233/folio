# HANDOFF_LOG.md — 跨会话 / 跨模型更新交接日志

## [2027-01-02] v0.6.30 — 修复星空滑块拖拽被浮层 occlude 拦截的问题

- **正式发布（已完成）**：Codex Cloud 分支 `codex/v0.6.30-slider-capture-fix`（功能提交 `09a79610`，合并提交 `9fa27577`） · Tag `v0.6.30` · https://github.com/daily233/folio/releases/tag/v0.6.30 · 单次快速发布通道 `Folio GPUI Windows`（Run `53291105173`，总耗时 13 分 55 秒，一次全绿）与 `CI`（Run `53291104925`）双绿通过；已发布 `Folio_0.6.30_x64-setup.exe`（18.17 MB，`sha256:84519c146894d5509eff3973826b07109db189a4717cfb715e47876a700b41ff`）与 `Folio-Clipper-Extension_0.6.30.zip`（0.02 MB，`sha256:494549cbf010f05fc40ef6c532606e27f6031e16045b9d7d72a56b08d10bb549`），已更新清爽中文 Release Notes。

- `crates/folio-gpui/src/ui.rs`：修复 GPUI `.occlude()` 浮层/弹窗拦截根容器冒泡 `on_mouse_move` / `on_mouse_up` 导致滑块只能点击不能拖拽的问题，将 `s.effort_drag` 的移动与松手事件统一迁入窗口级 `w.on_mouse_event` + `phase.capture()`；同时区分直接抓圆钮（`threshold = 0.`，1px 即时跟手）与点空白轨道（保留平滑过渡）、边缘拖出精准贴底，并新增 3 项拖拽/偏移/点击回归测试。
- `crates/folio-gpui/src/main.rs`：窗口失焦（`!w.is_window_active()`）时自动调用 `s.finish_slider()` 归位，避免切窗卡在按住状态。
- 本机 Windows 全量测试零警告零失败：`folio-gpui` 19 + 256 项通过、`folio-core` 136 项通过（1 忽略）；清单与锁文件同步 `0.6.30`，`src/` 未改，`src-tauri/` 仅同步版本。

## [2027-01-02] v0.6.29 — 星空滑块连续滑动磁吸 + 外部选中图片抽屉栏显示标注

- **正式发布（已完成）**：Codex Cloud 分支 `codex/v0.6.29-slider-and-drawer-marks`（功能提交 `34258ef`，合并提交 `d637140c`） · Tag `v0.6.29` · https://github.com/daily233/folio/releases/tag/v0.6.29 · 单次快速发布通道 `Folio GPUI Windows`（Run `53283488070`，总耗时 15 分 18 秒，一次全绿）与 `CI`（Run `53283487927`）双绿通过；已发布 `Folio_0.6.29_x64-setup.exe`（18.17 MB，`sha256:1b2266a4b87be6eaf432feda5d6f8516a14aca1c98463c7c3b7edbe680288188`）与 `Folio-Clipper-Extension_0.6.29.zip`（0.02 MB，`sha256:eb25cb325c8d91e9b55ab0c3f69c2fe7e2479a108ef17a717337686f60ab7a85`），已更新清爽中文 Release Notes。

- `crates/folio-gpui/src/{ui.rs,main.rs,settings_ai.rs,board/agent.rs,board/nodes.rs}`：为三处星空滑块（Agent 推理等级、Agent/画布生图画质等级、接口设置页推理等级）独立接入 `SliderAnim` 与单调正弦磁吸曲线 `magnetic_ratio`，支持连续拖拽跟随、经过档位磁吸阻尼与实时档位切换，以及松手/点击 140ms 三次缓出平滑归位，并在 `main.rs` 动画循环结束后自动回收已归位状态。
- `crates/folio-gpui/src/{annotations.rs,drawer.rs,ui.rs}`：移除 `sync_marks` 与 `drawer.rs` 对 `self.preview` 的前置限制，并统一多选「查看单条」回退素材选择；在素材库外部选中带标注图片时右侧抽屉直接显示完整标注列表（编辑、删除实时同步 SQLite 与 `annotation_index`），外部自动清除 `drawing`/`drag`/`hovered`/`pulse`/`fx` 避免误入框选或空跑脉冲动画。
- 本机 Windows 全量测试零警告零失败：`folio-gpui` 19 + 253 项通过（含 4 项新增滑块磁吸与外部抽屉单测）、`folio-core` 136 项通过（1 忽略）；清单与锁文件同步 `0.6.29`，`src/` 未改，`src-tauri/` 仅同步版本。

## [2027-01-02] v0.6.28 — 修复右侧 Agent 发送按钮被挤出与画布生图生成按钮右对齐

- **正式发布（已完成）**：合并提交 `01507829`（本地零 Codex 额度直改，修复右侧 Agent 底部发送按钮在默认/窄宽度下被挤出可视区，以及画布生图节点缩短模型下拉框后遗留的「生成」按钮左偏位移，Windows 404 项测试零警告一次全绿） · Tag `v0.6.28` · https://github.com/daily233/folio/releases/tag/v0.6.28 · 单次快速发布通道 `Folio GPUI Windows`（Run `53274660996`，总耗时 15 分 38 秒，一次全绿）与 `CI`（Run `53274661155`）双绿通过；已发布 `Folio_0.6.28_x64-setup.exe`（18.19 MB，`sha256:e3bdc06b2f911b64a4a349fc0c2c22efd0c9e21d72eb039d6cd95390bafab398`）与 `Folio-Clipper-Extension_0.6.28.zip`（0.02 MB，`sha256:0eb3e075314c8a7912a3765fed45d0cd5f5b3bdaa7a87ef4f067d4442910110a`），已更新清爽中文 Release Notes。

- `crates/folio-gpui/src/board/agent.rs`：为 `composer`、外层容器与 `toolbar` 补齐 `.w_full().min_w_0()`；为 `agent-models` 加上 `.min_w_0().flex_shrink().overflow_hidden()` 并调整各胶囊的窄宽度响应阈值（模式文字 `>= 380px`、技能文字 `>= 440px` 且窄态保留紫色激活圆点、模型短名 `>= 310px` 且支持平滑截断），确保 `send-agent` 在最小 `280px` 至最大 `680px` 全宽范围内始终完整贴齐右缘。
- `crates/folio-gpui/src/board/nodes.rs`：为画布 AI 节点 `creation(...)` 底部 `bar()` 补齐 `.w_full().min_w_0().gap_1p5()`，为参数与框选开关固定 `.flex_shrink_0()`、模型下拉设为 `.w(px(148.)).flex_shrink().min_w_0()`，并在「生成」按钮前插入 `div().flex_1().min_w_0()` 弹性占位，修复自 `v0.6.22` 遗留的生成按钮左移问题。
- 本机 Windows 全量测试零警告零失败：`folio-gpui` 19 + 249 项通过、`folio-core` 136 项通过（1 忽略）；清单与锁文件同步 `0.6.28`，`src/` 未改，`src-tauri/` 仅同步版本。

## [2027-01-02] v0.6.27 — 生图内置暗态流动 F 进度、流动星空滑轨与统一暗黑浮层

- **正式发布（已完成）**：合并提交 `3284106f`（本地零 Codex 额度直改，含生图点击自动收起对话框 + 放大暗态单色 Folio F 轮廓沿路径流动呼吸 + 底部内置进度轨、常驻流动紫色星空滑轨与顶到底端点几何、模型+推理等级合并卡片、生图参数与画质星空滑轨、工作模式与技能选择+开关合并卡片，Windows 404 项测试零警告一次全绿） · Tag `v0.6.27` · https://github.com/daily233/folio/releases/tag/v0.6.27 · 单次快速发布通道 `Folio GPUI Windows`（Run `53272325292`，总耗时 12 分 27 秒，一次全绿）与 `CI`（Run `53272325165`，2 分 36 秒）双绿通过；已发布 `Folio_0.6.27_x64-setup.exe`（18.18 MB，`sha256:252296fe7c07f62c59476f3ec0ef88bf380e984f9ce4edb1f3e1a8220bde7699`）与 `Folio-Clipper-Extension_0.6.27.zip`（0.02 MB，`sha256:6cc3c1262a5f3eddd128d27128e52e3050418cf8c88dc77b1d8bc0a477716a72`），已更新清爽中文 Release Notes。

- 本轮由本地直改完成（0 Codex 额度）。`generation.rs` 与 `board/nodes.rs` 重构画布 AI 生图节点：点击「生成」自动收起下方输入对话框；未生图与生图中统一使用暗炭底图 + 放大暗态单色 Folio「F」轮廓（无彩色方块），生图时沿「F」轮廓路径持续流动呼吸光效，底部贴边内置一体化进度条、耗时与取消按钮。
- `ui.rs` 新增常驻流动紫色星空滑轨 `nebula_slider`（流光紫云渐变 + 16 颗持续漂移闪烁星点），修正滑块端点几何使最低档与最高档滑块真正顶到底部左右两端；`main.rs` 接入零闲置功耗的按需帧刷新。
- `board/agent.rs` 与 `board/nodes.rs` 全面统一暗黑浮层风格：将「模型选择」与「推理等级」合并为单卡片（列表内联蓝紫推理角标 + 底部常驻流动星空滑轨）；重构「生图参数（分辨率/比例/张数/画质星空滑轨）」、「工作模式（Agent/图片生成）」与画布生图模型下拉；将「技能选择」与「技能生效开关」「生图自动放画布」合并为单一技能卡片，精简 Agent 底部工具栏。
- 本机 Windows 全量测试零警告零失败：`folio-gpui` 19 + 249 项通过、`folio-core` 136 项通过（1 忽略）；清单与锁文件同步 `0.6.27`，`src/` 未改，`src-tauri/` 仅同步版本。

## [2027-01-02] v0.6.26 — 放开自定义别名及 GPT Image 2.x/2.5/2.6 高分辨率尺寸

- **正式发布（已完成）**：合并提交 `6d02db7e`（本地零 Codex 额度直改，放开自定义路由别名如 `Openai2.6` 及 `gpt-image-2`/`2.5`/`2.6` 全部 16 倍数 2K/4K 实际像素尺寸请求与五档画质，仅对旧 1K 模型保留旧尺寸，官方 Seedream 与 Gemini 零改动，Windows 全量测试一次全绿） · Tag `v0.6.26` · https://github.com/daily233/folio/releases/tag/v0.6.26 · 单次快速发布通道 `Folio GPUI Windows`（Run `53268669082`，总耗时 11 分 41 秒，一次全绿）与 `CI`（Run `53268669089`，2 分 41 秒）双绿通过；已发布 `Folio_0.6.26_x64-setup.exe`（18.12 MB，`sha256:0cdd13f3a1ddeadfdf23fc20e61d628376f2966d316a4f66fbb201d259dcb048`）与 `Folio-Clipper-Extension_0.6.26.zip`（0.02 MB，`sha256:7bf7fba1afa1062e70298ae742eae7e08b4e70535fd1492f3c225a42054f3a01`），已更新清爽中文 Release Notes。

- 本轮由本地直改完成（0 Codex 额度）。`crates/folio-core/src/ai/gpt_image.rs` 与 `ai.rs` 将高分辨率 16 倍数自定义 `WxH` 尺寸逻辑由窄白名单改为仅排除已知旧 1K 固定尺寸模型（`dall-e-2`、`dall-e-3`、`gpt-image-1*`），彻底修复中转站自定义路由别名（如 `Openai2.6`）以及 `gpt-image-2`、`gpt-image-2.5-*` 在界面选择 2K/4K 时仍被回落为 1K（`1024x1024`/`1536x1024`）的问题。
- 同步按 AiHubMix 实时 Schema 调整画质档位：`gpt-image-2` / `gpt-image-2-free` 保持 `low/medium/high`，`gpt-image-2.5*` / `2.6*` 及自定义别名统一开放 `low/medium/high/xhigh/max`；官方火山 Seedream 与 Google Gemini 通道保持零改动、零限制。
- 本机 Windows `cargo test --manifest-path crates/folio-core/Cargo.toml` 136 项全绿通过（1 忽略），同步 10 份清单/锁文件至 `0.6.26`，`src/` 未改动，`src-tauri/` 仅同步版本与锁文件。

## [2027-01-02] v0.6.25 — 成图尺寸追踪和参考图选择器

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.25-image-size-report) 基于 c3a1862，版本清单及锁文件已同步，兼容层只改版本。

- core 的 ai.rs 与 ai/gpt_image.rs 统一 OpenAI 兼容生图、编辑和尺寸显示的 size 计算，扩大自动和固定尺寸小图提醒覆盖范围。models.rs 通过可选字段保留新成图请求尺寸。GPUI board/nodes.rs、board/agent.rs 在画布成图卡片显示请求和返回尺寸，重新生成时清除上次记录。修复画布添加图片和参考图选择器在调试构建中重复注册悬停样式的问题。
- 已按反馈在隔离 GPUI 测试库用 3072 × 2048 参考图、2K、16:9、极高、gpt-image-2.6-sunburst 操作节点。回环 HTTP 服务器确认 /v1/images/edits 表单 size 为 2560x1440，quality 为 xhigh，收到完整参考图。模拟返回 1536 × 1024 后，左上角显示实际尺寸，提示消失后成图卡片仍可见两组尺寸。新增对应回归测试。未调用 AiHubMix 付费接口，用户的真实请求和降档原因仍待核实。未更改指令、放大成图或自动重试。
- Linux 核心库 143 项通过、1 忽略，GPUI 19 + 248 项通过。三处 cargo check、剪藏测试、JS 语法、工作流 YAML 和 git diff --check 通过。
- **正式发布已完成** [v0.6.25](https://github.com/daily233/folio/releases/tag/v0.6.25) · 功能提交 16074ff · 合并提交及标签 a03ec74。[Windows 发布](https://github.com/daily233/folio/actions/runs/53260666281) 和 [CI](https://github.com/daily233/folio/actions/runs/53260664624) 均成功。已核对最新正式版、中文说明、两份附件下载大小和 SHA-256，扩展 ZIP 完整且内部版本正确。维护者明确不希望将输出尺寸或扩图要求插入提示词，继续通过独立 API 参数传递。
- Folio-Clipper-Extension_0.6.25.zip · sha256:68a79e25262bfe7c5b3b73f85414d0dfd9b690cf07933be056af4d428adf9e7b
- Folio_0.6.25_x64-setup.exe · sha256:450d0efceff220fcd940d898c229af36b179de9cdec3d467aa9e83ef38b69599

## [2027-01-02] v0.6.24 — GPT Image 2.6 实际请求尺寸与画质

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.24-gpt-image-size) 基于 9a84ba2。清单及锁文件同步 0.6.24，兼容层只改版本。

- core 的 ai.rs、ai/gpt_image.rs 将 GPT Image 2.6 的尺寸用于生成和编辑请求，自动比例取首张参考图，无图时按方图。尺寸按 16 的倍数以及最长边、总像素和宽高比限制计算。4K 方图为 2880 × 2880。新增 max，保留 xhigh。
- GPUI board/agent.rs、board/nodes.rs 共用画质选择和实际返回尺寸检查。画布提示首个尺寸差异，Agent 逐张报告差异，保留原始成图。
- Linux 核心库 142 通过、1 忽略，GPUI 19 + 248 通过，含本地模拟 HTTP 生图、编辑、降档提示及尺寸边界。三处 cargo check、剪藏测试、JS 语法、工作流 YAML 和 git diff --check 通过。未使用付费账户调用 AiHubMix 或官方 API，网关对自定义尺寸及 max 的实际支持待验证。
- **正式发布已完成** [v0.6.24](https://github.com/daily233/folio/releases/tag/v0.6.24) · 功能提交 0c54924 · 合并提交及标签 731241da。[Windows 发布](https://github.com/daily233/folio/actions/runs/53256613986) 和 [CI](https://github.com/daily233/folio/actions/runs/53256612374) 均成功。已核对最新正式版、中文说明、两份附件下载大小和 SHA-256，扩展 ZIP 完整且内部版本正确。
- Folio-Clipper-Extension_0.6.24.zip · sha256:5da8ea234b556d6160fc6b1d8f6df1cf4b88a1757ad72a4e7a2931d9f20e8d3d
- Folio_0.6.24_x64-setup.exe · sha256:8a5d7c6c34e8c948882fa6a10cfcdc63eadcdac31554537fb04830c8eb9edb1c

## [2027-01-02] v0.6.23 — 画布缩放、框选按钮与局部改图指令

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.23-region-fixes) 基于 b8fb7ed，版本清单和锁文件已同步。兼容层仅改版本。

- annotations.rs、board.rs 让编辑态标注层直接使用当前画布卡片尺寸，避免滚轮缩放时使用上一帧布局。board/nodes.rs 使用独立悬停色及「框选开」「框选关」文字。
- board/nodes/regions.rs 将实际可见框的参考图序号、原编号与变换后百分比位置一起写入指令，数字优先放框外。不传标注文字，开关打开且无可见框时阻止请求。按维护者选择保留模型返回整图，框外变化无法完全避免。
- Linux 核心库通过 139、忽略 1，GPUI 通过 19 + 248，含裁切、镜像、编号、指令及空框检查。三处 cargo check、剪藏测试、JS 语法、工作流 YAML 与 git diff --check 通过。隔离窗口验证画布从 100% 放到 476% 再缩回，鼠标不移动连续点击可切换按钮文字和高亮。未调用在线生图接口，Windows 高 DPI 和实际模型效果待回归。
- **正式发布已完成** [v0.6.23](https://github.com/daily233/folio/releases/tag/v0.6.23) · 功能提交 0da69bd · 合并提交及标签 2fdf9fd3。[Windows 发布](https://github.com/daily233/folio/actions/runs/53249262716) 和 [CI](https://github.com/daily233/folio/actions/runs/53249261663) 均成功。已核对最新正式版、中文说明、两份附件下载大小和 SHA-256，扩展 ZIP 完整且内部版本正确。
- Folio-Clipper-Extension_0.6.23.zip · sha256:ef102ff5f109abe6a993dfdd4ec86e4c0a641799303bffe24f10316156e85044
- Folio_0.6.23_x64-setup.exe · sha256:8f2f7cf5801a7d4e24938156276a8fe30fb6ecaaf76d3bd8199f2dbded826253

## [2027-01-01] v0.6.22 — 框选编辑、便签输入与 AI 编号参考图

- **正式发布（已完成）**：合并提交 `c91e4334`（含框选标注拖动移动与八向拉伸落盘、抽屉悬停持续循环收缩动画、1.5x 居中醒目气泡、画布便签去闪烁防跳动与双击光标置尾、AI 生图节点缩短模型下拉栏并新增数字框选局部改图开关且不传标注文字，Core 139 + GPUI 266 共 405 项测试全绿合入） · Tag `v0.6.22` · https://github.com/daily233/folio/releases/tag/v0.6.22 · 单次快速发布通道 `Folio GPUI Windows`（Run `53180314725`，总耗时 15 分 17 秒，一次全绿）与 `CI`（Run `53180314770`，2 分 54 秒）双绿通过；已发布 `Folio_0.6.22_x64-setup.exe`（18.09 MB，`sha256:5ff97701fec94c8970c61cdb5ae95910d7ced01a6d3a2ac929703d8fe7ef145f`）与 `Folio-Clipper-Extension_0.6.22.zip`（0.02 MB，`sha256:20b563e01d89a44f2f8b88e6c80886ad91d50df6f09fd6d685f8c87e69210f92`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.22-annotation-edit-and-ai) 基于 45586f7。预览与画布共用标注移动和八向缩放，松手保存。编号与名称居中放大，抽屉悬停连续回弹。便签减少重复排版，进入编辑时保留尺寸并定位到文末。生图节点可选框选引用，按画布副本优先读取坐标，只合成数字和框线，保留原提示词。清单与锁文件同步，兼容层仅改版本。

Linux 验证通过，core 139 通过、1 忽略，GPUI 19 + 247 通过，含 .fol 开关往返。三处 cargo check、剪藏测试、JS 语法、工作流 YAML 和 git diff --check 通过。未打包发布。Windows 待回归高 DPI 拖动、中文输入与多行居中或右对齐便签，未调用在线生图接口。

## [2027-01-01] v0.6.21 — 标注悬停、名称气泡、抽屉折叠与计数

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.21-annotation-hover) 基于 c5baea1，清单和锁文件同步 0.6.21，兼容层仅同步版本。

- GPUI annotations.rs 统一预览和画布区域投影。开启显示全部框与非空名称，关闭后悬停原区域可见，画布保留选图和拖动操作。右侧标注标题折叠列表，新增或定位时自动展开。悬停条目触发 380 毫秒收缩回弹，不改坐标。
- core 的 db/annotations.rs 按素材分组读取标注，main.rs 在打开库时建立索引，增删和改名同步更新。board.rs 优先读取工程内标注副本，video.rs 与画布工具栏显示数量，ui.rs 大图、小图和列表同步显示，零条隐藏。不改数据库结构或 .fol 格式。
- Linux 隔离窗口实测主页计数、预览悬停、名称、抽屉收放、画布标注增删与计数、条目悬停收缩。core 139 通过、1 忽略，GPUI 19 + 242 通过，三处 cargo check、剪藏测试、JS 语法、工作流 YAML 与 git diff --check 通过。Windows 实机交互待回归，建议重点复核高 DPI 下边缘气泡。
- **正式发布已完成** [v0.6.21](https://github.com/daily233/folio/releases/tag/v0.6.21) · 功能提交 66be745 · 合并提交及标签 8cab20f3。[Windows 发布](https://github.com/daily233/folio/actions/runs/53169392459) 和 [CI](https://github.com/daily233/folio/actions/runs/53169390959) 均成功。已核对最新正式版、中文说明、两份附件下载大小和 SHA-256，扩展 ZIP 完整且内部版本正确。
- Folio-Clipper-Extension_0.6.21.zip · sha256:9cfd511941d62cb6a00827ad50a062a28b992dc2e7e279bb5ad9e2f23c466527
- Folio_0.6.21_x64-setup.exe · sha256:f2df41a0e652ac37adce4bcf0215f5d2ba2793e3dee2dd7cb12735c383cd7dec

## [2027-01-01] v0.6.20 — 素材库与画布的图片框选标注、预览变换

- **正式发布已完成** [v0.6.20](https://github.com/daily233/folio/releases/tag/v0.6.20) · 功能提交 `d657cfc` · 合并提交及版本标签 `152ba679`。[Windows 正式发布](https://github.com/daily233/folio/actions/runs/53165123574) 和 [CI](https://github.com/daily233/folio/actions/runs/53165121294) 均成功。已核对最新正式版与中文说明，下载两份附件后 SHA-256 均匹配，扩展 ZIP 完整且版本正确。
- Folio-Clipper-Extension_0.6.20.zip · `sha256:7755af9a7675b664287f2b2ce92a2b4624c6f766860dbb009be1d79f7c9acb00`
- Folio_0.6.20_x64-setup.exe · `sha256:59f0b92a1cff20975047a052eddf470b122a8e54950e7f66e82b8cddd312bf05`

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.20-preview-annotations) 基于 31ded52。六份清单与四份锁文件同步 0.6.20。冻结的 src/ 未改，兼容层仅同步版本。

- GPUI annotations.rs、video.rs、drawer.rs、media.rs、icons.rs 共用原图归一化坐标。单图顶部依次为框选标注、水平翻转、顺时针 90°、原像素、适应。保留切图、滚轮、中键及吸色。预览变换不写原件。右栏显示局部图、序号、编辑与删除，点击编号可定位。
- board.rs、controls.rs、ui.rs 接入画布单图工具栏及右键菜单，退出恢复 Agent。core/db/annotations.rs 按素材 ID 共享本机标注。外部图片和导入工程的标注副本由 board_graphs 持久化。board/archive.rs 导出携带标注，导入重映射画布项 ID，不覆盖目标机素材库标注。修复抽屉及 Agent 添加参考按钮的重复 hover 调试断言。
- Linux 核心 139 项通过、1 项按声明忽略，GPUI 19 + 241 项通过，覆盖持久化、删除、旋转翻转裁切、留白、平移、工程往返。三项目 cargo check --locked、格式、扩展测试和脚本语法、SVG 与工作流 YAML 解析、版本与差异检查通过。隔离 Xvfb 和软件 Vulkan 下实测图片及画布多框选、文字、删除、重启读取、预览翻转旋转与两处同步。Windows 实机仍需复测高 DPI、中文输入及外部图片。

## [2027-01-01] v0.6.19 — .fol 画布与无后缀原件存储

- **正式发布（已完成）**：合并提交 `3a212c49`（全新 `.fol` 精简后缀与 PureRef 式无扩展名 `blobs/<sha256>` 无损 Stored ZIP 打包、文件头魔数识别、未知类型安全 `.blob` 保留并拦截默认应用直开、显式入库安全文件名清洗与 Windows NSIS `.fol` 关联并清理旧 `.folio`，Core 138 + GPUI 257 项测试一次全绿合入） · Tag `v0.6.19` · https://github.com/daily233/folio/releases/tag/v0.6.19 · 单次快速发布通道 `Folio GPUI Windows`（Run `53145506176`，总耗时 12 分 03 秒，一次全绿）与 `CI`（Run `53145506340`，2 分 30 秒）双绿通过；已发布 `Folio_0.6.19_x64-setup.exe`（18.01 MB，`sha256:28606841e351c66acb11a4b1a8c87deda7bd0d98dffc70b26f3049f00ece7bb8`）与 `Folio-Clipper-Extension_0.6.19.zip`（0.02 MB，`sha256:2caae2c0ef1c7fdfb517179a7d72df80238f014f40779311c8318c7f4c4022da`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

- 在 bfe37f87 上追加默认应用保护。controls.rs 与 ui.rs 的三处素材打开入口统一拦截 .blob（忽略大小写），保留定位、入库和再导出。Linux 复测 GPUI 19 + 238 项通过，待 Windows 实测。
- [功能分支](https://github.com/daily233/folio/tree/codex/v0.6.19-fol-blob-archive) 基于 2bf9c4b。board/archive.rs 使用 v2 Stored ZIP，原件按 SHA-256 去重，显示名仅作元数据。按内容识别缓存后缀，未知类型回退 .blob，显式入库由 backend/board_names.rs 清理文件名。更新界面、启动、拖放与 NSIS 关联，不读取旧版画布文件。
- Linux 核心 138 项通过、1 项忽略，GPUI 19 + 237 项通过。三项目检查、格式、剪藏测试、脚本语法、工作流 YAML 和差异检查通过。makensis 用占位程序验证脚本，未正式打包或发布。下一步在 Windows 实测升级关联、跨机导入与大视频导出。

## [2027-01-01] v0.6.18 — 修复画布保存后未生成 .folio 文件

- **已正式发布** [v0.6.18](https://github.com/daily233/folio/releases/tag/v0.6.18)。合并提交 `46fe610c`，标签与提交一致。[Windows 测试、构建和发布](https://github.com/daily233/folio/actions/runs/53126918470) 和 [CI](https://github.com/daily233/folio/actions/runs/53126916593) 均通过。已更新中文说明并确认最新正式版。已下载并校验以下两个附件，扩展 ZIP 完整、清单版本正确。
- Folio_0.6.18_x64-setup.exe · `sha256:a115fa55f8ff97367d28bdd4502dbe792cc9ad704052582708649ce6501c61b7`
- Folio-Clipper-Extension_0.6.18.zip · `sha256:7a34a5caac31bd77b5653d0f509abd2b7237d3f8310b89567be16282c7fcc811`
- [修复分支](https://github.com/daily233/folio/tree/codex/v0.6.17-export-fix) 基于 6f92c2c。eef97f2 修复导出，4aa0680 同步六份清单和四份锁文件。版本更新后 Linux 复测 GPUI 250 项通过。
- 在旧导出逻辑复现：磁盘原件为 PNG，素材显示名没有后缀，保存报“缺少扩展名”，整个工程未生成。原有短时状态还可能被后台 Idle 清除。没有用户的原始画布，尚不能确认其机器上的具体原因。
- board/archive.rs 统一处理侧栏画布管理和画布空白区右键导出。按原件后缀及当前素材类型校验，兼容旧画布分类，保留安全名称检查和文档白名单。补后缀保留多点文件名，防止隐式覆盖。同步后关闭临时文件再提交，核对最终文件大小。main.rs、ui.rs 单独显示打包、失败详情和成功定位，支持关闭和 Esc。
- board/archive/tests.rs 增加旧分类及无后缀显示名往返、中文多点文件名及覆盖保护、目标为目录时失败清理三个用例。
- Linux 验证通过。核心 138 项通过、1 项按声明忽略，GPUI 库 18 项、客户端 232 项通过。三个项目 cargo check --locked、cargo fmt --check、剪藏测试、三份扩展脚本语法、三份工作流 YAML 解析和 git diff --check 通过。
- 下一步在 Windows 用实际画布复核两处菜单、保存对话框、本机和同步目录、定位文件、文件占用提示和跨机导入。

## [2027-01-01] v0.6.17 — 独立画布工程格式 (.folio) 导出与跨电脑导入

- **正式发布（已完成）**：合并提交 `1024d6aa`（含全新 `.folio` 独立画布工程格式无损 ZIP 打包与 SHA-256 去重原子写入、跨电脑导入方案 A 同哈希复用与外部缓存零污染素材库、六类媒体右键入库索引修复、双右键菜单/侧栏按钮/拖放打开与 Windows NSIS `.folio` 双击文件关联，385 项测试一次全绿合入） · Tag `v0.6.17` · https://github.com/daily233/folio/releases/tag/v0.6.17 · 单次快速发布通道 `Folio GPUI Windows`（Run `53123149669`，总耗时 10 分 00 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53123151409`，2 分 59 秒）双绿通过；已发布 `Folio_0.6.17_x64-setup.exe`（17.99 MB，`sha256:b0a8ef6000b61eedc704630f6b387c45d43f4b10e52fc15790b93ce84493e01b`）与 `Folio-Clipper-Extension_0.6.17.zip`（0.02 MB，`sha256:addff186da704ab118eaf881aaf798f3c9675257b33f4240d70128295367de54`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.17-portable-folio-board) 基于 origin/main 的 96cd7cb，保留 v0.6.16 发布记录。六份清单和四份锁文件同步 0.6.17，UA 随版本更新。未改冻结的 src/，src-tauri/ 仅同步版本，未新增依赖。

- board/archive.rs、archive_rules.rs 实现 ZIP v1。JSON 压缩，原件按 SHA-256 去重并原样存储，临时文件完成后原子替换，缺失原件按画布项提示。导出不写本机素材路径或接口配置。导入校验路径、文件类型、清单、大小、引用和内容哈希，失败清理临时缓存。单份 JSON 上限 32 MiB，单原件 16 GiB，合计 64 GiB，最多 10000 个媒体条目。
- 按大小筛选本机素材后比对内容。未命中项存入 board-external，右键才入库。external.rs 保留提示词、备注、色板、来源和媒体规格。backend.rs 按路径查询全部已索引类型，修复此前只从图片和视频分析队列查找入库结果的问题。
- 新建画布自动去重命名，重建全库唯一的画布项 ID，同步分组、配方和连线。清理目标机未配置的接口 ID，保留模型标签和品牌。board.rs、controls.rs、ui.rs、main.rs 接入侧栏、两处菜单、拖放、启动参数和轻提示。installer.nsi 注册并卸载当前用户文件关联。
- Linux 三项目 cargo fmt --check、cargo metadata --offline --locked、cargo check 通过。核心测试 138 项通过，原有 sleeping_child 辅助用例按声明忽略 1 项。GPUI 库 18 项、客户端 229 项全部通过，含真实 ZIP 与 SQLite 往返、重复引用、同尺寸异内容、空库导入、六类媒体入库、损坏和越界路径拒绝、失败清理。独立 rustc --edition=2024 --test -D warnings 通过 3 项，覆盖文件名、路径、重名和菜单图标。
- node tests/clipper.mjs、三个扩展 JS 语法、115 个 SVG 解析、114 个图标注册、三个工作流 YAML 解析、十份版本文件和 git diff --check 均通过。人工复核 NSIS 并在 Linux 临时目录以占位程序执行 makensis -WX 通过。未生成正式安装包，未触发 Windows 构建、合并、打标签或发布。
- 下一步在 Windows 实机验证安装与卸载关联、双击冷启动、混合多文件拖入、原生对话框和跨机多媒体预览。六类媒体测试使用字节夹具验证复制和索引，实际解码与播放仍需实测。

## [2027-01-01] v0.6.16 — 识别模型下拉菜单支持框内实时搜索

- **正式发布（已完成）**：合并提交 `27637f44`（含 AI 设置页识别模型框内实时多关键词搜索、相关性排序、防误关、Enter 确认与全量浏览切换，以及画布 AI 生图节点与右侧 Agent 同步按模型自适应画质、支持 GPT Image 2.x/Sunburst/Flare 真实下发 `xhigh` 极高画质并自动隐藏无画质模型行与旧模型优雅降级，一次全绿合入） · Tag `v0.6.16` · https://github.com/daily233/folio/releases/tag/v0.6.16 · 单次快速发布通道 `Folio GPUI Windows`（Run `53121478840`，总耗时 9 分 42 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53121479232`，2 分 48 秒）双绿通过；已发布 `Folio_0.6.16_x64-setup.exe`（17.85 MB，`sha256:3bd1f9a3a1b1c211a536217af9be26237c99d250a8a71af2759a4f7e33ea13d2`）与 `Folio-Clipper-Extension_0.6.16.zip`（0.02 MB，`sha256:4c54cb1f96f846fc4a5c197f019447ed125ec50cd7ccb609db674112b72af733`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.16-model-dropdown-search) 基于 origin/main 的 d8f128b。六份清单与四份锁文件同步 0.6.16，UA 随包版本更新。冻结的 src/ 未改，src-tauri/ 仅同步版本和锁文件，未增加依赖。

- settings_ai.rs 复用模型输入框。识别完成或手动展开时显示全部模型，输入时按 ID 和标签跨字段匹配全部关键词，按精确、前缀（含短名）、子串稳定排序。更新计数并滚回顶部，无匹配时保留自定义名称。Enter 确认首项或保留精确 ID 和自定义名称，回填后不重开。
- ui.rs 复用浮层并隔离点击和滚轮。模型菜单对输入框与计数按钮排除外部按下事件，保留 Esc 和外部点击关闭。预设和画布分类菜单仍按原范围关闭。
- Linux 旧快照补齐 rustfmt 和锁定依赖。三个项目 cargo fmt --check、cargo metadata --offline --locked（含依赖）通过。独立 rustc --edition=2024 --test -D warnings 通过 5 项，使用源码匹配函数、状态方法和模型类型，以精简夹具替代 GPUI 滚动句柄及无关状态。
- node tests/clipper.mjs、三个扩展 JS 语法、115 个 SVG 解析、114 个 GPUI 图标注册一致性、三个工作流 YAML 解析（无 actionlint）、十份版本文件与 git diff --check 均通过。
- 追加第 2 项。folio-core/src/ai.rs 按去掉厂商前缀的模型短名统一画质档位和请求值。新版 OpenAI 兼容生图支持 xhigh，GPT Image 1 系列回落 high，DALL·E 3 映射 standard / hd，DALL·E 2 固定 standard。Seedream、Gemini 和 ComfyUI 隐藏画质。生成 JSON 和编辑 multipart 复用同一请求值。
- board/agent.rs、board/nodes.rs 共用动态画质行。画布读取当前节点接口，右侧 Agent 读取选定或默认生图接口，保留用户原始档位，切换模型即时调整高亮。对话指定其他生图工具时按实际调用接口归一化。
- 第 2 项复验通过，版本仍为 0.6.16。三项目 cargo fmt --check、cargo metadata --offline --locked、git diff --check 通过。独立 rustc --test -D warnings 通过画质 3 项及搜索 5 项。画质测试使用源码 image_body、真实 serde_json 和 base64，接口配置与聊天能力使用精简夹具。仓库 multipart 集成测试已增强 xhigh 字段断言，未运行 HTTP 集成测试。下一步在 Windows 核对两处四档布局、切换高亮及真实接口的生成和参考图编辑。
- 无共享构建缓存，按旧快照方案未冷编完整 cargo check/test。未触发 Windows 构建、合并、打标签、打包或发布。下一步在 Windows 编译并实测输入焦点、长列表滚动、鼠标选择与推理档位联动、Enter 和 Esc。

## [2027-01-01] v0.6.15 — 修复文档滚动、便签生图暗态窗可见与看图中键自由移图

- **正式发布（已完成）**：合并提交 `bfcf1d8b`（含恢复全六类文档预览顺畅滚动并移除表格/幻灯片纵向滚轮拦截、修复便签连 AI 生图节点出图后下方暗态窗可见并完整显示只读便签引用与真实提示词且重新生成不重复拼词、四大看图入口升级无限画布式全倍率随时中键自由移图与全倍率光标锚定缩放，以及便签移出画布视口时自动隐藏文字 HUD 并收起浮层，一次全绿合入） · Tag `v0.6.15` · https://github.com/daily233/folio/releases/tag/v0.6.15 · 单次快速发布通道 `Folio GPUI Windows`（Run `53117038991`，总耗时 15 分 29 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53117038712`，2 分 35 秒）双绿通过；已发布 `Folio_0.6.15_x64-setup.exe`（17.85 MB，`sha256:09ea64f5f76e82db713438fe4e5e60fd1f49ee9a16bd6e029bc60a7c0b6f509f`）与 `Folio-Clipper-Extension_0.6.15.zip`（0.02 MB，`sha256:fd3c1c5f110bfa7c95764399525eba0c22c9e67c117eb61cb80838dec79f4459`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.15-doc-scroll-note-recipe-free-pan) 基于 origin/main 的 da3a204。六份清单与四份锁文件同步 0.6.15，UA 随包版本更新。冻结的 src/ 未动，src-tauri/ 仅同步版本和锁文件，未新增依赖。

- pdf.rs 让 TXT、Markdown、PDF 正文、DOCX 和 PPTX 复用 ui::vertical，PDF 页面和 XLSX 使用双轴滚动。表格与工具栏保留横滚，移除滚轮拦截。幻灯片按最小高度自然伸展，整篇共用一个纵向滚动区。
- board/nodes.rs、board/external.rs 优先读取生成时保存的提示词，缺失时按连线顺序合并便签和节点提示词。暗态窗显示只读便签，展示与复制使用同一文本。原节点仍选中时单选首张结果，重新生成沿用原始配方及连线。
- viewer.rs、viewer_math.rs 统一中键拖动、光标锚定和边界约束。video.rs、board/compare.rs、generation.rs、discover_ui.rs 覆盖文件预览与对比、画布对比、全屏灯箱、CG 探索，区分普通缩放与主动复位。
- 追加第 4 项。board.rs 按平移、缩放后的便签矩形判断可见性，完全离屏时隐藏文字 HUD、关闭浮层并清除悬停预览，移回时保留选中并恢复工具栏。首次测量前保持原行为。三个项目 cargo fmt --check、独立 rustc --test -D warnings 的 6 项 HUD 测试（精简画布夹具，含四边离屏、移回和缩放）及 git diff --check 通过。
- Linux 旧快照补齐 rustfmt 和依赖缓存，三个项目 cargo fmt --check、cargo metadata --offline --locked（含依赖）通过。独立 rustc --edition=2024 --test -D warnings 共 14 项通过，含 viewer_math 7 项、媒体和探索缩放 2 项、文档排版与分页 3 项、节点链路与多图选择 2 项。独立测试使用源码函数，桌面状态、存储和数据模型以精简夹具替代。
- node tests/clipper.mjs、三个扩展 JS 语法、115 个 SVG 解析、114 个 GPUI 图标与注册表逐项匹配、三个工作流 YAML 解析（无 actionlint）、版本及 git diff --check 通过。
- 旧快照无共享构建缓存，按约定未冷编完整 cargo check/test。未触发 Windows 构建、合并、打标签、打包或发布。下一步在 Windows 编译并实测窄窗口滚轮和拖条、便签单图与多图生成后复制及重新生成、四入口低倍率拖动与 Alt 吸色。

## [2027-01-01] v0.6.14 — 右键菜单图标重设计与全局同功能图标统一

- **正式发布（已完成）**：合并提交 `5ee3f23a`（含新增 10 个细线极简语义图标、建立全局唯一 `action_icon()` 真源与 `action_button` 统一右键菜单/顶栏/侧栏/抽屉/画布 HUD/Agent/灯箱同功能图标，消除大量通用文档图标重复回退，并修复取消置顶、彻底删除标红与撤销重做图标，一次全绿合入） · Tag `v0.6.14` · https://github.com/daily233/folio/releases/tag/v0.6.14 · 单次快速发布通道 `Folio GPUI Windows`（Run `53103229930`，总耗时 14 分 31 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53103229695`，3 分 00 秒）双绿通过；已发布 `Folio_0.6.14_x64-setup.exe`（17.85 MB，`sha256:570a231cb768128ed6cfab117f3e7ee8929db9f233573407009d6c8365fdc325`）与 `Folio-Clipper-Extension_0.6.14.zip`（0.02 MB，`sha256:722d83638115113d84e29f1d76e498dbb8d4bdaeb810d18d22485ad0d3c64d9d`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.14-unified-menu-icons) 基于 origin/main 的 d8e7463。六份清单和四份锁文件同步至 0.6.14，UA 随包版本更新。冻结的 src/ 未动，src-tauri/ 仅同步版本与锁文件，未新增依赖。

- crates/folio-gpui/icons/ 与 src/icons.rs 新增并注册 10 个细线图标。controls.rs 的 action_icon 统一素材、预览素材、视频帧、文件夹、空白区、分类区、画布与画布项、画布管理、连线及快捷操作的图标。board_symbol 保留分组，is_danger 统一删除图标和红色样式，补齐彻底删除。
- ui.rs、drawer.rs、board.rs、board/hud.rs、board/agent.rs、generation.rs 对齐双屏对比、侧栏新建文件夹、卡片与抽屉置顶、打开与定位、路径复制、多选归档与加入画布、画布工具栏与选区排布、右侧 Agent 和生成结果灯箱。保留原有点击处理和菜单检索。
- Linux 旧快照无共享 CARGO_TARGET_DIR，补齐 rustfmt 与锁定依赖缓存后，三个项目 cargo fmt --check 和 cargo metadata --offline --locked（含依赖）通过。提取 controls.rs 实际映射、危险判定、分组函数与新增测试，rustc --edition=2024 --test -D warnings 两项通过，覆盖已知文案、跨区同义项、危险项和素材相邻项区分。
- node tests/clipper.mjs、三个扩展 JS 语法、115 个仓库 SVG 解析、114 个 GPUI 图标与注册表一一匹配、新图标属性、三个工作流 YAML 解析（无 actionlint）、版本和 git diff --check 均通过。
- 按旧快照策略未冷编译或运行完整 cargo check/test，未触发 Windows 构建，未合并、打标签、打包或发布。下一步在 Windows 编译并实测 14–16px 图标辨识度、窄窗口顶栏与抽屉布局、永久删除红色提示。

## [2027-01-01] v0.6.13 — 光标锚定缩放、1600% 放大、中键移图与左键放大镜 Alt 吸色

- **正式发布（已完成）**：合并提交 `9f217f4a`（含文件管理预览与对比、画布画面对比、全屏灯箱与 CG 探索大图四大入口统一接入光标锚定缩放、放大上限提至 1600% 并随倍率动态升档解码、鼠标中键流畅移图、左键 6× 局部高清放大镜与配合 Alt 精准吸色复制并兼容画布翻转/调色/灰度效果，一次全绿合入） · Tag `v0.6.13` · https://github.com/daily233/folio/releases/tag/v0.6.13 · 单次快速发布通道 `Folio GPUI Windows`（Run `53098976975`，总耗时 14 分 44 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53098977340`，2 分 52 秒）双绿通过；已发布 `Folio_0.6.13_x64-setup.exe`（17.85 MB，`sha256:72a7cb3f1e409467dcc32cdbaaef88e29c09b2f751120c87c7a3d99a64caa90b`）与 `Folio-Clipper-Extension_0.6.13.zip`（0.02 MB，`sha256:907f7afce50901185e73f58441684831dadfbf4d194b740104b55ed0bf449df5`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.13-viewer-zoom-loupe-eyedropper) 基于 origin/main 的 724cd9e。六份清单、四份锁文件同步 0.6.13，UA 随包版本更新。未改冻结的 src/，src-tauri/ 仅同步版本与锁文件，未新增依赖。

- crates/folio-gpui/src/viewer_math.rs、viewer.rs 统一光标锚定、平移边界、并排与卷帘坐标、Contain 黑边判断和中键拖动。左键按住显示 149px 的 6 倍原图放大镜，按 Alt 高亮准星并显示色号，松开左键复制并提示。main.rs、ui.rs 处理失焦、修饰键、顶层浮窗与提示消退。
- video.rs 覆盖文件管理单图、并排与卷帘，按钮按视口中心缩放，双击按指针位置渐进放大，保留视频左键播放和拖动进度。board/compare.rs 保留卷帘线左键拖动。generation.rs 灯箱翻页复位。discover_ui.rs 的 CG 大图复用已加载的图像。四处缩放上限均为 1600%，画布对比下限 25%，其余 50%。
- 本地图片复用 media::Effects::original 后台解码，按路径、修改时间和效果保留至多两张 RGBA，空闲 30 秒释放。首次快速吸色等待解码完成，黑边不复制。CG 采样精度受在线大图分辨率限制。
- 加载环境后无共享 CARGO_TARGET_DIR，ALSA 和 xkbcommon-x11 联合探测未通过，按旧快照策略跳过 Linux 冷编译及完整 cargo check/test。补齐 rustfmt 和锁定缓存，三个项目 cargo fmt --check、cargo metadata --offline --locked（含依赖）通过。rustc --edition=2024 --test -D warnings 运行共用数学模块及提取的入口方法和测试，窗口、素材用最小结构替代，11 项通过。翻转和灰度使用像素样例，media.rs 的真实图片特效联测待完整构建执行。
- node tests/clipper.mjs、三个扩展脚本语法、105 个 SVG 解析、104 个图标注册一致性、三个工作流 YAML 解析（无 actionlint）、版本检查及 git diff --check 通过。
- 未合并、打标签、打包或发布。下一步在 Windows 编译并实测高 DPI 光标定位、跨分割线取色、两种 Alt 时序、剪贴板、窗口外松键和失焦、视频拖动与大图内存占用。

## [2027-01-01] v0.6.12 — AI 批量解析并发提速与小窗口文档排版修复

- **正式发布（已完成）**：合并提交 `724cd9ec`（含 AI 批量解析保持一图一请求与 768px 画质升级 HTTP 四路并发共享连接池及 Codex CLI 两路并发、批量打标显式压低/关闭思考档并带 400/422 批次级无感自动回退、全面修复六类文档小窗口行高叠压/DOCX 宽表独立横滚/PPTX 页内纵滚与窄窗工具栏，一次全绿合入） · Tag `v0.6.12` · https://github.com/daily233/folio/releases/tag/v0.6.12 · 单次快速发布通道 `Folio GPUI Windows`（Run `53097484380`，总耗时 13 分 43 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53097484926`，2 分 43 秒）双绿通过；已发布 `Folio_0.6.12_x64-setup.exe`（17.81 MB，`sha256:2970fec9ab2adeb50342f2d63e2177da1bf4ea26292dfbd883cf773b8ece0952`）与 `Folio-Clipper-Extension_0.6.12.zip`（0.02 MB，`sha256:411fc6c2d26e4c287ce9f9f08f5796cba3cc0f12a1a4373e0f3c3d2970fa54dd`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.12-fast-batch-and-doc-layout) 基于 origin/main 的 959384c。六份清单、四份锁文件同步至 0.6.12，UA 随包版本更新。未新增依赖，冻结目录未动，Tauri 仅同步版本。

- crates/folio-gpui/src/batch.rs 与 crates/folio-core/src/ai.rs 覆盖素材右键批量打标、摘要和可选重命名。HTTP 最多四路共享客户端，Codex CLI 最多两路。保持一图一请求及 768px JPEG Q85，逐项更新进度，按输入顺序汇总成功与失败。仅批次内压低思考档，带参数请求遇 400/422 后清除参数重发一次，同批发送前复查共享标志。取消后停止领取新图，已发送的阻塞 HTTP 请求仍可能等到返回或超时。
- crates/folio-gpui/src/pdf.rs、selectable.rs 调整中央文档预览的行高、段距、工具栏与正文滚动。TXT、MD、PDF 正文按宽度折行，DOCX 表格独立横滚，PPTX 每页内部可纵滚，PDF 页面和 XLSX 保留双向滚动。保留划选及复制。
- 本地加载环境后无共享 CARGO_TARGET_DIR，ALSA 与 xkbcommon-x11 联合探测未通过，按旧快照策略跳过 Linux 冷编译和完整 cargo check/test。补齐 rustfmt 和锁定依赖缓存后，三项目 cargo fmt --check、cargo metadata --offline --locked 全部通过。提取源码纯逻辑并用最小数据结构独立运行 rustc --test -D warnings，6 项通过，覆盖档位、状态码回退、发送前降档、并发取消、排版和表格分组。
- node tests/clipper.mjs、3 个扩展脚本语法、105 个 SVG 解析、104 个图标注册一致性、3 个工作流 YAML 解析（无 actionlint）、版本及 git diff --check 通过。
- 未合并、打标签、打包或发布。下一步在 Windows 编译并实测六类文档窄窗滚动、划选复制及真实中转站和 CLI 的批量耗时、取消和错误提示。

## [2027-01-01] v0.6.11 — 画布文字 HUD 双色板重构与评分星星防跳动修复

- **正式发布（已完成）**：合并提交 `12743c91`（含画布文字 HUD 收紧至 355px、新增细线油漆桶 `fill.svg` 与 `A̲` 对称双独立色盘触发器、12 色文字圆形与 14 色深/浅背景方形色板、悬停实时预览、浅深背景智能黑白字适配、7 档快捷字号与 `Esc`/失焦互斥浮层收起，以及彻底移除抽屉评分星星右侧分值数字根治悬停跳动与点不中，一次全绿合入） · Tag `v0.6.11` · https://github.com/daily233/folio/releases/tag/v0.6.11 · 单次快速发布通道 `Folio GPUI Windows`（Run `53092116823`，总耗时 14 分 48 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53092117446`，2 分 46 秒）双绿通过；已发布 `Folio_0.6.11_x64-setup.exe`（17.80 MB，`sha256:51a6c8a867f501ac122b61f677d618a14ad437aeb68706fa141fdbb95d4710a6`）与 `Folio-Clipper-Extension_0.6.11.zip`（0.02 MB，`sha256:9c8a216717f4cd54dc634c7e379a7e713a141e3bb23bbb999cd79b1e291156b6`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.11-text-hud-and-rating-fix) 基于 origin/main 的 0d04b39。六份清单与四份锁文件的 Folio 版本同步到 0.6.11，UA 随包版本更新。未改冻结的 src/，src-tauri/ 仅同步版本与锁文件，未新增 Cargo 依赖。

- 画布便签。crates/folio-gpui/src/board.rs、board/{notes,note_hud}.rs、main.rs、ui.rs 为单选只读卡片与原地编辑共用 355px 工具栏，字体、七档快捷字号、12 色圆形文字色盘与 14 色分组方形背景色盘互斥。icons.rs 注册 fill.svg。触发器显示实际颜色，旧色值继续渲染。悬停只改变渲染，点击沿用便签样式与画布保存路径。背景预览与应用共用 sRGB 相对亮度判断，阈值 0.5，透明按深色处理，保留彩色文字。切换对象、失焦、退出编辑、进入其他模式、点击外部或 Esc 清理浮层和预览。
- 右抽屉。drawer.rs 删除动态评分数字，未评分、悬停和已评分共用固定五星条。沿用暖金动画、42% 半星区、58% 整星区、同分清零和连续评分写回保护。
- 本地验证。加载环境脚本后无共享 CARGO_TARGET_DIR，ALSA 与 xkbcommon-x11 联合探测未通过，按旧快照策略跳过 Linux 冷编译及完整 cargo check/test。补齐 rustfmt 和锁定依赖缓存，三个项目 cargo fmt --check、cargo metadata --offline --locked（含依赖）通过。rustc --edition=2024 --test -D warnings 独立运行 note_hud.rs 4 项和 interaction.rs 5 项通过，覆盖亮度、旧色、互斥与关闭、预览、浮层边界及评分命中、动画和连续点击。
- node tests/clipper.mjs、三个扩展 JS 语法检查通过。105 个 SVG 解析通过，104 个 GPUI 图标与注册逐一相符。无 actionlint，三个工作流 YAML 解析通过。版本核对及 git diff --check 通过。
- 未合并、打标签、打包或发布。待 Windows 编译与实机验证多行编辑焦点、窄画布滚动与翻转、旧便签预览及保存重开、未评分首次悬停和连续半星点击。

## [2027-01-01] v0.6.10 — 主界面框选多选、评分星星交互修复与剪藏抗谷歌翻译

- **正式发布（已完成）**：合并提交 `0de70877`（含主界面网格/大网格/列表鼠标框选多选及增量/边缘自动滚动、右侧评分星星去除黄框并加入暖金呼吸闪烁/第4星中心精准命中/连续点击防回跳及顶部筛选暖金呼应、浏览器剪藏抗谷歌自动翻译抓取同源原文 HTML 与 Midlibrary 去文案依赖原生复制，一次全绿合入） · Tag `v0.6.10` · https://github.com/daily233/folio/releases/tag/v0.6.10 · 单次快速发布通道 `Folio GPUI Windows`（Run `53018509838`，总耗时 13 分 59 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53018509732`，2 分 54 秒）双绿通过；已发布 `Folio_0.6.10_x64-setup.exe`（17.85 MB，`sha256:8934297713a37b38d292a0df82867428172deade9231184a6e4ee49de89867df`）与 `Folio-Clipper-Extension_0.6.10.zip`（0.02 MB，`sha256:1f542592f239d1e62fd1ee9344e8e8336bf530582b0b07f164d70b511e193305`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.10-marquee-stars-translate) 基于 origin/main 的 34944cd9。六份清单、四份锁文件与 CARGO_PKG_VERSION 派生 UA 同步到 0.6.10。未改冻结的 src/，src-tauri/ 仅同步版本与锁文件，未新增 Cargo 依赖。

1. 主素材区。crates/folio-gpui/src/{ui,main,marquee,interaction}.rs 在小网格、大网格和列表共用真实视口测量与内容坐标。左键从空白或卡片间隙拖动超过 4px 开始框选，按住 Ctrl 或 Shift 从起始集合追加。空白单击清空，修饰键单击保留，双击导入。命中跳过文件夹，保留卡片点击和拖放。选框沿用画布配色并裁切，12ms 循环按边缘距离滚动，处理 Esc、界面切换、失焦与 Windows 窗口外松键。
2. 评分。drawer.rs 的透明评分条按真实宽度分五槽，左 42% 半星，中心和右侧整星。预览与按下使用同一命中函数，数字同步，活跃星暖金呼吸，移出恢复，再点同分清零。main.rs 与 backend.rs 按素材跟踪待写评分，最后一笔完成前保持最新值，失败后恢复后台快照。controls.rs 的 1+ 到 5+ 筛选统一暖金悬停。
3. 剪藏。extensions/folio-clipper/content.js 为悬浮按钮和提示条禁用翻译。翻译态与 Midlibrary 详情用 2.5 秒超时同源抓取，按 URL 缓存 30 秒，最多四页。优先使用原文和原生复制结果，动态页补取 data 属性、meta 和 JSON-LD。Midlibrary 按卡片、当前平台与复制特征定位，清洗中英文反馈及占位。悬浮、右键、直投和图片重试共用处理。原生复制会改变系统剪贴板。若页面没有原文来源且剪贴板不可读，部分字段可能为空。

本地验证与后续

- 加载 /workspace/.folio-dev/env.sh 后仍无共享 CARGO_TARGET_DIR，缺 ALSA 和 xkbcommon-x11 开发库。按旧快照策略跳过 Linux 冷编译，未跑完整 cargo check/test。补齐 rustfmt 和锁定依赖缓存后，三个项目 cargo fmt --check、cargo metadata --offline --locked（含依赖）均通过。独立 rustc --edition=2024 --test -D warnings 运行 interaction.rs 五项测试通过，覆盖多列、列表、滚动、内边距、文件夹排除、追加和替换、半星边界、第四星中心、动画与连续评分清零。
- node tests/clipper.mjs 通过，含翻译态 Midlibrary、通用 HTML 和动态元数据回退。三个扩展脚本 node --check 通过。104 个 SVG 解析通过，103 个 GPUI 图标与注册逐一匹配。无 actionlint，三个工作流 YAML 解析通过。版本与变更范围核对、git diff --check 通过。
- 未打包、打标签或发布。待 Windows 编译与实机验证三视图跨屏滚动框选、窗口外释放、卡片拖放、连续半星点击与移出。真实 Chrome 需重载扩展、刷新页面，验证自动翻译、剪贴板权限、平台切换、图片直投和 403 重试。

## [2027-01-01] v0.6.9 — Midlibrary 提示词与八色板、灯箱剪藏、全屏编辑和半星评分

- **正式发布（已完成）**：合并提交 `1d1c1b7c`（含 Midlibrary 自动代点公开复制收提示词/SREF 与官方色板沿用、全库提色升级 8 色、穿透灯箱遮罩收录大图与非视频页隐藏视频菜单、备注/提示词/Agent 独立全屏状态防消失防跳动并向右扩满黑边、实心金星与 0.5–5.0 半星评分及旧库一次性迁移，一次全绿合入） · Tag `v0.6.9` · https://github.com/daily233/folio/releases/tag/v0.6.9 · 单次快速发布通道 `Folio GPUI Windows`（Run `53013329806`，总耗时 10 分 11 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53013330067`，2 分 50 秒）双绿通过；已发布 `Folio_0.6.9_x64-setup.exe`（17.77 MB，`sha256:5dfb6b9fd3079c229e62be8877e710ebb53dff14466fa84fa526daea1b7a8d3b`）与 `Folio-Clipper-Extension_0.6.9.zip`（0.02 MB，`sha256:ae6e905c17d84f5f1906e3db40137f14c17f83ee4dda25f01eb4d2f3bd34b88b`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.9-midlibrary-prompt-and-palette) 基于 origin/main 的 bcd71100。六份清单、四份锁文件与 CARGO_PKG_VERSION 派生 UA 同步至 0.6.9。冻结的 src/ 未改动，src-tauri/ 仅同步版本及锁文件，无新增 Cargo 依赖。 第四、五项从 bf50469e 继续，未调整版本或兼容层。

1. manifest.json 增加 clipboardRead。content.js 仅在 Midlibrary 显式收录且定位到公开按钮时读取基线并代点。覆盖列表、分类、SREF、相关推荐、当前平台顶图和各示例图，保留悬浮收录、右键入库、直投当前画布及 403 重试。短轮询等待文本变化或成功状态，剔除占位符，超时或受限回退 DOM。网站复制会改变系统剪贴板。详情页和同源抓取页优先按可见平台的 sp-colour 顺序取前八个不同颜色。
2. folio-core 的 clip.rs、db.rs 对旧 JSON 缺省兼容，严格清洗六位十六进制颜色。普通及云盘优先入库共用剪藏标注流程。enrichment.rs 跳过已有色板，SQLite 写入时再次保护，避免过期任务覆盖。普通图片以 32×32 最近邻采样，过滤近透明像素，按量化桶频率和均色距离筛选，最多八色，不重复补位。未批量重算历史非空色板。GPUI 的 board/external.rs 与 backend.rs 保留暂存记录中的提示词和色板，画布导入后按素材 ID 保存备注和颜色。drawer.rs 色条等分并去除横向内边距，保留悬停、左键同色搜索和右键复制。search.rs 验证第八格参与匹配。
3. 灯箱修复在 16ad9db4 上追加，保持 0.6.9。content.js 在右键时按坐标探测直接图片、遮罩下可见大图、灯箱容器图片和 CSS 背景，忽略 dp-cloud、BMP 占位和小图标。Chrome 未给 srcUrl 时复用命中的节点和 HTTP(S) 地址，保留 Midlibrary 提示词、色板和直投目标。空白处只提示「当前位置未检测到图片」。background.js 将两个图片入口扩展至 image、page、frame、link，按标签页汇总各框架的视频状态。初始化、焦点、右键和 DOM 变动时上报，切页、导航、关闭及服务工作线程重启时刷新，保留视频快捷键和开放 Shadow DOM 抓帧。
4. main.rs、drawer.rs、ui.rs 和 board/{mentions,nodes,agent}.rs 保持备注、节点提示词、Agent 小框挂载。打开时独立创建软换行输入状态并带入文字与光标，变更仅在文本不同时回写，保留原框排版缓存。全屏处理 @图、参考图点击和输入法保护。Esc、遮罩和收起共用关闭逻辑，备注在关闭、切换素材和进入画布时合并只读元信息保存。节点和会话草稿随变更同步，关闭时保存。按 gpui-component 0.5.1 的 10px 折行余量、8px 活动滑块和 4px 内缩移除外框重复右边距，输入区额外留 2px，工具栏单独缩进。
5. folio-core 的 db.rs、models.rs 用 u8 的 0–10 表示半星单位，写入上限 10。首次打开时用立即事务登记 settings.rating_half_star_v1 并把旧 1–5 整星翻倍，失败一起回滚。旧版客户端无法识别新评分单位，避免交替使用旧版写入。GPUI 的 icons.rs 注册 star-fill 和 star-half，drawer.rs 的五颗星各有左右两个点击区、悬停分数和重复点击清零，右侧显示一位小数。controls.rs 保留整星门槛并换算半星，选中使用实心金星。网格和预览没有额外星级渲染入口。

- 本容器无共享 CARGO_TARGET_DIR，缺 ALSA 和 xkbcommon-x11 开发库，按旧快照方案人工核对 Rust 接口与组件源码。三个清单的 cargo fmt --check 和 cargo metadata --offline --locked 通过。独立 rustc --test -D warnings 覆盖色板、搜索、半星映射与清零、筛选阈值、文本差异同步、输入法及 Enter 优先级（筛选用精简 Asset）。内存 SQLite 执行实际 SQL 验证色板保护、迁移回滚、重复执行和 0–10 读写。104 个 SVG 解析通过，GPUI 103 个图标与注册项逐一匹配。三个扩展 JS 语法检查、三个工作流 YAML 解析和 git diff --check 通过。
- node tests/clipper.mjs 模拟回归覆盖 Midlibrary、图片重试、灯箱遮罩、对话框、CSS 背景、BMP 占位、无图提示、动态视频增删、子框架及多标签页菜单切换。
- 未冷编译，未执行完整 cargo check/test，未打包或触发发布。维护者审核后按单次 Windows 工作流验证，重点检查 SQLite 与画布集成测试、三处全屏长文切换首帧、中文输入、@图补全、滚动条及半星左右点击。真实 Chrome 需重新加载扩展并刷新网页，实测剪贴板权限、平台切换、直投再入库、Midlibrary 和 Pinterest 灯箱及 B 站、YouTube 菜单时序。

## [2027-01-01] v0.6.8 — AI 成图提示词入库、抽屉文件名与备注编辑、批量 AI 命名

- **正式发布（已完成）**：合并提交 `31ea83db`（含收录 AI 成图自动将提示词写入备注并兼容旧画布与云盘优先导入、右抽屉文件名平时非编辑态+超长平滑慢滚+双击重命名、右抽屉备注框复用提示词/Agent 复制与全屏大框编辑、AI 批量打标可选同时 AI 重命名文件+`768px` JPEG 省 Token 与画布同步，一次全绿合入） · Tag `v0.6.8` · https://github.com/daily233/folio/releases/tag/v0.6.8 · 单次快速发布通道 `Folio GPUI Windows`（Run `53006518228`，总耗时 11 分 38 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `53006518249`，3 分 23 秒）双绿通过；已发布 `Folio_0.6.8_x64-setup.exe`（17.73 MB，`sha256:11da9e3cbcdd6f4836b425693ce20065bef8d07d4e452c703c9ce54e8ff532a5`）与 `Folio-Clipper-Extension_0.6.8.zip`（0.02 MB，`sha256:1f739b003fb977776595d3ca87b4ed8fbd0c35c10e135be3eeb7a2f62b8d87bf`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.8-ai-prompt-note-drawer-rename) 从 origin/main 的 6c780508 创建。六份版本清单、四份锁文件及 CARGO_PKG_VERSION 派生 UA 同步至 0.6.8。冻结的 src/ 未动，src-tauri/ 仅同步版本与锁文件，未新增 Cargo 依赖。

- board/external.rs、nodes.rs、agent.rs 和 agent/story.rs 在节点、Agent 对话和故事板补图共用的暂存记录中保存可选 prompt。旧图回查画布配方、Agent 输出及分镜。画布多选、Agent 和预览收录保留已有云盘优先队列、去重和跨画布关联。backend.rs、cloud.rs 和核心 clip.rs 合并剪藏正文，纯放大图不写空提示词，普通 BoardImport 在索引后按新素材 ID 写备注。
- drawer.rs、main.rs、controls.rs 和 ui.rs 默认显示单行文件名，按 Region 和 layout_line 测量，溢出时以 26 px/s 往返，两端各停 1.5 秒，悬停暂停。双击或当前项重命名进入输入框，回车或失焦提交，Esc 取消。备注与节点及 Agent 复用 mentions.rs 的软换行输入、22 px 框内工具栏、复制反馈、居中遮罩和滚轮隔离。收起、切换素材及切入画布前保存正文并保留只读元信息。
- batch.rs 默认勾选同时命名，运行时锁定。视觉输入改为最长边 768 px、中性底 RGB8 JPEG 质量 85。核心 ai.rs 按字节选择 MIME 和文件后缀。backend.rs 容错解析可选 title，先保存标签与摘要，再清洗名称、保留原扩展名、同目录顺延重名，复用 relocate 保持 ID 并登记 Drive mirror。刷新 Agent 历史图片及引用，分别反馈更新和命名数量。
- 本容器未设置共享 CARGO_TARGET_DIR，缺少 ALSA 和 xkbcommon-x11 开发库。按旧快照策略跳过冷编译，补齐 rustfmt 和锁定依赖缓存后，三个清单的 cargo fmt --check、cargo metadata --offline --locked 均通过。人工核对 Rust 接口，独立 rustc --test -D warnings 提取逻辑验证 7 项通过（含简化 Clip 结构）。102 个 SVG 全部解析，101 个 GPUI 图标注册一致。剪藏回归、扩展 JS 语法、三个工作流 YAML 解析和 git diff --check 通过。
- 未运行完整 cargo check/test，新增的 SQLite、JPEG 编解码、JSON 和画布集成测试待完整构建验证。未实测 Windows 中文输入、交互、在线模型及 Drive，未打包、打标签或触发发布。下一步由维护者审核后按单次 Windows 工作流验证，重点实测旧画布收录、备注切换保存及批量同名改名后的引用与镜像。

## [2027-01-01] v0.6.7 — Agent 暗色操作、画布点选动效、ComfyUI 空闲回收与离线模型、批量分析反馈

- **正式发布（已完成）**：合并提交 `b7e0493c`（含 Agent 细线暗色发送/停止/放大按钮、无黑底新版点选光标与平滑悬停高亮动效、底部多选排列 HUD 及二级菜单整体放大 1.5 倍、本地托管 ComfyUI 空闲 10 分钟自动释放显存关闭、免启动本地 ComfyUI 模型目录扫描、AI 批量打标过滤纯文本接口与真实报错/成功提示，一次全绿合入） · Tag `v0.6.7` · https://github.com/daily233/folio/releases/tag/v0.6.7 · 单次快速发布通道 `Folio GPUI Windows`（Run `52998993167`，总耗时 13 分 40 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52998992320`，2 分 43 秒）双绿通过；已发布 `Folio_0.6.7_x64-setup.exe`（17.71 MB，`sha256:d623184a2e837524e3bd5388a8826489a80fa4411d6b897fada1794276697b5e`）与 `Folio-Clipper-Extension_0.6.7.zip`（0.02 MB，`sha256:4e29bcb8c5a067023e1c575cf7a918da2261d3e4f3ea10b53396da788b842df2`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.7-ui-polish-comfy-and-batch) 基于 origin/main 的 73a4f350。六份清单、四份锁文件与 CARGO_PKG_VERSION 派生 UA 同步到 0.6.7。冻结的 src/ 未改动，src-tauri/ 仅同步版本和锁文件，未新增 Cargo 依赖。

- GPUI 的 board/agent.rs、icons.rs 和 icons/ 使用细线发送与停止图标，发送和开始放大共用冰青描边，运行中切换暗红停止态。board/nodes.rs、board/picking.rs、board.rs 与 main.rs 复用 12ms 帧驱动。对比第二张图、AI 生图及放大节点参考、Agent 添加参考共用透明点选按钮、渐变微放大和命中亮框呼吸。保留原点选命中、取消、平移与滚轮隔离。
- folio-core 的 ai.rs 与 ai/comfy_runtime.rs 从启动检查到排队、取图、报错或取消结束持有租约。按进程每 10 秒检查一次，最后任务结束满 10 分钟、已就绪且仍在托管表内才进入释放与终止流程。租约准入与回收互斥，回环别名可保护同端口任务，停止操作仍以原托管地址为准。settings_ai.rs 显示空闲关闭提示。
- ai/discovery.rs 与 settings_ai.rs 将全部配置传给模型发现，object_info 共用 1.5 秒预算，无结果时扫描本机目录、便携包及 extra_model_paths.yaml 的 base_path、单行与多行路径。轻量解析不覆盖完整 YAML 语法。限制递归深度 10 层、合计 2 万目录项，按相对路径排序去重，查询不启动服务。
- batch.rs 的默认选择、列表、执行前检查共用 supports_vision。全部失败保留弹窗和首条错误，可切换模型重试。部分成功仍报告失败，backend.rs 在数据库写回后通过 main.rs 触发成功轻提示。
- 旧快照无共享 CARGO_TARGET_DIR，缺 ALSA 和 xkbcommon-x11 开发库。补齐 rustfmt 与锁定依赖缓存后，三项目 cargo fmt --check 和 cargo metadata --offline --locked 通过。独立 rustc --test -D warnings 4 项通过，抽取实际租约判定、扫描、视觉过滤和错误记录逻辑，使用简化接口配置及模拟进程表与终止操作。102 个 SVG 解析、101 个 GPUI 图标注册、剪藏回归、3 个扩展脚本语法、3 份工作流 YAML、git diff --check 通过。
- 已补仓库单测。按旧快照策略跳过冷编译，尚未执行完整 cargo check/test、Windows CI、实机交互与真实 GPU 测试。未打包、打标签或发布。下一步在 Windows 核对窄栏与三入口悬停、批量失败重试和成功写回，实测托管并发任务、空闲释放、重启、外部服务隔离及外挂模型盘。

## [2026-12-31] v0.6.6 — 便签扩框稳定性、画布拖动层级、分组、视觉行排布、画布点选与多选 HUD

- **正式发布（已完成）**：合并提交 `91421d06`（含便签防跳动与防整行消失、去中轴磁吸、首次拖动置顶、分组框空地拖拽、视觉行阅读序排列、三入口搜索框镂空鼠标图标画布点选、多选底部浮动 HUD 条并移除右键菜单重复排列/打组项，一次全绿合入） · Tag `v0.6.6` · https://github.com/daily233/folio/releases/tag/v0.6.6 · 单次快速发布通道 `Folio GPUI Windows`（Run `52974199557`，总耗时 14 分 10 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52974199373`，2 分 49 秒）双绿通过；已发布 `Folio_0.6.6_x64-setup.exe`（17.71 MB，`sha256:496d1eb2f0bbb2a10451b98d3e374dd5f674cce01312bfdbbc5d1c50462d4a38`）与 `Folio-Clipper-Extension_0.6.6.zip`（0.02 MB，`sha256:b99cd92d0b4c9a1d0a37e31ac44a381788c706a1a049a0df6dcad633bd9c6817`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.6-canvas-ux-and-notes) 基于 origin/main 的 0575e975。六份版本清单、四份锁文件及由 CARGO_PKG_VERSION 派生的 UA 同步至 0.6.6。未改冻结的 src/，src-tauri/ 只同步版本和锁文件，未新增 Cargo 依赖。

- main.rs、board.rs、board/notes.rs 核对 gpui-component 0.5.1 的 state、element、input、mode、movement、mod 与 text_wrapper。普通输入在预绘制时跟踪光标，粘贴还会按上次布局调用 scroll_to，绘制结束才更新 last_bounds 和限制偏移。软换行仅创建竖条。进入编辑用 set_value 归零，两轴偏移字段不公开。使用 AutoGrow、固定折行列、额外下沿空间与独立的 16px 右侧裁剪区，限制纵向滚动范围。文本、格式和滚轮缩放变更通过 set_soft_wrap 清水平偏移。便签粘贴调用保留选区替换语义的 replace，跳过旧布局滚动。渲染前按当前缩放和 IME 临时文本测量副本，仅 Change 写回正文。保留定宽与样式记忆。
- board.rs、board/nodes.rs 仅吸附边缘，保留 6px 阈值、蓝线和 Alt。Move 与 Node 首次越过 3px 门槛后稳定提升选中项，保留同层原序，沿用拖动结束保存和历史快照。点击不置顶。单选、多选和混合组共用，故事板继续按层级合成。
- board/groups.rs 框内空白和标题共用左键整组选取、Ctrl/Shift 切换、空格平移和右键画布项菜单，复用故事板导出。保留标题双击改名、成员及连线与笔迹交互，画笔和裁切态让行。
- board/layout.rs 横向排成一行及选区紧密排布共用视觉行排序。按顶部扫描，重叠至少较短带高度的一半时收窄公共行带，行内按 x、y 和原序稳定排列。
- 第六项在同分支 999133c0d2 上追加，版本保持 0.6.6。board/nodes.rs 统一保存对比基准图与画布项 ID、节点 ID 或 Agent 目标。对比画面第二张图、AI 生图与放大节点添加参考图、右侧 Agent 的 + 共用原搜索框，Input::suffix 仅加入 icons.rs 注册的 1.5px 镂空 cursor.svg 和中文提示。普通素材搜索不变。
- board/picking.rs、board.rs、ui.rs 仅在画布视口覆盖暗罩、顶部提示与亮蓝高亮框。悬停与单击均按当前视口转换世界坐标，取可解析合法项中 z_index 最高者，同层取后绘制者。点选期间保留滚轮缩放、中键和空格拖动平移，隔离底层编辑、框选和移动。Esc、右键、空白点击、点击视口外、切换画布和打开其他面板退出。
- board/compare.rs 保留两张画布图各自的裁切、调色、翻转和全局灰度，按画布项 ID 排除基准图。节点复用列表的兼容性检查和 connect，跳过重复及循环连线。board/agent.rs 复用 attachment_asset、add_reference 和草稿保存，支持图片、视频、文档、便签，非图片切换到 Agent 模式。
- 第七项在 2bb5914baf 上追加。board/hud.rs 和 board.rs 在画布底部居中显示多选计数、排列素材与打组切换，按画布项和节点合计，画布项不足两件时隐藏排列按钮。复用 toolbar、divider、active 和 grid 图标，新增 1.5px 组合方框 group.svg，icons.rs 注册，右键打组入口同步图标。多选条与便签工具栏互斥，拖动、编辑、画笔、点选、对比、裁切、连线和弹窗期间隐藏。
- 排列菜单以按钮实测中心为锚点向上展开，按画布视口限宽限高，短视口使用 ui::vertical 内部滚动，拦截鼠标按下与滚轮。三项排列和六项对齐共用 layout::ACTIONS、controls.rs 的图标映射与原 action 路径。「宫格排列」对应「选区紧密排布」。board/groups.rs 复用 group_action，排列和打组沿用原保存与撤销快照。ui.rs 优先处理 Esc 收起菜单并保留选区，换选、外部按下、右键、执行操作及离开画布均收起菜单。
- 旧快照缺共享 CARGO_TARGET_DIR、alsa 和 xkbcommon-x11，按授权跳过冷编译。三项目 cargo fmt --check、cargo metadata --offline --locked 通过。独立 rustc --test 使用简化模型和实际函数，前五项需求的 5 项、画布点选的 3 项、多选 HUD 的 3 项均通过（去重后 11 项）。HUD 覆盖显示互斥、同数量换选、Esc 优先、九项排列与打组切换。剪藏回归、扩展 JS 语法、100 个 SVG（GPUI 图标目录 99 个全部注册）、3 份工作流 YAML 与 git diff --check 通过。
- 已增加仓库测试，尚未执行完整 cargo check/test、Windows CI 或实机交互验证。未打包、打标签或发布。下一步在 Windows 核对连续中英文输入、临界换行、长文本粘贴、选字、字号与缩放切换、分组空白拖动和故事板叠图撤销，并实测三个点选入口的悬停、缩放平移、取消、连线和草稿刷新。复核多选 HUD 的窄视口滚动隔离、菜单定位、分组状态及排列撤销，审核后按仓库单次发布流程处理。

## [2026-12-31] v0.6.5 — 大图剪贴板、窄便签防抖与故事板分层导出

- **正式发布（已完成）**：合并提交 `f6b11dd7`（4K/8K 原生 Win32 无损 PNG+DIB 剪贴板、窄宽文字防闪烁、故事板多图层 `z_index` 叠图合成、单入口 PNG/PDF 导出弹窗，一次全绿合入；同日已焕新主页 `README.md` 并接入 `MITNC-1.1` `LICENSE`） · Tag `v0.6.5` · https://github.com/daily233/folio/releases/tag/v0.6.5 · 单次快速发布通道 `Folio GPUI Windows`（Run `52965648180`，总耗时 11 分 25 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52965648667`，3 分 02 秒）双绿通过；已发布 `Folio_0.6.5_x64-setup.exe`（17.64 MB，`sha256:d4b0db455d49edb642cf69bf1186821d31ceb9c89f50ec4010907d34a24683ce`）与 `Folio-Clipper-Extension_0.6.5.zip`（0.02 MB，`sha256:56d4593207ef56e1c6fc60f14a7d236a90bea92a35335a55989e31d3a548387e`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.5-clipboard-flicker-storyboard) 基于 origin/main 的 5c7df781。六份清单、四份锁文件与包版本派生 UA 同步为 0.6.5。冻结的 src/ 未改动，src-tauri/ 仅同步清单与锁文件。只增加已有 windows 0.62.2 的功能开关。

- controls.rs 与 controls/bitmap.rs 统一服务拼图、原图、调色与深度图、视频帧复制。Windows 在开锁前编码透明 PNG 并准备自底向上 BGRA 位图，使用隐藏窗口、最多 10 次开锁尝试与 25ms 间隔。守卫负责关闭剪贴板、销毁窗口并释放未移交的句柄。原始像素超过 128 MiB 或兼容位图写入失败时保留 PNG 成功结果，旧应用可能只能通过保存文件导入。
- board/notes.rs 核对 gpui-component 0.5.1 的 10px 右边距、绝对定位滚动条与滚动偏移限制。静态文本和编辑框使用相同的整数像素折行列，按字号与缩放限制最小宽度，逐行向上取整并抑制微小尺寸回写。selectable.rs 和 board/agent.rs 约束文档、提示词与窄栏消息宽度，保留外层滚动。
- board/collage.rs 与 board/agent/story.rs 按原分镜 ID 或右侧配图确定画面框。组外图片、视频、笔迹与便签按中心或至少较小矩形 10% 的交集收集，跨镜取最大交集，同层保留画布顺序。PNG 与分页 PDF 共用局部坐标裁切合成，复用原图效果与矢量笔迹渲染。无原图或自由排列的便签依赖几何配对，需实机复核边界。
- Agent 卡片、分组标题和多选右键统一为「导出故事板」，保留 PNG、长图、PDF 搜索。board.rs、main.rs 复用深色拼图弹窗，默认 PNG 长图，会话内记住格式，超过 96 镜提示 PDF。遮罩、取消和 Esc 释放快照。
- 旧快照没有共享 CARGO_TARGET_DIR、ALSA 与 xkbcommon-x11 开发库。按本次授权跳过冷编译，补齐 rustfmt 与锁定依赖缓存。三项目 cargo fmt --check 和 cargo metadata --offline --locked 通过。独立 rustc --test 使用简化数据结构运行实际 DIB、便签宽高、图层归属和快照筛选函数，5 项通过。剪藏回归、扩展 JS 语法、98 个 SVG、3 份工作流 YAML 和 git diff --check 通过。
- 已补充仓库单测，未运行完整 cargo check/test 或 Windows CI，未打包、打标签或发布。下一步审核分支并在 Windows 验证 PNG 回读、锁竞争与 4K/8K 粘贴、临界折行缩放、三入口叠图与 PDF 分页，再按仓库单次发布流程处理。

## [2026-12-31] v0.6.4 — 只读文本划选、紧凑便签和 4K / 8K 拼图

- **正式发布（已完成）**：合并提交 `932ae620`（含 `d01e7e1` 原生视觉折行划选根治退选跳行与便签软换行/样式继承 + `e922584` 多选隐藏文字 HUD、拼图 4K/8K 与便签紧凑双向自适应，一次全绿合入） · Tag `v0.6.4` · https://github.com/daily233/folio/releases/tag/v0.6.4 · 单次快速发布通道 `Folio GPUI Windows`（Run `52917866456`，总耗时 15 分 49 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52917850435`，3 分 53 秒）双绿通过；已发布 `Folio_0.6.4_x64-setup.exe`（17.65 MB，`sha256:6645842ea736daae472e0f2f8b710a2acdb9bd58f7c5e32bc1c9ca412262bc69`）与 `Folio-Clipper-Extension_0.6.4.zip`（0.02 MB，`sha256:078e67d5ef56344c240d528e2a618f2dc0c00113e91dfd8639046ff68c5376b9`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.4-selection-and-notes) 基于 origin/main 的 efa7974d，在 d01e7e1 上追补本版三项交互修正。六份清单、四份锁文件同步为 0.6.4，UA 随包版本更新。未改变外部依赖版本，src/ 冻结，src-tauri/ 仅同步版本。

- selectable.rs、selection.rs、ui.rs、board.rs 和 pdf.rs 共用 GPUI StyledText 实际绘制的 WrappedLine 布局。按当前文本坐标和视觉行中心命中，按 UTF-8 字节锚点和活动端高亮复制。窗口捕获拖动、松键和新点击，双击选连续片段，三击选视觉行。Input Copy action 和普通 Ctrl+C 均先检查只读选区，无选区保留原复制逻辑。覆盖 Agent 用户与助手消息、已生成图片的提示词、文档正文、表格和幻灯片。DOCX 保留标题层级、行筛选、合并同单元格段落和复制正文，局部选区以段落或单元格为界。
- main.rs、board/notes.rs 和 backend.rs 开启多行软换行，补偿输入框 10px 右边距。进入编辑、输入、格式变动、拉伸时结合字体度量、LineWrapper 和窗口排版计算宽度与折行行数。六项格式经后台队列写入与快捷键共用的 config.json 独立 noteStyle 字段，沿用加锁和原子替换。board.rs、board/external.rs、board/nodes.rs、board/agent.rs 和 agent/story.rs 覆盖 T、右键、外部文本粘贴、拖线和分镜放置，仅新建时继承。
- 便签初始尺寸 92 × 42，单行自动宽度为 64–320，遇换行或长文取 320。增删文字时高度双向贴合，左上角不动。手动拖边或角后在该便签的 crop_json 记录 fixed_width，新建时重置。旧便签缺字段默认自动，加载时保留原几何。board.rs 仅在无面板且单选一张便签时显示文字工具栏，切换选区收起字体菜单。
- board/collage.rs 复用等宽分段按钮，PNG 保存与复制共用 1080p、2K、4K、8K 四档长边 1920、2560、3840、8192，默认 1080p。紧贴与原位布局应用 9000 万像素等比保护，全景保持 8192。
- Linux 已按锁文件补齐缓存。三 crate 的 cargo fmt --check、cargo metadata --offline --locked、剪藏回归、三份 JS 语法、98 个 SVG、三份工作流 YAML 解析（无 actionlint）、版本和锁文件比对、git diff --check 通过。独立 rustc --test 共 10 项通过，含视觉行边界、反选退选、UTF-8、多块互斥及复制回退、样式序列化和临时文件读回、短字收宽、增删行伸缩、手动定宽隔离、多选 HUD、四档拼图双布局及像素保护、全景尺寸、DOCX 结构筛选。提取实际函数并简化外围模型，字宽采用固定测试值，尺寸校验未分配 8K 位图。已对照 gpui 0.2.2、gpui-component 0.5.1 源码复核事件顺序、排版、类型借用及平台分支。
- 按维护者授权跳过三个 crate 的 Cargo 冷编译。未运行完整构建、Windows 实机或 CI，未打包、打标签或发布。下一步由 CI 验证整包，Windows 复测输入框保留焦点时的复制、滚动后跨折行反选、中文输入法、不同缩放下便签增删文字、手动定宽与重启、多选工具栏及 8K 拼图保存和复制的内存峰值。

## [2026-12-31] v0.6.3 — 右侧 Agent 栏拉宽优化与视频解析

- **正式发布（已完成）**：合并提交 `8dbc810c`（含 `b3ac8205` 右侧 Agent 捕获层顺滑拉宽去蓝条 + `198d8355` 视频多帧 Agent 解析全入口打通，一次全绿合入） · Tag `v0.6.3` · https://github.com/daily233/folio/releases/tag/v0.6.3 · 单次快速发布通道 `Folio GPUI Windows`（Run `52906332024`，总耗时 12 分 18 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52906317176`，2 分 30 秒）双绿通过；已发布 `Folio_0.6.3_x64-setup.exe`（17.67 MB，`sha256:9464a59b6ae706e0b7fdc0e01619d9772041db3131b09e2e4f8fa80e9daf721e`）与 `Folio-Clipper-Extension_0.6.3.zip`（0.02 MB，`sha256:48003fe97359c211e6d3f7335b87ed923ed9653dbf66d90c7146a205dbfa1f6e`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.3-agent-resize-smooth) 基于 origin/main 的 ad85d84b。第一项提交 b3ac820530，视频解析在其上追加，版本保持 0.6.3。六份清单、四份锁文件同步到 0.6.3，UA 随包版本更新。未新增依赖，src/ 冻结，src-tauri/ 仅同步版本。

- GPUI board/agent.rs 保留左缘 6px 透明热区和双向光标，按下记录横坐标和原宽。按总位移计算宽度，过滤小于 0.5px 的变化，复用画布帧调度。
- ui.rs 与 board.rs 将移动、左键释放移到窗口捕获阶段，拖动时保持监听并阻止传播，覆盖消息、选文、输入框、按钮和画布。移动发现左键已松开也结束手势。拖动期间画布只查解码缓存，结束通知重绘。
- controls.rs、board.rs、board/agent.rs 与 board/nodes.rs 共用附件类型判断。视频支持画布右键混选、顶栏 +、输出端口拖至空地以及对话附件区画布素材和素材库搜索。库内视频直接附加，生图、放大、卷帘对比只选图片，禁止视频直连生图节点。board/mentions.rs 复用单列选材与悬停预览，草稿和气泡显示 44px 封面或图标、文件名及时间。
- video.rs 后台探测本地视频，按时长等距采样，FFmpeg 管道输出最长边 1024px 的 PNG，失败时 Windows 用 Media Foundation 取帧，最后回退封面并提示模型只描述封面。抽帧间检查取消，运行中的 FFmpeg 可终止。单视频最多 10 帧，多视频共 12 帧，每个至少分配 2 帧，超过 6 个提示分批。短片或解码失败时实际帧数可更少。
- board/agent.rs 在抽帧前拦截 DeepSeek 等纯文本接口。视频时间轴与扫描页按附件顺序走 scans，参考图、@图编号、工具和故事板 use_refs 只计图片。支持无文字发送与视频文档混合总结。agent/persistence.rs 沿用原 SavedRef 结构，库内按 ID、外部按 board-external 来源恢复，历史保留摘要，重发依赖本地文件。
- Linux 加载环境脚本，在临时目录补齐开发库和共享编译目录。Core 与 GPUI 的 cargo check/test、Tauri cargo check 通过，核心 126 项通过、1 项按原标记忽略，GPUI 16 + 165 项通过，包含 video/mov_tests.rs 竖屏 MOV 抽帧、封面回退、取消、预算、能力拦截、图号、菜单、拖线、会话往返与侧栏拉宽。三 crate 的 cargo fmt --check、cargo metadata --offline --locked、剪藏回归、三份 JS 语法、98 个 SVG、三份工作流 YAML 解析（无 actionlint）和 git diff --check 通过。
- 逐行复核 Rust 与平台分支。独立 rustc 测试覆盖拉宽、时间轴、预算与默认提问，真实 FFmpeg 从合成 MP4 提取 6 张 1024×576 PNG，模拟 MF 回调验证首帧、通道转换、缩放和取消。未运行 Windows CI、实机或真实模型请求，未打包、打标签或发布。下一步在 Windows 复测跨控件快速拉宽、菜单打开时松键、大图补刷、窄栏滚动与拖线、无 FFmpeg 时 MF 解码、视频混合角色图生成故事板及纯文本提示。

## [2026-12-31] v0.6.2 — 画布边缘缩放与便签标注

- **正式发布（已完成）**：合并提交 `eceb5112`（含 `470dd4a` 画布缩放锚点与跨边热区修复、去左上角未入库徽标、便签快捷键与透明雅黑默认及对齐双字中文字体，一次全绿合入） · Tag `v0.6.2` · https://github.com/daily233/folio/releases/tag/v0.6.2 · 单次快速发布通道 `Folio GPUI Windows`（Run `52889491148`，总耗时 12 分 56 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52889476344`，3 分 00 秒）双绿通过；已发布 `Folio_0.6.2_x64-setup.exe`（17.63 MB，`sha256:c1e6e55566bf36aef31c46a4ac1f655911ee5916e38faf2b4f2cad4b0a61d361`）与 `Folio-Clipper-Extension_0.6.2.zip`（0.02 MB，`sha256:884e1da5641f483e16b471e2e6faf1e527fca1e0fc8c4706d6d817856a16873a`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.2-resize-and-note-polish) 基于 origin/main 的 dcca6f58。六份清单和四份锁文件同步到 0.6.2，UA 随包版本更新。未新增 Cargo 依赖，冻结 src/ 未改，src-tauri/ 仅同步版本。

- GPUI board.rs 用按下时的世界坐标和所选非笔画项的原始矩形计算总位移。便签边单轴拉伸，媒体边与各类角点等比缩放，角点沿原对角线投影。八个热区跨越真实屏幕边缘，预览按钮内收。board/nodes.rs 将画布项拖线限制在端口圆内。移除未入库文字角标，保留琥珀边框、顶栏提示和右键入库。
- shortcuts.rs、main.rs、controls.rs 与 board.rs 共用快捷键设置、输入焦点保护和便签创建逻辑。旧配置缺项补 T，若已占用优先用 Shift+T。选中项或组合选区左上角置顶新便签，无选区沿用光标位置，立即编辑。
- board/notes.rs、external.rs 和 collage.rs 覆盖快捷键、右键、粘贴、拖线便签和拼图、全景导出。新便签写入透明底、白字、微软雅黑，保留旧 JSON 样式。透明便签静止与导出无灰框。七款双字字体菜单复用滚动视口，支持 Esc 和外部点击收起。
- Linux 已加载环境脚本并按锁文件补齐缓存。三 crate 的 cargo fmt --check 和 cargo metadata --offline --locked、剪藏回归、三份 JS 语法、98 个 SVG、三份工作流 YAML（无 actionlint）、版本与 git diff --check 通过。独立 rustc --test 提取实际计算代码，以简化结构验证五档缩放触底回拖、热区和便签落位层级共三项。人工复核 Rust 类型、借用、Windows 光标分支与测试签名。
- 缺共享目标缓存及 Linux 开发库，按授权跳过冷编译，未跑完整 cargo check/test。未打包、打标签或发布。待 CI 运行完整测试，Windows 实机复测 20% 至 800% 缩放、端口与预览避让、输入焦点、字体菜单滚轮隔离及透明文字导出。

## [2026-12-31] v0.6.1 — Agent 读文档、便签直发、模型思考等级与提示词输入修复

- **正式发布（已完成）**：合并提交 `fdfad588`（含 `20124baa` 读文档与便签直发、`9b828419` 思考等级滑块、`88c80736` 输入框全宽与换行修复，一次全绿合入） · Tag `v0.6.1` · https://github.com/daily233/folio/releases/tag/v0.6.1 · 单次快速发布通道 `Folio GPUI Windows`（Run `52881379961`，总耗时 10 分 31 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52881367870`，3 分 54 秒）双绿通过；已发布 `Folio_0.6.1_x64-setup.exe`（17.62 MB，`sha256:2978c22ae698ec838233f88a0d5f6da7c1d1d5f983c4f1a7ea773cd0425c25d1`）与 `Folio-Clipper-Extension_0.6.1.zip`（0.02 MB，`sha256:01c02a1384af4696b1a4266840a0457660af02aea691bfec20f3f0c37c3e64a4`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.1-agent-docs-and-notes) 基于 origin/main 的 92b99866，第二项改动追加在 [文档与便签提交 20124baa](https://github.com/daily233/folio/commit/20124baaee47627148746d6cdee5553311c8764b) 之上。第三项基于 [思考等级提交 9b828419](https://github.com/daily233/folio/commit/9b82841944a003e4ee1e216db7bee703962fa1ab)。已同步六份清单、四份锁文件与版本派生 UA。无新增 Cargo 依赖，冻结 src/ 未改，src-tauri/ 仅同步版本。

- folio-core 的 documents.rs、ai.rs 在后台提取 Office、表格、文本和 PDF，单份 4 万字，单次附件及历史片段共 8 万字。保留现有 Office 单 XML 8 MiB 保护，XLSX 每表最多分配 200 万个单元格。PDF 有效字符少于 40 且有页面时按扫描件处理，极短的文字 PDF 也可能触发此规则。GPUI pdf.rs 在 Windows MTA 线程渲染前 6 页，最长边 1536。DeepSeek 和自定义 CLI 遇到扫描件会提示切换接口。
- controls、board、nodes、agent、mentions 统一画布右键、顶栏 +、拖线到空地、附件区画布与素材库搜索、草稿及气泡预览。新建对话改用独立图标。挂载文档或便签时切回 Agent。生图、放大、对比、@图编号、故事板配图及工具引用只使用图片。
- agent/persistence 兼容旧会话，便签直接使用画布正文，发送时刷新，删除后回退草稿快照，历史复用固定发送时正文。文档保存引用和简短片段，重发需要源文件可用。新增格式提取、视觉能力、菜单、图号、便签快照和旧会话恢复测试。
- Core ai.rs 与 ai/discovery.rs 统一判断支持的思考档位。Codex CLI 按本机模型缓存或内置列表传参，OpenAI 对话传 reasoning_effort，Gemini 3 使用 thinkingLevel，2.5 使用 thinkingBudget，Pro 排除零预算。默认、越界、DeepSeek、旧 Gemini、GPT-3/4 系列、自定义 CLI、生图及 ComfyUI 不额外传参。
- GPUI ui.rs 复用 studio_panel 滑轨和 Region 实测宽度，设置页和 Agent 工具栏共用点击、拖动吸附和中文刻度。settings_ai 后台载入 Codex 缓存，识别模型不会把 CLI 默认值写成显式覆盖。agent 与 persistence 保存会话及轮次选项，空档沿用接口设置，切换模型、恢复或重发时校验。新增协议、缓存、滑块、会话覆盖与旧 JSON 兼容测试。
- mentions、agent、nodes 共用全宽软换行编辑区和框内 22px 右对齐底栏，Agent 框高 108px，生图节点 124px。浮起编辑和已生成图片的只读提示词也把复制移到底部。Shift+Enter 换行，普通 Enter 在 Agent 发送、节点生成、浮起编辑换行。输入法组词、@ 选词及按住回车时防误发，补全菜单避开节点裁切。
- Linux 已加载环境脚本，按锁文件补齐 Cargo 缓存，三 crate 的 cargo fmt --check、cargo metadata --offline --locked、剪藏回归、三个 JS 语法、98 个 SVG、三个工作流 YAML 解析（无 actionlint）、版本及 git diff --check 通过。无共享目标缓存，缺 ALSA 与 xkbcommon-x11 开发包，按授权跳过冷编译。已人工复核 Rust 类型、借用、回调、两平台分支及测试签名，未运行 cargo check/test。第二项另用 rustc --test 单独提取无外部依赖的逻辑（移除序列化标注），档位判定、Codex 缓存与设置过滤、滑块吸附 3 项测试通过。请求体、CLI 和会话持久化等完整测试待 CI。第三项核对 gpui-component 0.5.1 的 soft_wrap、size_full 和事件 API，独立 rustc --test 回车优先级测试通过，新增布局测试待 CI。
- 未打包、打标签或发布。待 CI 编译和运行 Rust 测试，Windows 实机重点检查扫描页渲染、真实多模态与纯文本接口、混合引用生图、窄栏滚轮、重启恢复、思考浮层互斥与拖动、切换模型回退及真实后端参数。复测中英文长文滚动、输入法选词、@ 补全、浮起编辑与节点生成快捷键。

## [2026-12-30] v0.6.0 汇总 — 画布、剪藏、Agent 与素材库

- **正式发布（已完成）**：合并提交 `fb1d11f6`（含 Part 1 `5e0b608a` + Part 2 `7366dde6`，7 大功能一次全绿合入） · Tag `v0.6.0` · https://github.com/daily233/folio/releases/tag/v0.6.0 · 单次快速发布通道 `Folio GPUI Windows`（Run `52803847955`，总耗时 10 分 08 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52803846964`，2 分 38 秒）双绿通过；已发布 `Folio_0.6.0_x64-setup.exe`（17.46 MB，`sha256:b3da9e931df6cc1c8484df79c7a295ccff2f6fd276c1e7e559d666a31982b4ed`）与 `Folio-Clipper-Extension_0.6.0.zip`（0.02 MB，`sha256:3a1b684c69308d62a63086f249670c549024e9de767f9c31c2277cd80b06f639`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程（不要复用旧线程）。

[第二段功能分支](https://github.com/daily233/folio/tree/codex/v0.6.0-part2-export-dedup-palette) 基于已合并第一段的 origin/main `5e0b608a`。六份版本清单、四份锁文件和通过 CARGO_PKG_VERSION 生成的 UA 同步至 0.6.0。冻结的 src/ 未改，src-tauri/ 仅更新版本及锁文件。

1. 视频深度提速。GPUI depth/ 和播放面板移除 Base，旧模型按媒体类型迁移。图片默认 Large，视频默认 SmallFp16 + Fast。播放、暂停和拖动统一短边 224 单次预览，待处理帧只保留最新一张。导出按精度独立推理，显示 DirectML 回退原因，CPU 最多 8 线程。
2. 剪藏直投当前画布。扩展、Core clip 与 clipper_server、GPUI cloud 和 board/external 通过 active_board 将图片暂存本机，等面积避让，保留来源与提示词。手动入库带入元数据。没有活动画布时回退到库，下载时切换画布需重试。
3. Agent 按画布恢复。db/boards 与 board/agent/persistence 异步保存会话、折叠状态、引用、配方、故事板镜号映射及用量，切换画布停止运行中任务，删除画布级联清理。快照排除运行句柄与配置，并脱敏密钥。
4. 故事板导出。board/agent/story、agent 卡片、画布分组标题及组合选区右键共用 board/collage。未放置的故事板用副本排版。优先按镜头对象 ID 配图，普通选区按位置配对，缺图留框。复用中文便签栅格和原图效果，PNG 长图按约 9000 万像素缩放，超过 96 镜请用 PDF。A4 PDF 1.4 每页三镜，逐页内嵌高质量 JPEG。
5. 画布全景。空白右键通过 controls、board.rs、board/collage 和 depth/jobs 异步导出长边 8192 像素的 PNG，包含分组标题框、便签、SDF 标注、图片和视频帧或封面，保留裁切、双轴翻转、调色、灰度和可用模型的深度效果。节点及非图像文件以文字卡表示。两类导出沿用源文件保护与同名冲突处理。
6. 素材库查重及 AI 批处理。筛选栏打开查重，Core dedup 优先读缩略图，并行计算 dHash，按汉明距离 2、6、10 分组，每张副本与建议保留项直接比较，按像素面积乘文件大小推荐。相似度不保证文件相同，删除前请复核。batch、main、backend 沿用画布引用检查，强制回收站并清理缩略图。单选、多选及预览右键可选择启用的对话接口，开始后逐张发送最长边 1536 的 PNG。实际视觉能力依模型而定。取消保留已完成结果，按最新记录追加标签、中文摘要，保留手写备注与只读元信息并重建索引。
7. 五色条检索。drawer 左键按主色在全库搜索，右键复制色值。search、main、controls、ui 和 navigation 保存加权 RGB 容差 36、按最近主色排序，筛选栏折叠时仍可通过色值胶囊清除。

Linux 通过三个 crate 的 cargo fmt --check 和锁定离线元数据检查、剪藏回归、三个扩展 JS 语法、98 个 SVG、三个工作流 YAML 解析（无 actionlint）、版本和 git diff --check。旧环境没有共享 CARGO_TARGET_DIR，缺少 ALSA、xkbcommon-x11 开发库。按本轮授权跳过冷编译，人工核对 Rust 类型、接口、生命周期、回调和测试参数。未执行 cargo check/test。已补分镜排序与缺图、PDF 头尾及交叉引用、全景缩放、哈希与保留建议、AI JSON 容错与元信息保护、色距排序测试，待编译运行。

未打包、打标签或发布。审核后按仓库流程做 Windows 编译与测试，实机重点验证中文多页打印、超大画布内存与视频深度、直投及会话恢复、查重引用保护与滚轮隔离、真实视觉接口取消写回、五色条导航。

## [2026-12-30] v0.6.0 第一段 — 视频深度、剪藏直投与 Agent 历史

[功能分支](https://github.com/daily233/folio/tree/codex/v0.6.0-part1-depth-clipper-agent-persist) 基于 origin/main 的 2b917f6f。三项实现与回归用例已提交，六份清单与锁文件保持 0.5.9。未改冻结 src/ 和 src-tauri/，未打标签或打包。第二段合并前统一升版，单次打包。

- GPUI depth/、深度面板及播放控件移除 Base，旧记录按媒体类型兼容。图片默认 Large，视频默认 SmallFp16 + Fast，播放、暂停、拖动统一短边 224 单次预览，只保留最新待处理帧。导出单独按精度推理。DirectML 回退显示原因，CPU 最多 8 线程。
- Core clip、clipper_server 与 GPUI cloud、board/external 和扩展右键支持 active_board，本机暂存、等面积避让、来源与提示词随项保存，手动入库带入元数据。无画布时回退素材库，下载时切换画布需重试。
- db/boards 与 board/agent/persistence 按画布有序异步保存多会话、折叠、引用、成图配方、故事板映射和用量，删除画布级联清理。切走时停止运行中任务，恢复后空闲。快照排除配置和运行句柄，并脱敏已配置密钥。
- Linux 三个 crate 格式及锁定离线元数据、剪藏回归、三个 JS 语法、98 个 SVG、3 个工作流 YAML、SQLite 内存读写与级联、版本和 diff 检查通过。无共享目标缓存且缺 ALSA、xkbcommon-x11 开发库，按授权人工核对 Rust 和 Windows 分支，跳过冷编译。cargo check/test、新增 Rust 用例及 Windows 实机验证待执行，重点检查推理帧率与回退、直投与补图重启恢复。

## [2026-12-30] v0.5.9 — Agent 故事板与对话交互

- **正式发布（已完成）**：合并提交 `7e90f256`（含助手深色气泡、修复收起右侧栏点不开 Agent 与左边界自由拉宽 `280–680px`） · Tag `v0.5.9` · https://github.com/daily233/folio/releases/tag/v0.5.9 · 单次快速发布通道 `Folio GPUI Windows`（Run `52772010921`，总耗时 9 分 27 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52772010451`）全绿通过；已发布 `Folio_0.5.9_x64-setup.exe`（17.23 MB，`sha256:ff62d4bb12c721a8cd3c2c8e1fa725969d2a562437418fe16da348bf48b2f297`）与 `Folio-Clipper-Extension_0.5.9.zip`（`sha256:d3d26327e9357e47533172427d55b33143f2917aab8353683609eca352124f21`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.5.9-storyboard-agent-polish) 基于 origin/main 的 95274b26。六份版本清单、四份锁文件和由 CARGO_PKG_VERSION 生成的 UA 同步至 0.5.9。冻结的 src/ 未改，src-tauri/ 仅同步版本与锁文件。

- folio-core 的 ai.rs 和 ai/image_tool.rs 共用工具块解析，故事板默认仅生成便签，显式带图或补图时逐镜调用生图。OpenAI、Gemini 读取官方用量，CLI 等缺失数据按字符估算，成图和放大记录返回张数。models.rs 为配方增加兼容旧记录的模型名与品牌快照。
- GPUI 的 board/agent.rs、agent/story.rs、board/external.rs 和 board.rs 复用便签、等面积尺寸、board-external/、参考图连线、进度取消和画布历史。按镜号或卡片补全缺图，按画布区分镜头对象 ID。每批便签和成图同组保存一次，可撤销。对话、用量与镜号映射保留在内存，重启后画布内容和配方仍在，原卡片不可恢复。
- agent/usage.rs 和 icons.rs 提供单图标悬停统计。历史轮可独立展开，发送时收起上一轮。ui.rs、pdf.rs、board/nodes.rs 和 Agent 共用转义后的 TextView，覆盖用户提问、助手回复和成图提示词。Agent 模型按钮、画布创建卡和旧节点选择器统一品牌显示。成图和放大读配方快照，旧记录回退到接口配置。
- Linux 通过三个 crate 的 cargo fmt --check、锁定离线元数据检查、版本核对、剪藏回归、三个扩展脚本语法、98 个 SVG 和三个工作流 YAML 解析（无 actionlint）、git diff --check。当前容器缺少共享 CARGO_TARGET_DIR 及 ALSA、xkbcommon-x11 开发库，按本轮授权跳过冷编译。已人工核对 Rust 类型、生命周期、GPUI 组件接口、回调及测试参数，未运行 cargo check/test。新增协议容错与防重复调用、成对排版和跨画布放置、折叠切换、多模型统计、旧配方回退测试待执行。
- 未打包、未打标签、未发布。功能分支推送不会自动触发 gpui-windows.yml。审核后按仓库流程运行 Windows 编译、全套测试与打包。实机重点验证带参考图的指定镜号补图、取消、撤销、Ctrl+C 局部复制、悬浮统计与删除接口后的成图模型显示。

## [2026-12-30] v0.5.8 — 本机 ComfyUI 按需静默启动与退出回收

- **正式发布（已完成）**：合并提交 `d4a4e076`（含 4 项前端精修：去 AI 节点 `×`、去空选右键重命名/删除画布、「对比画面」移至「复制文件」下、对比顶部栏不遮图） · Tag `v0.5.8` · https://github.com/daily233/folio/releases/tag/v0.5.8 · 单次快速发布通道 `Folio GPUI Windows`（Run `52765461574`，总耗时 14 分 38 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52765462224`）全绿通过；已发布 `Folio_0.5.8_x64-setup.exe`（17.17 MB，`sha256:e82cef23429d5468ed7baedee0f523c48184e322c84c79f9cd535798a41ed282`）与 `Folio-Clipper-Extension_0.5.8.zip`（`sha256:5443aa58f3d95833f4688c1fd321fa6e2ffa8fa82d95952ae0072051329b1c30`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.5.8-comfyui-managed-runtime) 基于 origin/main `c6c67fb4`。六份清单、四份锁文件和按 CARGO_PKG_VERSION 生成的 UA 已同步至 0.5.8。冻结的 src/ 未改，src-tauri/ 仅同步版本及锁文件。

- Core 的 ai.rs、ai/comfy_runtime.rs 和 ai/discovery.rs 统一 ComfyUI 地址与回环直连。旧配置默认开启按需自启，未填写目录时可共享同地址工作流的路径。支持父目录、ComfyUI 目录、main.py、整合包 Python 和虚拟环境。连接测试不启动服务，外部服务只复用。按地址登记 Folio 子进程，并发任务共用启动过程，取消启动会结束该进程并停止同次启动的等待任务。启动失败返回有限日志摘要。
- GPUI 的 settings_ai.rs 复用目录选择、开关与后台操作。board/nodes.rs、board/agent.rs、generation.rs 覆盖画布生图与放大、Agent 直接生图与放大、对话工具调用的进度和取消。main.rs 在末窗口关闭和应用退出时禁止继续拉起进程，尝试中断、卸载模型并回收托管进程，Windows 使用隐藏窗口的 taskkill 清理进程树。
- Linux 已通过三个 crate 的 cargo fmt --check 与锁定离线元数据检查、版本核对、剪藏回归、三个扩展 JS 语法、97 个 SVG 和 3 个工作流 YAML 解析（无 actionlint）及 diff 检查。已人工核对 Rust 类型、回调、Windows 分支和测试。环境无共享 CARGO_TARGET_DIR，缺少 ALSA 与 xkbcommon-x11 开发库，按本轮授权跳过冷编译，未运行 cargo check/test。新增路径与解释器优先级、地址限制、旧配置、目录共享、托管停止和取消回收测试，更新外部服务和放大 HTTP 模拟测试，均待执行。
- 未打包、未打标签、未发布。推送本功能分支不会自动触发 gpui-windows.yml。待审核后按仓库流程运行 Windows 编译、全套测试和打包。实机需验证整合包与 venv 静默启动、双工作流并发及取消、外部进程保留、停止与退出后的进程树和显存释放。

## [2026-12-30] v0.5.7 — ComfyUI 超分放大与参考图深度回退

- **正式发布（已完成）**：合并提交 `65b913c1`（含 ComfyUI 真取消中断 `b76bd788`） · Tag `v0.5.7` · https://github.com/daily233/folio/releases/tag/v0.5.7 · 单次快速发布通道 `Folio GPUI Windows`（Run `52760511456`，总耗时 13 分 53 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52760511071`）全绿通过；已发布 `Folio_0.5.7_x64-setup.exe`（17.12 MB，`sha256:c3c2779fe8c1c8a057d6140345add3d1888557c02c1bba40e9775f28eb347b54`）与 `Folio-Clipper-Extension_0.5.7.zip`（`sha256:7a3c3dfa8f704037deccc5c5583d41bd7aefe97ca662a45de31141d1558c8d7f`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.5.7-comfyui-upscale-ui) 基于 origin/main `1cbec52d`。六份版本清单、四份锁文件和通过 CARGO_PKG_VERSION 生成的 UA 同步至 0.5.7。冻结的 src/ 未改，src-tauri/ 仅同步清单与锁文件。

- Core 的 ai.rs、ai/upscale.rs 解析 API 和带 widgets_values_named 的网页工作流，恢复连线、过滤对比节点。缺少可靠的命名参数时提示导出 API JSON。按工作流识别浮点、整数或原生长边设置，执行时按第一张实际发送的参考图换算，清理互斥参数。
- models.rs 在 BoardNode 和画布默认值 ImageDefaults 中保存放大设置。GPUI 的 settings_ai.rs 在后台加载和保存时识别能力，icons.rs 区分工作流名称。board/nodes.rs、board/agent.rs 共用模式、选项和尺寸预估，纯放大只需参考图。成图暂存 board-external/，画布保留连线与暗态摘要，重新放大继承原图和设置。
- media.rs 复用裁切计算。depth/engine.rs、depth/jobs.rs 在深度模型缺失或校验失败时为拼图、节点与 Agent 参考图保留原分辨率、裁切、双轴翻转、调色与灰度。显式深度导出仍提示安装模型。
- Linux 已通过三个 crate 的 cargo fmt --check、锁定离线元数据、版本核对、剪藏回归、三个扩展 JS 语法、97 个 SVG 和三个工作流 YAML 解析（无 actionlint）、git diff --check。已人工核对 Rust 类型、签名、分支与测试参数。容器缺少共享 CARGO_TARGET_DIR、ALSA 和 xkbcommon-x11 开发库，按本次授权跳过冷编译，未执行 cargo check/test。网页转换、能力与参数回写、尺寸、模拟 HTTP、旧画布和分支继承、Agent 空提示词及深度回退测试待运行。
- 未打包、未打标签、未发布。推送功能分支不会自动触发 gpui-windows.yml。待维护者审核后按仓库发布流程运行 Windows 编译、全套测试与打包。实机待核对 SeedVR2 和 VOSR2 的实际输出、模型切换、取消、重开画布、卷帘对比和未下载深度模型时的参考图像素。

## [2026-12-30] v0.5.6 — 画布、提示词与快捷键交互完善

- **正式发布（已完成）**：合并提交 `0e9db819` · Tag `v0.5.6` · https://github.com/daily233/folio/releases/tag/v0.5.6 · 单次快速发布通道 `Folio GPUI Windows`（Run `52756694043`，总耗时 10 分 37 秒，一次全绿，含 `--release` 复用测试）与 `CI`（Run `52756694973`）全绿通过；已发布 `Folio_0.5.6_x64-setup.exe`（16.98 MB，`sha256:1233f393a17931240f7a7cdc84624fe92705658a42e29ca99377de24017a4198`）与 `Folio-Clipper-Extension_0.5.6.zip`（`sha256:8944196787b07968df115b1b378f1ce41fec0d170b1baf87ed7bc5b7cbfdac18`），已更新清爽中文 Release Notes。下一版请按 `AGENTS.md` 新开干净 Codex Cloud 线程。

[评审分支](https://github.com/daily233/folio/tree/codex/v0.5.6-ux-polish) 基于 origin/main `88e7424d`。六份版本清单、四份锁文件及通过 CARGO_PKG_VERSION 生成的 UA 同步至 0.5.6。冻结的 src/ 未改，src-tauri/ 仅同步版本与锁文件。

1. board/mentions.rs 按按钮边长居中绘制虚线，覆盖 Agent 44px 和节点 60px 两种尺寸。
2. board/{mentions,nodes,agent}.rs 共用框内复制按钮，位于浮起编辑左侧。点击读取最新输入、保留焦点并提示已复制。成图使用暗底只读框，浮起编辑也能复制。
3. board.rs 将常态、选中蓝框和未入库琥珀框改用绝对定位叠层，切换状态不改变内容尺寸。
4. 画布项单选和多选右键移除画笔，保留空白右键、顶栏和 B。
5. controls.rs 仅在至少选中两个画布项时列出导出拼图 PNG。
6. ImageGen 移除 34px 标题栏，悬停或选中时浮显删除，保留内框拖动。画幅、端口中心和旧节点参考图尺寸同步。
7. 右键快捷栏移除置顶置底及动作，保留聚焦，按选区显示裁切或还原、水平翻转、垂直翻转和黑白灰度。图标反馈状态，搜索时复用同组操作。folio-core 的 models.rs 和 db{,/boards}.rs 为 flip_y 提供旧 JSON 默认值和 SQLite 自动迁移。media.rs 统一裁切、双轴翻转、调色、灰度，覆盖图库与外部素材加入画布、静态图片和视频帧、调色缓存、全屏、原分辨率复制、拼图、卷帘对比、节点与 Agent 参考图预览和原图发送、深度缓存与图片及视频导出。同步裁切坐标反算、参考图复用和撤销重做。翻转视频等待首个处理帧时使用同方向封面。
8. icons.rs、ui.rs 接入空心圆角三角导航图标，保留禁用灰态及后退、前进提示。
9. shortcuts.rs、main.rs、controls.rs 统一素材库和画布的 copy 动作与菜单提示，默认 Ctrl+C。旧默认自动迁移，保留其他自定义键，文本框及便签编辑优先复制文字。

Linux 已通过三个 crate 的 cargo fmt --check、锁定离线元数据、版本核对、node tests/clipper.mjs、三个扩展 JS 语法、96 个 GPUI SVG 与嵌入路径、三个工作流 YAML 解析（无 actionlint）、独立 SQLite 新旧表默认值与读写、git diff --check。已人工核对 Rust 签名、结构体初始化、调用点与新增测试。环境未配置共享 CARGO_TARGET_DIR，缺少 ALSA 和 xkbcommon-x11 开发库，按本次授权跳过冷编译，未执行 cargo check/test。新增或更新的迁移、双轴裁切和原图、拼图、对比、深度缓存、AI 引用、历史、虚线、比例、菜单与快捷键单测均待运行。

未打包、未打标签、未发布。功能分支推送不会自动启动 gpui-windows.yml。待维护者审核合并后按单次发布流程运行 Windows 工作流，核对 Core、GPUI 的 release 测试和安装包。Windows 实机待核对高 DPI 虚线与选中无抖动、输入法和复制焦点、节点拖动与删除、右键检索及激活态、导航灰态、旧快捷键和便签、旧库重启、翻转与裁切还原、撤销重做、视频播放及深度导出、剪贴板与拼图像素、对比和两条 AI 参考图路径。

## [2026-12-30] v0.5.5 — 画布交互与生图入库（代码已提交，待 Rust 验证和推送）

- **正式发布（已完成）**：合并提交 `18ec29e0` + 1 行测试类型修正 `5cc64542` · Tag `v0.5.5` · https://github.com/daily233/folio/releases/tag/v0.5.5 · 单次快速发布通道 `Folio GPUI Windows`（Run `52750394894`，总耗时 10 分 46 秒，含 `--release` 复用测试）与 `CI`（Run `52750395146`）全绿通过；已发布 `Folio_0.5.5_x64-setup.exe`（16.97 MB，`sha256:8f56a4372e1349d46a6a76e57b228d06cef5b0a8a1b9f16b897d973f4f4061bb`）与 `Folio-Clipper-Extension_0.5.5.zip`（`sha256:fd4977665d91f20f5794a0caa1a23416eea3c337e00d233024feb5412506d6b6`），已更新清爽中文 Release Notes。下一版请严格按 `AGENTS.md` 新开干净 Codex Cloud 线程，勿跨版本复用旧线程。

本地评审分支 `codex/v0.5.5-canvas-polish-and-fixes` 基于 `origin/main` 的 `b2b4f8df`。[推送后查看分支](https://github.com/daily233/folio/tree/codex/v0.5.5-canvas-polish-and-fixes)。六份清单、四份锁文件及读取 CARGO_PKG_VERSION 的 UA 同步至 0.5.5。未修改冻结 src/，Tauri 仅同步版本与锁文件。

- `board/nodes.rs` 的创作卡随节点平移和裁切。成图只读，预览和编辑均可复制。重新生成向右避让并继承配方和上游图文连接，聚焦后手动发送。旧节点预览按物理尺寸分级解码。
- `board/agent.rs`、`board/external.rs`、`generation.rs`、`cloud.rs`、`folio-core/src/db/boards.rs` 将直接出图与工具桥接统一暂存到 board-external，按实际模型、提示词、参数与参考图放置。右键、消息、全屏显式导入复用云盘优先队列，以缓存 ID 去重，升级画布和会话记录。
- `board.rs` 与上述画布模块统一图库添加、拖入、外部粘贴、节点、Agent 和参考图的初始面积与多图间距。以 129600 为准，21:9 约 550×236，极端比例限制在 1:9 至 9:1。复用单选、框选与分组移动，按缩放吸附边和中心，Alt 释放，沿用松手保存和撤销。
- `ui.rs`、`board/mentions.rs`、`board/nodes.rs` 裁切列表并隔离滚轮。参考图和对比页签支持搜索、单列缩略图与悬停放大，框选单图对比回退首项。Agent 参考图缩至 44px。安全入库开关前置且默认关，未登录开启时提醒。
- 新增 Rust 单测覆盖尺寸、横排、吸附、复制文本、只读分支、解码档、筛选、首项回退、暂存、配方、导入关联、历史、参考图尺寸与云盘策略。Linux 已通过三个 crate 的 cargo fmt --check、锁定元数据检查、node tests/clipper.mjs、扩展 JS 语法、三个工作流 YAML 解析、独立 SQLite 更新和去重验证、git diff --check。
- 本环境 env.sh 未配置共享 CARGO_TARGET_DIR，缺 GPUI 编译产物和 ALSA、xkbcommon-x11 开发包。按零冷编译限制未执行三个 crate 的 cargo check/test，不能认定编译与测试通过。待恢复热缓存或获准补依赖冷编译后跑全套验证，处理问题后推评审分支。未打包、未触发 Windows CI、未打标签。
- Windows 实机待核对高 DPI 平移与缩放裁切、复制焦点和系统剪贴板、重新生成及多图避让、旧图高清档、分组吸附及撤销、浮层滚轮与 Esc、对比特效、Agent 两条生图路径和三处导入、断网或未登录的云盘优先拦截与关闭、重启后的跨画布引用。

## [2026-12-30] v0.5.4 三批汇总 — 画布工作流与视频深度预览、导出

- **正式发布（已完成）**：合并提交 `b1188a4` · Tag `v0.5.4` · https://github.com/daily233/folio/releases/tag/v0.5.4 · 单次快速发布通道 `Folio GPUI Windows`（Run `52706368584`，总耗时 17 分 32 秒，含 `--release` 复用测试）与 `CI`（Run `52706354746`）全绿通过；已发布 `Folio_0.5.4_x64-setup.exe`（16.95 MB，`sha256:3b336166da567569d0106e75677e685f4e27afb29701e3043a8f67301ac713f3`）与 `Folio-Clipper-Extension_0.5.4.zip`（`sha256:f573eb473da93fba3a9e3495b7ad50e5f70f96851f941b519b18539bdb858205`），已更新清爽中文 Release Notes。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.5.4-canvas-workflow-and-polish) 保持 0.5.4。基线 origin/main c08e4f7。沿用第一批六份清单、四份锁文件版本，第三批仅更新 GPUI 依赖关系，复用已锁定的 half、rayon。未改冻结 src/，Tauri 兼容层不依赖 GPUI。

- [第一批 ae4ef66](https://github.com/daily233/folio/commit/ae4ef66) 修复 Drive 长传输和中断重试，隔离单文件失败。CLI 识别限额、登录、网络和模型错误。删除素材前提示画布引用，可解绑保留副本。设置和选材改为悬浮下拉，统一模型简称和品牌图标，精简滚动条、右键分组和二级菜单。
- [第二批 5f75b54](https://github.com/daily233/folio/commit/5f75b54) 节点成图保存在本机 board-external/，转为未入库画布图片，可编辑提示词并继承来源新建分支。三层创作面板、参数记忆、浮起编辑、拖线空地菜单、端口遮挡、连线选择删除、打组和卷帘对比已接入。前两批细节见下方记录。
- 第三批 depth/engine.rs、board/depth_panel.rs、board.rs 为视频增加极速视频 Small FP16（约 47.3 MB）。固定 onnx-community/depth-anything-v2-small 的 4472b7362082ad9968fee890ca0f1e5aca36b93d 版 onnx/model_fp16.onnx，下载与离线导入都校验 SHA-256，不随安装包分发。ORT 分别判断输入、输出 FP16/FP32，DirectML 初始化或运行失败回退 CPU。静态图继续沿用原 Base/Large 文件与校验值。
- 新视频默认极速，优先本地 Small FP16，只有已安装的大模型时沿用本地可用模型，均未安装时推荐 Small。已保存的模型与精度继续生效，包括旧的精细 1080p 配置。video.rs、board/playback.rs、depth/{cache,jobs,fusion}.rs 复用两帧解码队列，空闲时仅预推下一帧，按需滚动保留原有最多 360 帧压缩深度历史。无需全片预处理。首帧深度未就绪时播放解码画面。播放及默认暂停预览使用相同解码几何和短边目标 392、14 倍数对齐。
- depth.rs、depth/{guided,fusion,engine,jobs}.rs 视频快速路径使用 Triangle 缩放，按通道并行归一化、引导滤波及并行着色。极速与高清导出短边目标分别为 518 和 756，长边上限 1568，单次推理加原尺寸边缘引导。精细 1080p 保留分块。解码、推理、合成写出之间各用容量 2 的有界队列，监控取消并终止回收 FFmpeg。MP4 按 NVENC、AMF、QSV 顺序单帧试编码并缓存，奇数尺寸走软件。硬编失败时丢弃临时输出并用 libx264 veryfast CRF 18 从头重试。面板显示帧数和平均 fps。
- Linux 加载 /workspace/.folio-dev/env.sh 复用共享 target，仅清理旧 Folio 增量目录。三个 crate 的 cargo fmt --check、cargo check、cargo test 全通过，零错误零警告。Core 104、GPUI 14 + 131、Tauri 23，共 272 项。覆盖模型注册与旧配置、单次推理与对齐、超前帧复用、编码器顺序与参数、三段顺序、取消、子进程回收和错误传播。使用 FFmpeg 7.1.5 和模拟估算器验证 PNG、MP4 顺序和尺寸。剪藏回归、三份扩展 JS 语法、三份工作流 YAML 解析（无 actionlint）、git diff --check 均通过。
- Windows CI、实机与发布待执行。复测前两批 Drive 断线、CLI、删除保留副本、画布与 IME 交互。第三批验证 Small 在线及离线安装、Base/Large 旧缓存、FP16/FP32 真模型、DirectML 与 CPU 回退，长片首帧、循环、拖动定位、暂停、内存上限，三类显卡及软编、4K/竖屏/奇数裁切、取消与源文件保护。用同机同片对比旧版与本版吞吐、延迟、显存和边缘质量。尚未实测真实模型与 Windows GPU，10–20 倍为目标，未作为测试结论。仅推送功能分支，未打包、合并或打标签。

## [2026-12-30] v0.5.4 第二批 — 无限画布生图、连线、分组与卷帘对比

[功能分支](https://github.com/daily233/folio/tree/codex/v0.5.4-canvas-workflow-and-polish) 在第一批 ae4ef66 上继续，版本保持 0.5.4。冻结 src/、清单、锁文件及 src-tauri/ 未改动。

- Core models.rs、db/boards.rs 扩展 board_graphs，兼容旧版节点与连线数组。新增生成记录、画布级生图偏好与混合分组，纳入保存、历史恢复及删除清理。
- GPUI board/external.rs、nodes.rs 将节点成图暂存到库外 board-external/，生成后原地转换为未入库图片，多张横排，来源连线复制到各张，已有下游接首张。复用原生画布图片的编辑、全屏及 480/1600/4096 分级解码。满意后手动导入再走同步规则。右侧 Agent 延用原入库行为。
- 单选成图可编辑提示词并新建继承参数和来源的分支。新空框宽 200，分辨率、比例、画质和接口按画布记忆。agent.rs、mentions.rs、ui.rs 统一参考槽、提示词内框、分组参数和浮起编辑，共用输入状态，支持缩略图悬停和 @图N。
- 拖线到空地提供按方向新建节点、便签、选图或发给 Agent 的入口。连线可点选、加选、框选、批删与撤销。端口按叠放遮挡和悬停显示，直径 10 至 15 屏幕像素。board/groups.rs、board.rs、main.rs、controls.rs 支持 Ctrl+G 打组、Ctrl+Shift+G 解散、组名双击修改、Alt 或双击穿透。
- board/compare.rs 支持单图选配对图、双图直开、卷帘与并排、同步缩放平移、交换和 Esc 退出。对比保留画布裁切、翻转、灰度和调色。
- Linux 加载 /workspace/.folio-dev/env.sh 并复用共享 target。三个 crate 的 rustfmt --check、cargo check 和 cargo test 全通过，零错误零警告。Core 104、GPUI 14 + 125、Tauri 23，共 266 项。新增旧图结构、暂存与分支、解码档位、连线命中及历史、端口遮挡、分组和卷帘状态测试。剪藏回归、三份扩展 JS 语法、三份工作流 YAML 解析（环境无 actionlint）及 git diff --check 通过。
- 尚未运行 Windows CI、实机、付费生图、真实云端同步或发布。下一步在 Windows 核验多 DPI 下输入法与浮层定位、拖线遮挡与空地落点、组内编辑和撤销、高清卷帘拖动、批量成图重开与导入前后 Drive 行为。未入库成图仅保存在本机外部缓存，请勿清理该目录。

## [2026-12-30] v0.5.4 第一批 — Drive 传输、CLI 诊断、画布删除保护与界面整理

[功能分支](https://github.com/daily233/folio/tree/codex/v0.5.4-canvas-workflow-and-polish) 从 origin/main `c08e4f7` 切出。六份清单与四份锁文件同步 0.5.4，冻结 `src/` 无变化，Tauri 仅改版本与依赖锁，无 GPUI。

- Drive 连接与空闲池超时各 15 秒，读取连续停滞 60 秒才超时。目录与下载 GET 在初次失败后最多退避重试三次，每次使用新临时文件，校验长度后无覆盖落盘。逐文件记录失败并继续，末尾汇总成功与失败。目录请求耗尽重试仍报错，避免把不完整目录当作成功。
- CLI 从 stderr 和 stdout 识别限额、鉴权、模型与网络错误，UTC 恢复时刻按当地时区显示，倒计时仅取数字及时间单位，未知错误沿用脱敏摘要。
- 右键、抽屉、文件夹及 Delete / Backspace 统一检查画布引用，永久删除风险合并确认。可取消、同时移除或保留画布副本。后台复查，复用已有 board-external 文件或先复制原件，全部准备成功后事务解绑，保留几何与效果。移除时清理引用边，刷新打开的画布与撤销历史。
- 设置提供商、识别结果和画布添加素材的类型及文件夹均改为锚定浮层，支持外部点击及 Esc。保留推荐排序和 @ 全类型检索。新增 11 个品牌 SVG，节点、Agent 与设置使用模型简称及原 ID 提示。滚动条改为 Scrolling，利用裁切让常态滑块露出约 5px，横向留底部间隔。
- 画布菜单统一导出与入库顺序，单图支持拼图导出，AI 独立分组，多选隐藏画笔。聚焦与图层操作移到图标栏，排列与对齐支持侧向展开和搜索直达，空白处保留全局视图命令。
- Linux stable 加载预热环境并复用共享 target，仅清理旧 Folio 增量目录。三个 crate 的 cargo fmt --check、cargo check、cargo test 均通过，零错误、零警告。Core 103、GPUI 14 + 120、Tauri 23，共 260 项。覆盖 Drive 429/502、目录解码与下载中断、日志、CLI 分类与本地时间、跨画布解绑和边清理、缓存复用与复制失败、品牌简称及菜单分组和搜索。剪藏回归、三份扩展 JS 语法、三份工作流 YAML 解析（无 actionlint）、SVG 解析与 git diff --check 通过。
- Windows CI 与实机待测：长于 60 秒的真实 Drive 大文件和代理断连、Codex 额度提示、回收站与永久删除场景的文件和多级目录副本恢复、撤销与重开、不同 DPI 下浮层定位及边缘子菜单、滚动条拖动与横向间距。未使用真实云端账号或执行发布。

## [2026-12-30] v0.5.3 — 画布节点点击与拖动、生图分辨率

- **正式发布（已完成）**：合并提交 `7920ce3` · Tag `v0.5.3` · https://github.com/daily233/folio/releases/tag/v0.5.3 · 单次快速发布通道 `Folio GPUI Windows`（Run `52671644421`，总耗时 13 分 18 秒，含 `--release` 复用测试）与 `CI`（Run `52671629408`）全绿通过；已发布 `Folio_0.5.3_x64-setup.exe`（16.67 MB，`sha256:f77c7f8ba7e16430e0b741d6ce06f1183883aaa10cd601f686e0427ebb83b921`）与 `Folio-Clipper-Extension_0.5.3.zip`（`sha256:2c3d9a0d9a187d759cc9c1700ccd3713d74571b51e9398da059f365c79de876d`），已更新清爽中文 Release Notes。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.5.3-node-drag-perf-resolution) 基于 origin/main `e936231`。六份清单和四份锁文件已同步 0.5.3。冻结的 `src/` 未动，Tauri 只同步版本与依赖锁，未引入 GPUI。

**发版前打磨 · 接续 `2baa5b2`，保持 0.5.3**

- 常规设置的当前与最近资产库路径移除 truncate，允许换行，最近目录按钮高度随文本增长。核对存储、剪藏与 Drive 路径展示。
- 节点成图正常入库并追加输出 ID，默认预览最新结果，auto 按原图比例调整高度。多图翻页仅记在内存中，下游按当前显示结果读取原图。停止自动创建重复画布项与输出边，保留历史画布项。
- 节点与 Agent 共用窗口顶层预览。支持滚轮 50%–500%、双击原始像素与适窗切换、方向键翻页、Esc 优先关闭、独立复制原图和手动放到画布。
- 两处生图共用可取消进度条。百分比按实际完成张数及当前张耗时估算，非服务端实时百分比。Agent 多工具调用合并计数，结束后停止刷新。
- Linux 复用预热缓存。三个 crate 的 cargo check、cargo test、cargo fmt --check 通过，零错误、零警告。Core 102、GPUI 14 + 119、Tauri 23，共 258 项。覆盖节点输出、自动比例、翻页串联、预览状态、进度边界及多工具阶段。剪藏回归、三份扩展 JS 语法、三份工作流 YAML 解析（无 actionlint）和 git diff --check 通过。版本、锁文件、冻结 src/ 和 Tauri 未改动。
- 待 Windows CI 与实机确认长路径折行、高 DPI 全屏图标与缩放、Esc 和鼠标事件隔离、原图剪贴板、多张生成取消及跨节点取图。本轮未调用付费服务，未打包或发布。

**工具栏批次 · 接续 `1145523`，保持 0.5.3**

- 画布 Agent 左侧短胶囊切换 Agent 与图片生成，右侧蓝色立方体显示当前模型提示，点击仅列出本类已启用接口。浮层可滚动，底部固定模型管理入口，空分类引导配置。
- 两类选择独立保存在面板内存中，失效时回落同类首项。历史重试恢复原接口与模式。发送时记录生图偏好，工具指令未指定接口时优先用已选生图模型，显式指定时沿用原匹配规则。
- Linux 复验三个 crate 的 cargo check、cargo test、cargo fmt --check 均通过，零错误、零警告。Core 102、GPUI 14 + 117、Tauri 23，共 256 项，含分类、切换记忆、禁用回退和工具调度回归。剪藏、三个 JS 语法、三份工作流 YAML 解析（无 actionlint）和 git diff --check 通过。另单独提交 Core 三个文件已有的 rustfmt 差异。
- 待 Windows CI 与实机确认高 DPI 工具栏、长列表滚动与固定入口、空分类跳转、切换模式与真实 Agent 调度。未调用付费模型，未发布。

**追加批次 · 接续 `b19ebab`，保持 0.5.3**

- 核查 Cargo 缓存的 GPUI 0.2.2 `platform/windows/events.rs` 与 gpui-component 0.5.1 `input/state.rs`。GPUI 在 marked range 存在时会翻译消息并跳过动作，但也会把 VK_PROCESSKEY 还原为实际键。若输入法已接管按键而组合范围尚不可见，动作仍可能进入应用。组件 Backspace 在无标记、空选区时向前选一个字符再删除。组合更新只通知重绘，未发出 Change，没有发现 Agent 的 Change 订阅主动清空组合范围。以上是源码识别的风险路径，未采集 Windows 实机消息轨迹。
- 新增 `ime.rs`，由 `main.rs` 为 Folio 窗口安装子类回调。IME 接管的按键沿原始消息翻译，组合与提交消息继续交 GPUI 处理，失焦清除状态，窗口销毁时移除回调。`ui.rs` 在根视图按焦点输入框的组合范围保护退格、删除、回车、方向键、Esc 和 Tab，Agent 及 `board/mentions.rs` 额外保护发送、换行与补全。未修改 Cargo 缓存或引入 vendor 补丁。
- Core `ai/image_tool.rs` 和 GPUI `board/agent.rs` 支持对话接口及 CLI 调度已启用生图接口。工具目录仅列 ID、名称和模型。保留原系统提示和最近六轮同接口上下文，处理多指令、别名回退、参数继承与参考图重排。自定义 CLI 只接收文本及附件编号说明，实际图片由 Folio 转给生图接口。按轮次显示清理后的回复、当前调用状态、链路和生成图。复用原入库队列与自动放置开关。停止会忽略迟到结果并阻止后续任务，不能撤回服务端已接收的请求、费用或已完成入库。
- Linux stable 最终复验三个 crate 的 cargo check 与 cargo test 零错误、零警告。Core 102、GPUI 14 + 116、Tauri 23，共 255 项。新增 IME 按键判定、指令解析、别名匹配、普通对话、多阶段调度、参考图重排、结果应用、缺失接口和停止测试。剪藏回归、三个 JS 语法、三份工作流 YAML 解析（无 actionlint）、改动文件 rustfmt 与 git diff --check 通过。版本清单、锁文件、冻结的 `src/` 与 Tauri 均未改动。
- 未打包、未打标签，未运行 Windows 构建或付费服务。待 Windows 实机用微软拼音等测试未上屏退格、回车确认、候选导航、普通退格和 Shift+Enter，覆盖 Agent、节点、设置与搜索。待以真实 Codex 和对话模型验证指令遵循、跨接口生图、云盘优先、阶段停止及画布放置。

**首批 · `b19ebab`**

- `ui.rs` 在窗口捕获阶段接收画布手势的移动和松手，覆盖顶栏、浮层与侧栏。`board.rs`、`board/nodes.rs` 移除预览卡片的鼠标遮挡，单选在按下时即显示创作卡片。节点、素材、缩放手柄和平移超过 3 px 才启动，未移动不提交该手势，保留画笔点按及待保存的独立变更。移动时按帧合并重绘，`media.rs`、`lib.rs` 提供只读预览缓存。
- `models.rs`、`ai.rs`、`board/agent.rs` 与 `board/nodes.rs` 支持 1K、2K、4K 和 21:9，旧节点缺失或空值按 2K 处理。参数保存在节点及内存会话，保留原调用入口。Gemini 使用 imageSize，Seedream 按档位与画幅选尺寸，ComfyUI 数值型 EmptyLatentImage 尺寸就近对齐 64。OpenAI 使用各模型允许的质量及尺寸，Imagen 4 非 Fast 的独立预测接口最多请求 2K。界面显示选定档位，实际输出由服务决定。
- Linux stable 加载预热环境后复用共享构建目录。因磁盘不足清理旧版 Folio 自身增量缓存、测试和链接产物，保留依赖。最终三个 crate 均通过 cargo check 和 cargo test，Core 100、GPUI 14 + 111、Tauri 23，共 248 项，零错误、零警告。覆盖按下可见性、阈值与提交判定、缓存、旧 JSON、分辨率和各协议尺寸。剪藏回归、三个 JS 语法、三份工作流 YAML 解析（无 actionlint）、改动文件 rustfmt 和 git diff --check 通过。
- 未打包、未打标签、未触发 Windows 发布流程。Windows 实机待测高回报率鼠标在卡片内拖动、跨侧栏及顶栏松手、拖线吸附、点击写盘与撤销、多 DPI 参数浮层、切换会话和重开旧库。未实测帧率或调用付费模型，需核验真实输出尺寸和服务限制。维护者审核后再合并发布。

## [2026-12-30] v0.5.2 — 即梦、CLI 与画布参考图交互

- **正式发布（已完成）**：合并提交 `fbe9e2d` · Tag `v0.5.2` · https://github.com/daily233/folio/releases/tag/v0.5.2 · 单次快速发布通道 `Folio GPUI Windows`（Run `52664921556`，总耗时 11 分 5 秒，含 `--release` 复用测试）与 `CI`（Run `52664906941`）全绿通过；已发布 `Folio_0.5.2_x64-setup.exe`（16.62 MB，`sha256:d1d3f0f4475f9b290c1054082f4cca0a4d615da46fdd06844f7fb71efec7ec74`）与 `Folio-Clipper-Extension_0.5.2.zip`（`sha256:3d4d6add75830e815fb2aa4c942549f6ce6fc896384a49565268da41e8bb06da`），已更新清爽中文 Release Notes。

[功能分支](https://github.com/daily233/folio/tree/codex/v0.5.2-fixes-jimeng-cli) 基于 origin/main `9702811`。六份清单与四份锁文件同步 0.5.2。冻结的 `src/` 无变更，Tauri 只更新版本和依赖锁，未引入 GPUI。

- `ui.rs`、`controls.rs` 与 `settings_ai.rs` 修复纵向滚动区、设置页和当前及最近资产库路径宽度。官方地址移入主表单，自定义 API 按协议预填地址。保留中转站提醒。
- `ai.rs` 与 `ai/discovery.rs` 接入即梦（火山方舟 Seedream），支持文生图、单图及有序多图 JSON 请求、质量画幅映射和常用候选。404 或空列表提示可填 ep- 接入点，401/403 仍报错。Codex 缓存别名解析、非交互参数、CLI 并发读取与最近 64 KiB 错误摘要、Windows 子进程继承系统静态代理。已有进程代理优先，不处理 PAC 脚本。
- `board.rs`、`board/nodes.rs`、`main.rs` 使用统一生图输入端口，兼容历史提示词边，支持便签文本融合、反向拖线、节点串联、卡片主体与 28 px 端口吸附，起线时计算兼容目标，松手复核环路与重复。串联使用上游最新输出对应的画布项，缺图时提示。双来源虚拟网格复用拼音、文件名与标签索引，库内图片自动放置避让并连线保存。
- `board/mentions.rs` 与 `board/agent.rs` 共用编号、点击插入和 @ 补全，支持方向键、Enter、Tab 和 Esc。发送按附件顺序添加引用映射。
- Linux stable 复用预热目标目录，三个 crate 的 cargo check 和 cargo test 零错误、零警告。Core 99、GPUI 14 + 110、Tauri 23，共 246 项。新增本地 HTTP 请求及鉴权、CLI 大量 stderr 与脱敏、代理解析、别名、地址、反向连线、吸附、避让、便签、上游图片和补全测试。剪藏回归、三个 JS 语法、三份工作流 YAML 解析（未安装 actionlint）、改动文件 rustfmt、版本与 git diff --check 通过。
- 未运行 Windows CI、未打包或打标签。待 Windows 实机核验多 DPI 路径与滚动条、系统代理与真实 Codex 登录态、方舟接入点及多图生成、缩放下磁吸与旧库重开、便签和跨节点连线、参考图浮层与中文输入法、Agent 快捷键。未调用付费接口。维护者评审后再决定合并发布。

## [2026-12-30] v0.5.1 — 模型提供商管理、画布 Agent、节点交互、深色滚动条与接口模型识别

- **正式发布（已完成）**：合并提交 `ebd8a88` · Tag `v0.5.1` · https://github.com/daily233/folio/releases/tag/v0.5.1 · 单次快速发布通道 `Folio GPUI Windows`（Run `52656686059`，总耗时 10 分 54 秒，含 `--release` 复用测试）与 `CI`（Run `52656671008`）全绿通过；已发布 `Folio_0.5.1_x64-setup.exe`（16.54 MB，`sha256:ea6c150cb6b2eb73a126bf9d613a1d4620855146a1aecd2165262327d411c390`）与 `Folio-Clipper-Extension_0.5.1.zip`（`sha256:d921af14897104d76ce55294671fefee20c5f8ea32a59c78245478ab0ba5deb7`），已更新清爽中文 Release Notes。

[评审分支](https://github.com/daily233/folio/tree/codex/v0.5.1-scrollbars-model-discovery) 基于 origin/main `3fc453a`。六处清单与四份锁文件同步 0.5.1，UA 沿用包版本。冻结的 `src/` 未动，Tauri 只同步版本及依赖锁。

**第三批 · 接续 `b4fb5d6`，版本保持 0.5.1**

- GPUI 的 `settings_ai.rs` 与 `cloud.rs` 将模型页改为默认折叠的卡片列表。编辑时按配置恢复官方、自定义 API 或本机 CLI 分段。保留异步模型选择、CLI 探测和推理档位，切换提供商或关闭编辑器时旧请求失效。测试针对已保存配置，启停随保存生效，写入成功后收起。修改官方地址时提醒确认密钥接收方。
- Core 的 `ai.rs` 内置九个提供商预设，旧 JSON 兼容读取。显式密钥优先，留空时请求按环境变量名取值，变量值不写入配置。自定义 API 默认不继承官方环境变量。切换提供商清空原密钥，同一家切换用途保留密钥。
- Linux stable 全量复验零错误、零警告。三个 crate 均通过 cargo check 与 cargo test，Core 94、GPUI 14 + 107、Tauri 23，共 238 项。新增目录、旧配置、请求头与落盘、卡片折叠和分段恢复测试。剪藏回归、三个扩展 JS 语法、三份工作流 YAML 解析（无 actionlint）、改动 Rust 文件格式、六份清单、四份锁文件与 git diff --check 通过。本批未改动 `src/` 或 `src-tauri/`。
- 未打包、未触发 Windows CI、未打标签。Windows 实机待测不同 DPI 下的下拉和嵌套滚动、旧配置重开、切换分段时的慢请求、环境变量提示、CLI 探测及真实服务鉴权。目录默认模型需按账号权限核实，未调用付费服务。维护者审核后按发布流程合并。

**第二批 · 接续 `3ab1ddd`，版本保持 0.5.1**

- `board/agent.rs`、`board.rs`、`ui.rs` 与 `controls.rs` 在画布中使用 336 px 可折叠 Agent 栏，调色与深度工作台按需替换。非画布模式沿用 268 px 属性栏。支持发送参考图、多轮文本、提示词复用、重新生成、复制、生图参数、入库和放置。图片预览优先定位已有画布项。会话仅保留在当前素材库的内存里，同一接口携带最近六轮文本，切库或退出清空。
- `models.rs`、`ai.rs` 与 `board/nodes.rs` 支持质量和自适应画幅，保留旧调用和历史 Agent 节点。移除新建 Agent 入口。生图节点单选时展开创作卡片，预览框可拖动，端口使用 24 px 命中区和约 140 ms 空心环动画。画布工具栏展示精简素材信息，琥珀色标签区分尚未入库的素材。
- `board.rs`、`board/nodes.rs`、`media.rs` 与 `main.rs` 支持节点与素材混合框选、增减选、移动、适应和批量删除。坐标即时更新，按帧合并重绘。拖动时隐藏创作卡片，解码器只查缓存，松手后处理等待中的 AI 输出并独立保存。停止操作会结束本机 CLI 子进程、停止轮询和后续批次，无法撤销服务端已接收的任务或已完成的入库。切到其他画布时生成图仍可从会话手动放置。
- Linux stable 最终复验零错误、零警告。三个 crate 均通过 cargo check 和 cargo test，Core 92、GPUI 14 + 106、Tauri 23，共 235 项。覆盖旧节点反序列化、协议请求与质量映射、CLI 停止、混选移动与删除、端口动画和命中、创作卡片可见性、拖动解码缓存、素材信息及会话状态。剪藏回归、三个扩展 JS 语法、三份工作流 YAML 解析（未安装 actionlint）、改动文件 rustfmt、版本及 git diff --check 通过。第二批未改动 `src/` 和 `src-tauri/`。
- 未打包、未触发 Windows 工作流、未打标签。Windows 实机待测 250–1000 Hz 鼠标拖动与帧率、多 DPI、混选撤销、缩放下端口拖线与断线、旧库重开、调色与深度切换、未入库标识和导入、输入法与 Enter / Shift+Enter、会话与真实模型、取消及云盘优先入库。由维护者审核后决定合并和发布。

**第一批 · `3ab1ddd`**

- GPUI 的 `ui.rs`、`main.rs` 复用 gpui-component 0.5.1 常显滚动条，独立保存普通和虚拟列表句柄。覆盖素材、抽屉、探索、设置与模型选择、文件夹、长菜单和对比、画布工作台与节点、文档及更新日志。横向工具栏同步接入。保留 228/268 px 抽屉尺寸和原网格计算。
- Core 的 `ai.rs`、`ai/discovery.rs` 与 GPUI 的 `settings_ai.rs` 接入七种接口的异步模型识别、选择和测试计数。Gemini 使用头部鉴权，最多五页。Codex 只查配置和模型缓存，支持 xhigh 等档位。自定义 CLI 支持本机候选、模型参数与占位符，ComfyUI 工作流支持可选 `{{model}}`。Claude 和 Gemini CLI 候选含常用别名或推荐值，实际可用性由本机登录与权限决定。
- Linux stable 最终检查零错误、零警告。三个 crate 的 cargo check 和 cargo test 通过，Core 90 项、GPUI 14 + 99 项、Tauri 23 项。剪藏测试、三个扩展脚本语法、三份工作流 YAML 解析（无 actionlint）、本轮 Rust 格式、版本与 git diff --check 通过。环境补齐 ALSA 与 xkbcommon-x11 库，共用构建目录。HTTP 和 CLI 以本地模拟服务、临时程序与配置验证，未调用付费模型。
- 未打包、未打标签、未触发 Windows 工作流。Windows 实机待测多 DPI 下滚动条拖动、轨道点击、嵌套滚轮与复位，顶栏拖动及抽屉对齐，菜单不穿透、双屏对比、画布缩放、节点拖线和文档划选。另测真实中转站、ComfyUI 模型路径、Codex 默认值与档位、多个 CLI 选择、Windows 无黑框启动与超时。由维护者审核后决定合并和发布。

## [2026-12-29] v0.5.0 — 画布节点与 API、Agent 管理

- **正式发布（已完成）**：合并提交 `aa5b54ed` · Tag `v0.5.0` · https://github.com/daily233/folio/releases/tag/v0.5.0 · 单次快速发布通道 `Folio GPUI Windows`（Run `52544607345`，总耗时 12 分 50 秒，含 `--release` 复用测试）与 `CI`（Run `52544608300`）全绿通过；已发布 `Folio_0.5.0_x64-setup.exe`（16.31 MB，`sha256:ba722aa33f33dd1f831bb082cf36af63a46884eb6d3ec336d2e05c3a95f0484e`）与 `Folio-Clipper-Extension_0.5.0.zip`（`sha256:0a0c742ad750ce0c0dfd6e10433e9cdfdcd5c695412ffb014a0eb04d1c71bbde`），已更新清爽中文 Release Notes。

[评审分支](https://github.com/daily233/folio/tree/codex/v0.5.0-canvas-nodes-api) 基于 origin/main `d253ab1c60d70bc27ddab2ec16251ab743dc20d9`。六处清单及四份锁文件同步至 0.5.0，Folio UA 取包版本。冻结的 `src/` 未动。

- 新增 `crates/folio-core/src/ai.rs`、`crates/folio-gpui/src/settings_ai.rs`。由 `lib.rs`、`main.rs`、`controls.rs` 接入 OpenAI 与 Gemini 生图及对话、Codex CLI、自定义 CLI、ComfyUI。支持多接口增删改、启停与异步测试。密钥仅随配置写入本机应用配置目录的 `ai_providers.json`，本地明文存储，列表脱敏，编辑留空保留原值。Codex 仅启动本机 CLI，临时目录随任务释放。
- 核心 `models.rs`、`db.rs`、`db/boards.rs` 给旧画布补空节点与连线，新增 `board_graphs` 与画布项同事务保存。画布仅引用接口 ID，运行状态与错误留在内存。
- 新增 `board/nodes.rs`、`icons/nodes.svg`。GPUI 的 `board.rs`、`board/hud.rs`、`icons.rs`、`ui.rs` 和菜单接入两类节点、端口拖线、类型与环路检查、断线、撤销重做、上游文本融合、复制和批量生图。`board/notes.rs`、`board/paint.rs` 同步测试数据。
- 参考图复用 `depth::collage_pixels` 原图管线，保留裁切、翻转、调色、灰度及深度效果。`cloud.rs` 复用剪藏队列、文件名清洗去重、索引和 Drive 上传顺序。服务返回比例有偏差时，画布采用可还原的居中裁切，库中保留完整图片。ComfyUI 需 API 格式工作流，参考图按 LoadImage 输入绑定。Imagen 文生图与自定义 CLI 仅接收文本。
- 顶栏精简（在 `a82d938` 上追加）。移除添加节点按钮与专用浮层，保留画布空白和图片右键的四个入口。`board.rs`、`board/hud.rs`、`board/nodes.rs` 及 `icons.rs`、`icons/lines-*.svg` 实现单图标切换。每次打开画布默认全部显示，点击依次切换为仅显示选中节点或素材的直接连线、隐藏常驻连线、全部显示。只过滤绘制，拖线预览、上游输入、断连与执行保持可用。新增两项测试覆盖选中、未选中、多选、模式循环及缩放平移后的拖线预览。
- Linux stable 复用共享构建目录，三个 crate 的 cargo check 和 cargo test 均零错误、零警告。Core 81 项、GPUI 14 + 97 项、Tauri 23 项通过，剪藏测试、三个扩展脚本语法、三份工作流 YAML 解析（未安装 actionlint）及 git diff --check 通过。HTTP 用本机模拟服务，CLI 用临时测试程序，未调用付费模型。
- 未打包、未触发 Windows CI、未打标签。Windows 实机待测不同 DPI 下的连线模式图标、提示和节点拖线、中文输入与缩放、旧库重开、深度原图、系统代理、Codex 各安装路径与无黑框启动、真实模型和 ComfyUI 工作流、Drive 云盘优先上传失败及去重。由维护者审核后决定合并与发布。

## [2026-12-29] v0.4.9 — 文件夹排版、更新日志与圆头笔迹

- **正式发布（已完成）**：合并提交 `aa64bb98` · Tag `v0.4.9` · https://github.com/daily233/folio/releases/tag/v0.4.9 · 单次快速发布通道 `Folio GPUI Windows`（Run `52534650690`，总耗时 9 分 8 秒，含 `--release` 复用测试）与 `CI`（Run `52534651269`）全绿通过；已发布 `Folio_0.4.9_x64-setup.exe`（16.12 MB，`sha256:90d496a5dc62a261eed21ff0d226367336b7d776ab7152033ead9d3085cdb872`）与 `Folio-Clipper-Extension_0.4.9.zip`（`sha256:e897d4a9053eef008f72d5d2caee4401d5b657c123646af57044dc668189fbe0`），已更新清爽中文 Release Notes。

[评审分支](https://github.com/daily233/folio/tree/codex/v0.4.9-polish) 基于 origin/main `4baa84c`。六处清单和四份锁文件同步到 0.4.9，冻结的 `src/` 未改动。

- `ui.rs` 统一三种视图的文件夹内框、名称和详情行，保留导航、菜单与两类拖放。
- `updater.rs` 保留 Atom 段落和列表，识别中文标题、中点项目符号，支持长行折行。
- `board.rs`、`board/paint.rs`、`board/collage.rs` 共用平滑路径与距离场抗锯齿，实时绘制按设备像素裁切、缓存并释放旧图。
- Linux 补齐 ALSA 和 xkbcommon-x11 开发库后全套复验零错误、零警告。核心 73 项、GPUI 14 + 91 项通过，含 6 项新增回归测试。Tauri 检查、剪藏测试、扩展 JS 语法、工作流 YAML 解析和 diff 检查通过。
- 未打包、未手动触发 Windows 工作流。下一步由维护者合并发版，在 Windows 实机复核不同 DPI 的卡片对齐、拖放和 DirectX 笔迹。

## [2026-12-29] v0.4.8 — 剪藏命名、腾讯视频识别与抓帧快捷键

- **正式发布（已完成）**：合并提交 `a88b5e7`（PR #5） · Tag `v0.4.8` · https://github.com/daily233/folio/releases/tag/v0.4.8 · Windows `Folio GPUI Windows`（PR 校验 Run `52519821185` + 正式发布 Run `52521617869`）与 `CI`（Run `52521616388`）均全绿通过，已发布 `Folio_0.4.8_x64-setup.exe`（16.06 MB，`sha256:27a3ef9d34fafca964d104ed7e6c4c37d2be732222fd067cc57eaeaf5f09e816`）与 `Folio-Clipper-Extension_0.4.8.zip`（`sha256:0363cd82f23ccb54986a0cf25d6f75f13abd8dae39532a1426b9379a0131afbd`），已更新清爽中文 Release Notes；随后已将 `.github/workflows/gpui-windows.yml` 升级为 `--release` 复用测试编译，下一版起直接合并发版不再重复编 PR 与 Debug/Release 两套。

[评审分支](https://github.com/daily233/folio/tree/codex/v0.4.8-fixes) 在 `17ced30` 上追加。六处清单及锁文件维持 0.4.8。

- `folio-core/src/clip.rs` 按原标题、提示词、站点、Folio 选取安全文件名。GPUI 和 Tauri 传入库根目录，云盘优先时先只读检查重名，上传成功后用 create_new 原子创建。若上传期间同名文件被占用，本地继续递增，云端保留上传时名称，使用 Drive ID 关联。
- `extensions/folio-clipper` 递归查找开放 Shadow DOM 的视频，清理腾讯视频标题并提取集号，区分 DRM、分片流和缺少直链。Alt+Shift+F 对活动标签页主文档抓帧，复用右键菜单的跨域裁剪、提示与角标。嵌入 iframe 的视频可在播放器上右键抓帧。
- Linux 验证通过，核心 73 项、GPUI 14 + 85 项（含 embedded_extension），Tauri 检查、扩展脚本语法、tests/clipper.mjs、工作流 YAML 解析、diff 检查以及独立 mf.rs 和 crop.rs Windows GNU 目标检查通过，零错误、零警告。
- 未打包、未手动触发 Windows 工作流。腾讯视频与快捷键通过模拟页面和扩展 API 验证，下一步在浏览器重新加载扩展后实测快捷键冲突、分集标题和受保护内容的提示，再由维护者提 PR。

## [2026-12-29] v0.4.8 — 视频裁剪、探索双流与预览界面修复

[评审分支](https://github.com/daily233/folio/tree/codex/v0.4.8-fixes) 基于 origin/main `a4ce81b`。版本清单和锁文件已同步，冻结的 `src/` 未改动。

- `mf.rs`、`crop.rs` 按显示区域和有符号步长复制可见像素，媒体类型改变时刷新裁剪区域。`video.rs` 固定 FFmpeg 输出尺寸并支持独立音频地址。
- `discover/web.rs`、`discover_ui/playback.rs` 和 `stream.rs` 优先请求 1080p DASH，按 AVC 和 AAC 选流，共享回环代理及取消生命周期。缺轨或代理预读失败时回退单文件，剪藏下载仍用带声音的 MP4。详情页优先展示解码帧尺寸并回写条目。
- `ui.rs`、`video.rs` 移除预览底部规格栏，保留抽屉属性。`drawer.rs` 支持打开 Drive 文件、所在目录、配置根目录或我的云端硬盘，另设复制路径按钮。
- Linux 全量检查通过，核心 70 项、GPUI 14 + 85 项测试通过，Tauri 兼容检查、扩展测试、JS 语法、工作流 YAML 解析和 diff 检查通过。独立检查工程引用仓库 mf.rs 和 crop.rs，以 x86_64-pc-windows-gnu 执行 cargo check --tests 通过。最终验证零错误、零警告。
- 未打包、未手动触发 Windows 工作流。下一步由维护者提 PR，在 Windows 实机核对非整宏块视频、B 站在线清晰度及拖动音画同步后发布。选流和代理使用本地测试数据，实际清晰度取决于站点返回。

## [2026-12-29] v0.4.7 — 画布交互、MOV 与深度播放、探索视频按需串流

- **正式发布（已完成）**：合并提交 `6eabdf9`（PR #4） · Tag `v0.4.7` · https://github.com/daily233/folio/releases/tag/v0.4.7 · Windows `Folio GPUI Windows`（PR 校验 Run `52508513151` + 正式发布 Run `52511063036`）与 `CI`（Run `52511061421`）均全绿通过，已发布 `Folio_0.4.7_x64-setup.exe`（16.05 MB，`sha256:e97bb673f05ab76a32df959322339cf0a0c93b03bb19985fe4df162a8f84cfc8`）与 `Folio-Clipper-Extension_0.4.7.zip`（`sha256:5e174b6d7345e19d5b2de07c50d4b8619d82bbbe791d0d55767db1c330247912`）并同步更新清爽中文 Release Notes。

[评审分支](https://github.com/daily233/folio/tree/codex/v0.4.7-ux-fixes) · 已同步 origin/main 的跨机交接提交 d4639f2。五轮改动均在功能分支，待 PR 验证，未合入 main、打标签或打包。

**第一轮 · 684710b · 深度导出、拼图布局与蒙版**

- depth/{engine,jobs,conflict}.rs、board.rs 与 board/{depth_panel,collage}.rs 清理过期预览状态，仅安装 Large 时自动选用。深度默认后缀固定为 `_depth`。仅重名时弹窗，保护源文件，递进命名原子保存，PNG 序列统一递进前缀。
- board/layout.rs 按画布等比压缩空隙，保留叠加标注。board/grading.rs 直接读取画布卡片边界，支持中心移动、边点缩放、等比缩放、旋转及线性渐变方向与羽化。

**第二轮 · 22c85b0 · 浮栏与边缘缩放**

- board/collage.rs 紧贴拼图固定 24 像素空隙，移除选择器。board/{hud,notes,paint}.rs 和 icons.rs 统一便签与画笔浮栏，新增字体预览菜单、字号步进、对齐图标、色环与粗细圆点。
- board.rs 普通选中项使用四边和四角透明缩放区，图片与视频等比，便签拖边可单独调整宽高。裁切保留可见手柄，调色蒙版优先接收鼠标事件。Windows 对角光标使用系统接口补足 GPUI 支持。

**第三轮 · dc0fcc1 · MOV 解码与导出反馈**

- mf.rs 增加 ARGB32 协商、格式变更刷新与定位失败后顺序解码。core/video_tools.rs、video.rs、video/{probe,codecs}.rs、audio.rs、depth/jobs.rs 共用解码器查找。FFprobe 按路径、修改时间和大小缓存。FFmpeg 实时预览长边上限 1920，截帧和导出使用原生分辨率。
- 视频解码失败卡片、设置常规和深度面板支持按需安装 [Gyan FFmpeg 9.1 Essentials x64](https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip)。已下载实包，SHA-256 `b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd` 与发布元数据一致。校验后仅提取 FFmpeg 和 FFprobe，安装包不内嵌。board/depth_panel.rs 统一解析外部素材，底部固定进度、错误与取消，结束时显示提示。MP4 预检编码器，帧率未知时回退 30 fps。
- Linux FFmpeg 7.1.5 实测 MOV 的 MPEG-4、ProRes 422 / 4444、HEVC、Animation、DNxHR，覆盖透明通道、竖屏、缩放后原尺寸截帧、PCM 24 位 / AAC / ALAC 解码。设置 `FOLIO_TEST_FFMPEG_ZIP` 指向上述 ZIP 可复测实包提取。

**第四轮 · 286f3bb · 画布视频与深度缓存**

- board/playback.rs、video.rs 新增画布视频播放、暂停、拖动定位与缓存区间。depth/{jobs,engine,fusion,cache}.rs 播放时短边目标 392，单次推理，长边 640 预览，按帧序号滚动保留 360 帧 u16 深度。暂停、逐帧和导出沿用所选精度与引导滤波。
- board.rs、main.rs、controls.rs、video/probe.rs、depth/disk.rs 在移除画布项、删除画布、素材或文件夹及清空缓存时清理内存和磁盘贴图。旧单哈希文件命中后迁移，未命中的旧文件可在设置中统一清除。Windows 实机需测首帧耗时、循环帧率、拖动定位与暂停清晰度。

**第五轮 · f673df2 · 探索视频按需串流**

- discover_ui/playback.rs 与 playback/stream.rs 为每次预览创建独立回环地址，先探测并在内存保留至多 64 KiB，再按 GET / HEAD 和 Range 请求传输。预览不写临时视频文件，解除原 64 MiB 上限。剪藏入库仍保留 200 MiB 限制。
- core/clip.rs 复用公网地址、逐跳重定向校验和系统代理，发送 Chrome UA 与来源页 Referer。video.rs、video/probe.rs 和 audio.rs 仅对已注册的预览地址开放 HTTP 解码。切换视频或关闭详情会停止监听并取消传输。站点不支持 Range 时只能顺序播放，拒绝访问或解码失败可在浏览器打开原页。
- Linux 内存 MP4 实测跨 64 KiB 取片、FFprobe 探测、FFmpeg 定位取帧和音频解码。关闭预览时阻塞的 HTTP 请求及两个解码进程均在 2 秒测试时限内退出。模拟 1 GiB 响应验证仅取首段和尾部 4 字节，另测 403 和 HTML 拒绝。

**验证与下一步**

- 六份版本清单及关联锁文件均为 0.4.7，src/ 无变动，Tauri 未引入 GPUI。Linux 三项 cargo check、Core 69 项和 GPUI 96 项测试、剪藏用例、扩展 JS 语法、三份工作流 YAML 解析、本轮 Rust 格式及 git diff --check 全部通过，零错误、零警告。
- 由维护者提 PR 核验 Windows CI 与 Folio GPUI Windows。Windows 实机复测 MF 协商、MOV 与回环流定位、长视频首帧、音画同步、系统代理及 B 站来源、切换详情释放连接、解码器安装。另测深度模型切换与导出、外部素材、重名弹窗与源文件保护、拼图像素、便签焦点、边角光标、蒙版拖动与撤销。

## [2026-12-29] v0.4.6 — 无限画布聚焦、调色蒙版、拼图与视频剪藏

- **正式发布（已完成）**：合并提交 `e98ccee` · Tag `v0.4.6` · https://github.com/daily233/folio/releases/tag/v0.4.6 · Windows `Folio GPUI Windows`（PR 校验 Run `52461435717` + 正式发布 Run `52463260739`）与 `CI`（Run `52463252841`）均全绿通过，已发布 `Folio_0.4.6_x64-setup.exe`（15.89 MB，`sha256:8cce656c5a9d05c86ab6da4630f3b01d782b468f6ac5d80323f6daad30702549`）与 `Folio-Clipper-Extension_0.4.6.zip`（`sha256:f823a32fe7b4574ae9bc83e8cd3821a961594c56e69349984b046ba8bfffaeea`）并同步更新清爽中文 Release Notes。

[评审分支](https://github.com/daily233/folio/tree/codex/v0.4.6-board-ui-polish) · 基于 origin/main 4fc4357，已通过 PR #3 合并进 main 并完成正式发布。

- GPUI 的 board.rs、board/{layout,collage,paint}.rs、controls.rs 和 icons.rs 支持选区紧密排布、横竖排列、六种对齐与分组右键菜单。画笔移至右键。拼图默认紧贴、间隔 16px，可保留原位，支持复制 RGBA 或保存 PNG。
- board/{studio_panel,grading,depth_panel}.rs 统一调色与深度面板。depth/jobs.rs 为拼图和深度 PNG、序列、MP4 共用默认递进命名及原子覆盖，按规范路径和文件身份保护源文件。updater.rs 原生排版更新说明。
- board.rs、media.rs、grade.rs 支持 5%–3200% 缩放、双击图片或视频聚焦与还原、选区适应。调色拖动复用裁切翻转后的 1600px 预览，松手最高 4096px。调色与深度支持数值直输。椭圆、矩形、线性蒙版支持反选、旋转、羽化与中心拖动，复制及拼图共用像素处理。深度文件可选后缀，序列示例 `shot01_depth_000001.png`。
- 扩展 content.js、background.js 处理上下文失效、视频原帧及直链收录。跨域画布受限时使用 activeTab 裁剪可见区域，可能包含播放器遮挡，跨域嵌入页无法定位时需打开原页。core 的 clip.rs、discover/web.rs 支持视频格式识别、哔哩哔哩分集、云盘优先上传。ui.rs 在网格卡片显示时间、标题等彩色标签，不写入图片。
- Linux 通过三项 cargo check、core 67 项和 GPUI 76 项测试、剪藏与视频模拟用例、扩展 JS 语法、三份工作流 YAML、格式与 diff 检查。FFmpeg 测试使用模拟估计器。下一步通过 PR 验证 Windows CI，实机检查 4K 调色性能、剪贴板、数值输入、DirectML、视频导出及 Chrome/Edge 真实站点。扩展更新后请刷新旧标签页。

## [2026-12-29] v0.4.5 — 等比深度贴图、画布拼图、外部粘贴与探索播放

- **正式发布（已完成）**：合并提交 `3fa5a85` · Tag `v0.4.5` · https://github.com/daily233/folio/releases/tag/v0.4.5 · Windows `Folio GPUI Windows`（PR 校验 Run `52446436279` + 正式发布 Run `52447719082`）与 `CI`（Run `52447710578`）均全绿通过，已发布 `Folio_0.4.5_x64-setup.exe`（15.77 MB，`sha256:13ef8259d06f39459f06ecb477447a65619e2c6ed9330a3fdf331a235c62518e`）与 `Folio-Clipper-Extension_0.4.5.zip`（`sha256:ec764ed9101bb0ab26216ac30486afd528b57750126091564e416163b435901a`）并同步更新中文 Release Notes。

[评审分支](https://github.com/daily233/folio/tree/codex/v0.4.5-depth-collage) · 基于 origin/main 8b6c8b5，已通过 PR #2 合并进 main 并完成正式发布。

- GPUI 的 depth.rs、depth/{engine,fusion,guided,jobs}.rs 和 board/depth_panel.rs 改用 Base / Large，按 Hugging Face 文件元数据固定版本与 SHA-256。默认 Base、精细 1080p。三档等比推理、全局引导四块融合、亮度引导滤波、GPU 失败重试 CPU。模型、精度和视频封面参与缓存键。模型和运行时仍按需获取。
- controls.rs、board.rs、board/collage.rs 支持多选右键导出拼图 PNG，长边 1920 / 2560，深色或透明背景。后台按图层合成原图、视频当前帧或封面、便签与标注，原子保存到新文件。
- board/external.rs、backend.rs 支持画布 Ctrl+V、外部文件拖放和文字便签。图片与视频原件按 UUID 存在缩略图目录旁的 board-external，沿用 image / video，asset_id 为空，note_text 保存缓存文件名和元信息。仅右键外部项可批量复制到库根目录，索引并触发镜像，原位保留调色和深度。缓存副本保留用于撤销。
- core 的 discover.rs、discover/web.rs、clip.rs 与 GPUI 的 discover_ui/playback.rs、video.rs 接入哔哩哔哩渐进式 MP4 与直链视频。播放临时文件随详情释放，单次下载上限 64 MiB，受限时可跳转浏览器。大图独立下载，支持 50%–500% 和原像素查看。
- **下一版（v0.4.6）已记录小优化**：crates/folio-gpui/src/updater.rs 的更新日志预览区需解析或自动清洗 Markdown 符号（#、**、`  `、-），以标题与圆点列表原生排版展示，避免今后任何 Release Notes 显示裸符号（
0.4.5 GitHub Release 文案已先行改为无 Markdown 符号的清爽纯文本）。
- Linux 通过 core 66 项、GPUI 66 项测试、三项 cargo check、剪藏、扩展 JS、工作流 YAML 和 diff 检查。工作区 sysroot 补齐 ALSA 与 xkbcommon-x11。FFmpeg 实测使用测试估计器。云端无法下载模型，待 PR Windows CI 和实机验证模型、DirectML 回退、视频、字体、CF_HDROP、跨应用拖放、Drive 同步及导出交互。已验证模拟代理和 FFmpeg 临时预览，真实站点限流、登录和编码兼容性待实测。

## [2026-12-29] v0.4.4 — 画布内达芬奇风格 AI 深度贴图

- **正式发布（已完成）**：合并提交 `6f52860` · Tag `v0.4.4` · https://github.com/daily233/folio/releases/tag/v0.4.4 · Windows `Folio GPUI Windows`（PR 校验 Run `52423874699` + 正式发布 Run `52425731758`）与 `CI`（Run `52425722576`）均全绿通过，已发布 `Folio_0.4.4_x64-setup.exe`（14.93 MB，`sha256:6f3d7a4743d4e8aa7c26373b7a7cc63d85696e07d6b4e6f9d8217f02433bbeff`）与 `Folio-Clipper-Extension_0.4.4.zip`（`sha256:0581789859ad04b2ba94c7d985cb161e3c7aa7cb12a19cdbbd71c23c8d8dea74`）并同步更新中文 Release Notes。

[评审分支](https://github.com/daily233/folio/commits/codex/v0.4.4-depth-map) · 基于 origin/main 1ad90f9，已通过 PR #1 合并进 main 并完成正式发布。

- 画布图片与视频右键「深度贴图…」。folio-core 的 board_items 增量迁移 depth_json，参数随画布保存与撤销。GPUI 的 board/depth_panel.rs、depth.rs 和 depth/ 实现近远平面、伽马、反相、边缘平滑、羽化、叠加与原画面对照。后台合并预览请求，复用内存与磁盘深度通道。
- Depth Anything V2 Small FP32（onnx-community f7421df）、ORT 1.22.0 和 DirectML 1.15.4 按需校验下载或离线导入，安装包不含模型与运行时。图片按原始裁切尺寸复制或导出 PNG。视频可暂停、步进、取消导出 PNG 序列或 H.264。详见 crates/folio-gpui/README.md。
- Linux 验证包括 core 64 项与 GPUI 54 项测试、三个 cargo check、剪藏、扩展 JS、工作流 YAML 与 diff 检查。实际 FFmpeg 编解码配合测试估计器验证顺序、尺寸与源文件。另用临时 Linux 程序验证微软 NuGet 与 x64 DLL 解包及缓存摘要。云端无法直接下载模型，摘要来自 Hugging Face 文件元数据。
- 待 Windows CI 和实机验证安装、真实模型、DirectML 与 CPU、MF、剪贴板和交互。后退一帧按素材帧率估算，变帧率 MP4 按平均帧率输出，奇数尺寸用 yuv444p。取消序列保留已完成文件。

## [2026-12-28] v0.4.3 — 无限画布创作、探索、素材浏览、播放与剪藏

[分支提交](https://github.com/daily233/folio/commits/codex/v0.4.3-release) · 基于 origin/main 9a908a8（v0.4.2）。仅交付评审分支，未打标签或发布。

### 下一版 v0.4.4 既定开发计划（供另一台电脑无缝接手）

**核心需求为画布内达芬奇风格 AI 深度贴图（Depth Map）**。以下是待开发计划，0.4.3 尚未包含模型或推理功能。换机后先确认已取得本条记录所在提交，阅读 AGENTS.md，核对评审分支是否已合入 main。

1. 图片与视频均支持，仅在无限画布非破坏性生效，绝不修改源文件。优先采用真正的单目深度估计模型 Depth Anything V2 Small ONNX，通过 Rust `ort` 接入 Windows DirectML GPU 加速与 CPU 兜底。按需下载轻量模型到本地缓存，校验版本和摘要，不打进安装包。
2. 在后台推理并缓存 0–1 深度通道。区分素材版本、模型版本和视频帧位置。将推理与实时调参分开，拖动参数时复用深度缓存。参考 `board/grading.rs` 的侧边面板、`media.rs` 的预览分级与画布撤销边界。
3. 交互面板提供近平面 Near、远平面 Far、伽马过渡 Gamma、反相 Invert（近白远黑 ⇄ 远白近黑）、边缘平滑与羽化、叠加和纯深度通道预览切换。按画布项持久化参数，支持撤销、重做和复位。
4. 图片支持无损原分辨率复制和导出调参后的深度通道图。视频支持当前帧实时预览调参，按当前远近等参数导出深度通道序列或视频。验收覆盖离线缓存、GPU 不可用时的 CPU 路径、源文件不变、输出尺寸与帧顺序。

### 更新说明

- 无限画布便签新建和双击时在框内多行编辑，失焦或 Esc 保存。浮动工具条支持四种字体、11–48 字号、字色、背景含透明、加粗与左中右对齐。样式保存在 note 的 crop_json 中，画布管理仍使用阻塞弹窗。
- 画笔 B、橡皮擦 E、箭头、矩形、六色和四档粗细。stroke 的 note_text 保存世界坐标与笔触参数，GPUI PathBuilder 渲染。橡皮擦沿移动轨迹命中整条笔迹，Esc 返回选择。笔迹、便签与调色共用画布撤销和重做。
- 图片右键「调色盘…」打开侧边三色轮与主滑块，支持曝光、对比度、饱和度、色温、色调、双击复位和整体重置。旧库增量迁移可空 grade_json。拖动时合并预览请求，松手按屏幕分级刷新并落库。单图 Ctrl+C、右键复制原图和调色盘复制从原文件读取，依次裁切、水平翻转、调色、灰度，以裁切区域原分辨率复制 RGBA8，不改原件。

- 探索默认使用 Wallhaven、Pinterest、Bilibili、Sketchfab、Artic 和 Civitai。移除默认材质源，保留外站链接和旧剪藏处理。B 站保留中文原词，Pinterest 支持游标翻页，两者缓存会话 15 分钟。详情支持全高画布、50%–400% 缩放、拖动、双击与原像素查看，信息栏提供作品介绍、配色、参数、复制和标签检索。
- 顶栏保留 Logo 与 228px 对齐区，前进后退支持视图历史。视图切换只显示图标，搜索和筛选紧靠右侧。Windows 空白区通过 GPUI 命中测试和原生系统移动命令处理拖动，双击切换最大化，保留顶部缩放边缘。右键菜单按可用高度展开，置顶素材使用金色角标与描边。
- 「全部」与文件夹只显示直属文件，再显示直属文件夹。搜索或启用筛选条件时穿透子目录。文件夹卡片支持进入、菜单、内部移动与外部导入。画布添加浮层可浏览分类和文件夹，推荐按图片、视频排序，@ 前缀搜索全类型。
- 文档支持居中阅读、表格和幻灯片排版、选区复制与复制正文。音频接入现有播放器，支持进度拖动、音量、静音、倍速与循环，补齐 WMA、Opus 分类。Windows 优先使用 Media Foundation，非 Windows 播放及解码兜底依赖 FFmpeg，时长兜底依赖 ffprobe。
- 设置提供 18 个可录制快捷键，检查冲突并支持恢复默认。快捷键保存在 app_config.json 同目录的 config.json。Drive 账号显示脱敏。
- 固定目录剪藏插件随版本、端口或令牌变化自动同步，扩展启动、安装、每 30 分钟及状态请求时检查更新，同一版本只自动重载一次。MidLibrary 精确读取样图提示词，列表可同源补抓，剔除复制提示与 SREF 占位。

### 关键文件与验证

- 本轮画布入口为 `crates/folio-gpui/src/board.rs`、`board/{notes,paint,grading}.rs`，像素管线见同目录 `grade.rs`、`media.rs`、`controls.rs`。迁移和读写见 `crates/folio-core/src/{models.rs,db.rs,db/boards.rs}`。已更新两份 README 和 AGENTS.md。新增测试覆盖旧库升级、旧 JSON、样式解析、世界坐标跨缩放擦除、色轮方向和范围、恒等与调色像素、全分辨率输出和源文件字节不变。

- 核心改动在 crates/folio-core/src/{discover.rs,discover/web.rs,documents.rs,scanner.rs,db.rs}。桌面改动在 crates/folio-gpui/src/{main,ui,lib,navigation,discover_ui,controls,backend,shortcuts,cloud,board,pdf,audio,mf,video}.rs。扩展及测试在 extensions/folio-clipper/ 和 tests/clipper.mjs。六处清单和锁文件同步至 0.4.3。
- Linux 使用 /workspace/.folio-dev/env.sh，core check/test（63）、GPUI check/test（14 + 33）、Tauri check、node tests/clipper.mjs 全通过，零错误零警告。补齐开发环境 xkbcommon-x11 链接与 ALSA 开发文件。扩展 JS 语法、版本、工作流 YAML 和 git diff --check 通过。冻结 src/，未运行 TS/Vite。
- Windows GNU 目标独立检查 audio.rs、mf.rs 和提取的原生拖窗函数（以 HasWindowHandle 泛型代替 GPUI 窗口）通过。Linux 使用虚拟 ALSA 输出验证 WAV、MP3 的时长、跳转起播和倍速解码至播放结束。没有运行 Windows workflow、整机交互、实体声卡试听、NSIS 或发布打包。

### 限制与下一步

1. 在 Windows 实机复核标题栏拖动、缩放与控件点击、高 DPI 看图、文档划选和多格式音频。代理对两个新图源的会话请求返回 403，本轮通过本地 HTTP 和固定响应验证请求、解析与分页，待实站复核。
2. Chrome / Edge 实测固定目录升级。旧版首次升级需手动重载一次，旧连接因端口或令牌变化无法访问服务时也需手动重载。固定目录含本机令牌，勿分享。
3. 待 Windows 实机验证便签中文输入与对齐、连续绘制与平移、调色拖动流畅度、其他软件粘贴 RGBA 和重启后画布还原。当前测试覆盖像素输出，未测试系统剪贴板跨应用粘贴。

---

以下为历史版本记录，现行架构和发布规范以 AGENTS.md 为准。

## [2026-12-28] v0.4.2 — Windows 音频、剪藏与 CG 探索

[分支提交](https://github.com/daily233/folio/commits/codex/v0.4.2-release) · 基于 origin/main cab4087。未打标签，未发布。

### 更新说明

- Windows 音频使用独立 MTA 解码线程和有界队列，依次协商 PCM16、默认 PCM 和 Float32。按实际消费帧计时，避免 rodio 0.20.1 按音源重置读数导致的跨块误差。MF 无输出且未停止时才启动 FFmpeg。
- 剪藏补齐浏览器请求头，新增 MidLibrary 识别，下载失败后用浏览器会话或画布重试。图片字节限制 32 MiB，校验后复用云盘优先入库。已安装用户需更新并重新加载扩展。
- 探索新增 Wallhaven 与 Artic，改善四个原有来源的召回。加入分页、来源开关、翻译提示和响应式卡片。顶栏合并视图按钮，统一返回位置。画布确认后创建，管理操作使用居中弹窗。
- 标签按名称稳定配色，点击抽屉色点切换并保存。剪藏只读字段从备注分离，保留旧数据，原图链接可打开和复制。

### 实现与验证

- 核心文件为 crates/folio-core/src/{clip,clipper_server,db,models,discover}.rs、crates/folio-core/src/discover/translation.rs，客户端为 crates/folio-gpui/src/{audio,mf,video,ui,board,controls,main,drawer,cloud,discover_ui}.rs，扩展为 extensions/folio-clipper/{content,background}.js，兼容层为 src-tauri/src/commands/network.rs。
- Linux 按 env.sh 运行 core check/test（57）、GPUI check/test（12 + 18）、Tauri check，零错误零警告。tests/clipper.mjs 覆盖 12 个站点及两条重试路径。无 actionlint，用 YAML 解析两份 Windows 工作流。冻结 src/，未运行 TS/Vite。
- Windows GNU 目标单独检查 audio.rs、mf.rs 和测试通过。提交时完整 Windows CI 和 NSIS 尚未验证。下一步优先在无 FFmpeg 的 Windows 实测 AAC、多声道、变速与跳转，再核对实际站点和窄窗口。云环境代理拒绝站点连接，浏览器 CORS 与受污染画布仍可能限制导出。

## [2026-12-28] v0.4.1 Pass 2 — 安装升级、磁盘缓存、媒体预览与画布
- **正式发布（已完成）**：Tag `v0.4.1` · https://github.com/daily233/folio/releases/tag/v0.4.1 · Windows `Folio GPUI Windows`（构建校验 Run `52291575244` + 发布 Run `52293425638`）与 `CI`（Run `52291575239`）均已全绿通过，已发布 `Folio_0.4.1_x64-setup.exe`（14.5 MB，sha256:8adca2bf228034fe406ebf3665c9805e977a75354f9803b2aee2cab518ece4b7）、`Folio-GPUI_0.4.1_x64.exe`（39.2 MB，sha256:96238431f1d7edac9e24d7b43cd608bcd8c667beade5b9f6a69a9fcde9c44ae4） 与 `Folio-Clipper-Extension_0.4.1.zip`（0.0 MB） 并同步更新中文 Release Notes。

[交付分支提交](https://github.com/daily233/folio/commits/codex/v0.4.1-gpui-polish) · 基于 [Pass 1 50a4cc7](https://github.com/daily233/folio/commit/50a4cc78130cd70fbe2da30aa142680ddafeb4d7)。五份版本清单均为 0.4.1。本次仅提交功能分支，未推 main、打标签或发布 Release。

### 累计更新

- 第一轮修复 Windows 原生标题栏拖动与最大化、工作区设置和菜单层级，内嵌浏览器剪藏，完善安全入库、Drive 拉取、画布分级图像与框选、探索代理兼容和详情预览。Pass 1 恢复三视图、目录面包屑、文件夹图标配色和子树管理、多选右键、抽屉元信息、图片 / PDF / 视频上下文菜单和三种截帧操作。
- Pass 2 新增中英文当前用户 NSIS 安装向导、开始菜单和桌面快捷方式、卸载注册与图标刷新。工作流打包安装版、便携版及剪藏 ZIP。GitHub API 遇 403 / 429 时改读网页最新版本和 Atom。安装版等待退出后静默升级再启动，便携版原子替换。发布方提供 SHA-256 时强制匹配。网页回退缺少发布摘要时只能校验来源、文件格式及下载后交接前的一致性。
- 图片和视频共用 480px 磁盘小图，优先使用安装目录配置，不可写时回退 AppData。可在常规设置管理缓存。删除、文件夹移除和重扫同步清理衍生文件。手动封面只刷新单条资产，阻止迟到首帧覆盖。图片支持缩放、平移和切图。视频新增图标播控、划动定格、音量、静音、倍速与循环，Windows 使用独立 MF PCM 线程、FFmpeg 兜底和 rodio/WASAPI。图片与视频均支持拼音选取对比、并排、卷帘和换位。
- 画布新增右键拖动、等比四角手柄、无损裁切、紧密排布、80 步历史、指针附近缩略图检索、单条视频原地循环、延迟保存视口和 Windows 置顶。补齐分层 Esc、区间多选、标签全拼 / 首字母 / 多音字、Drive 凭据单独保存与登录失败提示、外部拖入目录提示。
- 自查对照冻结的 src/App.tsx 与 src/components/*.tsx。额外修复筛选空结果误提示导入、抽屉带空格标签点击未加引号与长标签挤压、菜单外点击穿透和关闭后焦点、无匹配操作反馈。对比候选改为虚拟列表，取消固定数量截断。退出应用时补写未落盘视口。

### 关键文件

- 新增 crates/folio-gpui/installer.nsi，调整 .github/workflows/gpui-windows.yml、crates/folio-gpui/{Cargo.toml,Cargo.lock}。
- crates/folio-core/src/{lib,db,thumbnails}.rs 和 crates/folio-gpui/src/{audio,backend,board,cloud,controls,drawer,icons,lib,main,media,mf,search,ui,updater,video}.rs，图标位于 crates/folio-gpui/icons/{mute,pause,play,repeat,volume}.svg。前两轮涉及的探索、网络、文档等文件见下方 Pass 1 记录。

### 验证和 Windows 实测清单

- 加载 env.sh 后按顺序通过 core check、core test（53）、GPUI check、GPUI test（11 + 17）、Tauri check，零错误零警告。另通过 GPUI 无默认特性测试（11）、rustfmt、SVG 解析、两份 Windows 工作流 actionlint 和 git diff --check。限流用本地 HTTP 模拟 JSON 和重定向两条路径。未改冻结前端或 Tauri 功能，未跑 TS / Vite。
- Linux 上 makensis 3.11 使用正式图标和占位程序试编译通过。完整 x86_64-pc-windows-msvc 交叉检查在 ring 构建时因缺少 MSVC lib.exe 中止。独立 Windows 目标检查通过 MF 视频和音频、rodio 输出、以 HasWindowHandle 泛型验证的 SetWindowPos、更新交接与图标刷新。未运行 Windows CI、构建正式 Windows EXE 或在真机执行安装与音视频测试。
- Windows 优先实测自定义中文含空格路径、首次与静默覆盖安装、快捷方式图标、升级重启、缓存和配置保留及只读回退。再测高 DPI 标题栏和置顶、4K 缩放与卷帘、MF / FFmpeg 有声和无声素材、无音频设备、倍速、循环、A/B 静音、切换后无残音和长片同步。最后复核画布裁切与撤销、外部拖入、PDF、Drive、剪藏和代理探索。

## [2026-12-28] v0.4.1 Pass 1 — GPUI 工作台、文件夹与预览

- [功能分支提交记录](https://github.com/daily233/folio/commits/codex/v0.4.1-gpui-polish) · 已纳入 origin/main 的交接记录 6aba3a0，保留第一轮全部修复。五份清单统一 0.4.1。仅交付分支，未推 main、打 Tag 或发布安装包。
- 工作台恢复大图、小图、带缩略图的列表，补齐面包屑、筛选分组、快捷键、侧栏画布管理及多选抽屉。文件夹支持 14 个图标、7 色和路径预览，重命名保留子树、素材 ID、封面和 Drive 映射，待同步名称写入 SQLite。
- 图片、文档、视频及双屏画面支持按目标右键操作。右键保留多选，支持批量移动、加入画布和回收。截帧取菜单打开时的画面，支持拷贝、保存 PNG、设置封面，封面只更新单条记录并清除该素材缓存。
- 同步纳入首轮原生 Windows 标题栏、分组设置、内嵌剪藏、云端新增文件拉取、画布分级解码与框选、探索详情、代理和缓存修复。关键路径为 `crates/folio-core/src/{clip,db,discover,drive}.rs`、`crates/folio-gpui/src/{backend,board,cloud,controls,discover_ui,drawer,icons,lib,main,media,pdf,ui,updater,video}.rs` 和 `crates/folio-gpui/icons/`。
- Linux Cloud 加载 env.sh 并补齐 sysroot 的 libxkbcommon-x11.so 链接。依次通过 core check/test（50）、GPUI check/test（9 + 14）、Tauri check，另通过 GPUI 无默认特性测试（9）、格式、SVG、actionlint 和 diff 检查。零错误零警告。未改 React 或 Tauri 功能，未运行 TS/Vite、Windows CI 或打包。
- 下一步在 Windows 实测拖动、还原、PDF、视频截帧、浏览器扩展及 Drive 同步。Cloud 仅有 Linux 目标，五个探索 API 的实时请求被代理返回 403，代理和接口逻辑已用本地模拟及样本校验。Pass 2 继续图片缩放、视频自定义播控与卷帘对比、画布深修。

## [2026-12-28] v0.4.1 进行中（跨电脑交接）— GPUI 全面体验修复与 UI 重构
- **当前状态**：第一轮大规模修复已由 Codex Cloud（`gpt-6.3-astra` / `medium`）在云端工作区完成约 98%（49 项 `folio-core` 单测通过 + `src-tauri` 兼容检查通过），在跑最后几项 GPUI 单测时触发 5 小时额度上限暂停，尚未 `git push`；本机定时任务已取消，方便换电脑在额度恢复后无缝续接。
- **Codex Cloud 续接关键信息**：
  - **Environment ID**：`2dd55d9e-b3a7-4d4f-983d-e7d4394f7118~asenvcfg_24e5f6bbac68819181b2551a9bcf321c`
  - **模型 / 推理档位**：`gpt-6.3-astra` / **`medium`**（用户已明确切换为中等思考，勿切回 `high`）
  - **云端线程 ID**：`6b3213d3-65ec-83ec-8a6f-3744c72d510b`（基于 `origin/main` `69bdcab`，分支 `codex/v0.4.1-gpui-polish`）
  - **额度恢复时间**：`2026-12-28 11:24 UTC`（北京时间 `19:24`）
  - **续跑命令**（优先复用原线程保留第一轮全部改动）：
    ```bash
    codex exec resume --cloud 6b3213d3-65ec-83ec-8a6f-3744c72d510b -
    ```
    （注：`codex exec resume --cloud` 不接受 `--env` 和 `-m` 参数，自动沿用原线程环境与模型；若原线程失效再从 `main` 新建线程重做下方完整清单。）
- **第一轮已在云端工作区完成的修复（待跑完 GPUI 单测后提交）**：
  1. **Windows 窗口拖动与最大化/还原**：核对 `gpui 0.2.2` 源码证实 Windows 下 `zoom()` 永远发送 `SW_MAXIMIZE` 导致最大化后无法缩回；已改用对齐 `gpui-component` 的原生 `WindowControlArea::Max`（按 `IsZoomed` 切换 `SW_NORMAL`/`SW_MAXIMIZE`），同时保留顶部缩放热区，解决无法拖动与无法还原问题。
  2. **无限画布高清显示、框选与菜单收敛**：
     - 修复 `board.rs` 硬编码 `large = false`（300px 缩略图）及 `media.rs` 仅 `Cache::new(2)` 导致画布图片严重糊掉的根因，升级为按物理屏幕尺寸动态分级解码，并在高清解码期间保留已缓存画面不闪烁；
     - 新增画布空白处左键拖拽框选（支持反向框选），删除画布顶部 13 个杂乱文字按钮，将操作收敛进选中项右键菜单（保留多选、支持便签、支持 `Delete` 删除）。
  3. **CG 探索修复与详情预览**：
     - 修复 `crates/folio-core/src/clip.rs` 强制 `.no_proxy()` 及拦截 `198.18.0.0/15` 导致代理/TUN 环境下预览图 100% 加载失败的问题（保留全部 SSRF 私有地址拦截测试通过，支持系统代理与 HTTPS Fake-IP）；
     - `discover_ui.rs` 改用共享异步运行时 + 5 路并发拉取预览图、缓存 Poly Haven 目录、支持点击卡片打开大图详情预览（含完整 Prompt 复制与一键入库）；
     - 移除把探索空结果塞进全局右下角弹窗的错误逻辑，全部状态内联在探索页展示；同时修复 `ui.rs` 右下角任务框缺少 `min_w_0()` 导致关闭按钮被挤出屏幕的问题。
  4. **设置弹窗 UI 重构 + 内置浏览器剪藏插件 + Drive 安全拉取**：
     - 重构设置弹窗分层暗色卡片与分段标签页，去掉输入框双层边框、移除图片预览/视频对比底部与右抽屉重复的打开/定位按钮；
     - 将 `extensions/folio-clipper` 全部 6 个文件（含 `icon.png`）内置进 `Folio-GPUI.exe`，支持在设置中一键释放插件目录并自动预填端口与令牌；
     - 新增 Google Drive 缺失文件安全拉取（保留同名本地文件不覆盖，已通过本地 Mock Drive 单测）。
  5. **验证进度**：`folio-core` 49 项单测全部通过；`src-tauri` 兼容检查通过；Windows Workflows 通过 `actionlint`；仅剩 GPUI 单测收尾与 `git push`（Linux 云端无 Windows target，Windows 原生构建需靠 GitHub Actions `windows-latest` 最终验证）。
- **本轮续跑必须追加的 4 项用户新需求（同一分支 `codex/v0.4.1-gpui-polish` 一并发布）**：
  1. **右键新建文件夹 + 图标与颜色选择**（参照原版 `src/components/NewFolderModal.tsx` 与 `src/components/Icons.tsx`）：
     - 左侧文件夹区空白处右键「新建分类文件夹」，已有文件夹右键「新建子文件夹 / 修改图标与颜色 / 重命名 / 删除文件夹」；
     - 弹窗包含名称输入、本地/云端路径实时预览、7 列图标网格（把 `FOLDER_ICON_KEYS` 对应 SVG 补进 `crates/folio-gpui/icons/` 并在 `icons.rs` 注册）及 `FOLDER_COLORS` 色板，持久化 `icon`/`color` 并在侧边栏按颜色渲染对应图标。
  2. **点开图片预览后支持右键菜单**（`crates/folio-gpui/src/ui.rs`）：居中展开图片预览时，右键画布即可唤起完整素材右键菜单（复制原图、复制文件、添加到画布、移动到文件夹、置顶、默认应用打开、资源管理器定位、删除）。
  3. **点开视频（及文档）预览后支持右键菜单**（`crates/folio-gpui/src/video.rs`、`pdf.rs`）：单屏与双屏对比视频画面右键均可针对该视频唤起右键菜单（含「设当前帧为封面」、复制文件、添加到画布、移动到文件夹、置顶、默认应用打开、资源管理器定位、删除）。
  4. **右抽屉栏信息完全对标原版重构**（`crates/folio-gpui/src/drawer.rs` 参照 `src/components/InspectorDrawer.tsx`）：
     - 按原版清晰层次重排：顶部 16:9 缩略图 + 底部色卡条 → 可编辑标题 → 单行「文件夹」下拉选择器（禁止平铺一堆文件夹按钮）→ 标签胶囊行 + inline `+ 标签` → 备注框 → 分隔线 → 严格左右对齐键值属性表（评分 / 类型 / 编码 / 规格 / 大小 / 创建时间 / 修改时间）→ 镜像路径状态卡片（含同步状态点与紧凑打开/定位按钮）→ 底部固定删除按钮。
- **下一台电脑接续步骤**：
  1. 19:24（北京时间）额度恢复后，续跑线程 `6b3213d3-65ec-83ec-8a6f-3744c72d510b` 完成上述 4 项 + 剩余 GPUI 单测 + 5 份清单版本号升至 `0.4.1` + 推送 `codex/v0.4.1-gpui-polish`。
  2. 将 `codex/v0.4.1-gpui-polish` 合并进 `main`，等待 GitHub Actions `Folio GPUI Windows`（`windows-latest`）编译通过（确保 `#[cfg(windows)]` 无编译错误）并发布 **`v0.4.1`** Release（`Folio-GPUI_0.4.1_x64.exe` + `Folio-Clipper-Extension_0.4.1.zip`）。
  3. **持续约束**：不再更新旧版 Tauri 前端功能，仅保持 `src-tauri` 编译通过；本地只做只读排查不拉依赖，构建与测试全部在 Codex Cloud 及 GitHub Actions 完成。
## [2026-12-28] v0.4.0 完整版 — GPUI 独立运行与发布
- **正式发布（已完成）**：Tag `v0.4.0` · https://github.com/daily233/folio/releases/tag/v0.4.0 · Windows `Folio GPUI Windows`（Run `52244390889`）与 `CI`（Run `52244390827`）均已通过，已发布 `Folio-GPUI_0.4.0_x64.exe`（35 MB）与浏览器剪藏插件压缩包并同步更新中文 Release Notes。

- 基于 [6b823f4](https://github.com/daily233/folio/commit/6b823f4)，见[功能分支提交](https://github.com/daily233/folio/commits/codex/v0.4.0-gpui-full)。五份清单均为 0.4.0。GPUI 为主端，沿用共享配置、SQLite 和上一阶段的画布、文档、对比、探索与编辑界面。本轮未修改 React 或推送 main，未创建标签、Release 或安装包。
- `crates/folio-core/src/drive.rs` 共享 OAuth 回环、PKCE、state、三级凭据、令牌刷新持久化、401 单次重试、分片和内存上传。`src-tauri/src/drive_sync.rs` 只保留适配层。`crates/folio-gpui/src/cloud.rs` 接入账号、根目录、删除策略、立即同步、日志和串行后台队列。本地导入、归类、改名、删除、建目录后异步镜像。
- `crates/folio-core/src/clipper_server.rs` 提供带 Token 和扩展来源检查的回环路由。GPUI 首选 41595，端口占用时自动换端口，在设置查看并配置扩展。剪藏与 `crates/folio-gpui/src/discover_ui.rs` 共用下载、去重和备注标签流程。云盘优先时必须先在内存上传并取得远端 ID，授权或上传失败不保存素材。成功后刷新列表并提示。
- `crates/folio-core/src/watcher.rs` 与 `crates/folio-gpui/src/backend.rs` 接入递归监听、暂停计数和 400ms 去抖。普通文件增量处理，目录和溢出事件重扫。明确配对的文件改名可保留 ID。未配对时可能按删除和新增处理。`crates/folio-gpui/src/ui.rs` 和 `drag_out.rs` 支持多选拖入文件夹或未分类，Windows 边缘交给 OLE 复制原文件。
- `crates/folio-gpui/src/updater.rs` 启动检查最新 Release，用户确认后校验便携版下载长度与 GitHub SHA-256，移交隐藏 PowerShell 等待退出、复核摘要、原子替换、刷新图标和重启。缺少摘要时禁用安装。版本改变时另行通知 Windows Shell。
- `.github/workflows/gpui-windows.yml` 负责凭据注入、便携版与扩展 ZIP 打包、按版本创建或更新 Release。手动指定标签时需选对应提交。`.github/workflows/release-windows.yml` 仅手动触发。`AGENTS.md` 已更新标准命令。
- Linux Cloud 已加载环境并依次通过 core check、core test（44）、GPUI check、GPUI test（8 + 8）、Tauri check，零错误零警告。未安装 actionlint，两份工作流均通过 PyYAML 解析。未运行旧前端构建。
- 优先验证 windows-latest 构建、Windows 实机 OLE 跨应用拖出、便携版替换回滚和图标刷新，再用测试账号联调 Google 登录及浏览器扩展。当前为本地向 Drive 的镜像，无远程变更回拉。队列在内存中，退出前应等待同步完成，中断的远程删除不会自动重放。

## [2026-12-28] v0.4.0 第二阶段 — Rust + GPUI 主力桌面端

- **交付**　基于 [633dd93](https://github.com/daily233/folio/commit/633dd93f0c3aba7de09cb8e653d7492cbe014857)，[功能分支及提交](https://github.com/daily233/folio/commits/codex/v0.4.0-gpui-full)。五处版本号保持 0.4.0。后续桌面功能优先落在 GPUI，未改 React 的 `src/`，未向 Tauri 引入 GPUI。未合并 main、打标签、发版或打包 NSIS。
- **工作台**　`crates/folio-gpui/src/{main,ui,icons,controls,drawer,backend}.rs` 和 `crates/folio-gpui/icons/` 内嵌折页 F 与线性 SVG，显式设置 SVG 颜色。左右拉手使用 10×64 图形和 28×112 热区。顶栏提供搜索、网格/列表、折叠筛选与设置。素材、空白和文件夹右键菜单按拼音或中文检索。设置集中管理切库、最近目录、导入、删除、Drive 配置与云盘优先。右栏支持色板复制、文件改名、评分、置顶、移动、标签、失焦保存备注、规格和来源链接。文件移动检查库边界与同名冲突。持久化列表滚动句柄，方向键换项后返回可定位选中行。
- **画布与剪贴板**　`crates/folio-gpui/src/{board,media}.rs` 复用共享库的 boards/board_items，采用 Tauri 的 x/y/k 视口与 x/y/w/h 归一化裁切。中键平移、滚轮 0.15–4 倍、适应/重置、Ctrl+F 或双击检索落位、便签、拖动缩放、多选、层级、翻转、灰度、裁切和删除。独立选区联动抽屉。`crates/folio-core/src/db/boards.rs` 单独更新视口，滚轮无需重写元素。Ctrl+C 为图片解码原始分辨率像素，非图片复制文件。右键分开提供原图、文件和路径，Windows 文件列表采用 arboard 的 CF_HDROP。
- **阅读**　解析及 9 项测试从 `src-tauri/src/documents.rs` 迁入 `crates/folio-core/src/documents.rs`，原命令保留异步薄封装。DOCX 表格定位字段不进入 Tauri 序列化。`crates/folio-gpui/src/pdf.rs` 后台读取文档，支持 DOCX 正文筛选、工作表切换、PPTX 卡片、文本统计与复制。Windows 使用 Windows.Data.Pdf，提供翻页、缩放、适宽、四页缓存与正文切换。Linux 展示提取文本，保留默认应用入口。
- **视频和对比**　`crates/folio-gpui/src/{mf,video}.rs` 实现 Windows MTA 线程和 Media Foundation RGB32 解码、时间戳定位、本机 FFmpeg 兜底、有界帧队列、悬停划帧、倍速/循环/拖动、设封面和双屏联动。Ctrl 或 Shift 选择两个视频或图片后点双屏对比，滚轮同步缩放，时轴共用秒数并按较短的已知时长停止。
- **探索与保护**　`crates/folio-gpui/src/discover_ui.rs` 调用 core 五源、221 条术语、可关闭在线补译、六组预设、分辨率阈值及 24 个外站。虚拟网格按需加载预览，`crates/folio-core/src/clip.rs` 复用公网校验并限制预览为 8 MiB。最多四项并发入库，按来源去重并写备注和标签。网络收录读取共享 cloudFirstIngest，开启后要求 Drive 已启用、有访问令牌及目标目录映射，内存上传取得文件 ID 后才落盘，保存前复查设置和库路径。配置异常、上传失败拒绝写入素材。
- **校验**　Linux Cloud 在开发 sysroot 补齐 libxkbcommon-x11 开发库及运行库，加载 env.sh，依次通过 npm run typecheck、test:pinyin（23）、build、core test（35）、Tauri check/test（31）、GPUI check/test（8 库 + 6 桌面），最终全量日志 0 错误、0 警告。Linux 桌面用隔离库和 Mesa 软件 Vulkan 实测 SVG、TXT 中栏、返回滚动偏移、右键、H.264 样片播放、画布创建和选区恢复。修复 X11 关闭回调重入后退出码为 0。用独立 x86_64-pc-windows-msvc 检查工程验证 windows 0.62.2 的 MF 和 WinRT PDF 字节读取调用。未验证完整 Windows 构建及实机，现有工作流不会因该功能分支普通 push 自动执行。
- **限制与下一步**　① Windows 10/11 实测系统编解码器、PDF、输入法和跨应用剪贴板，N 版缺少媒体组件或专业编码仍可能需 FFmpeg。视频当前只播放画面。② Drive 依赖既有授权和映射，尚无 GPUI 登录、令牌刷新、常驻双向同步和文件监听，普通本地操作不会主动推送 Drive。真实外站、补译及授权直传还需联网联调。云盘优先仅约束网络素材收录。③ Office 属于结构化预览，表格最多 200 行 × 50 列，PDF 正文解析沿用 16 MiB 限制。画布快捷裁切居中保留 80%，再按还原。避免双客户端同时编辑同一画布。

## [2026-12-28] v0.4.0 第一阶段 — CG 探索、精选外站、Chrome / Edge 剪藏与云盘优先

- **交付** 基于 [origin/main 96e9a59](https://github.com/daily233/folio/commit/96e9a592423a006f55b9d3b9e7f8d3057562566f)，[功能提交 3f861a6](https://github.com/daily233/folio/commit/3f861a6d7b118bfdfb37075941ed978834f9ad86)，[分支提交记录](https://github.com/daily233/folio/commits/codex/v0.4.0-discover-clipper)。仅交付功能分支，未合并 main、打 Tag、发布 Release、运行 Windows CI 或生成 NSIS。
- **2026-12-28 合并前补充 · 中文探索与外站带词搜索**
  - 在 [b36a077](https://github.com/daily233/folio/commit/b36a077fc28ba78f431208022774bfaa7802bfce) 上继续开发，版本保持 0.4.0。选择「全部精选」后可一次向五源检索中英混排关键词。点击「英文检索词」回填微调。24 个胶囊按当前输入直达搜索，空输入打开精选首页，悬停显示当前行为。未按回车也能带词直达。
  - `crates/folio-core/src/discover/{cg.tsv,translation.rs}` 内置 221 条最长优先术语。在线补译默认开启，可在探索页关闭并由 WebView 本地保存偏好。仅将未识别的中文片段发往 MyMemory，查询共用 2.5 秒预算，失败保留原片段。128 项内存 LRU 共享并发请求，失败结果短暂缓存。例「UE5 赛博朋克雨夜」得到「UE5 cyberpunk rain night」。
  - `crates/folio-core/src/discover.rs` 增加 translatedQuery、CuratedSite.searchUrlTemplate 与 build_site_url，模板使用 UTF-8 百分号编码。Poly Haven 和 Civitai 的本地关键词过滤允许词序变化。适配文件为 `src-tauri/src/{commands/network,lib}.rs` 与 `src/components/DiscoverView.tsx`。GPUI 可直接复用核心接口。
  - 补充后加载 env.sh，顺序通过 npm typecheck、test:pinyin（23）、build、core test（26）、Tauri check/test（40）、GPUI check，无错误或警告。新增覆盖混排、最长匹配、并发与 LRU 淘汰、超时回退、结果字段及 24 个模板编码。Cloud 代理访问 MyMemory、Midlibrary、Savee 和 Midjourney 返回 403，仍需联网确认各站查询参数、登录后跳转和真实翻译效果。
- **用户可见变化**
  - 左栏未分类下新增 CG 探索。五个公开源独立返回，支持六组预设、关键词、来源、长边阈值（默认 1280 px）、目标文件夹、瀑布流、详情与 Prompt 复制。已收录卡片显示入库状态。三组共 24 个精选外站通过系统浏览器打开。
  - 设置 → 网络采集与剪藏显示本机端口与复制 Token。Chrome / Edge 开发者模式加载仓库的 `extensions/folio-clipper` 目录，弹窗填入端口、Token 后保存，可指定文件夹及悬停按钮。右键图片选择「收入 Folio」。扩展从可见页面及图片属性读取原图线索、作者、标签、Prompt 和参数，不转发登录 Cookie，不处理反爬挑战。
  - 云盘优先默认关闭，沿用本地写入和后台上传。开启后必须已连接且启用 Drive。网络收录在内存下载并先上传，取得文件 ID 才创建本地素材，同时写入来源、备注、标签及 synced 状态，跳过上传队列。Drive 失败不会降级本地保存。范围限 Folio 收录链路，不控制系统换页、浏览器或 WebView 的预览缓存。
- **实现与关键文件**
  - `crates/folio-core/src/discover.rs` 负责 Poly Haven、ambientCG、Sketchfab Staff Picks、Civitai 安全高赞及 Lexica 的搜索与外站目录。Civitai 在公开高赞响应内筛关键词。Poly Haven 按清单选可用单文件（HDR、模型或漫反射贴图），卡片显示资源最高分辨率。ambientCG 优先 8K / 4K JPG 材质 ZIP，缺少合适文件时标明预览。Sketchfab 收录渲染预览。
  - `crates/folio-core/src/{clip,upload,db,scanner,lib}.rs` 无 Tauri 依赖。下载上限 200 MiB，每跳校验公网地址并固定 DNS 解析。SQLite 迁移增加 source_url 和非空唯一索引，按素材 URL 精确防重。上传采用 5 MiB 以内 multipart、超出后 4 MiB Resumable 分片。Transport 和 Uploader 供 GPUI 接入授权与镜像目录。
  - `src-tauri/src/{storage,drive_sync,commands,commands/network,lib}.rs` 持久化 cloudFirstIngest 和 clipperToken，复用 401 单次刷新、队列和增量索引。独立 Axum 服务优先绑定 127.0.0.1:41595，冲突回退随机端口。GET /api/clip/status 与 POST /api/clip 校验 X-Folio-Token，CORS 仅接受扩展来源，成功发出 folio://clipped。
  - `src/App.tsx`、`src/components/{Sidebar,SettingsModal,DiscoverView}.tsx`、`extensions/folio-clipper/` 和 `tests/clipper.mjs` 负责交互与提取器。同步前后端清单及锁文件。GPUI 的 `crates/folio-gpui/vendor/stacksafe-macro` 基于 Apache-2.0 版 0.1.4，仅将诊断改用 syn，消除 proc-macro-error2 的 E0365 未来兼容警告。上游修复后移除本地补丁。
- **验证** 加载 /workspace/.folio-dev/env.sh 后按顺序通过 npm typecheck、test:pinyin（23）、build，core test（19），Tauri check、test（40），GPUI check，零错误零警告。另通过 Rust 格式检查、git diff --check、扩展 JS 语法和 11 个站点脚本样本。覆盖旧库与配置、五源样本、SSRF、去重、备注、HTTP 模拟直传顺序与失败、401 请求体重放、真实回环路由及临时 SQLite 文件写入。
- **限制与下一步**
  1. Cloud 代理对五个 API 实时请求返回 403。优先在 Windows 联调真实 API、Chrome / Edge、Drive OAuth 和目录映射。站点 DOM、签名 URL 与下载权限会影响提取，URL 变化可能导致重复。没有通过真实账号上传。
  2. 直传成功但本地写入失败时云端可能保留文件，后续补偿与重试需避免重复创建。继续完善 Poly Haven 多文件依赖与更多格式预览。
  3. 第二阶段 GPUI 接入共享搜索、入库、网络设置和授权适配器，验证多客户端库切换、并发与 Windows 打包。

---

## [2026-12-28] v0.3.0 第二阶段 — GPUI 原生工作台 MVP 与 Windows 云端构建
- **正式发布（已完成）**：Tag `v0.3.0` · https://github.com/daily233/folio/releases/tag/v0.3.0 · Windows CI（Run `52223003650`）、`Folio GPUI Windows`（Run `52223003642`）与 `Build Windows Release`（Run `52225177388`）均已通过，已双端发布 `Folio_0.3.0_x64-setup.exe`（7.7 MB）与 `Folio-GPUI_0.3.0_x64.exe`（24.4 MB）并同步更新中文 Release Notes。

- **交付** 基于 [origin/main cc9c00f](https://github.com/daily233/folio/commit/cc9c00fada656b1ab4de7b5a8f027eef1f9f8423)，[功能提交 4266b00](https://github.com/daily233/folio/commit/4266b00949fd88c6813eb73f22da3c8d9b0a916b)，[分支记录](https://github.com/daily233/folio/commits/codex/v0.3.0-gpui-mvp)。未合并、打 Tag、发布 Release 或构建 NSIS。
- **用户可见变化** 独立深色三栏窗口支持多级目录、按类型浏览、网格和轻量列表、拼音及精准标签检索。拖入文件和目录可复制或移动到当前文件夹。Ctrl 或 Shift 单击多选，Delete 默认回收，永久删除需确认。中栏预览图像与文本，其他格式可交给系统应用。右栏显示色板、标签、备注和规格，可置顶、定位及删除。F5 重扫。
- **架构** `crates/folio-gpui/Cargo.toml` 和独立 Cargo.lock 固定 gpui 0.2.2 与 gpui-component 0.5.1，直接依赖 folio-core。包内 `src/backend.rs` 兼容 Tauri 的 vault_root、recent_vaults 及驼峰字段，保留其他设置，复用 .folio/folio.db。单写入线程调度增量扫描、并发导入、批量删除和元数据池，每 48 项让出队列。`src/main.rs`、`src/ui.rs`、`src/lib.rs` 负责窗口、uniform_list、过滤与选区，`src/search.rs` 预建拼音索引，`src/media.rs` 分离缩略图和高清解码，分别缓存 128 张和 2 张。文本上限 128 KiB，图片预览最长边 2048 px。`build.rs` 嵌入既有 Windows 图标，运行方法见包内 README.md。
- **流水线** `.github/workflows/gpui-windows.yml` 在匹配路径的 main 推送、PR、v* 标签及手动触发时测试并编译，上传 Folio-GPUI-windows-x64。标签构建等待已有 Release 最多约 30 分钟，手动指定 tag 时直接检查。独立写权限任务仅补传 Folio-GPUI_0.3.0_x64.exe。未改 Tauri 及其两条工作流。
- **验证** Cloud stable Rust 1.101.0 加载 env.sh 后通过 npm typecheck、test:pinyin（23）、build，core test（14），Tauri check/test（38），GPUI check/test（8）、无默认特性测试（8）、Linux debug build、rustfmt 与 actionlint。Xvfb + Mesa 软件 Vulkan 临时库 10,002 项实测网格、Markdown 与图片中栏切换、Esc、输入 yb09999 命中样本09999.txt、轻量列表。尚未执行 Windows Actions。
- **限制及后续**
  1. Linux sysroot 补装 libxkbcommon-x11-dev。保留锁文件中的 libc 0.2.189，避免 xattr 0.2.3 引用已移除的 ENOATTR。Folio 源码无警告，Cargo 报 gpui → stacksafe → proc-macro-error2 2.0.1 的未来兼容性警告 E0365。跟踪上游升级。
  2. 优先在 PR 验证 windows-latest 的 DirectX、图标及 Release 编译，再实测中文输入、外部拖放、回收站恢复和高 DPI。功能分支 push 不触发此工作流。
  3. 当前客户端仅管理本地资产，未接入 Drive、文件监听、原生拖出或元数据编辑，不建议两个客户端同时修改同一库。下一步接入同步队列、缩略图和封面清理、目录管理及更多媒体预览。

---

## [2026-12-28] v0.3.0 第一阶段 — folio-core、并发导入与批量回收站删除

- **交付** 基于 [origin/main b7a534f](https://github.com/daily233/folio/commit/b7a534fd4091fb2379e31628c9543555c9b3039f)，[代码提交 90e16dc1492afc0df3e75bb43ac064d79fa58ee7](https://github.com/daily233/folio/commit/90e16dc1492afc0df3e75bb43ac064d79fa58ee7)，[分支提交记录](https://github.com/daily233/folio/commits/codex/v0.3.0-core-engine)。仅交付功能分支，不合并 main，不打 Tag，不发布 Release。
- **用户可见变化**
  - 设置 → 本地存储新增文件导入和本地删除选项。默认复制、移至系统回收站。移动模式同盘重命名，跨盘复制成功后删除原件。过滤项留在原处，物理删除需主动选择。
  - 导入、移动、删除和后台元数据处理在画布右下角显示进度。浏览、切换目录、搜索和预览不依赖任务完成。删除完成仅清理已删除项的选区。Drive 与色板、视频信息更新只刷新数据库快照。
- **实现与关键文件**
  - `crates/folio-core/Cargo.toml`、`src/lib.rs`（crate 内）独立构建，无 Tauri/WebView。原有 DB、画布表、模型、视频容器解析迁入 `crates/folio-core/src/{db.rs,db/boards.rs,models.rs,video_meta.rs}`。通过 Cleanup 接入 `src-tauri/src/thumbnails.rs` 缓存与封面清理。保留 Tauri 独立清单、锁文件和原 rust-cache 配置。
  - `crates/folio-core/src/{import,delete}.rs` 先收集、避重、建目录，再以 4–8 个线程传输。复制独占创建文件，失败清理半成品。回收站调用一次 trash::delete_all，永久删除并行。进度按 75 ms 节流，系统回收站仅提供批次开始和结束。
  - `crates/folio-core/src/{scanner,db,enrichment}.rs` 按本批相对路径增量入库，全扫跳过大小和修改时间不变的资产，兼容旧库分钟时间戳。WAL + NORMAL、内存临时表、约 32 MB 缓存、5 s busy timeout。扫描写入采用 BEGIN IMMEDIATE 和缓存 UPSERT。前台只读图像头，后台 3 个线程提取色板及视频信息，每 48 项提交，按 ID、路径、大小和时间防止过期覆盖。pending_metadata 支持重启续做。
  - `src-tauri/src/{commands.rs,commands/bulk.rs,commands/jobs.rs,watcher.rs}` 在 spawn_blocking 中使用独立 WAL 连接，避免持 runtime 锁执行批量文件操作。Watcher 嵌套计数与 400 ms 冷却。Drive 通过单消费者队列串行处理，自动任务无需等待网络，手动同步等结果时释放本地操作锁。切库或切账号前等待相关队列完成。
  - `src-tauri/src/{storage,lib}.rs`、`src/types/vault.ts`、`src/lib/tauri.ts`、`src/components/VaultSettingsModal.tsx`（SettingsModal 的本地存储页）、`src/App.tsx`、`src/components/InspectorDrawer.tsx` 接入配置、进度与静默刷新。package.json、package-lock.json、Tauri 配置和两套 Cargo 清单及锁文件同步 0.3.0。
- **校验** Linux Cloud 加载 env.sh 后依次通过 npm run typecheck、npm run test:pinyin（23）、npm run build、folio-core cargo check/test（14）、src-tauri cargo check/test（38），零错误、零警告。原 40 项 Rust 测试中 6 项迁至 core。新增测试覆盖跨文件系统、同盘 inode、过滤、避重、批量回收站与永久删除、扫描事务回滚、指纹和异步补齐、串行队列、配置及 watcher。未执行 Windows CI 或 NSIS 打包。
- **限制与下一步**
  1. 优先在 Windows WebView2 实测大视频、机械盘、批量回收站恢复、搜索与对比预览。Linux 500 个 4 KiB 文件最终调试测试复制 21.3 ms、增量入库并读列表 16.0 ms、永久删除并删索引 2.8 ms，仅覆盖本机核心操作，不代表 Windows 性能。
  2. 用真实 Drive 账号复核上传中移动或删除、断网、切库。Drive 队列驻内存，强退可能丢失待处理任务，后续考虑持久化重试。Watcher 暂停及冷却期间外部并发改动可能需要手动刷新。
  3. 后续 GPUI 客户端可直接复用 folio-core，按需实现缓存清理和事件适配。

---

## [2026-12-27] v0.2.8 — 大视频打开提速、视频播控、画布检索与信息抽屉
- **正式发布（已完成）**：Tag `v0.2.8` · https://github.com/daily233/folio/releases/tag/v0.2.8 · Windows CI（Run `52126393927`，前端 23 项 + Rust 40 项测试全部通过）与 `main Build Windows Release`（Run `52126698522`，已在 `main` 作用域完成 Release Rust 缓存预热）均已通过，已发布 `Folio_0.2.8_x64-setup.exe`（7.5 MB）并同步更新中文 Release Notes。
- **交付** 基于 [origin/main 1dbe246](https://github.com/daily233/folio/commit/1dbe246899bd63a3900d9892cc2ec4a4bc87565a)，[codex/v0.2.8-release 提交记录](https://github.com/daily233/folio/commits/codex/v0.2.8-release)。合并、Tag 和 Release 由外层处理。
- **追加优化** [最新代码提交 9cb4b629103d569c6feb947aefba6fbfabf51180](https://github.com/daily233/folio/commit/9cb4b629103d569c6feb947aefba6fbfabf51180)，版本仍为 0.2.8。
- **更新说明（待发布）**
  - 大视频连续分段请求复用内存中的已校验路径，减少重复查库和磁盘路径解析。启动时预取本机媒体服务地址，单视频与双屏对比可同步取址。预览优先显示手动封面或已有缩略图，首帧加载后接管。保留 `Cache-Control: no-store`，不新增媒体磁盘缓存。
  - 视频按空格播放或暂停，Esc 返回。单击或右击菜单外部只关闭菜单。底部播控条自动淡出，支持缓冲显示、时间预览、拖动跳转、音量、倍速、循环和 F 全屏。全屏仍可划动审片。
  - 画布内 Ctrl+F 或双击空白处就近检索，顶栏按钮下方也能打开，引用按打开位置落位。顶栏改用图标，隐藏资产库视图、筛选和搜索，选中元素时保持稳定，裁切时显示确认和取消。
  - 画布选中图片或视频即可编辑右栏资料，多选可逐项切换，便签和空选不显示资产。退出画布恢复资产库选择。侧栏拉手改为 10×64px，热区扩大到 28×112px，拖动时停用。
- **实现与关键文件** `src/components/InCanvasViewer.tsx`、`src/components/VideoControls.tsx` 复用 seekQueue，以播放器容器全屏。`src/components/ContextMenu.tsx` 将菜单和遮罩挂到全屏元素或 body。`src/components/CompareViewer.tsx` 按检索框实际尺寸钳制坐标。`src/components/InfiniteBoard.tsx`、`src/components/Studio.tsx`、`src/components/InspectorDrawer.tsx`、`src/App.tsx`、`src/index.css` 处理工具栏、独立选区和抽屉。App 与 `src/lib/tauri.ts`、`package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock` 同步为 0.2.8。
- **提速实现** `src-tauri/src/media_server.rs` 将流缓冲增至 512 KiB，最多缓存 512 个路径及文件标识，不缓存视频内容。命中后重新打开并读取长度，文件失效时淘汰并重查一次。`src-tauri/src/commands.rs` 在初始化、切库、重扫、导入、移动、重命名和删除前清空缓存，代次检查阻止旧路径回填。`src-tauri/Cargo.toml` 与 `src-tauri/Cargo.lock` 显式引入 Windows 文件句柄查询依赖。`src/lib/tauri.ts`、`src/App.tsx`、`src/components/InCanvasViewer.tsx`、`src/components/CompareViewer.tsx` 复用预热结果，保留冷启动和 IPC 失败兜底。
- **校验与打包** Linux Cloud 加载 env.sh 后依次通过 npm run typecheck、npm run test:pinyin（23 项）、npm run build、cargo check --manifest-path src-tauri/Cargo.toml、cargo test --manifest-path src-tauri/Cargo.toml（40 项），零错误、零警告。新增 4 项 Rust 测试，覆盖连续 32 次 Range 复用、no-store、长度刷新、删除、移动回源、切库与 Unix 链接越界。临时 Chromium 组件测试模拟 Tauri 与 Range 服务，验证预热 IPC 合并、首渲染地址与 poster、空格、菜单防穿透、全屏跳转与拖动、循环、显隐、检索锚点、落位及选中回调。未验证 Windows CI，未构建 NSIS。
- **限制与下一步**
  1. 尚未在 Windows 实测 645 MB 分段 MP4。优先比较冷、热启动到首帧的耗时与磁盘写入，确认 Windows 文件标识校验。再用 WebView2 实测高码率视频连续拖动、全屏右键截帧、解码兜底和高 DPI 拉手。
  2. 实库复核画布多选逐项编辑、重命名与 Drive 同步，以及退出画布后资产库选区恢复。

---

## [2026-12-27] v0.2.7 — 视频划动定格、双屏对比与无限画布
- **正式发布（已完成）**：Tag `v0.2.7` · https://github.com/daily233/folio/releases/tag/v0.2.7 · Windows CI（Run `52121249504`，前端 23 项 + Rust 36 项测试全部通过）与 `Build Windows Release`（Run `52121609567`）均已通过，已发布 `Folio_0.2.7_x64-setup.exe`（7.5 MB）并同步更新中文 Release Notes。
- **交付** 基于 [origin/main 6345808](https://github.com/daily233/folio/commit/63458087a665a8a07883866246b45d94bf80ca67)，[codex/v0.2.7-release 提交记录](https://github.com/daily233/folio/commits/codex/v0.2.7-release)。合并、Tag、Release 和正式更新说明留给外层。
- **更新说明（待发布）**
  - 视频适应画布时单击切换播放，拖动查看时间码与画面，松手暂停定格。放大后保留平移，顶栏文件名可拖出原件。
  - 图片、视频右键检索同类素材，在中间画布并排或卷帘对比，支持替换、互换、联动缩放和平移。双视频共用较短片长，独立静音，空格同步播放，拖动同步审片。
  - 侧栏管理多个画布，右键批量送入或在画布内按 Ctrl+F 检索引用。支持框选、平移、缩放、排布、对齐、便签、撤销重做、黑白、镜像、无损裁切和窗口置顶。Delete 只移除引用。
- **实现与关键文件**
  - `src/components/InCanvasViewer.tsx`、`src/lib/useVideoScrub.tsx`、`src/lib/studio.ts`、`src/components/CompareViewer.tsx` 复用本机 Range 服务。每路只保留最新待解码目标，seeked 后再跳转，松手清队列并精确设置 currentTime。
  - `src/App.tsx`、`src/components/ContextMenu.tsx`、`src/components/Sidebar.tsx`、`src/components/Studio.tsx`、`src/components/InfiniteBoard.tsx`、`src/lib/boards.ts`、`src/index.css` 接入检索、快捷键隔离、80 步历史与 300ms 防抖保存。视口外 120px 卸载媒体，图片显示超过 520px 加载原图，单路视频静音循环。
  - `src-tauri/src/db.rs`、`src-tauri/src/db/boards.rs`、`src-tauri/src/models.rs`、`src-tauri/src/commands.rs`、`src-tauri/src/commands/boards.rs`、`src-tauri/src/lib.rs`、`src-tauri/capabilities/default.json` 新增两表、外键级联、事务保存、八个命令与置顶权限。App 与 `package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src/lib/tauri.ts` 同步至 0.2.7。
- **校验与打包** Linux Cloud 按序通过 npm run typecheck、npm run test:pinyin（23 项，含 `tests/pinyinSearch.test.mjs` 的双路 seek、Pack 与缩放）、npm run build、cargo check --manifest-path src-tauri/Cargo.toml、cargo test --manifest-path src-tauri/Cargo.toml（36 项，含旧库迁移、画布 CRUD、元素回读、删除与重扫级联）。零错误、零警告。未验证 Windows CI，未构建 NSIS。
- **限制与下一步**
  1. 在 Windows WebView2 用不同 GOP 和帧率的 2K 视频实测连续划动、松手帧与音画同步，核对系统解码和默认应用兜底。尚无实机帧率数据。
  2. 在高 DPI、窄窗口和百图混排场景验证缓存冷启动、内存、持续缩放、拖入、置顶及快速关窗时的最后一次保存。本轮未执行桌面交互验收。

---

## [2026-12-27] v0.2.6 — 本机视频流、画布缩放、媒体信息与本地缩略图缓存
- **正式发布（已完成）**：Tag `v0.2.6` · https://github.com/daily233/folio/releases/tag/v0.2.6 · Windows CI（Run `52118913104`，前端 21 项 + Rust 35 项测试全部通过）与 `Build Windows Release`（Run `52119410038`）均已通过，已发布 `Folio_0.2.6_x64-setup.exe`（7.5 MB）并同步更新中文 Release Notes。
- **交付** 基于 origin/main `998e7f4`，[代码提交 60a8757](https://github.com/daily233/folio/commit/60a87570d45a5dd39003db98d270f5ba697ac498) · [缩略图功能提交 25152c505cb77395d6e929150b475cc6afd0131e](https://github.com/daily233/folio/commit/25152c505cb77395d6e929150b475cc6afd0131e) · [交付分支 codex/v0.2.6-release](https://github.com/daily233/folio/tree/codex/v0.2.6-release)。合并、Tag 和 Release 由外层处理。
- **更新说明（待发布）**
  - 大视频按需分段读取。图片和视频自动适应中间画布，可在 50%–400% 内缩放、双击切换、放大后拖动画面。图片适应时仍可拖出原文件。视频按 F 或点全屏进入全屏，无法解码时保留默认应用入口。
  - 图片和视频共用本地小图缓存，网格、列表和信息栏靠近视口时加载。视频命中后直接显示静态图，未命中且无手动封面时才自动取帧。展开预览、复制及原生拖出仍使用原件。
  - 设置 → 本地存储可查看缓存路径、数量和占用空间，支持启停、更改、打开和清空。切换缓存目录时清理旧目录中 Folio 生成的小图，新目录按需重建。清空保留原件和手动封面。
  - 设置视频封面会立即更新小图，迟到的自动帧不会覆盖手动封面。删除素材、删除文件夹及重扫发现文件已从磁盘移除时，同步清理对应小图与旧封面。
  - 右侧信息区补充编码、分辨率、时长、帧率及创建时间。重新扫描即可更新已有素材，保留标签、备注、评分、目录与 Drive 映射。
  - Ctrl+F 聚焦并选中检索文字。Windows 和 macOS 可右键「复制图片」或按 Ctrl+Shift+C 复制原分辨率 RGBA 位图。Windows 复制文件时隐藏 PowerShell 窗口。
  - GitHub API 返回 403 或 429 时，改从发布页和 Atom 获取版本及说明，用 HEAD 查询安装包大小。HEAD 不可用时尝试读取下载响应长度。
- **实现与关键文件**
  - `src-tauri/src/media_server.rs`、`src-tauri/src/lib.rs`、`src-tauri/src/commands.rs` 在随机环回端口校验会话令牌，按 ID 查当前库并核对规范化路径，支持 GET、HEAD 和单段 Range，分块流式发送。原生剪贴板按目标系统引入 arboard。
  - `src-tauri/src/thumbnails.rs`、`src-tauri/src/storage.rs`、`src-tauri/src/db.rs` 优先使用安装目录的 cache.config.json 与 cache/thumbnails，安装目录不可写时合并配置到 app_config_dir/app_config.json 并使用该目录下的 cache/thumbnails。缓存目录与库互斥，批量导入跳过缓存树和其中的文件，避免进入 Drive 同步。
  - `src-tauri/src/media_server.rs` 的 /thumb 按资产 ID 和文件指纹读取，后台限制两路并发，最长边 480px，JPEG 质量 80，透明 PNG/WebP/GIF 采用 PNG，SVG 直接显示。手动封面通过唯一文件名刷新。涉及 `src-tauri/src/commands.rs`、`src-tauri/src/lib.rs`、`src/lib/tauri.ts`、`src/components/AssetCard.tsx`、`src/components/VaultSettingsModal.tsx`。
  - `src-tauri/src/video_meta.rs`、`src-tauri/src/scanner.rs`、`src-tauri/src/models.rs`、`src-tauri/src/db.rs`、`src/types/vault.ts` 解析 ISO BMFF 与 EBML，失败时尝试静默 ffprobe。SQLite 缺列时追加 created_at，文件系统不提供创建时间时使用修改时间。更新兜底见 `src-tauri/src/updater.rs`。
  - `src/components/AssetCard.tsx`、`src/components/InCanvasViewer.tsx`、`src/components/InspectorDrawer.tsx`、`src/components/ContextMenu.tsx` 接入新交互。版本与命令同步至 `src/App.tsx`、`src/lib/tauri.ts`、`package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`。
- **校验与打包** Linux Cloud 加载 env.sh 后按序通过 npm run typecheck、npm run test:pinyin（21 项）、npm run build、cargo check --manifest-path src-tauri/Cargo.toml、cargo test --manifest-path src-tauri/Cargo.toml（35 项），零错误、零警告。新增测试覆盖鉴权及 Range、旋转 MP4、WebM、旧库迁移与重扫、403/429 回退。缓存追加 7 项，覆盖配置回退、重叠路径、导入隔离、鉴权与二次命中、透明图失效重建、三种删除路径、自动帧与手动封面覆盖、清空归零及重建。另在禁用 ffprobe 的情况下验证了 2560 × 1440 H.264 MP4 和 MKV 样本。当前分支推送不触发 main/PR CI，未构建 NSIS。
- **限制与下一步**
  1. Windows WebView2 实测 2K/4K 首帧、连续跳转、截帧、缩放平移及全屏退出，核对高 DPI 和 960px 窗口。解码能力取决于系统，尚无实机性能数据。
  2. Windows/macOS 实测透明 PNG 与大图粘贴，Linux 暂提示使用复制文件。在真实代理限流环境复核发布页、Atom、安装包下载及静默升级。
  3. Windows 实机验证安装目录写入及只读回退、大图库冷启动与二次打开、悬停划动、连续设封面和清空后重建。自动取帧依赖 WebView2 解码，尚未实测 Windows 硬解与真实 Drive 账号同步。

---

## [2026-12-27] v0.2.5 — 贴边抽屉拉手与三种缩略图视图
- **正式发布（已完成）**：Tag `v0.2.5` · https://github.com/daily233/folio/releases/tag/v0.2.5 · Windows CI（Run `52112551008`，命中 Rust 缓存，前端 21 项 + Rust 23 项测试全部通过）与 `Build Windows Release`（Run `52112811562`，同步完成 Release Rust 缓存预热）均已通过，已发布 `Folio_0.2.5_x64-setup.exe`（7.2 MB）并同步更新中文 Release Notes。
- **交付** 基于 origin/main `a7627bd`，分支 [codex/v0.2.5-release](https://github.com/daily233/folio/tree/codex/v0.2.5-release)，[代码提交 078c02c3cfe7fd8d6f60d07b478f27895f9dbd8e](https://github.com/daily233/folio/commit/078c02c3cfe7fd8d6f60d07b478f27895f9dbd8e)。合并、Tag 和 Release 留给外层处理。
- **更新说明** 左右抽屉使用同色贴边拉手，鼠标悬停或键盘聚焦时显示，拖拽时停用。顶栏移除缩放滑块，可直接切换原比例大图瀑布流、4:3 密集小图网格和带缩略图的列表。
- **实现与关键文件** `src/App.tsx` 保留 20×80 热区与原有选中、预览、右键和拖拽处理。列表增加规格，`src/components/AssetCard.tsx` 的 mini 模式展示图片、视频封面或首帧、语义色格式缩写，关闭视频遮标与划动。`src/index.css` 用容器查询精简窄卡片。以上 App 版本与 `package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src/lib/tauri.ts` 同步至 0.2.5。
- **校验与打包** Linux Cloud 加载 env.sh，依次通过 npm run typecheck、npm run test:pinyin（21 项）、npm run build、cargo check --manifest-path src-tauri/Cargo.toml、cargo test --manifest-path src-tauri/Cargo.toml（23 项），零错误、零警告。未验证 Windows CI，未构建 NSIS。
- **限制与下一步**
  1. Windows 10/11 WebView2 在 960px 窗宽及高 DPI 下检查拉手接缝、键盘聚焦、双侧收起展开、文件夹移动、原生拖出和外部导入。
  2. 用透明 PNG/SVG、长文件名、文档和有无封面的视频测试三视图、单击预览与右键菜单。无封面首帧依赖系统解码，重点检查 MOV 和大量视频列表的加载表现。

---

## [2026-12-27] v0.2.4 — Drive 登录结果反馈与侧栏悬浮箭头
- **正式发布（已完成）**：Tag `v0.2.4` · https://github.com/daily233/folio/releases/tag/v0.2.4 · Windows CI（Run `52108357513`，前端 21 项 + Rust 23 项测试全部通过）与 `Build Windows Release`（Run `52108915249`）均已通过，已发布 `Folio_0.2.4_x64-setup.exe`（7.2 MB）并同步更新中文 Release Notes。
- **交付** 基于 origin/main `3004f6e`，[代码提交 82edece](https://github.com/daily233/folio/commit/82edecef4610283d1011f06af38f9718db54b4c8) · [分支 codex/v0.2.4-release](https://github.com/daily233/folio/tree/codex/v0.2.4-release)。仅交付分支，合并、Tag 与 Release 由外层统一处理。
- **更新说明（待发布）**
  - Google Drive 和更新器支持 Windows 系统代理。登录完成后浏览器显示账号，Folio 尝试回到前台并展示已连接卡片。失败原因保留在设置与同步动态中，重试或保存凭据时清除提示。
  - 移除顶栏两侧的切换按钮。悬停画布左右边缘中点或用键盘聚焦即可展开或收起侧栏。拖动资产或拖入外部文件时停用热区。
- **实现与关键文件**
  - `src-tauri/src/drive_sync.rs`、`src-tauri/src/commands.rs`、`src-tauri/src/db.rs`、`src-tauri/src/updater.rs`。连接限时 15 秒，Drive 请求和更新检查限时 60 秒，安装包下载使用 60 秒读取超时。120 秒内跳过非回调请求，完成令牌交换、邮箱和根目录查询后，在 SQLite 事务中更新配置与映射、记录成功、读取快照，提交后才回复浏览器。失败时保留旧配置并尝试记录 oauth/error。
  - `src/App.tsx`、`src/components/DriveSyncModal.tsx`、`src/lib/tauri.ts`。失败时通过 get_library 刷新动态。44px 顶栏保留拖动与窗口控制，20×80px 热区位于画布内侧。前端演示版本与 `package.json`、`package-lock.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock` 同步为 0.2.4。
- **校验与打包** Linux Cloud 加载 env.sh 后按序通过 npm run typecheck、npm run test:pinyin（21 项）、npm run build、cargo check、cargo test（23 项），零错误、零警告。回环测试模拟 favicon、成功、令牌 403、错误 state 和数据库写入失败，核对 HTTP 页面与数据库回滚。未验证 Windows CI，未生成 NSIS 安装包。
- **限制与下一步**
  1. 在 Windows 10/11 设置系统代理 127.0.0.1:7892，实测真实账号授权、最小化后聚焦、切换账号、撤销授权、代理断开重试、同步及更新下载。数据库完全不可写时错误日志也可能无法保存。
  2. 在 WebView2 的 960px 窗宽和高 DPI 下测试键盘聚焦、两侧滚动、拖入文件夹、窗口边缘原生拖出和外部文件导入。

---

## [2026-12-27] v0.2.3 — 几何折页 F、未分类、统一设置与标签检索
- **正式发布（已完成）**：Tag `v0.2.3` · https://github.com/daily233/folio/releases/tag/v0.2.3 · Windows CI（Run `52084792419`，前端 21 项 + Rust 22 项测试全部通过）与 `Build Windows Release`（Run `52085655423`，含 7 帧 `icon.ico` 与 `nsis/hooks.nsh`）均已通过，已发布 `Folio_0.2.3_x64-setup.exe`（7.1 MB）并同步更新中文 Release Notes。
- **交付** 基于 origin/main `4d70512`，[代码提交](https://github.com/daily233/folio/commit/1a8acc9eb6d389e1bc012c487a033060b581516c) · [交付分支](https://github.com/daily233/folio/tree/codex/v0.2.3-release)。仅交付分支，未合并 main，未打 Tag 或创建 Release。
- **更新说明（待发布）**
  - 启用几何折页 F，统一顶栏、网页、桌面与任务栏图标。安装后、静默升级重启前及首次运行新版本时通知 Windows 刷新图标。
  - 「全部」下新增「未分类」，可以拖回根目录，也能直接导入。启用 Drive 后沿用本地与云端的移动同步流程。
  - 44px 顶栏按 228px 左栏和 268px 信息抽屉对齐。齿轮统一管理 Google Drive、本地存储和软件更新。点击更新提示或按 Ctrl+Shift+U 可直达更新，迁移与升级期间锁定关闭和切换。
  - 搜索支持多音字、标签原文、全拼与首字母。用 `#fm png` 联合查找，多个 # 条件同时生效。展开筛选可选择常用前 12 个标签，点击右侧标签文字可检索或取消。
- **实现与关键文件**
  - `public/folio.svg`、`index.html`、`src/components/FolioLogo.tsx`、`src-tauri/icons/`。桌面版将 SVG 画布裁为 4 4 40 40，4 倍采样后缩放。32x32.png、128x128.png、128x128@2x.png、icon.png 对应 32、128、256、512px，icon.ico 含 16、24、32、48、64、128、256px。
  - `src-tauri/nsis/hooks.nsh`、`src-tauri/src/{updater,lib}.rs`、`src-tauri/tauri.conf.json`。安装和升级调用 SHChangeNotify 与 ie4uinit，启动后台线程按配置目录 icon-version 标记仅通知一次。同步版本至 `package.json`、`package-lock.json`、`src-tauri/{Cargo.toml,Cargo.lock}` 与前端演示数据。
  - `src/App.tsx`、`src/components/{Sidebar,InspectorDrawer,SettingsModal,DriveSyncModal,VaultSettingsModal,UpdateModal}.tsx`、`src/lib/{pinyinSearch,tauri}.ts`、`tests/pinyinSearch.test.mjs`。区分画布与空 ID 根目录落点，跳过原目录移动。标签词仅匹配完整标签，含空格标签可用双引号。
- **校验与打包** Linux Cloud 加载 env.sh 后按序通过 npm run typecheck、npm run test:pinyin（21 项）、npm run build、cargo check、cargo test（22 项），零错误、零警告。测试覆盖脚本刷新顺序、NSIS 钩子内容、PNG 与 ICO 各帧解码。分支推送不触发当前 main/PR CI，未编译 Windows NSIS。
- **限制与下一步**
  1. 在 Windows 10/11 实测安装、固定任务栏及静默升级。v0.2.2 发起升级使用旧脚本，新版安装钩子与首次启动通知可生效。新 PowerShell 刷新步骤从 v0.2.3 发起后续升级时生效。
  2. 在 WebView2 验证 960px 与高 DPI 下拖动和双击、设置锁定及跨目录拖放，使用真实 Drive 账号核对根目录移动和同步结果。本次未实测这些平台交互。

---

## [2026-12-27] v0.2.2 — Windows 静默升级与离线拼音搜索
- **正式发布（已完成）**：Tag `v0.2.2` · https://github.com/daily233/folio/releases/tag/v0.2.2 · Windows CI（Run `52075351988`，含拼音与 Windows Rust 测试）与 `Build Windows Release`（Run `52076098988`）均已通过，已发布 `Folio_0.2.2_x64-setup.exe`（7.1 MB）并同步更新中文 Release Notes。
- **交付** 基于 origin/main `a206ce5`，[代码提交](https://github.com/daily233/folio/commit/0cab0ac0d69ed04e18cfc00515f103f0552cf40f) · [交付分支](https://github.com/daily233/folio/tree/codex/v0.2.2-release)。按要求仅推送分支，未合并 main、打 Tag 或发布 Release。
- **更新说明（待发布）**
  - 点击顶栏更新先查看说明，选择「立即升级」后在应用内显示下载量与进度。Windows 自动静默安装并重启，无需浏览器下载或点击安装向导。
  - 文件名、格式、备注、相对路径和标签支持离线全拼、首字母、中英文混排与空格多词联合搜索。素材、画布、文件夹右键菜单及目标文件夹支持相同搜索，可用 cmm 或 zmm 查找重命名。
- **实现** 重新核对最新 Release 资产，校验字节数，写入 .part 并 flush 后同目录重命名。下载占 0–90%，95–100% 表示移交后台，约 350 ms 后退出。隐藏 PowerShell 等待原 PID 最多 15 秒，执行 NSIS /S，成功后从原路径或两个 LocalAppData 候选路径启动并清理文件。脚本运行异常记录在 %TEMP%\folio-updates\update-error.log。拼音按文本和中文片段分层缓存，多音字逐位匹配首字母，避免枚举组合。
- **关键文件** `src/App.tsx`、`src/components/{UpdateModal,ContextMenu}.tsx`、`src/lib/{pinyinSearch,tauri}.ts`、`src/types/vault.ts`、`src-tauri/src/updater.rs`、`src-tauri/{Cargo.toml,Cargo.lock,tauri.conf.json}`、`package.json`、`package-lock.json`、`vite.config.ts`、`tests/pinyinSearch.test.mjs`、`.github/workflows/ci.yml`、`HANDOFF_LOG.md`。
- **校验** Linux Cloud 按序通过 npm run typecheck、npm run build、cargo check、cargo test、npm run test:pinyin，零错误、零警告。Rust 21 项通过，新增脚本与路径转义、进度序列化测试并扩展版本比较。Node 10 项通过，含多音字、混排、跨字段 AND、快捷键、长文本及反例。分支推送不触发当前 main/PR CI，未构建 Windows NSIS。
- **限制与下一步**
  1. 用 Windows 当前用户安装版实测升级到后续版本，覆盖中文、空格、单引号路径和脚本执行策略。旧版 v0.2.1 客户端仍沿用旧升级流程。界面进度不反映退出后 NSIS 的实际完成比例。
  2. 增加安装包签名验证与重启后错误反馈。全拼使用词组读音，多音字的其他读音仅扩展首字母。

---

## [2026-12-27] v0.2.1 — 大文件阅读、Drive 分片上传与无边框工作台
- **正式发布（已完成）**：Tag `v0.2.1` · https://github.com/daily233/folio/releases/tag/v0.2.1 · Windows CI（Run `52070133027`）与 `Build Windows Release`（Run `52070652504`）均已通过，已发布 `Folio_0.2.1_x64-setup.exe`（6.9 MB）并同步更新中文 Release Notes。
- **代码提交** [a17709b](https://github.com/daily233/folio/commit/a17709be1bd8be7d85cd8255b87980c273a624df) · [交付分支](https://github.com/daily233/folio/tree/codex/v0.2.1-release) · 基于 origin/main c68e0a7。仅交付分支，未打 Tag 或发布 Release。
- **更新说明（待发布）**
  - 大文档可直接预览。DOCX、PPTX 按需解压正文，跳过媒体。表格从磁盘打开，CSV 和文本按预算读取并提示截断。
  - PDF 使用离线 PDF.js 按需读取，支持缩放、翻页、本页与正文文本提取，异步显示页数、标题、作者。移除整文件 base64，超过 16 MiB 跳过 lopdf。分片限当前库内常规 PDF，单次最多 4 MiB。
  - Drive 超过 5 MiB 自动创建可续传会话，按 4 MiB 上传，依据 308 Range 调整偏移，沿用 401 刷新一次机制。小文件继续使用 multipart。
  - 44px 顶栏整合窗口拖动、双击最大化与三键控制。侧栏移除底部操作，保留设置内目录更改。画布空白双击导入，右键支持导入、新建、刷新、打开目录与存储设置。
  - 文件夹右键支持新建同级或子级、指定目录导入、打开及确认删除。复用可搜索菜单与现有本地和 Drive 删除流程。修复目录名中 % 和 _ 可能误匹配其他目录的问题。
- **关键文件** `package.json`、`package-lock.json`、`src-tauri/{Cargo.toml,Cargo.lock,tauri.conf.json,capabilities/default.json}`、`src-tauri/src/{documents,drive_sync,lib,db}.rs`、`src/App.tsx`、`src/components/{DocumentViewer,ContextMenu,Sidebar}.tsx`、`src/lib/tauri.ts`、`src/types/vault.ts`、`HANDOFF_LOG.md`。
- **校验与打包** Linux Cloud 按顺序执行 npm run typecheck、npm run build、cargo check、cargo test，均零错误、零警告，19 项测试全部通过。强化 3 个 Office 样本（各含 25 MiB 无关附件），新增大 CSV/TXT、编码边界、PDF 区间及越界、Drive HTTP 308→200、目录精确删除 5 项测试。核对 worker、CMap 和标准字体产物。Node 模拟 300 MiB PDF 数据源，读取首页信息与标题共请求首尾 512 KiB。未验证 GitHub CI、Windows NSIS、WebView2 和真实 Google 账号。
- **已知限制** Office 单个 XML 上限 8 MiB，表格预览 32 张 × 200 行 × 50 列，2 MiB 单元格内容预算。calamine 内部共享字符串和 XLS/ODS 工作表仍可能占用较多内存。CSV 读取最多 2 MiB，文本 512 KiB。PDF 正文保留 300 页和约 50 万字符限制，异常布局或大量连续空白可能拖慢 PDF.js，连续空格压力样本未跑完。Drive 会话未持久化，删除按现有同步设置执行。
- **下一步**
  1. Windows 实机验证高 DPI 窗口控制、拖放、右键与真实大型画册的离线阅读。
  2. 使用真实 Drive 验证大文件新增、更新与断网恢复，补充上传进度、跨重启续传和删除失败重试。
  3. 评估超大表格解析峰值，增加资源隔离。

---

## [2026-12-27] v0.2.0 — 拖入导入、内置文档阅读、资产库迁移与 Google 账号登录
- **Commit / Release**：3757970 →  9fbd94 · Tag 
0.2.0 · https://github.com/daily233/folio/releases/tag/v0.2.0
- **本次更新说明（同步至 Release Notes）**
  - 支持从资源管理器直接拖入多个文件和多级文件夹。按系统缩放定位侧栏目标，未命中则导入当前目录或根目录。跳过库内路径、包含当前库的上级目录、链接及扫描器忽略的隐藏项，重名自动避让。扫描后镜像本次新增目录与文件，Drive 出错时保留本地副本并记录待同步状态。
  - 文档在三种布局下均可单击在中间画布阅读。离线 PDF.js 通过本地字节加载，支持翻页、缩放、适宽、提取正文和复制。Vite 随包提供 worker、CMap 及标准字体。保留左右栏、默认应用入口与原有直拖交互。
  - 支持 DOCX 标题、段落和表格文字，PPTX 分页要点，XLSX/XLS/ODS/CSV 多表阅读，中文文本编码回退、JSON 排版、基础 RTF 文本、搜索高亮、复制及右侧摘要。旧 DOC/PPT 仅展示基础信息。
  - 从侧栏或 Drive 设置更改存储路径，支持手动输入、选择文件夹、最近 8 个目录与恢复默认。配置原子写入应用配置目录的 `app_config.json`，启动时不可用则回退到 Documents/FolioVault。
  - 可复制整库到空目录，释放监听与 SQLite 连接后复制多级素材及 .folio，在新库重映射素材、封面并扫描。原库保留。
  - Google 登录支持切换账号、退出及折叠的高级配置。凭据按自定义、运行期、编译期顺序选择。发布工作流读取同名 Secrets，缺省时可用自定义 Desktop 凭据。
  - 通过 opener 修复 Windows 授权参数截断，增加 PKCE S256、state 与取消授权提示。令牌提前 60 秒刷新，401 最多重试一次，刷新结果写回 SQLite。
- **修改文件**：`package.json`、`package-lock.json`、`.github/workflows/release-windows.yml`、`src-tauri/{Cargo.toml,Cargo.lock,tauri.conf.json}`、`src-tauri/src/{lib,storage,commands,db,models,drive_sync,updater,scanner,documents}.rs`、`src/App.tsx`、`src/components/{Sidebar,DriveSyncModal,VaultSettingsModal,AssetCard,InCanvasViewer,DocumentViewer,InspectorDrawer}.tsx`、`src/lib/{tauri,fileTypes}.ts`、`vite.config.ts`、`src/index.css`、`src/types/vault.ts`、`HANDOFF_LOG.md`。
- **验证与打包状态**：Linux Cloud 按顺序通过 npm run typecheck、npm run build、cargo check、cargo test，14 项测试全部通过，零错误、零警告。已核对 dist 离线 PDF 资源。含递归导入、重名与自拖过滤、DOCX/XLSX/PPTX/CSV/TXT/PDF 样本、迁移、PKCE、回调与本地 HTTP 401 重试持久化。GitHub Actions CI（Run 52066404036，Windows x64 Rust Check + Frontend Build）与 Build Windows Release（Run 52066980047）均已通过，已发布 Folio_0.2.0_x64-setup.exe（7.0 MB）并同步更新中文 Release Notes。
- **已知限制**：PDF 上限 50 MiB，正文视图最多 300 页、约 50 万字符。Office 上限 24 MiB，CSV 上限 8 MiB，表格最多 32 张、每张 200 行 × 50 列，文本读取 512 KiB。Office 以内容为主，未复刻原版式。批量导入中断会保留已完成文件。迁移拒绝非空目标、符号链接和特殊文件，失败可能留下部分副本。浏览器使用内存演示。尚未实测 Windows、真实 Google 账号和安装包。桌面程序内置凭据可被提取，令牌仍保存在库内 SQLite，迁移副本须妥善保管。
- **下一步修改方向**
  1. 配置 FOLIO_GOOGLE_CLIENT_ID 与按需配置 FOLIO_GOOGLE_CLIENT_SECRET，在 Windows 验证高 DPI 拖入和拖出、WebView2 离线 PDF 阅读、真实登录、换号、重启和跨盘迁移。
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
