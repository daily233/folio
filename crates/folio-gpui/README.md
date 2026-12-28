# Folio GPUI 0.4.0

独立原生客户端，默认启用桌面功能。与 Tauri 共用本机配置和库内 SQLite。首次试用建议先备份资产库，并关闭另一个客户端，避免同时修改文件。GPUI 独立运行 Drive 授权与同步队列、回环剪藏服务、文件监听和更新检查。云盘优先开启时须先完成 Drive 上传才写入本地。

在仓库根目录使用 stable Rust 执行以下命令。

```sh
cargo run --locked --manifest-path crates/folio-gpui/Cargo.toml
cargo test --locked --manifest-path crates/folio-gpui/Cargo.toml
cargo test --locked --manifest-path crates/folio-gpui/Cargo.toml --no-default-features
```

最后一条仅运行逻辑测试，无需图形开发库。Windows Release 使用 Windows SDK 的 fxc.exe。Linux 构建需要 XKB Common 及其 X11 开发库。保留本包 Cargo.lock，更新时特别检查 zed-async-tar 引入的 xattr 0.2.3 与 libc 的 ENOATTR 兼容性。

- 在文件夹分类下导入到该文件夹，其他分类导入到根目录。移动模式会移走源文件。文件夹旁的加号在当前目录创建自动避重的“新建文件夹”。
- 搜索支持文件名、备注、标签、全拼、首字母。空格连接多个条件，输入 `#旅行 上海` 可筛选有完整标签“旅行”且包含“上海”的素材。
- 单击选择图片，再次单击预览。其他格式单击预览。Ctrl 或 Shift 单击切换多选。Space 切换预览，方向键切换素材，Esc 返回，F5 重扫。点击卡片后使用快捷键，输入框编辑时不会触发素材删除。
- Delete 按设置中的删除模式处理整个选区。永久删除需要在右下角确认。设置中的模式会写回共享配置，也影响下次启动的 Tauri。
- 图像预览最长边 2048 px，缩略图最长边 300 px。Ctrl+C 复制原图像素，非图片复制文件。右键可分别复制文件和路径。多选两个图片或视频后点击双屏对比。
- 新建参考画布后，在空白处双击或用 Ctrl+F 搜索，按中键拖动平移，滚轮缩放。裁切开关保留中心 80%，再按一次恢复。便签和画布名称编辑后点击确认。
- Windows 使用 Media Foundation 读取视频帧，使用 Windows.Data.Pdf 显示页面。视频可回退到本机 FFmpeg，当前仅播放画面。Linux 使用 FFmpeg 和 PDF 正文视图。Office 支持结构化限量预览，表格每页签最多 200 行、50 列。
- CG 探索的在线补译会把词典未覆盖的中文片段提交给 MyMemory，可切换到仅离线。云盘优先仅保护网络收录，上传失败不保存素材。切换库、改名、编辑元数据与删除均会修改实际本地资产库。
