//! The learner's data: one SQLite database owned by the core, behind a small
//! JSON command API (`Engine::call`). Hosts (the web UI, a future
//! Compose/UniFFI front end) only open the engine from saved bytes, call
//! commands, and save the bytes again when `is_dirty`. See `docs/core-api.md`.
//!
//! Rules kept from doc 28 §3.9: ids are the disc's content ids, timestamps
//! are epoch ms UTC, every result records the content version it was earned
//! on, givens are never counted, variants never share rows.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::bundle::Disc;
use crate::course::Outline;
use crate::db::{Db, Val};
use crate::progress::{notice_fingerprint, LessonSummary, VERDICTS};

/// Newest database layout this build understands (`PRAGMA user_version`).
pub const DB_VERSION: i64 = 1;
pub const BACKUP_SCHEMA: &str = "acorn-backup/1";

const SCHEMA_V1: &str = "
create table settings(
  key text primary key, value text not null, updated_at integer not null);
create table course(
  disc_id text primary key, content_version text not null, started_at integer not null,
  last_lesson text, updated_at integer not null);
create table notice_ack(
  disc_id text not null, notice_id text not null, fingerprint text not null,
  acked_at integer not null, updated_at integer not null,
  primary key(disc_id, notice_id));
create table lesson(
  disc_id text not null, lesson_key text not null, content_version text not null,
  completed_at integer, last_at integer not null, best_correct integer not null default 0,
  orphaned integer not null default 0, updated_at integer not null,
  primary key(disc_id, lesson_key));
create table act_result(
  disc_id text not null, lesson_key text not null, act_key text not null, ref text not null default '',
  verdict text not null, attempts integer not null, last_at integer not null,
  content_version text not null, updated_at integer not null,
  primary key(disc_id, lesson_key, act_key));
create table attempt(
  id integer primary key autoincrement,
  disc_id text not null, lesson_key text not null, act_key text not null, ref text not null default '',
  verdict text not null, at integer not null, kind text not null,
  unique(disc_id, lesson_key, act_key, at));
create table card(
  disc_id text not null, card_key text not null, stability real not null, difficulty real not null,
  due integer not null, last_review integer not null, reps integer not null, lapses integer not null,
  content_version text not null, orphaned integer not null default 0, updated_at integer not null,
  primary key(disc_id, card_key));
create table review_log(
  id integer primary key autoincrement,
  disc_id text not null, card_key text not null, rating integer not null, at integer not null,
  elapsed_days real not null, scheduled_days real not null, stability real not null, difficulty real not null,
  unique(disc_id, card_key, at));
create index card_due on card(disc_id, due);
";

/// One table as exported: columns in order, the primary key, whether rows have
/// an `updated_at` (newest wins on merge), and whether `id` is auto-numbered
/// (left out of exports; the unique key de-duplicates on merge).
struct Table {
    name: &'static str,
    cols: &'static [&'static str],
    pk: &'static [&'static str],
    updated: bool,
}

const TABLES: &[Table] = &[
    Table { name: "settings", cols: &["key", "value", "updated_at"], pk: &["key"], updated: true },
    Table { name: "course", cols: &["disc_id", "content_version", "started_at", "last_lesson", "updated_at"], pk: &["disc_id"], updated: true },
    Table { name: "notice_ack", cols: &["disc_id", "notice_id", "fingerprint", "acked_at", "updated_at"], pk: &["disc_id", "notice_id"], updated: true },
    Table {
        name: "lesson",
        cols: &["disc_id", "lesson_key", "content_version", "completed_at", "last_at", "best_correct", "orphaned", "updated_at"],
        pk: &["disc_id", "lesson_key"],
        updated: true,
    },
    Table {
        name: "act_result",
        cols: &["disc_id", "lesson_key", "act_key", "ref", "verdict", "attempts", "last_at", "content_version", "updated_at"],
        pk: &["disc_id", "lesson_key", "act_key"],
        updated: true,
    },
    Table { name: "attempt", cols: &["disc_id", "lesson_key", "act_key", "ref", "verdict", "at", "kind"], pk: &["disc_id", "lesson_key", "act_key", "at"], updated: false },
    Table {
        name: "card",
        cols: &["disc_id", "card_key", "stability", "difficulty", "due", "last_review", "reps", "lapses", "content_version", "orphaned", "updated_at"],
        pk: &["disc_id", "card_key"],
        updated: true,
    },
    Table {
        name: "review_log",
        cols: &["disc_id", "card_key", "rating", "at", "elapsed_days", "scheduled_days", "stability", "difficulty"],
        pk: &["disc_id", "card_key", "at"],
        updated: false,
    },
];

