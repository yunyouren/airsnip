// SPDX-License-Identifier: GPL-3.0-only
//! SYS-10. Keep the legacy schema and commit retention with each update.
use super::*;
use rusqlite::{Connection, params};
use std::path::Path;

pub(super) fn run(path: &Path, m: &Value, photos: &[Photo]) -> Result<Response, String> {
    let op = m["op"].as_str().unwrap_or_default();
    let id = m["id"].as_i64().unwrap_or_default();
    let text = m["text"].as_str().unwrap_or_default();
    let missing = || L::ActionError.t().to_string();
    if op != "add" && !path.try_exists().map_err(fail)? {
        if matches!(op, "get" | "edit") {
            return Err(missing());
        }
        return Ok(Response {
            meta: json!({"entries":[]}),
            blob: vec![],
        });
    }
    let png = if op == "add" {
        photos.first().ok_or_else(missing)?.encode_png().map_err(fail)?
    } else {
        vec![]
    };
    std::fs::create_dir_all(path.parent().ok_or_else(missing)?).map_err(fail)?;
    let mut db = Connection::open(path).map_err(fail)?;
    db.busy_timeout(Duration::from_secs(8)).map_err(fail)?;
    db.execute_batch("PRAGMA secure_delete=ON; CREATE TABLE IF NOT EXISTS captures(id INTEGER PRIMARY KEY AUTOINCREMENT,stamp INTEGER,text TEXT,png BLOB,star INTEGER DEFAULT 0)").map_err(fail)?;
    if op == "get" {
        return db
            .query_row("SELECT text,png FROM captures WHERE id=?", [id], |r| {
                Ok(Response {
                    meta: json!({"text":r.get::<_,String>(0)?}),
                    blob: r.get(1)?,
                })
            })
            .map_err(fail);
    }
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(fail)?;
    let changed = match op {
        "add" => tx.execute(
            "INSERT INTO captures(stamp,text,png) VALUES(unixepoch(),?,?)",
            params![text, png],
        ),
        "edit" => tx.execute("UPDATE captures SET text=? WHERE id=?", params![text, id]),
        "star" => tx.execute("UPDATE captures SET star=1-star WHERE id=?", [id]),
        "clear" => tx.execute("DELETE FROM captures", []),
        "remove" => tx.execute("DELETE FROM captures WHERE id=?", [id]),
        "list" => Ok(0),
        _ => return Err(missing()),
    }
    .map_err(fail)?;
    if op == "edit" && changed == 0 {
        return Err(missing());
    }
    let days = m["days"].as_i64().unwrap_or(30);
    if days > 0 {
        tx.execute(
            "DELETE FROM captures WHERE star=0 AND stamp<unixepoch()-?*86400",
            [days],
        )
        .map_err(fail)?;
    }
    tx.execute("DELETE FROM captures WHERE star=0 AND id NOT IN (SELECT id FROM captures WHERE star=0 ORDER BY id DESC LIMIT ?)",[m["limit"].as_i64().unwrap_or(30).max(1)]).map_err(fail)?;
    let meta = if op == "add" {
        json!({"id":tx.last_insert_rowid()})
    } else {
        let mut q=tx.prepare("SELECT id,strftime('%Y-%m-%d  %H:%M',stamp,'unixepoch','localtime'),text,star FROM captures ORDER BY star DESC,id DESC").map_err(fail)?;
        let entries = q
            .query_map([], |r| {
                Ok(json!([
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?
                ]))
            })
            .map_err(fail)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(fail)?;
        json!({"entries":entries})
    };
    tx.commit().map_err(fail)?;
    Ok(Response { meta, blob: vec![] })
}
