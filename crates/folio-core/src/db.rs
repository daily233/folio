pub mod annotations;
mod boards;
use crate::models::{Asset, DriveConfig, FolderNode, SyncLogEntry};
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;
use std::path::Path;

pub trait Cleanup {
    fn remove(cache: Option<&Self>, covers: Option<&Path>, ids: &[&str]) -> std::io::Result<()>;
}
impl Cleanup for () {
    fn remove(_: Option<&Self>, covers: Option<&Path>, ids: &[&str]) -> std::io::Result<()> {
        crate::thumbnails::remove(covers, ids)
    }
}
pub type VaultDb = Database<()>;
pub type Fingerprint = (String, u64, String, bool, bool, bool);
pub struct Database<C: Cleanup> {
    pub(crate) conn: Connection,
    pub cache: Option<C>,
    covers: Option<std::path::PathBuf>,
}

impl<C: Cleanup> Database<C> {
    pub fn batch<T>(&self, action: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let tx = rusqlite::Transaction::new_unchecked(
            &self.conn,
            rusqlite::TransactionBehavior::Immediate,
        )
        .map_err(|e| e.to_string())?;
        let value = action()?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(value)
    }
    pub fn list_asset_fingerprints(&self) -> Result<HashMap<String, Fingerprint>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT relative_path, id, size_bytes, modified_at, palette_json!='[]',
                    width IS NOT NULL AND height IS NOT NULL,
                    duration_sec IS NOT NULL OR fps IS NOT NULL OR codec IS NOT NULL
             FROM assets",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    (
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ),
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<_>>()
            .map_err(|e| e.to_string())
    }
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create db dir: {e}"))?;
        }
        let conn = Connection::open(db_path).map_err(|e| format!("open sqlite: {e}"))?;
        let db = Self {
            conn,
            cache: None,
            covers: db_path
                .parent()
                .filter(|dir| dir.ends_with(".folio"))
                .map(|dir| dir.join("covers")),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "
                PRAGMA busy_timeout=5000; PRAGMA synchronous=NORMAL; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-32000;
                PRAGMA journal_mode = WAL;
                PRAGMA foreign_keys = ON;
                CREATE TABLE IF NOT EXISTS tag_colors(tag TEXT PRIMARY KEY,color_key INTEGER NOT NULL);
                CREATE TABLE IF NOT EXISTS image_annotations (
                    id INTEGER PRIMARY KEY AUTOINCREMENT, asset_id TEXT NOT NULL REFERENCES assets(id) ON DELETE CASCADE,
                    x0 REAL NOT NULL, y0 REAL NOT NULL, x1 REAL NOT NULL, y1 REAL NOT NULL, text TEXT NOT NULL DEFAULT '',
                    CHECK (0 <= x0 AND x0 < x1 AND x1 <= 1 AND 0 <= y0 AND y0 < y1 AND y1 <= 1)
                );
                CREATE INDEX IF NOT EXISTS annotations_by_asset ON image_annotations(asset_id);
                CREATE TABLE IF NOT EXISTS boards (id TEXT PRIMARY KEY,name TEXT NOT NULL,viewport_json TEXT NOT NULL,global_grayscale INTEGER NOT NULL DEFAULT 0,created_at TEXT NOT NULL,updated_at TEXT NOT NULL);
                CREATE TABLE IF NOT EXISTS board_agent_state (
                    board_id TEXT PRIMARY KEY REFERENCES boards(id) ON DELETE CASCADE,
                    state_json TEXT NOT NULL, updated_at TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS board_graphs (board_id TEXT PRIMARY KEY REFERENCES boards(id) ON DELETE CASCADE, graph TEXT NOT NULL);
                CREATE TABLE IF NOT EXISTS board_items (id TEXT PRIMARY KEY,board_id TEXT NOT NULL REFERENCES boards(id) ON DELETE CASCADE,kind TEXT NOT NULL,asset_id TEXT REFERENCES assets(id) ON DELETE CASCADE,x REAL NOT NULL,y REAL NOT NULL,width REAL NOT NULL,height REAL NOT NULL,z_index INTEGER NOT NULL,flip_x INTEGER NOT NULL DEFAULT 0,flip_y INTEGER NOT NULL DEFAULT 0,grayscale INTEGER NOT NULL DEFAULT 0,crop_json TEXT,grade_json TEXT,depth_json TEXT,note_text TEXT NOT NULL DEFAULT '');
                CREATE INDEX IF NOT EXISTS by_board ON board_items(board_id);
                CREATE INDEX IF NOT EXISTS by_asset ON board_items(asset_id);

                CREATE TABLE IF NOT EXISTS folders (
                    id TEXT PRIMARY KEY,
                    parent_id TEXT,
                    name TEXT NOT NULL,
                    relative_path TEXT NOT NULL UNIQUE,
                    icon TEXT NOT NULL DEFAULT 'folder',
                    color TEXT NOT NULL DEFAULT '#60a5fa',
                    drive_folder_id TEXT,
                    cover_asset_id TEXT
                );

                CREATE TABLE IF NOT EXISTS pending_folder_names (
                    id TEXT PRIMARY KEY REFERENCES folders(id) ON DELETE CASCADE,
                    name TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS assets (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    relative_path TEXT NOT NULL UNIQUE,
                    abs_path TEXT NOT NULL,
                    folder_id TEXT NOT NULL DEFAULT '',
                    file_type TEXT NOT NULL,
                    format TEXT NOT NULL,
                    size_bytes INTEGER NOT NULL DEFAULT 0,
                    width INTEGER,
                    height INTEGER,
                    duration_sec REAL,
                    fps TEXT,
                    codec TEXT,
                    rating INTEGER NOT NULL DEFAULT 0,
                    pinned INTEGER NOT NULL DEFAULT 0,
                    tags_json TEXT NOT NULL DEFAULT '[]',
                    note TEXT NOT NULL DEFAULT '',
                    palette_json TEXT NOT NULL DEFAULT '[]',
                    cover_path TEXT,
                    drive_file_id TEXT,
                    sync_status TEXT NOT NULL DEFAULT 'local',
                    modified_at TEXT NOT NULL,
                    created_at TEXT NOT NULL DEFAULT ''
                );

                CREATE TABLE IF NOT EXISTS pending_metadata (
                    asset_id TEXT PRIMARY KEY REFERENCES assets(id) ON DELETE CASCADE
                );
                CREATE TABLE IF NOT EXISTS settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS sync_logs (
                    id TEXT PRIMARY KEY,
                    timestamp TEXT NOT NULL,
                    action TEXT NOT NULL,
                    detail TEXT NOT NULL,
                    status TEXT NOT NULL
                );
                ",
            )
            .map_err(|e| format!("init schema: {e}"))?;
        for (column, ty) in [
            ("grade_json", "TEXT"),
            ("depth_json", "TEXT"),
            ("flip_y", "INTEGER NOT NULL DEFAULT 0"),
        ] {
            let exists: bool = self
                .conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM pragma_table_info('board_items') WHERE name=?1)",
                    [column],
                    |row| row.get(0),
                )
                .map_err(|e| e.to_string())?;
            if !exists {
                self.conn
                    .execute(
                        &format!("ALTER TABLE board_items ADD COLUMN {column} {ty}"),
                        [],
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        let has_created: bool = self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('assets') WHERE name='created_at')",
                [],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if !has_created {
            self.conn
                .execute(
                    "ALTER TABLE assets ADD COLUMN created_at TEXT NOT NULL DEFAULT ''",
                    [],
                )
                .map_err(|e| e.to_string())?;
        }
        if !self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('assets') WHERE name='source_url')",
                [],
                |r| r.get::<_, bool>(0),
            )
            .map_err(|e| e.to_string())?
        {
            self.conn
                .execute("ALTER TABLE assets ADD COLUMN source_url TEXT", [])
                .map_err(|e| e.to_string())?;
        }
        self.conn.execute("CREATE UNIQUE INDEX IF NOT EXISTS assets_source ON assets(source_url) WHERE source_url IS NOT NULL",[]).map_err(|e|e.to_string())?;
        // Most opens (including background readers) need no write lock.
        if self
            .conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM settings WHERE key='rating_half_star_v1')",
                [],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|e| e.to_string())?
        {
            return Ok(());
        }
        // Claim the migration under the same immediate transaction as the update.
        self.batch(|| {
            let first = self
                .conn
                .execute(
                    "INSERT OR IGNORE INTO settings(key,value) VALUES ('rating_half_star_v1','1')",
                    [],
                )
                .map_err(|e| e.to_string())?;
            if first == 1 {
                self.conn
                    .execute(
                        "UPDATE assets SET rating = rating * 2 WHERE rating BETWEEN 1 AND 5",
                        [],
                    )
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        })
    }

    pub fn upsert_folder(
        &self,
        id: &str,
        parent_id: Option<&str>,
        name: &str,
        relative_path: &str,
        icon: &str,
        color: &str,
    ) -> Result<String, String> {
        if let Some(existing_id) = self
            .conn
            .query_row(
                "SELECT id FROM folders WHERE relative_path = ?1",
                params![relative_path],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|e| e.to_string())?
        {
            self.conn
                .execute(
                    "UPDATE folders SET parent_id = ?1, name = ?2 WHERE id = ?3",
                    params![parent_id, name, existing_id],
                )
                .map_err(|e| e.to_string())?;
            return Ok(existing_id);
        }

        self.conn
            .execute(
                "INSERT INTO folders (id, parent_id, name, relative_path, icon, color)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, parent_id, name, relative_path, icon, color],
            )
            .map_err(|e| e.to_string())?;
        Ok(id.to_string())
    }

    /// Update paths in place to keep board links, metadata and Drive IDs intact.
    /// Match a literal prefix including the separator, never SQL wildcards.
    pub fn rename_folder_tree(
        &self,
        root: &Path,
        id: &str,
        old: &str,
        new: &str,
        name: &str,
    ) -> Result<(), String> {
        let prefix = format!("{old}/");
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,relative_path FROM assets WHERE substr(relative_path,1,length(?1))=?1",
            )
            .map_err(|e| e.to_string())?;
        let paths = stmt
            .query_map([&prefix], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let n = self
            .conn
            .execute(
                "UPDATE folders SET name=?1,relative_path=?2 WHERE id=?3 AND relative_path=?4",
                params![name, new, id, old],
            )
            .map_err(|e| e.to_string())?;
        if n != 1 {
            return Err("目录已变化，请刷新后重试".into());
        }
        self.conn.execute("UPDATE folders SET relative_path=?1 || substr(relative_path,length(?2)) WHERE substr(relative_path,1,length(?2))=?2",params![new,prefix]).map_err(|e|e.to_string())?;
        let mut update = self
            .conn
            .prepare("UPDATE assets SET relative_path=?1,abs_path=?2 WHERE id=?3")
            .map_err(|e| e.to_string())?;
        for (asset, path) in paths {
            let rel = format!("{new}{}", &path[old.len()..]);
            let abs = rel.split('/').fold(root.to_path_buf(), |p, n| p.join(n));
            update
                .execute(params![rel, abs.to_string_lossy(), asset])
                .map_err(|e| e.to_string())?;
        }
        self.conn
            .execute(
                "INSERT OR REPLACE INTO pending_folder_names(id,name) VALUES(?1,?2)",
                params![id, name],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub fn update_folder_style(
        &self,
        folder_id: &str,
        icon: &str,
        color: &str,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE folders SET icon = ?1, color = ?2 WHERE id = ?3",
                params![icon, color, folder_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_folder_cover(&self, folder_id: &str, asset_id: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE folders SET cover_asset_id = ?1 WHERE id = ?2",
                params![asset_id, folder_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_folder_drive_id(&self, folder_id: &str, drive_id: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE folders SET drive_folder_id = ?1 WHERE id = ?2",
                params![drive_id, folder_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_folder_by_id(&self, folder_id: &str) -> Result<Option<FolderNode>, String> {
        self.conn
            .query_row(
                "SELECT id, parent_id, name, relative_path, icon, color, drive_folder_id, cover_asset_id
                 FROM folders WHERE id = ?1",
                params![folder_id],
                |r| {
                    Ok(FolderNode {
                        id: r.get(0)?,
                        parent_id: r.get(1)?,
                        name: r.get(2)?,
                        relative_path: r.get(3)?,
                        icon: r.get(4)?,
                        color: r.get(5)?,
                        drive_folder_id: r.get(6)?,
                        cover_asset_id: r.get(7)?,
                        children: Vec::new(),
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    pub fn list_folder_tree(&self) -> Result<Vec<FolderNode>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, parent_id, name, relative_path, icon, color, drive_folder_id, cover_asset_id
                 FROM folders ORDER BY relative_path ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows: Vec<FolderNode> = stmt
            .query_map([], |r| {
                Ok(FolderNode {
                    id: r.get(0)?,
                    parent_id: r.get(1)?,
                    name: r.get(2)?,
                    relative_path: r.get(3)?,
                    icon: r.get(4)?,
                    color: r.get(5)?,
                    drive_folder_id: r.get(6)?,
                    cover_asset_id: r.get(7)?,
                    children: Vec::new(),
                })
            })
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();

        Ok(build_tree(rows))
    }

    pub fn delete_folder_by_prefix(&self, relative_path: &str) -> Result<Vec<String>, String> {
        let prefix = format!("{}/", relative_path);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT drive_folder_id FROM folders WHERE relative_path = ?1 OR instr(relative_path, ?2) = 1",
            )
            .map_err(|e| e.to_string())?;
        let drive_ids: Vec<String> = stmt
            .query_map(params![relative_path, prefix], |r| {
                r.get::<_, Option<String>>(0)
            })
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .flatten()
            .collect();

        let mut query = self
            .conn
            .prepare("SELECT id FROM assets WHERE instr(relative_path, ?1) = 1")
            .map_err(|e| e.to_string())?;
        let ids = query
            .query_map([&prefix], |r| r.get::<_, String>(0))
            .map_err(|e| e.to_string())?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        let ids = ids.iter().map(String::as_str).collect::<Vec<_>>();
        self.remove_thumbnails(&ids)?;
        self.prune_asset_edges(&ids)?;
        self.conn
            .execute(
                "DELETE FROM assets WHERE instr(relative_path, ?1) = 1",
                params![format!("{}/", relative_path)],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "DELETE FROM folders WHERE relative_path = ?1 OR instr(relative_path, ?2) = 1",
                params![relative_path, prefix],
            )
            .map_err(|e| e.to_string())?;
        Ok(drive_ids)
    }

    pub fn prune_missing_folders(&self, existing_rel_paths: &[String]) -> Result<(), String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, relative_path FROM folders")
            .map_err(|e| e.to_string())?;
        let all: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();

        let keep: std::collections::HashSet<_> = existing_rel_paths.iter().collect();
        for (id, rel) in all {
            if !keep.contains(&rel) {
                self.conn
                    .execute("DELETE FROM folders WHERE id = ?1", params![id])
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn upsert_scanned_asset(&self, asset: &Asset) -> Result<String, String> {
        let mut stmt=self.conn.prepare_cached(
            "INSERT INTO assets (
                id, name, relative_path, abs_path, folder_id, file_type, format,
                size_bytes, width, height, duration_sec, fps, codec,
                rating, pinned, tags_json, note, palette_json, cover_path,
                drive_file_id, sync_status, modified_at, created_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23
             ) ON CONFLICT(relative_path) DO UPDATE SET
                name=excluded.name, abs_path=excluded.abs_path, folder_id=excluded.folder_id,
                file_type=excluded.file_type, format=excluded.format, size_bytes=excluded.size_bytes,
                width=excluded.width, height=excluded.height, duration_sec=excluded.duration_sec,
                fps=excluded.fps, codec=excluded.codec, palette_json=excluded.palette_json,
                modified_at=excluded.modified_at,
                created_at=coalesce(nullif(excluded.created_at,''),assets.created_at) RETURNING id"
        ).map_err(|e|e.to_string())?;
        stmt.query_row(
            params![
                asset.id,
                asset.name,
                asset.relative_path,
                asset.abs_path,
                asset.folder_id,
                asset.file_type,
                asset.format,
                asset.size_bytes,
                asset.width,
                asset.height,
                asset.duration_sec,
                asset.fps,
                asset.codec,
                asset.rating.min(10),
                asset.pinned,
                serde_json::json!(asset.tags).to_string(),
                asset.note,
                serde_json::json!(asset.palette).to_string(),
                asset.cover_path,
                asset.drive_file_id,
                asset.sync_status,
                asset.modified_at,
                asset.created_at
            ],
            |row| row.get(0),
        )
        .map_err(|e| e.to_string())
    }

    pub fn prune_missing_assets(
        &self,
        existing_rel_paths: &[String],
    ) -> Result<Vec<Asset>, String> {
        let existing: std::collections::HashSet<_> = existing_rel_paths.iter().collect();
        let removed: Vec<_> = self
            .list_assets()?
            .into_iter()
            .filter(|a| !existing.contains(&a.relative_path))
            .collect();
        self.delete_rows(&removed)?;
        Ok(removed)
    }

    pub fn list_assets(&self) -> Result<Vec<Asset>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, relative_path, abs_path, folder_id, file_type, format,
                        size_bytes, width, height, duration_sec, fps, codec,
                        rating, pinned, tags_json, note, palette_json, cover_path,
                        drive_file_id, sync_status, modified_at, created_at,source_url
                 FROM assets
                 ORDER BY pinned DESC, modified_at DESC",
            )
            .map_err(|e| e.to_string())?;

        let list = stmt
            .query_map([], map_asset_row)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        Ok(list)
    }

    pub fn assets_at(
        &self,
        paths: &std::collections::HashSet<String>,
    ) -> Result<Vec<Asset>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, name, relative_path, abs_path, folder_id, file_type, format,
                        size_bytes, width, height, duration_sec, fps, codec,
                        rating, pinned, tags_json, note, palette_json, cover_path,
                        drive_file_id, sync_status, modified_at, created_at,source_url
                 FROM assets WHERE relative_path = ?1",
            )
            .map_err(|e| e.to_string())?;
        let mut result = vec![];
        for path in paths {
            if let Some(a) = stmt
                .query_row([path], map_asset_row)
                .optional()
                .map_err(|e| e.to_string())?
            {
                result.push(a);
            }
        }
        Ok(result)
    }

    pub fn get_asset(&self, asset_id: &str) -> Result<Option<Asset>, String> {
        self.conn
            .prepare_cached(
                "SELECT id, name, relative_path, abs_path, folder_id, file_type, format,
                        size_bytes, width, height, duration_sec, fps, codec,
                        rating, pinned, tags_json, note, palette_json, cover_path,
                        drive_file_id, sync_status, modified_at, created_at,source_url
                 FROM assets WHERE id = ?1",
            )
            .map_err(|e| e.to_string())?
            .query_row(params![asset_id], map_asset_row)
            .optional()
            .map_err(|e| e.to_string())
    }

    pub fn save_palette(&self, id: &str, values: &[String]) -> Result<(), String> {
        let colors = crate::clip::clean_palette(values);
        if !colors.is_empty() {
            self.conn
                .execute(
                    "UPDATE assets SET palette_json=? WHERE id=?",
                    (serde_json::json!(colors).to_string(), id),
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn update_asset_meta(
        &self,
        asset_id: &str,
        name: Option<&str>,
        relative_path: Option<&str>,
        abs_path: Option<&str>,
        tags: Option<&[String]>,
        note: Option<&str>,
        rating: Option<u8>,
        pinned: Option<bool>,
    ) -> Result<(), String> {
        if let Some(n) = name {
            self.conn
                .execute(
                    "UPDATE assets SET name = ?1 WHERE id = ?2",
                    params![n, asset_id],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(rp) = relative_path {
            self.conn
                .execute(
                    "UPDATE assets SET relative_path = ?1 WHERE id = ?2",
                    params![rp, asset_id],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(ap) = abs_path {
            self.conn
                .execute(
                    "UPDATE assets SET abs_path = ?1 WHERE id = ?2",
                    params![ap, asset_id],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(t) = tags {
            let json = serde_json::to_string(t).unwrap_or_else(|_| "[]".into());
            self.conn
                .execute(
                    "UPDATE assets SET tags_json = ?1 WHERE id = ?2",
                    params![json, asset_id],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(nt) = note {
            self.conn
                .execute(
                    "UPDATE assets SET note = ?1 WHERE id = ?2",
                    params![nt, asset_id],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(rt) = rating {
            self.conn
                .execute(
                    "UPDATE assets SET rating = ?1 WHERE id = ?2",
                    params![rt.min(10), asset_id],
                )
                .map_err(|e| e.to_string())?;
        }
        if let Some(pn) = pinned {
            self.conn
                .execute(
                    "UPDATE assets SET pinned = ?1 WHERE id = ?2",
                    params![if pn { 1 } else { 0 }, asset_id],
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn update_asset_location(
        &self,
        asset_id: &str,
        folder_id: &str,
        relative_path: &str,
        abs_path: &str,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE assets SET folder_id = ?1, relative_path = ?2, abs_path = ?3, name=?5 WHERE id = ?4",
                params![folder_id, relative_path, abs_path, asset_id,relative_path.rsplit('/').next()],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_asset_cover(&self, asset_id: &str, cover_path: &str) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE assets SET cover_path = ?1 WHERE id = ?2",
                params![cover_path, asset_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn set_asset_drive_state(
        &self,
        asset_id: &str,
        drive_file_id: Option<&str>,
        sync_status: &str,
    ) -> Result<(), String> {
        self.conn
            .execute(
                "UPDATE assets SET drive_file_id = COALESCE(?1, drive_file_id), sync_status = ?2 WHERE id = ?3",
                params![drive_file_id, sync_status, asset_id],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn remove_thumbnails(&self, ids: &[&str]) -> Result<(), String> {
        // Earlier GPUI covers used an independent UUID instead of the asset prefix.
        if let Some(dir) = self
            .covers
            .as_ref()
            .filter(|d| d.is_dir() && !d.is_symlink())
        {
            let mut query = self
                .conn
                .prepare("SELECT cover_path FROM assets WHERE id=?1")
                .map_err(|e| e.to_string())?;
            for id in ids {
                if let Ok(Some(path)) = query.query_row([id], |r| r.get::<_, Option<String>>(0)) {
                    let p = Path::new(&path);
                    if p.parent() == Some(dir)
                        && p.file_stem()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| uuid::Uuid::parse_str(n).is_ok())
                        && p.is_file()
                    {
                        std::fs::remove_file(p).map_err(|e| e.to_string())?;
                    }
                }
            }
        }
        C::remove(self.cache.as_ref(), self.covers.as_deref(), ids)
            .map_err(|e| format!("清理缩略图失败：{e}"))
    }

    pub fn delete_rows(&self, removed: &[Asset]) -> Result<(), String> {
        let ids = removed.iter().map(|a| a.id.as_str()).collect::<Vec<_>>();
        self.remove_thumbnails(&ids)?;
        self.prune_asset_edges(&ids)?;
        let mut stmt = self
            .conn
            .prepare("DELETE FROM assets WHERE id = ?1")
            .map_err(|e| e.to_string())?;
        for a in removed {
            stmt.execute(params![a.id]).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    pub fn get_drive_config(&self) -> Result<DriveConfig, String> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'drive_config'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())?;
        match raw {
            Some(s) => serde_json::from_str(&s).map_err(|e| e.to_string()),
            None => Ok(DriveConfig::default()),
        }
    }

    pub fn save_drive_config(&self, cfg: &DriveConfig) -> Result<(), String> {
        let json = serde_json::to_string(cfg).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT INTO settings (key, value) VALUES ('drive_config', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![json],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn append_sync_log(
        &self,
        action: &str,
        detail: &str,
        status: &str,
    ) -> Result<SyncLogEntry, String> {
        let entry = SyncLogEntry {
            id: uuid::Uuid::new_v4().to_string(),
            timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
            action: action.to_string(),
            detail: detail.to_string(),
            status: status.to_string(),
        };
        self.conn
            .execute(
                "INSERT INTO sync_logs (id, timestamp, action, detail, status) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![entry.id, entry.timestamp, entry.action, entry.detail, entry.status],
            )
            .map_err(|e| e.to_string())?;
        let _ = self.conn.execute(
            "DELETE FROM sync_logs WHERE rowid NOT IN (SELECT rowid FROM sync_logs ORDER BY rowid DESC LIMIT 40)",
            [],
        );
        Ok(entry)
    }

    pub fn list_sync_logs(&self) -> Result<Vec<SyncLogEntry>, String> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, timestamp, action, detail, status FROM sync_logs ORDER BY rowid DESC LIMIT 25")
            .map_err(|e| e.to_string())?;
        let list = stmt
            .query_map([], |r| {
                Ok(SyncLogEntry {
                    id: r.get(0)?,
                    timestamp: r.get(1)?,
                    action: r.get(2)?,
                    detail: r.get(3)?,
                    status: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        Ok(list)
    }
}

fn map_asset_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Asset> {
    let tags_json: String = r.get(15)?;
    let palette_json: String = r.get(17)?;
    // Older libraries cached these extensions as documents and skip unchanged files on scan.
    let format: String = r.get(6)?;
    let mut file_type: String = r.get(5)?;
    if file_type == "doc" && matches!(format.as_str(), "WMA" | "OPUS") {
        file_type = "audio".into()
    }
    Ok(Asset {
        id: r.get(0)?,
        name: r.get(1)?,
        relative_path: r.get(2)?,
        abs_path: r.get(3)?,
        folder_id: r.get(4)?,
        file_type,
        format,
        size_bytes: r.get::<_, i64>(7)?.max(0) as u64,
        width: r.get(8)?,
        height: r.get(9)?,
        duration_sec: r.get(10)?,
        fps: r.get(11)?,
        codec: r.get(12)?,
        rating: r.get(13)?,
        pinned: r.get::<_, i64>(14)? != 0,
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
        note: r.get(16)?,
        source_url: r.get(23)?,
        palette: serde_json::from_str(&palette_json).unwrap_or_default(),
        cover_path: r.get(18)?,
        drive_file_id: r.get(19)?,
        sync_status: r.get(20)?,
        modified_at: r.get(21)?,
        created_at: r.get(22)?,
    })
}

fn build_tree(flat: Vec<FolderNode>) -> Vec<FolderNode> {
    let mut children_map: HashMap<Option<String>, Vec<FolderNode>> = HashMap::new();
    for node in flat {
        children_map
            .entry(node.parent_id.clone())
            .or_default()
            .push(node);
    }

    fn attach(
        parent_id: Option<String>,
        map: &mut HashMap<Option<String>, Vec<FolderNode>>,
    ) -> Vec<FolderNode> {
        let mut list = map.remove(&parent_id).unwrap_or_default();
        for node in &mut list {
            node.children = attach(Some(node.id.clone()), map);
        }
        list
    }

    attach(None, &mut children_map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_folder_preserves_descendants_and_drive_identity() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let db = VaultDb::open(&root.join(".test.db")).unwrap();
        for dir in ["图_%", "图_%/child", "图ab"] {
            std::fs::create_dir(root.join(dir)).unwrap();
            db.upsert_folder(dir, None, dir, dir, "lamp", "#fff")
                .unwrap();
            db.set_folder_drive_id(dir, dir).unwrap();
        }
        std::fs::write(root.join("图_%/child/a.png"), "test").unwrap();
        crate::scanner::scan_import(root, &db, &["图_%/child/a.png".into()].into()).unwrap();
        let id = db.list_assets().unwrap()[0].id.clone();
        db.batch(|| db.rename_folder_tree(root, "图_%", "图_%", "新名", "新名"))
            .unwrap();
        let child = db.get_folder_by_id("图_%/child").unwrap().unwrap();
        assert_eq!(child.relative_path, "新名/child");
        assert_eq!(child.drive_folder_id.as_deref(), Some("图_%/child"));
        assert_eq!(
            db.get_asset(&id).unwrap().unwrap().relative_path,
            "新名/child/a.png"
        );
        assert_eq!(
            db.get_folder_by_id("图ab").unwrap().unwrap().relative_path,
            "图ab"
        );
        let queued: String = db
            .conn
            .query_row("SELECT name FROM pending_folder_names", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(queued, "新名");
    }
    #[test]
    fn delete_literal_folder_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let db = VaultDb::open(&dir.path().join("test.db")).unwrap();
        for path in ["a_%", "a_%/child", "abc/child"] {
            db.upsert_folder(path, None, path, path, "lamp", "#ffffff")
                .unwrap();
            db.set_folder_drive_id(path, path).unwrap();
        }
        let mut deleted = db.delete_folder_by_prefix("a_%").unwrap();
        deleted.sort();
        assert_eq!(deleted, ["a_%", "a_%/child"]);
        assert!(db.get_folder_by_id("abc/child").unwrap().is_some());
    }

    #[test]
    fn migrate_boards_and_preserve_assets() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("library.db");
        let db = VaultDb::open(&path).unwrap();
        db.conn.execute_batch(r#"
            DROP TABLE board_items; DROP TABLE boards;
            INSERT INTO assets (id,name,relative_path,abs_path,folder_id,file_type,format,size_bytes,
                rating,pinned,tags_json,note,palette_json,drive_file_id,sync_status,modified_at)
            VALUES ('old','x.mov','x.mov','/x.mov','folder','video','MOV',123,
                5,1,'["tag"]','note','[]','drive','synced','2026');
        "#).unwrap();
        drop(db);
        let db = VaultDb::open(&path).unwrap();
        use crate::models::BoardItem;
        let asset = db.get_asset("old").unwrap().unwrap();
        assert!(db.list_boards().unwrap().is_empty());
        let id = db.create_board("A".into()).unwrap();
        db.rename_board(id.clone(), "B".into()).unwrap();
        assert_eq!(db.list_boards().unwrap()[0].name, "B");
        let mut board = db.get_board_detail(id.clone()).unwrap();
        board.global_grayscale = true;
        assert!(board.nodes.is_empty() && board.edges.is_empty());
        board.nodes.push(crate::models::BoardNode {
            id: "node".into(),
            prompt: "原图".into(),
            ..Default::default()
        });
        board.viewport_json = r#"{"k":2}"#.into();
        let reference = BoardItem {
            id: "ref".into(),
            kind: "video".into(),
            asset_id: Some(asset.id.clone()),
            x: -3.,
            y: 5.,
            width: 10.,
            height: 20.,
            z_index: 2,
            flip_x: true,
            flip_y: false,
            grayscale: true,
            depth_json: Some(r#"{"enabled":true}"#.into()),
            grade_json: Some(r#"{"exposure":0.5}"#.into()),
            crop_json: Some(r#"{"x":0,"y":0,"w":0.5,"h":1}"#.into()),
            note_text: String::new(),
        };
        let note = BoardItem {
            id: "note".into(),
            kind: "note".into(),
            asset_id: None,
            note_text: "镜头".into(),
            depth_json: None,
            grade_json: None,
            ..reference.clone()
        };
        board.items = vec![reference.clone(), note.clone()];
        db.save_board_state(board.clone()).unwrap();
        let saved = db.get_board_detail(id.clone()).unwrap();
        assert!(saved.global_grayscale);
        assert_eq!(saved.viewport_json, board.viewport_json);
        assert_eq!(saved.nodes, board.nodes);
        assert_eq!(saved.items, board.items);
        db.remove_board_items(id.clone(), vec![note.id.clone()])
            .unwrap();
        assert_eq!(
            db.get_board_detail(id.clone()).unwrap().items,
            [reference.clone()]
        );
        let ids = vec![asset.id.clone()];
        assert_eq!(db.boards_using_assets(&ids).unwrap(), 1);
        assert!(db
            .detach_board_items_for_assets(&ids, |_, _| Err("复制失败".into()))
            .is_err());
        assert_eq!(db.boards_using_assets(&ids).unwrap(), 1);
        db.detach_board_items_for_assets(&ids, |_, _| Ok("cache".into()))
            .unwrap();
        let mut detached = reference.clone();
        detached.asset_id = None;
        detached.note_text = "cache".into();
        assert_eq!(db.get_board_detail(id.clone()).unwrap().items, [detached]);
        assert_eq!(db.boards_using_assets(&ids).unwrap(), 0);
        db.delete_board(id.clone()).unwrap();
        assert!(db.get_board_detail(id).is_err());
        assert!(db.get_asset("old").unwrap().is_some());
        let id = db.create_board("C".into()).unwrap();
        db.add_assets_to_board(id.clone(), vec![reference.clone(), note.clone()])
            .unwrap();
        let other = db.create_board("Other".into()).unwrap();
        let mut second = reference.clone();
        second.id = "second".into();
        db.add_assets_to_board(other.clone(), vec![second]).unwrap();
        assert_eq!(db.boards_using_assets(&ids).unwrap(), 2);
        let mut linked = db.get_board_detail(id.clone()).unwrap();
        linked.edges.push(crate::models::BoardEdge {
            id: "wire".into(),
            from: crate::models::NodeEndpoint::ItemOutput {
                item_id: reference.id.clone(),
            },
            to: crate::models::NodeEndpoint::NodeRefImageIn {
                node_id: "receiver".into(),
            },
        });
        db.save_board_state(linked).unwrap();
        db.delete_rows(std::slice::from_ref(&asset)).unwrap();
        assert!(db.get_board_detail(id.clone()).unwrap().edges.is_empty());
        assert_eq!(
            db.get_board_detail(id.clone()).unwrap().items,
            [note.clone()]
        );
        db.upsert_scanned_asset(&asset).unwrap();
        db.add_assets_to_board(id.clone(), vec![reference]).unwrap();
        db.prune_missing_assets(&[]).unwrap();
        assert_eq!(db.get_board_detail(id).unwrap().items, [note]);
    }

    #[test]
    fn half_star_migration_and_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("library.db");
        {
            let db = VaultDb::open(&path).unwrap();
            db.conn
                .execute("DELETE FROM settings WHERE key='rating_half_star_v1'", [])
                .unwrap();
            for n in 0u8..=5 {
                db.conn.execute("INSERT INTO assets(id,name,relative_path,abs_path,file_type,format,rating,modified_at)
                    VALUES (?1,?1,?1,?1,'image','PNG',?2,'today')", params![n.to_string(),n]).unwrap();
            }
        }
        for _ in 0..2 {
            let db = VaultDb::open(&path).unwrap();
            for n in 0u8..=5 {
                assert_eq!(db.get_asset(&n.to_string()).unwrap().unwrap().rating, n * 2);
            }
        }
        for rating in (0u8..=10).chain([255]) {
            let db = VaultDb::open(&path).unwrap();
            db.update_asset_meta("0", None, None, None, None, None, Some(rating), None)
                .unwrap();
            drop(db);
            let db = VaultDb::open(&path).unwrap();
            assert_eq!(db.get_asset("0").unwrap().unwrap().rating, rating.min(10));
        }
    }

    #[test]
    fn migrate_created_at_and_rescan() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("library.db");
        let db = VaultDb::open(&path).unwrap();
        db.conn.execute_batch(r#"
            DROP INDEX assets_source;
            ALTER TABLE assets DROP COLUMN source_url;
            ALTER TABLE assets DROP COLUMN created_at;
            INSERT INTO assets (id,name,relative_path,abs_path,folder_id,file_type,format,size_bytes,
                rating,pinned,tags_json,note,palette_json,drive_file_id,sync_status,modified_at)
            VALUES ('old','x.mov','x.mov','/x.mov','folder','video','MOV',123,
                5,1,'["tag"]','note','[]','drive','synced','2026');
        "#).unwrap();
        drop(db);
        let db = VaultDb::open(&path).unwrap();
        let mut asset = db.get_asset("old").unwrap().unwrap();
        assert!(asset.created_at.is_empty());
        asset.created_at = "2026-12-27 10:00".into();
        asset.codec = Some("AV1".into());
        asset.width = Some(3840);
        asset.height = Some(2160);
        asset.duration_sec = Some(32.);
        asset.fps = Some("60 fps".into());
        asset.tags.clear();
        asset.note.clear();
        asset.drive_file_id = None;
        asset.rating = 0;
        db.upsert_scanned_asset(&asset).unwrap();
        let saved = db.list_assets().unwrap().pop().unwrap();
        assert_eq!(saved.created_at, asset.created_at);
        assert_eq!(saved.codec, asset.codec);
        assert_eq!(saved.width, asset.width);
        assert_eq!(saved.height, asset.height);
        assert_eq!(saved.duration_sec, asset.duration_sec);
        assert_eq!(saved.fps, asset.fps);
        assert_eq!(saved.tags, ["tag"]);
        assert_eq!(saved.note, "note");
        assert_eq!(saved.rating, 5);
        assert_eq!(saved.folder_id, "folder");
        assert_eq!(saved.drive_file_id.as_deref(), Some("drive"));
    }

    #[test]
    fn folder_tree_and_asset_crud() {
        let tmp = std::env::temp_dir().join(format!("folio_test_{}.db", uuid::Uuid::new_v4()));
        let db = VaultDb::open(&tmp).unwrap();
        let root_id = db
            .upsert_folder("f1", None, "后期", "后期", "lamp", "#f87171")
            .unwrap();
        let child_id = db
            .upsert_folder(
                "f2",
                Some(&root_id),
                "遮罩",
                "后期/遮罩",
                "playBox",
                "#a78bfa",
            )
            .unwrap();
        let tree = db.list_folder_tree().unwrap();
        assert_eq!(tree.len(), 1);
        assert_eq!(tree[0].children.len(), 1);
        assert_eq!(tree[0].children[0].id, child_id);

        let asset = Asset {
            id: "a1".into(),
            name: "mask.mov".into(),
            relative_path: "后期/遮罩/mask.mov".into(),
            abs_path: "/tmp/后期/遮罩/mask.mov".into(),
            folder_id: child_id.clone(),
            file_type: "video".into(),
            format: "MOV".into(),
            size_bytes: 1024,
            width: Some(1920),
            height: Some(1080),
            duration_sec: Some(12.0),
            fps: Some("60 fps".into()),
            codec: None,
            rating: 5,
            pinned: false,
            tags: vec!["遮罩".into()],
            note: "test note".into(),
            source_url: None,
            palette: vec!["#a78bfa".into()],
            cover_path: None,
            drive_file_id: None,
            sync_status: "local".into(),
            created_at: String::new(),
            modified_at: "2026-12-26 20:00".into(),
        };
        db.upsert_scanned_asset(&asset).unwrap();
        assert_eq!(db.list_assets().unwrap().len(), 1);
        let _ = std::fs::remove_file(tmp);
    }
}

impl<C: Cleanup> Database<C> {
    pub fn remap_paths(&self, old: &Path, new: &Path) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| e.to_string())?;
        for asset in self.list_assets()? {
            let cover = asset
                .cover_path
                .as_deref()
                .and_then(|p| Path::new(p).strip_prefix(old).ok())
                .map(|p| new.join(p).to_string_lossy().into_owned());
            tx.execute(
                "UPDATE assets SET abs_path=?1,cover_path=?2 WHERE id=?3",
                params![
                    new.join(asset.relative_path).to_string_lossy(),
                    cover,
                    asset.id
                ],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }
    pub fn reset_drive_mapping(&self, cfg: &DriveConfig) -> Result<(), String> {
        self.commit_drive_config(cfg, true, || Ok(()))
    }
    pub fn commit_drive_config<T>(
        &self,
        cfg: &DriveConfig,
        reset: bool,
        finish: impl FnOnce() -> Result<T, String>,
    ) -> Result<T, String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|e| e.to_string())?;
        if reset {
            tx.execute_batch("DELETE FROM pending_folder_names; UPDATE folders SET drive_folder_id=NULL; UPDATE assets SET drive_file_id=NULL,sync_status='local';").map_err(|e|e.to_string())?;
        }
        self.save_drive_config(cfg)?;
        let result = finish()?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(result)
    }
}

impl<C: Cleanup> Database<C> {
    pub fn tag_colors(&self) -> Result<std::collections::HashMap<String, usize>, String> {
        let mut st = self
            .conn
            .prepare("SELECT tag,color_key FROM tag_colors")
            .map_err(|e| e.to_string())?;
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?;
        rows.collect::<rusqlite::Result<_>>()
            .map_err(|e| e.to_string())
    }
    pub fn set_tag_color(&self, tag: &str, color: usize) -> Result<(), String> {
        self.conn
            .execute(
                "INSERT OR REPLACE INTO tag_colors VALUES(?,?)",
                (tag, color),
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
#[test]
fn tag_color_persists() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    VaultDb::open(&path)
        .unwrap()
        .set_tag_color("雨夜", 3)
        .unwrap();
    assert_eq!(
        VaultDb::open(&path).unwrap().tag_colors().unwrap()["雨夜"],
        3
    );
}

#[test]
fn migrate_legacy_board_grading_depth_and_flip() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("legacy.db");
    let db = Database::<()>::open(&path).unwrap();
    let id = db.create_board("Legacy".into()).unwrap();
    db.conn
        .execute("ALTER TABLE board_items DROP COLUMN depth_json", [])
        .unwrap();
    db.conn
        .execute("ALTER TABLE board_items DROP COLUMN grade_json", [])
        .unwrap();
    db.conn
        .execute("ALTER TABLE board_items DROP COLUMN flip_y", [])
        .unwrap();
    db.conn.execute("INSERT INTO board_items(id,board_id,kind,x,y,width,height,z_index,note_text) VALUES ('note',?1,'note',1,2,3,4,5,'原文')",[&id]).unwrap();
    drop(db);
    let db = Database::<()>::open(&path).unwrap();
    let item = db.get_board_detail(id).unwrap().items.remove(0);
    assert_eq!(item.note_text, "原文");
    assert!(item.depth_json.is_none());
    assert!(item.grade_json.is_none());
    let mut json = serde_json::to_value(&item).unwrap();
    assert!(!item.flip_y);
    json.as_object_mut().unwrap().remove("flip_y");
    json.as_object_mut().unwrap().remove("depth_json");
    json.as_object_mut().unwrap().remove("grade_json");
    assert_eq!(
        serde_json::from_value::<crate::models::BoardItem>(json).unwrap(),
        item
    );
}

#[test]
fn migrate_v043_preserves_grading_and_depth_on_reopen() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("v043.db");
    let db = Database::<()>::open(&path).unwrap();
    let id = db.create_board("Depth".into()).unwrap();
    db.conn
        .execute("ALTER TABLE board_items DROP COLUMN depth_json", [])
        .unwrap();
    db.conn
        .execute(
            "INSERT INTO board_items(id,board_id,kind,x,y,width,height,z_index,grade_json)
         VALUES ('still',?1,'image',1,2,3,4,5,?2)",
            [id.as_str(), r#"{"exposure":1}"#],
        )
        .unwrap();
    drop(db);
    let db = Database::<()>::open(&path).unwrap();
    let mut board = db.get_board_detail(id.clone()).unwrap();
    assert_eq!(
        board.items[0].grade_json.as_deref(),
        Some(r#"{"exposure":1}"#)
    );
    assert!(board.items[0].depth_json.is_none());
    board.items[0].flip_y = true;
    board.items[0].depth_json = Some(r#"{"enabled":true,"gamma":2}"#.into());
    db.save_board_state(board.clone()).unwrap();
    drop(db);
    let db = Database::<()>::open(&path).unwrap();
    assert_eq!(db.get_board_detail(id).unwrap().items, board.items);
}
