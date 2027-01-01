use super::*;
use crate::models::{Board, BoardItem};
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Graph {
    annotations: HashMap<String, Vec<super::annotations::Annotation>>,
    nodes: Vec<crate::models::BoardNode>,
    edges: Vec<crate::models::BoardEdge>,
    recipes: Vec<crate::models::BoardNode>,
    groups: Vec<crate::models::BoardGroup>,
    defaults: crate::models::ImageDefaults,
}
fn encode_graph(board: &Board) -> serde_json::Result<String> {
    serde_json::to_string(
        &serde_json::json!({"annotations":board.annotations,"nodes":board.nodes,"edges":board.edges,"recipes":board.recipes,"groups":board.groups,"defaults":board.defaults}),
    )
}
fn decode_graph(raw: &str) -> serde_json::Result<Graph> {
    if raw.trim_start().starts_with('[') {
        let (nodes, edges) = serde_json::from_str(raw)?;
        Ok(Graph {
            nodes,
            edges,
            ..Default::default()
        })
    } else {
        serde_json::from_str(raw)
    }
}
#[test]
fn graph_versions() {
    let old = decode_graph("[[],[]]").unwrap();
    assert!(old.groups.is_empty() && old.recipes.is_empty());
    let graph=decode_graph(r#"{"groups":[{"members":["a","b"]}],"recipes":[{"id":"a","prompt":"test"}],"defaults":{"resolution":"4K"}}"#).unwrap();
    assert_eq!(graph.groups[0].members.len(), 2);
    assert_eq!(graph.recipes[0].prompt, "test");
    assert_eq!(graph.defaults.resolution, "4K")
}
fn summary(r: &rusqlite::Row) -> rusqlite::Result<Board> {
    Ok(Board {
        id: r.get(0)?,
        name: r.get(1)?,
        viewport_json: r.get(2)?,
        global_grayscale: r.get(3)?,
        items: vec![],
        nodes: vec![],
        edges: vec![],
        groups: vec![],
        recipes: vec![],
        annotations: Default::default(),
        defaults: Default::default(),
    })
}
impl<C: Cleanup> Database<C> {
    /// Link every persisted placement of one staged image across boards.
    pub fn link_staged_image(&self, file: &str, asset: &str) -> Result<usize, String> {
        self.conn
            .execute(
                "UPDATE board_items SET asset_id=?2 WHERE kind='image' AND asset_id IS NULL
 AND CASE WHEN json_valid(note_text) THEN json_extract(note_text,'$.file') END = ?1
 AND EXISTS (SELECT 1 FROM assets WHERE id=?2)",
                rusqlite::params![file, asset],
            )
            .map_err(|e| e.to_string())
    }
    pub fn boards_using_assets(&self, ids: &[String]) -> Result<usize, String> {
        let json = serde_json::to_string(ids).map_err(|e| e.to_string())?;
        self.conn.query_row(
 "SELECT count(DISTINCT board_id) FROM board_items WHERE asset_id IN (SELECT value FROM json_each(?))",
 [json],|r|r.get(0),
 ).map_err(|e|e.to_string())
    }
    pub fn detach_board_items_for_assets(
        &self,
        ids: &[String],
        mut prepare: impl FnMut(&str, &str) -> Result<String, String>,
    ) -> Result<(), String> {
        let mut query=self.conn.prepare("SELECT id,asset_id,note_text FROM board_items WHERE asset_id IN (SELECT value FROM json_each(?))").map_err(|e|e.to_string())?;
        let mut updates = Vec::new();
        let rows = query
            .query_map(
                [serde_json::to_string(ids).map_err(|e| e.to_string())?],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .map_err(|e| e.to_string())?;
        for row in rows {
            let (item, asset, note) = row.map_err(|e| e.to_string())?;
            let external = prepare(&asset, &note)?;
            updates.push((item, asset, external));
        }
        self.batch(|| {
            for (item, asset, note) in updates {
                let changed = self.conn.execute(
                    "UPDATE board_items SET asset_id=NULL,note_text=? WHERE id=? AND asset_id=?",
                    params![note, item, asset],
                ).map_err(|e| e.to_string())?;
                if changed != 1 {
                    return Err("画布引用已变化，请重试".into());
                }
            }
            if self.boards_using_assets(ids)? > 0 {
                return Err("画布新增了素材引用，请重试".into());
            }
            Ok(())
        })
    }
    pub(super) fn prune_asset_edges(&self, ids: &[&str]) -> Result<(), String> {
        use crate::models::NodeEndpoint::{ItemInput, ItemOutput};
        let mut query=self.conn.prepare("SELECT board_id,id FROM board_items WHERE asset_id IN (SELECT value FROM json_each(?))").map_err(|e|e.to_string())?;

        let mut affected: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
        for row in query
            .query_map(
                [serde_json::to_string(&ids).map_err(|e| e.to_string())?],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .map_err(|e| e.to_string())?
        {
            let (board, item) = row.map_err(|e| e.to_string())?;
            affected.entry(board).or_default().insert(item);
        }
        for (id, items) in affected {
            let mut board = self
                .get_board_detail(id.clone())
                .map_err(|e| e.to_string())?;
            let removed = |port: &crate::models::NodeEndpoint| match port {
                ItemInput { item_id } | ItemOutput { item_id } => items.contains(item_id),
                _ => false,
            };
            board
                .edges
                .retain(|edge| !removed(&edge.from) && !removed(&edge.to));
            board.recipes.retain(|n| !items.contains(&n.id));
            for group in &mut board.groups {
                group.members.retain(|id| !items.contains(id))
            }
            board.groups.retain(|g| !g.members.is_empty());
            let graph = encode_graph(&board).map_err(|e| e.to_string())?;
            self.conn
                .execute(
                    "UPDATE board_graphs SET graph=? WHERE board_id=?",
                    params![graph, id],
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn list_boards(&self) -> rusqlite::Result<Vec<Board>> {
        let mut s = self.conn.prepare(
            "SELECT id,name,viewport_json,global_grayscale FROM boards ORDER BY created_at,rowid",
        )?;
        let rows = s.query_map([], summary)?;
        rows.collect()
    }
    pub fn create_board(&self, name: String) -> rusqlite::Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO boards VALUES(?1,?2,'{}',0,CURRENT_TIMESTAMP,CURRENT_TIMESTAMP)",
            params![id, name],
        )?;
        Ok(id)
    }
    pub fn rename_board(&self, id: String, name: String) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE boards SET name=?2,updated_at=CURRENT_TIMESTAMP WHERE id=?1",
            params![id, name],
        )?;
        Ok(())
    }
    pub fn get_board_agent_state(&self, board_id: &str) -> rusqlite::Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT state_json FROM board_agent_state WHERE board_id=?",
                [board_id],
                |r| r.get(0),
            )
            .optional()
    }
    pub fn save_board_agent_state(&self, board_id: &str, json: &str) -> rusqlite::Result<()> {
        // Late asynchronous writes must never recreate a deleted board's state.
        self.conn.execute("INSERT INTO board_agent_state(board_id,state_json,updated_at)
            SELECT id,?2,CURRENT_TIMESTAMP FROM boards WHERE id=?1
            ON CONFLICT(board_id) DO UPDATE SET state_json=excluded.state_json,updated_at=excluded.updated_at",
            params![board_id,json])?;
        Ok(())
    }
    pub fn delete_board(&self, id: String) -> rusqlite::Result<()> {
        self.conn.execute("DELETE FROM boards WHERE id=?", [id])?;
        Ok(())
    }
    pub fn get_board_detail(&self, id: String) -> rusqlite::Result<Board> {
        let mut board = self.conn.query_row(
            "SELECT id,name,viewport_json,global_grayscale FROM boards WHERE id=?",
            [&id],
            summary,
        )?;
        let graph: Option<String> = self
            .conn
            .query_row(
                "SELECT graph FROM board_graphs WHERE board_id=?",
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(raw) = graph {
            let graph = decode_graph(&raw).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
            board.annotations = graph.annotations;
            board.nodes = graph.nodes;
            board.edges = graph.edges;
            board.recipes = graph.recipes;
            board.groups = graph.groups;
            board.defaults = graph.defaults;
        }
        let mut s=self.conn.prepare("SELECT id,kind,asset_id,x,y,width,height,z_index,flip_x,grayscale,crop_json,note_text,grade_json,depth_json,flip_y FROM board_items WHERE board_id=? ORDER BY z_index,rowid")?;
        board.items = s
            .query_map([id], |r| {
                Ok(BoardItem {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    asset_id: r.get(2)?,
                    x: r.get(3)?,
                    y: r.get(4)?,
                    width: r.get(5)?,
                    height: r.get(6)?,
                    z_index: r.get(7)?,
                    flip_x: r.get(8)?,
                    grayscale: r.get(9)?,
                    crop_json: r.get(10)?,
                    note_text: r.get(11)?,
                    grade_json: r.get(12)?,
                    depth_json: r.get(13)?,
                    flip_y: r.get(14)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(board)
    }
    fn insert_items(&self, id: &str, items: Vec<BoardItem>) -> rusqlite::Result<()> {
        // A scan may have removed an asset while the editor was open.
        let mut s=self.conn.prepare("INSERT INTO board_items(board_id,id,kind,asset_id,x,y,width,height,z_index,flip_x,grayscale,crop_json,note_text,grade_json,depth_json,flip_y) SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16 WHERE ?4 IS NULL OR EXISTS(SELECT 1 FROM assets WHERE id=?4)")?;
        for i in items {
            s.execute(params![
                id,
                i.id,
                i.kind,
                i.asset_id,
                i.x,
                i.y,
                i.width,
                i.height,
                i.z_index,
                i.flip_x,
                i.grayscale,
                i.crop_json,
                i.note_text,
                i.grade_json,
                i.depth_json,
                i.flip_y
            ])?;
        }
        Ok(())
    }
    pub fn update_board_viewport(&self, id: &str, viewport: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "UPDATE boards SET viewport_json=?2,updated_at=CURRENT_TIMESTAMP WHERE id=?1",
            params![id, viewport],
        )?;
        Ok(())
    }
    pub fn save_board_state(&self, board: Board) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        let graph = encode_graph(&board)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        tx.execute(
            "INSERT OR REPLACE INTO board_graphs(board_id,graph) VALUES (?,?)",
            params![board.id, graph],
        )?;
        tx.execute("UPDATE boards SET viewport_json=?2,global_grayscale=?3,updated_at=CURRENT_TIMESTAMP WHERE id=?1",params![board.id,board.viewport_json,board.global_grayscale])?;
        tx.execute("DELETE FROM board_items WHERE board_id=?", [&board.id])?;
        self.insert_items(&board.id, board.items)?;
        tx.commit()
    }
    pub fn add_assets_to_board(&self, id: String, items: Vec<BoardItem>) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        self.insert_items(&id, items)?;
        tx.execute(
            "UPDATE boards SET updated_at=CURRENT_TIMESTAMP WHERE id=?",
            [id],
        )?;
        tx.commit()
    }
    pub fn remove_board_items(&self, id: String, ids: Vec<String>) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for item in ids {
            tx.execute(
                "DELETE FROM board_items WHERE board_id=? AND id=?",
                params![id, item],
            )?;
        }
        tx.execute(
            "UPDATE boards SET updated_at=CURRENT_TIMESTAMP WHERE id=?",
            [id],
        )?;
        tx.commit()
    }
}

#[test]
fn board_agent_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("folio.db");
    let db = VaultDb::open(&path).unwrap();
    let id = db.create_board("test".into()).unwrap();
    assert_eq!(db.get_board_agent_state(&id).unwrap(), None);
    db.save_board_agent_state(&id, "{}").unwrap();
    db.save_board_agent_state(&id, "{\"current\":1}").unwrap();
    drop(db);
    let db = VaultDb::open(&path).unwrap();
    assert_eq!(
        db.get_board_agent_state(&id).unwrap().as_deref(),
        Some("{\"current\":1}")
    );
    db.delete_board(id.clone()).unwrap();
    db.save_board_agent_state(&id, "{}").unwrap();
    assert_eq!(db.get_board_agent_state(&id).unwrap(), None);
}
