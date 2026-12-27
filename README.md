# Folio

Local-first visual & media asset manager built with **Tauri v2 (Rust + React / TypeScript / Tailwind CSS)**.

## Features

- **Eagle-inspired 3-pane workspace**: Collapsible sidebar, clean waterfall / grid / lightweight list views, collapsible filter bar, and right inspector drawer for file info, tags, rating, and multi-line notes.
- **Direct OS drag-out (no drag buttons)**: Grab any asset card directly to move into a sidebar folder, or drag past the window edge to hand off lossless original files to Photoshop, Figma, Premiere, Jianying, WeChat, or File Explorer.
- **Single-click in-canvas preview**: Click a video, document, 3D model, or audio asset to expand it inside the center canvas while keeping the left folder tree and right info/notes drawer open.
- **Searchable right-click context menu**: Instant search inside the context menu for video frame capture (`设置当前画面为视频封面`, `拷贝当前画面`, `保存当前画面`), open in default app, reveal in explorer, move to folder, pin, rename, copy file/path, and synced deletion.
- **1:1 Local Disk ↔ Google Drive real-time sync**: Creating subfolders, moving, renaming, or deleting files mirrors directly on your local filesystem and Google Drive (with Trash or permanent deletion policy).
- **Lightweight File-Type UI**: Unified visual cards & 1.65px outline icons for images, videos, PDF, Excel, PPT, TXT/MD, Blender/3D, audio, and design projects.
- **Built-in Check for Updates**: Checks GitHub Releases automatically/manually and downloads + launches the Windows NSIS installer with live progress.

## Collaboration & Release Rules

- Read **[AGENTS.md](./AGENTS.md)** for UI/UX design invariants, SemVer bump rules, build/test commands, and Windows NSIS release instructions.
- Read **[HANDOFF_LOG.md](./HANDOFF_LOG.md)** for newest-first release notes, modified files, known limitations, and the next roadmap items across sessions and AI models.

## Development

```bash
npm install
npm run tauri dev
```

Build frontend only:

```bash
npm run build
```

Run Rust checks & tests:

```bash
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```
