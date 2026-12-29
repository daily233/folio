# Folio GPUI 0.4.7

主桌面端使用 Rust + GPUI，默认启用 desktop。文件监听、Drive 授权与同步、回环剪藏和更新检查均独立运行。打开既有库前建议备份，不要让多个客户端同时写同一素材库。

## 在仓库根目录运行

```bash
cargo run --locked --manifest-path crates/folio-gpui/Cargo.toml
cargo test --locked --manifest-path crates/folio-gpui/Cargo.toml
cargo test --locked --manifest-path crates/folio-gpui/Cargo.toml --no-default-features
cargo build --release --locked --manifest-path crates/folio-gpui/Cargo.toml
```

第三条只验证独立逻辑。环境、全套验证与安装包发布见[根目录说明](../../README.md)和[开发规范](../../AGENTS.md)。保留本包 Cargo.lock。

## 常用操作

- 左右抽屉分别用于分类和元信息。输入文件名、标签、备注、拼音或首字母进行检索。用空格叠加条件，例如 `#旅行 上海`。文件夹视图导入至当前目录，移动模式会移走源文件。
- 再次单击选中的图片进入预览。视频、音频和文档单击打开。Space 切换预览或暂停播放，Alt+左右方向键浏览历史。按住 Ctrl 或 Shift 选择多项。设置 → 快捷键可录制和重置。
- Windows 通过 Media Foundation 在独立 MTA 线程解码视频与音频，支持音量、变速、循环和跳转。解码能力取决于系统组件和可用的后备解码器。文档正文可选取复制，宽表格可横向滚动。
- CG 探索支持分页和可选自动英译。详情优先加载高清原图，支持 50%–500% 滚轮缩放、双击切换倍率、拖动平移和 1:1 原像素查看。带 ▶ 标志的视频在详情中按需流式播放，不写入临时视频文件。支持 HTTP Range 的站点可以拖动定位，关闭详情或切换视频时停止传输。站点拒绝访问或解码失败时可点击「在浏览器打开原页」。剪藏插件从固定目录加载后会随桌面版本同步，旧版首次升级可能需要手动重载。

## MOV 播放与解码器

