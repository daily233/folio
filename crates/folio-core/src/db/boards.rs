use super::*;
use crate::models::{Board, BoardItem};
fn summary(r: &rusqlite::Row) -> rusqlite::Result<Board> {
    Ok(Board {
        id: r.get(0)?,
        name: r.get(1)?,
        viewport_json: r.get(2)?,
        global_grayscale: r.get(3)?,
        items: vec![],
        nodes: vec![],
        edges: vec![],
    })
}
impl<C: Cleanup> Database<C> {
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
            (board.nodes, board.edges) = serde_json::from_str(&raw).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
        }
        let mut s=self.conn.prepare("SELECT id,kind,asset_id,x,y,width,height,z_index,flip_x,grayscale,crop_json,note_text,grade_json,depth_json FROM board_items WHERE board_id=? ORDER BY z_index,rowid")?;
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
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(board)
    }
    fn insert_items(&self, id: &str, items: Vec<BoardItem>) -> rusqlite::Result<()> {
        // A scan may have removed an asset while the editor was open.
        let mut s=self.conn.prepare("INSERT INTO board_items(board_id,id,kind,asset_id,x,y,width,height,z_index,flip_x,grayscale,crop_json,note_text,grade_json,depth_json) SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15 WHERE ?4 IS NULL OR EXISTS(SELECT 1 FROM assets WHERE id=?4)")?;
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
                i.depth_json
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
        let graph = serde_json::to_string(&(&board.nodes, &board.edges))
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