#[derive(Serialize, Debug, Default, PartialEq)]
pub struct ImportReport {
    pub mode: String,
    pub rows: BTreeMap<String, usize>,
}

pub struct Engine {
    pub(crate) db: Db,
    dirty: bool,
}

pub(crate) fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

impl Engine {
    /// Open saved bytes (a database image made by `save`), or start empty.
    pub fn open(saved: Option<&[u8]>) -> Result<Engine, String> {
        let db = Db::open(saved)?;
        let version = db.query("pragma user_version", &[])?[0][0].int();
        if version > DB_VERSION {
            return Err(format!("this progress file is from a newer version of the app (database version {version})"));
        }
        let mut e = Engine { db, dirty: false };
        if version < 1 {
            e.db.transaction(|d| {
                d.exec(SCHEMA_V1)?;
                d.exec(&format!("pragma user_version = {DB_VERSION}"))
            })?;
            e.dirty = true;
        }
        Ok(e)
    }

    /// The database as bytes for the host to store; clears the dirty flag.
    pub fn save(&mut self) -> Result<Vec<u8>, String> {
        let b = self.db.serialize()?;
        self.dirty = false;
        Ok(b)
    }

    /// True when something changed since the last `save`.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub(crate) fn touch(&mut self) {
        self.dirty = true;
    }

    // ---------------------------------------------------------------- settings

    pub fn settings(&self) -> Result<BTreeMap<String, String>, String> {
        Ok(self.db.query("select key, value from settings", &[])?.into_iter().map(|r| (r[0].text(), r[1].text())).collect())
    }

    pub fn reset_setting(&mut self, key: &str) -> Result<(), String> {
        self.db.execute("delete from settings where key=?", &[key.into()])?;
        self.touch();
        Ok(())
    }

    pub fn set_setting(&mut self, key: &str, value: &str, now: i64) -> Result<(), String> {
        self.db.execute(
            "insert into settings(key,value,updated_at) values(?,?,?)
             on conflict(key) do update set value=excluded.value, updated_at=excluded.updated_at",
            &[key.into(), value.into(), now.into()],
        )?;
        self.touch();
        Ok(())
    }

    // ---------------------------------------------------------------- progress

    fn touch_course(&self, disc: &Disc, now: i64) -> Result<(), String> {
        self.db.execute(
            "insert into course(disc_id,content_version,started_at,updated_at) values(?,?,?,?)
             on conflict(disc_id) do update set content_version=excluded.content_version, updated_at=excluded.updated_at",
            &[disc.id.as_str().into(), disc.content_version.as_str().into(), now.into(), now.into()],
        )?;
        Ok(())
    }

    /// must_display notices not yet acknowledged in their current wording.
    pub fn pending_notices(&self, disc: &Disc) -> Result<Vec<crate::bundle::Notice>, String> {
        let acked: BTreeMap<String, String> = self
            .db
            .query("select notice_id, fingerprint from notice_ack where disc_id=?", &[disc.id.as_str().into()])?
            .into_iter()
            .map(|r| (r[0].text(), r[1].text()))
            .collect();
        Ok(disc
            .notices
            .iter()
            .filter(|n| n.must_display)
            .filter(|n| acked.get(&n.id) != Some(&notice_fingerprint(n)))
            .cloned()
            .collect())
    }

    pub fn acknowledge_notices(&mut self, disc: &Disc, now: i64) -> Result<(), String> {
        self.db.transaction(|d| {
            self.touch_course(disc, now)?;
            for n in disc.notices.iter().filter(|n| n.must_display) {
                d.execute(
                    "insert into notice_ack(disc_id,notice_id,fingerprint,acked_at,updated_at) values(?,?,?,?,?)
                     on conflict(disc_id,notice_id) do update set fingerprint=excluded.fingerprint,
                       acked_at=excluded.acked_at, updated_at=excluded.updated_at",
                    &[disc.id.as_str().into(), n.id.as_str().into(), notice_fingerprint(n).into(), now.into(), now.into()],
                )?;
            }
            Ok(())
        })?;
        self.touch();
        Ok(())
    }

    /// Record one answered challenge act. `reference` is the act's content ref
    /// (the card key for spaced review); `kind` is "lesson" or "review".
    pub fn record_act(
        &mut self,
        disc: &Disc,
        lesson_key: &str,
        act_key: &str,
        reference: &str,
        verdict: &str,
        kind: &str,
        now: i64,
    ) -> Result<(), String> {
        if !VERDICTS.contains(&verdict) {
            return Err(format!("unknown verdict {verdict:?}"));
        }
        if kind != "lesson" && kind != "review" {
            return Err(format!("unknown attempt kind {kind:?}"));
        }
        let id = disc.id.as_str();
        self.db.transaction(|d| {
            self.touch_course(disc, now)?;
            d.execute("update course set last_lesson=? where disc_id=?", &[lesson_key.into(), id.into()])?;
            d.execute(
                "insert into lesson(disc_id,lesson_key,content_version,last_at,updated_at) values(?,?,?,?,?)
                 on conflict(disc_id,lesson_key) do update set content_version=excluded.content_version,
                   last_at=excluded.last_at, orphaned=0, updated_at=excluded.updated_at",
                &[id.into(), lesson_key.into(), disc.content_version.as_str().into(), now.into(), now.into()],
            )?;
            d.execute(
                "insert into act_result(disc_id,lesson_key,act_key,ref,verdict,attempts,last_at,content_version,updated_at)
                 values(?,?,?,?,?,1,?,?,?)
                 on conflict(disc_id,lesson_key,act_key) do update set ref=excluded.ref, verdict=excluded.verdict,
                   attempts=attempts+1, last_at=excluded.last_at, content_version=excluded.content_version,
                   updated_at=excluded.updated_at",
                &[
                    id.into(),
                    lesson_key.into(),
                    act_key.into(),
                    reference.into(),
                    verdict.into(),
                    now.into(),
                    disc.content_version.as_str().into(),
                    now.into(),
                ],
            )?;
            d.execute(
                "insert or ignore into attempt(disc_id,lesson_key,act_key,ref,verdict,at,kind) values(?,?,?,?,?,?,?)",
                &[id.into(), lesson_key.into(), act_key.into(), reference.into(), verdict.into(), now.into(), kind.into()],
            )?;
            Ok(())
        })?;
        self.touch();
        Ok(())
    }

    /// Log a speaking practice attempt. It is never graded: it touches neither the lesson
    /// result nor the review cards; `close` says whether the coarse score was near the model.
    pub fn record_speak(&mut self, disc: &Disc, lesson_key: &str, act_key: &str, reference: &str, close: bool, now: i64) -> Result<(), String> {
        let verdict = if close { "accepted" } else { "skipped" };
        self.db.transaction(|d| {
            self.touch_course(disc, now)?;
            d.execute(
                "insert or ignore into attempt(disc_id,lesson_key,act_key,ref,verdict,at,kind) values(?,?,?,?,?,?,'speak')",
                &[disc.id.as_str().into(), lesson_key.into(), act_key.into(), reference.into(), verdict.into(), now.into()],
            )?;
            Ok(())
        })?;
        self.touch();
        Ok(())
    }

    pub fn complete_lesson(&mut self, disc: &Disc, lesson_key: &str, since: i64, now: i64) -> Result<(), String> {
        let id = disc.id.as_str();
        self.db.transaction(|d| {
            self.touch_course(disc, now)?;
            let correct = d.query(
                "select count(*) from act_result where disc_id=? and lesson_key=? and verdict in ('correct','accepted')",
                &[id.into(), lesson_key.into()],
            )?[0][0]
                .int();
            d.execute(
                "insert into lesson(disc_id,lesson_key,content_version,completed_at,last_at,best_correct,updated_at)
                 values(?,?,?,?,?,?,?)
                 on conflict(disc_id,lesson_key) do update set content_version=excluded.content_version,
                   completed_at=excluded.completed_at, last_at=excluded.last_at, orphaned=0,
                   best_correct=max(best_correct, excluded.best_correct), updated_at=excluded.updated_at",
                &[id.into(), lesson_key.into(), disc.content_version.as_str().into(), now.into(), now.into(), correct.into(), now.into()],
            )?;
            d.execute("update course set last_lesson=? where disc_id=?", &[lesson_key.into(), id.into()])?;
            self.rate_lesson_cards(disc, lesson_key, since, now)?;
            Ok(())
        })?;
        self.touch();
        Ok(())
    }

    /// Delete everything learned for one disc (its files are removed by the host).
    pub fn forget_course(&mut self, disc_id: &str) -> Result<(), String> {
        self.db.transaction(|d| {
            for t in TABLES.iter().filter(|t| t.cols.contains(&"disc_id")) {
                d.execute(&format!("delete from {} where disc_id=?", t.name), &[disc_id.into()])?;
            }
            Ok(())
        })?;
        self.touch();
        Ok(())
    }

    pub fn summary(&self, disc: &Disc, outline: &Outline) -> Result<Vec<LessonSummary>, String> {
        let id: Val = disc.id.as_str().into();
        let lessons: BTreeMap<String, (String, Option<i64>)> = self
            .db
            .query("select lesson_key, content_version, completed_at from lesson where disc_id=?", std::slice::from_ref(&id))?
            .into_iter()
            .map(|r| (r[0].text(), (r[1].text(), r[2].opt_int())))
            .collect();
        // only answers to acts the current course still has count toward the lesson
        let valid: std::collections::HashSet<(&str, &str)> =
            outline.lessons.iter().flat_map(|l| l.challenge_keys.iter().map(move |k| (l.key.as_str(), k.as_str()))).collect();
        let mut counts: BTreeMap<String, [usize; 3]> = BTreeMap::new();
        for r in self.db.query("select lesson_key, act_key, verdict from act_result where disc_id=?", &[id])? {
            let (lk, ak) = (r[0].text(), r[1].text());
            if !valid.contains(&(lk.as_str(), ak.as_str())) {
                continue;
            }
            let c = counts.entry(lk).or_default();
            match r[2].text().as_str() {
                "correct" | "accepted" => c[0] += 1,
                "incorrect" => c[1] += 1,
                "skipped" => c[2] += 1,
                _ => {}
            }
        }
        Ok(outline
            .lessons
            .iter()
            .map(|l| {
                let lp = lessons.get(&l.key);
                let c = counts.get(&l.key).copied().unwrap_or_default();
                LessonSummary {
                    key: l.key.clone(),
                    completed: lp.and_then(|x| x.1).is_some(),
                    correct: c[0],
                    incorrect: c[1],
                    skipped: c[2],
                    challenges: l.challenge_count,
                    older_version: lp.map(|x| !x.0.is_empty() && x.0 != disc.content_version).unwrap_or(false),
                }
            })
            .collect())
    }

    // ---------------------------------------------------------------- backup

    fn cell_json(v: &Val) -> Value {
        match v {
            Val::Null => Value::Null,
            Val::Int(i) => json!(i),
            Val::Real(r) => json!(r),
            Val::Text(t) => json!(t),
        }
    }

    /// Everything learned, as portable JSON (`acorn-backup/1`). Installed
    /// discs are not included; they come back from their own files.
    pub fn export_json(&self, now: i64) -> Result<String, String> {
        let mut tables = Map::new();
        for t in TABLES {
            let rows = self.db.query(&format!("select {} from {} order by rowid", t.cols.join(","), t.name), &[])?;
            tables.insert(t.name.into(), json!({ "columns": t.cols, "rows": rows.iter().map(|r| r.iter().map(Self::cell_json).collect::<Vec<_>>()).collect::<Vec<_>>() }));
        }
        serde_json::to_string(&json!({
            "schema": BACKUP_SCHEMA,
            "app": concat!("acorn-core ", env!("CARGO_PKG_VERSION")),
            "db_version": DB_VERSION,
            "exported_at": now,
            "tables": tables,
        }))
        .map_err(err)
    }

    /// The review history as CSV (one row per answered act or card review).
    pub fn export_csv(&self) -> Result<String, String> {
        fn cell(s: &str) -> String {
            if s.contains([',', '"', '\n', '\r']) {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s.to_string()
            }
        }
        let mut out = String::from("kind,disc_id,lesson_key,act_key,card_key,result,at_ms\n");
        for r in self.db.query("select kind, disc_id, lesson_key, act_key, ref, verdict, at from attempt order by at, id", &[])? {
            let line: Vec<String> = r.iter().map(|v| cell(&v.text())).collect();
            out.push_str(&line.join(","));
            out.push('\n');
        }
        for r in self.db.query("select disc_id, card_key, rating, at from review_log order by at, id", &[])? {
            out.push_str(&format!("rating,{},,,{},{},{}\n", cell(&r[0].text()), cell(&r[1].text()), r[2].int(), r[3].int()));
        }
        Ok(out)
    }

    /// Import a backup. `merge` keeps what is here and adds or updates from the
    /// file (newest `updated_at` wins); `replace` makes this device match the
    /// file. Accepts an `acorn-backup/1` JSON export or a raw database image.
    pub fn import(&mut self, data: &[u8], mode: &str) -> Result<ImportReport, String> {
        if mode != "merge" && mode != "replace" {
            return Err(format!("unknown import mode {mode:?} (use merge or replace)"));
        }
        if data.starts_with(b"SQLite format 3\0") {
            let other = Engine::open(Some(data))?;
            let json = other.export_json(0)?;
            return self.import(json.as_bytes(), mode);
        }
        let v: Value = serde_json::from_slice(data).map_err(|e| format!("not a backup file: {e}"))?;
        if v.get("schema").and_then(Value::as_str) != Some(BACKUP_SCHEMA) {
            return Err(format!("not a backup file (expected schema {BACKUP_SCHEMA})"));
        }
        if v.get("db_version").and_then(Value::as_i64).unwrap_or(0) > DB_VERSION {
            return Err("this backup is from a newer version of the app".into());
        }
        let tables = v.get("tables").and_then(Value::as_object).ok_or("backup has no tables")?;
        // validate everything before touching anything
        let mut parsed: Vec<(&Table, Vec<usize>, &Vec<Value>)> = vec![];
        for (name, body) in tables {
            let t = TABLES.iter().find(|t| t.name == name).ok_or_else(|| format!("unknown table {name:?} in backup"))?;
            let cols = body.get("columns").and_then(Value::as_array).ok_or_else(|| format!("{name}: no columns"))?;
            let idx: Vec<usize> = t
                .cols
                .iter()
                .map(|c| cols.iter().position(|x| x.as_str() == Some(c)).ok_or_else(|| format!("{name}: missing column {c}")))
                .collect::<Result<_, _>>()?;
            let rows = body.get("rows").and_then(Value::as_array).ok_or_else(|| format!("{name}: no rows"))?;
            for r in rows {
                let r = r.as_array().ok_or_else(|| format!("{name}: bad row"))?;
                if r.len() != cols.len() || r.iter().any(|c| !(c.is_null() || c.is_string() || c.is_number())) {
                    return Err(format!("{name}: bad row"));
                }
            }
            parsed.push((t, idx, rows));
        }
        let mut report = ImportReport { mode: mode.into(), rows: BTreeMap::new() };
        self.db.transaction(|d| {
            if mode == "replace" {
                for t in TABLES {
                    d.execute(&format!("delete from {}", t.name), &[])?;
                }
            }
            for (t, idx, rows) in &parsed {
                let marks = vec!["?"; t.cols.len()].join(",");
                let sql = if !t.updated {
                    format!("insert or ignore into {}({}) values({marks})", t.name, t.cols.join(","))
                } else {
                    let set: Vec<String> = t.cols.iter().filter(|c| !t.pk.contains(c)).map(|c| format!("{c}=excluded.{c}")).collect();
                    format!(
                        "insert into {n}({c}) values({marks}) on conflict({pk}) do update set {set} where excluded.updated_at > {n}.updated_at",
                        n = t.name,
                        c = t.cols.join(","),
                        pk = t.pk.join(","),
                        set = set.join(",")
                    )
                };
                let mut n = 0;
                for r in rows.iter() {
                    let r = r.as_array().unwrap();
                    let params: Vec<Val> = idx
                        .iter()
                        .map(|&i| match &r[i] {
                            Value::Null => Val::Null,
                            Value::String(s) => Val::Text(s.clone()),
                            Value::Number(x) => x.as_i64().map(Val::Int).unwrap_or_else(|| Val::Real(x.as_f64().unwrap_or(0.0))),
                            _ => Val::Null,
                        })
                        .collect();
                    n += d.execute(&sql, &params)?;
                }
                report.rows.insert(t.name.to_string(), n);
            }
            Ok(())
        })?;
        self.touch();
        Ok(report)
    }

    /// Forget everything (all courses, cards, settings).
    pub fn reset_all(&mut self) -> Result<(), String> {
        self.db.transaction(|d| {
            for t in TABLES {
                d.execute(&format!("delete from {}", t.name), &[])?;
            }
            Ok(())
        })?;
        self.touch();
        Ok(())
    }

    /// Import an old `acorn-progress/1` JSON document (the skeleton's storage).
    pub fn import_legacy(&mut self, json: &str, now: i64) -> Result<usize, String> {
        let p = crate::progress::parse(json);
        let mut n = 0;
        self.db.transaction(|d| {
            for (disc_id, c) in &p.courses {
                d.execute(
                    "insert or ignore into course(disc_id,content_version,started_at,last_lesson,updated_at) values(?,?,?,?,?)",
                    &[disc_id.as_str().into(), c.content_version.as_str().into(), c.started_at.into(), c.last_lesson.clone().into(), now.into()],
                )?;
                for (nid, fp) in &c.notices_ack {
                    d.execute(
                        "insert or ignore into notice_ack(disc_id,notice_id,fingerprint,acked_at,updated_at) values(?,?,?,?,?)",
                        &[disc_id.as_str().into(), nid.as_str().into(), fp.as_str().into(), now.into(), now.into()],
                    )?;
                }
                for (lk, l) in &c.lessons {
                    let correct = l.acts.values().filter(|a| a.verdict == "correct" || a.verdict == "accepted").count() as i64;
                    d.execute(
                        "insert or ignore into lesson(disc_id,lesson_key,content_version,completed_at,last_at,best_correct,updated_at) values(?,?,?,?,?,?,?)",
                        &[disc_id.as_str().into(), lk.as_str().into(), l.content_version.as_str().into(), l.completed_at.into(), l.completed_at.unwrap_or(c.started_at).into(), correct.into(), now.into()],
                    )?;
                    for (ak, a) in &l.acts {
                        d.execute(
                            "insert or ignore into act_result(disc_id,lesson_key,act_key,ref,verdict,attempts,last_at,content_version,updated_at) values(?,?,?,?,?,?,?,?,?)",
                            &[disc_id.as_str().into(), lk.as_str().into(), ak.as_str().into(), "".into(), a.verdict.as_str().into(), (a.attempts as i64).into(), a.last_at.into(), l.content_version.as_str().into(), now.into()],
                        )?;
                        n += 1;
                    }
                }
            }
            Ok(())
        })?;
        self.touch();
        Ok(n)
    }

}