Windows 优先使用 Media Foundation。遇到无法播放的 MOV，可在播放失败卡片、深度视频导出区或「设置 → 常规」点击「下载内置解码器 (FFmpeg)」。Folio 会下载 [Gyan FFmpeg 9.1 Essentials](https://github.com/GyanD/codexffmpeg/releases/tag/9.1) Windows x64 压缩包（约 114 MiB），校验 SHA-256 后将 FFmpeg 与 FFprobe 安装到缓存下的 `ffmpeg` 目录。安装包不包含解码器。也可将两个程序放在 Folio 可执行文件旁或加入 PATH。

FFmpeg 支持 ProRes 422 / 4444、HEVC、Animation 和 DNxHR 等 MOV 编码。大画面实时播放时长边最多 1920 像素，截帧与导出使用原生分辨率。透明通道取决于源编码和解码器支持。

## 视频剪藏

更新扩展后请刷新原有网页。在视频或播放器覆盖层右键，可抓取当前帧或收录视频。时间与标题作为卡片标签显示，不写入像素。优先抓取原尺寸 PNG。跨域限制下仅裁剪当前标签页内完整可见的视频区域，画质与遮挡取决于屏幕显示。无法定位跨域嵌入播放器时请打开视频原页。

支持公网 MP4、MOV、WebM 直链和哔哩哔哩可用的渐进式 MP4，文件上限 200 MiB。登录限制、加密或分片播放可能阻止下载。

## 无限画布

双击空白处或按 Ctrl+F 打开添加面板。推荐按图片、视频排序，可切换分类或文件夹，输入 `@` 搜索全部类型。滚轮以指针为中心缩放（5%–3200%）。双击图片或视频聚焦，再次双击还原视口。右键「聚焦选中项」可一次框入整个选区。中键、右键或空格配合拖动平移。Ctrl+Z 和 Ctrl+Y 撤销与重做。

| 操作 | 使用方式 |
| --- | --- |
| 外部素材 | 拖入图片、视频或按 Ctrl+V 粘贴文件、位图和文字。文字生成便签。媒体原件先放在缩略图目录旁的 `board-external` 中。右键外部项 → 导入到素材库，会将选中外部项复制到库根目录并保留画布效果。 |
| 画布视频 | 选中或播放时显示底部控制条。点击或拖动进度条定位，保持播放或暂停状态。蓝色短线标记已缓存的深度帧。 |
| 缩放选中项 | 拖动图片或视频的边缘或角落等比缩放。便签拖边可单独调整宽高，拖角等比缩放。裁切模式显示裁切手柄。 |
| 便签 | 右键空白处新建，双击已有便签编辑。展开字体菜单预览四种字体，用 − 和 + 调整字号。工具条还可调整加粗、对齐、字色和背景。点击外部或 Esc 保存。 |
| 矢量标注 | 右键选择「画笔标注」或按 B 打开画笔，E 切换橡皮擦。浮栏可选箭头、矩形、颜色和四档粗细。擦除命中整笔，Esc 退出。 |
| 图片处理 | H 水平翻转，G 灰度，C 进入裁切，拖动边界后确认。右键图片选择「调色盘…」。 |
| 调色 | Lift、Gamma、Gain 分别调整暗部、中间调与高光。拖动圆点改变偏色，下方滑块改变主明度或增益。另有曝光、对比度、饱和度、色温和色调。双击控件复位。调色与深度滑块可点击数值直接输入，Enter 或失焦确认，Esc 取消。 |
| 调色蒙版 | 支持椭圆、矩形、线性渐变及反选。拖动中心移动蒙版，拖动边点改变宽高，拖动角点等比缩放，拖动圆柄旋转。线性渐变的方向柄可同时调整角度和羽化。参考框仅用于编辑。 |
| 排列与对齐 | 右键多选项，紧密排布、横排、竖排或按边缘及中心对齐。一次撤销恢复整个选区。空白处右键「紧密排布」整理全画布。 |
| 导出拼图 | 框选至少两项，右键已选项 → 导出拼图 PNG…。选择长边 1920 或 2560 像素。深色背景留 24 像素边距，透明背景无边距。默认紧贴拼图，空隙固定为 24 像素。紧贴模式只收窄过大的空隙，保留相对大小和叠加标注。「保持画布原位」保留所有空隙。可直接复制 RGBA 位图或保存 PNG，Enter 保存，Esc 取消。 |
| 无损复制 | 单选画布图片后按 Ctrl+C 或使用「复制无损原图」。从源文件解码，依次裁切、翻转、调色、灰度，按裁切区域的原分辨率写入 RGBA8 位图。需要原始文件字节时使用「复制文件」。 |

## 实现入口

`src/board.rs` 管理视口、选择和撤销历史。`src/board/notes.rs` 在 note 的 crop_json 中保存样式。`src/board/paint.rs` 将世界坐标与笔触参数写入 stroke 的 note_text。`src/board/grading.rs` 管理调色交互，图片参数保存在可空的 grade_json 中。`src/grade.rs` 的颜色计算由 `src/media.rs` 的预览与全分辨率复制共同调用。所有编辑只影响画布项。

外部项依赖本机缓存。迁移缓存位置时请同时迁移 `board-external`，或先将所需素材导入库。导入后保留缓存副本以支持撤销。

### AI 深度贴图

画布内右击单张图片或视频，打开「深度贴图…」。双击滑块复位，松手记录一次撤销。纯深度和叠加共用推理结果。导出始终使用灰度通道，遵循裁切与水平翻转，不写入素材。深度导出默认后缀为 `_depth`，序列从 `原名_depth_000001.png` 开始。拼图与深度导出仅在重名时提示覆盖、自动递进命名或取消，禁止覆盖源素材。序列统一递进前缀，例如 `原名_depth_1_000001.png`。取消序列导出会保留已完成的 PNG。

- 首次安装从 Hugging Face 下载（失败时尝试 hf-mirror.com），离线导入同一 FP32 文件。模型与精度按画布项保存，默认 Base、精细 1080p。仅安装 Large 时，新项目自动使用 Large。大图采用全局引导分块融合，显存不足可回退 CPU。
- [Base](https://huggingface.co/onnx-community/depth-anything-v2-base/blob/bbfd1e8453c8cdeca624459b8f5b27a9549e4f02/onnx/model.onnx) SHA-256 `dab40f67d5ead5e0ed52acfae41a717a708b02bc57f6cb761c5de828f26a7289`
- [Large](https://huggingface.co/onnx-community/depth-anything-v2-large/blob/0306443f3d6bd5eab8723897d5201f2c8aac95de/onnx/model.onnx) SHA-256 `a93aa89b5e92e30e0afbe0f7c3ec692b35cfca791ae9004a190fb0ca2010e905`
- Windows x64 首次下载另需约 220 MB。离线机器可在模型旁放置 Microsoft.ML.OnnxRuntime.DirectML 1.22.0 NuGet 包的 `runtimes/win-x64/native/{onnxruntime.dll,onnxruntime_providers_shared.dll}` 和 Microsoft.AI.DirectML 1.15.4 的 `bin/x64-win/DirectML.dll`，按固定摘要校验后导入。已有应用同目录运行时优先。Linux 需自行提供 ONNX Runtime 1.22，设置 `ORT_DYLIB_PATH` 为动态库绝对路径。
- 预览缓存位于缩略图缓存同一根目录的 `depth` 下，静态图内存保留 32 份，磁盘保留 128 份。模型和运行时不进入安装包。
- 播放时自动单次推理，滚动缓存最多 360 帧 16 位深度数据，暂停、逐帧查看和导出时使用所选精度。移除画布项、删除画布或删除库中素材时清理对应缓存。设置中清空缓存也会清除深度贴图，保留模型。
- Windows 序列导出优先使用 Media Foundation。其他平台需要 FFmpeg 和 ffprobe。MP4 需要 FFmpeg 的 libx264 编码器，按源平均帧率输出无声恒帧率视频。平均帧率不可用时使用素材帧率，仍未知时使用 30 fps。奇数尺寸用 yuv444p 保留尺寸。需要逐帧无损通道时使用 PNG 序列。
