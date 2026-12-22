# SPDX-License-Identifier: GPL-3.0-only
"""Local opt-in history. The native app decides whether to record a capture."""
from contextlib import closing
import os
from pathlib import Path
import sqlite3
import time


def archive(action, value=None, *, options):
    db_path = Path(os.environ["APPDATA"]) / "airsnip-ocr" / "history.sqlite3"
    if not db_path.exists() and action != "add":
        return []
    db_path.parent.mkdir(exist_ok=True, parents=True)
    with closing(sqlite3.connect(db_path, timeout=8)) as db, db:
        db.execute("pragma secure_delete=on")
        db.execute(
            "create table if not exists captures("
            "id integer primary key autoincrement, stamp integer, "
            "text text, png blob, star integer default 0)"
        )
        if action == "get":
            return db.execute("select text,png from captures where id=?", (value,)).fetchone()
        if action == "add":
            text, png = value
            key = db.execute(
                "insert into captures(stamp,text,png) values(?,?,?)", (int(time.time()), text, png)
            ).lastrowid
        elif action == "clear":
            db.execute("delete from captures")
        elif action == "remove":
            db.execute("delete from captures where id=?", (value,))
        elif action == "star":
            db.execute("update captures set star=1-star where id=?", (value,))
        elif action == "edit":
            changed = db.execute("update captures set text=? where id=?", value)
            if not changed.rowcount:
                raise LookupError("entry missing")
        elif action != "list":
            raise ValueError("invalid history operation")
        days = options["days"]
        if days:
            db.execute("delete from captures where star=0 and stamp<?", (time.time()-days*86400,))
        db.execute(
            "delete from captures where star=0 and id not in "
            "(select id from captures where star=0 order by id desc limit ?)",
            (max(1, options["limit"]),),
        )
        if action == "add":
            return key
        return db.execute(
            "select id, stamp, text, star from captures order by star desc, id desc"
        ).fetchall()
