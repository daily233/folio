use super::{Cleanup, Database};
use rusqlite::{Result, params};

#[derive(Debug, PartialEq, Clone, serde::Serialize, serde::Deserialize)]
pub struct Annotation {
    pub id: i64,
    /// Opposite corners in normalized, untransformed image coordinates.
    pub bounds: [f32; 4],
    pub text: String,
}

impl<C: Cleanup> Database<C> {
    pub fn annotation_index(&self) -> Result<std::collections::HashMap<String, Vec<Annotation>>> {
        let mut index = std::collections::HashMap::<String, Vec<Annotation>>::new();
        let mut stmt = self
            .conn
            .prepare("SELECT asset_id,id,x0,y0,x1,y1,text FROM image_annotations ORDER BY id")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            index.entry(row.get(0)?).or_default().push(Annotation {
                id: row.get(1)?,
                bounds: [row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?],
                text: row.get(6)?,
            });
        }
        Ok(index)
    }

    pub fn annotations(&self, asset: &str) -> Result<Vec<Annotation>> {
        self.conn
            .prepare(
                "SELECT id,x0,y0,x1,y1,text FROM image_annotations WHERE asset_id=? ORDER BY id",
            )?
            .query_map([asset], |row| {
                Ok(Annotation {
                    id: row.get(0)?,
                    bounds: [row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?],
                    text: row.get(5)?,
                })
            })?
            .collect()
    }

    pub fn add_annotation(&self, asset: &str, [x, y, r, b]: [f32; 4]) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO image_annotations(asset_id,x0,y0,x1,y1) VALUES(?,?,?,?,?)",
            params![asset, x, y, r, b],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn update_annotation_bounds(&self, asset: &str, id: i64, bounds: [f32; 4]) -> Result<()> {
        let [l, t, r, b] = bounds;
        self.conn.execute(
            "UPDATE image_annotations SET x0=?,y0=?,x1=?,y1=? WHERE asset_id=? AND id=?",
            params![l, t, r, b, asset, id],
        )?;
        Ok(())
    }

    pub fn edit_annotation(&self, asset: &str, id: i64, text: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE image_annotations SET text=? WHERE asset_id=? AND id=?",
            params![text, asset, id],
        )?;
        Ok(())
    }

    pub fn remove_annotation(&self, asset: &str, id: i64) -> Result<()> {
        self.conn.execute(
            "DELETE FROM image_annotations WHERE asset_id=? AND id=?",
            params![asset, id],
        )?;
        Ok(())
    }
}

#[test]
fn regions_survive_reopen_and_follow_asset_lifetime() {
    use super::VaultDb;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("vault.db");
    let db = VaultDb::open(&path).unwrap();
    db.conn.execute("INSERT INTO assets(id,name,relative_path,abs_path,file_type,format,modified_at) VALUES('a','A','A','A','image','PNG','today')", []).unwrap();
    let bounds = [0.1, 0.25, 0.4, 1.];
    assert!(db.add_annotation("a", [0., 0., 0., 1.]).is_err());
    let id = db.add_annotation("a", [0., 0., 1., 1.]).unwrap();
    db.update_annotation_bounds("a", id, bounds).unwrap();
    db.update_annotation_bounds("b", id, [0., 0., 1., 1.])
        .unwrap();
    let next = db.add_annotation("a", bounds).unwrap();
    db.edit_annotation("a", id, "眼睛").unwrap();
    db.remove_annotation("b", id).unwrap();
    drop(db);
    let db = VaultDb::open(&path).unwrap();
    let list = db.annotations("a").unwrap();
    assert_eq!(
        list[0],
        Annotation {
            id,
            bounds,
            text: "眼睛".into()
        }
    );
    assert_eq!(db.annotation_index().unwrap()["a"], list);
    assert_eq!(list[1].id, next);
    db.remove_annotation("a", id).unwrap();
    assert_eq!(db.annotations("a").unwrap().len(), 1);
    db.conn
        .execute("DELETE FROM assets WHERE id='a'", [])
        .unwrap();
    assert!(db.annotation_index().unwrap().is_empty());
    assert!(db.annotations("a").unwrap().is_empty());
}
