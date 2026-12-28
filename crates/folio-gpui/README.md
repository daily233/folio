# Folio GPUI 0.4.3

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
- CG 探索支持分页和可选自动英译。详情画布可滚轮缩放、双击切换倍率及拖动平移。剪藏插件从固定目录加载后会随桌面版本同步，旧版首次升级可能需要手动重载。

## 无限画布

双击空白处或按 Ctrl+F 打开添加面板。推荐按图片、视频排序，可切换分类或文件夹，输入 `@` 搜索全部类型。滚轮缩放，中键、右键或空格配合拖动平移。Ctrl+Z 和 Ctrl+Y 撤销与重做。

| 操作 | 使用方式 |
| --- | --- |
| 便签 | 右键空白处新建，双击已有便签编辑。工具条调整字体、字号、加粗、对齐、字色和背景。点击外部或 Esc 保存。 |
| 矢量标注 | B 打开画笔，E 切换橡皮擦。浮栏可选箭头、矩形、颜色和四档粗细。擦除命中整笔，Esc 退出。 |
| 图片处理 | H 水平翻转，G 灰度，C 进入裁切，拖动边界后确认。右键图片选择「调色盘…」。 |
| 调色 | Lift、Gamma、Gain 分别调整暗部、中间调与高光。拖动圆点改变偏色，下方滑块改变主明度或增益。另有曝光、对比度、饱和度、色温和色调。双击控件复位。 |
| 无损复制 | 单选画布图片后按 Ctrl+C 或使用「复制无损原图」。从源文件解码，依次裁切、翻转、调色、灰度，按裁切区域的原分辨率写入 RGBA8 位图。需要原始文件字节时使用「复制文件」。 |

## 实现入口

`src/board.rs` 管理视口、选择和撤销历史。`src/board/notes.rs` 在 note 的 crop_json 中保存样式。`src/board/paint.rs` 将世界坐标与笔触参数写入 stroke 的 note_text。`src/board/grading.rs` 管理调色交互，图片参数保存在可空的 grade_json 中。`src/grade.rs` 的颜色计算由 `src/media.rs` 的预览与全分辨率复制共同调用。所有编辑只影响画布项。
