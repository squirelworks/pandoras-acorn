//! A very small SQLite wrapper over the C API. The same code runs natively
//! (libsqlite3-sys, bundled) and in the browser/WebView (sqlite-wasm-rs), both
//! of which expose the same C functions. The database lives in memory;
//! `serialize` gives the host the bytes to persist and `open` takes them back.

use std::ffi::{c_char, c_int, c_void, CStr, CString};

#[cfg(not(target_arch = "wasm32"))]
use libsqlite3_sys as ffi;
#[cfg(target_arch = "wasm32")]
use sqlite_wasm_rs as ffi;

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
}

impl Val {
    pub fn int(&self) -> i64 {
        match self {
            Val::Int(i) => *i,
            Val::Real(r) => *r as i64,
            _ => 0,
        }
    }
    pub fn real(&self) -> f64 {
        match self {
            Val::Int(i) => *i as f64,
            Val::Real(r) => *r,
            _ => 0.0,
        }
    }
    pub fn text(&self) -> String {
        match self {
            Val::Text(s) => s.clone(),
            Val::Int(i) => i.to_string(),
            Val::Real(r) => r.to_string(),
            Val::Null => String::new(),
        }
    }
    pub fn opt_text(&self) -> Option<String> {
        if matches!(self, Val::Null) {
            None
        } else {
            Some(self.text())
        }
    }
    pub fn opt_int(&self) -> Option<i64> {
        if matches!(self, Val::Null) {
            None
        } else {
            Some(self.int())
        }
    }
}

impl From<i64> for Val {
    fn from(v: i64) -> Self {
        Val::Int(v)
    }
}
impl From<u32> for Val {
    fn from(v: u32) -> Self {
        Val::Int(i64::from(v))
    }
}
impl From<f64> for Val {
    fn from(v: f64) -> Self {
        Val::Real(v)
    }
}
impl From<&str> for Val {
    fn from(v: &str) -> Self {
        Val::Text(v.to_string())
    }
}
impl From<String> for Val {
    fn from(v: String) -> Self {
        Val::Text(v)
    }
}
impl<T: Into<Val>> From<Option<T>> for Val {
    fn from(v: Option<T>) -> Self {
        v.map_or(Val::Null, Into::into)
    }
}

pub type Row = Vec<Val>;

pub struct Db {
    raw: *mut ffi::sqlite3,
}

// The core is single-threaded per engine; the pointer is never shared.
unsafe impl Send for Db {}

fn msg(db: *mut ffi::sqlite3) -> String {
    unsafe {
        let p = ffi::sqlite3_errmsg(db);
        if p.is_null() {
            "sqlite error".into()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

impl Db {
    /// An in-memory database, optionally loaded from bytes made by `serialize`.
    pub fn open(blob: Option<&[u8]>) -> Result<Db, String> {
        let mut raw = std::ptr::null_mut();
        let rc = unsafe {
            ffi::sqlite3_open_v2(
                c":memory:".as_ptr().cast::<c_char>(),
                &mut raw,
                (ffi::SQLITE_OPEN_READWRITE | ffi::SQLITE_OPEN_CREATE) as c_int,
                std::ptr::null(),
            )
        };
        if rc != ffi::SQLITE_OK as c_int {
            return Err(format!("could not open the database ({rc})"));
        }
        let db = Db { raw };
        if let Some(bytes) = blob.filter(|b| !b.is_empty()) {
            unsafe {
                let buf = ffi::sqlite3_malloc64(bytes.len() as _) as *mut u8;
                if buf.is_null() {
                    return Err("out of memory".into());
                }
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, bytes.len());
                let rc = ffi::sqlite3_deserialize(
                    raw,
                    c"main".as_ptr().cast::<c_char>(),
                    buf,
                    bytes.len() as _,
                    bytes.len() as _,
                    (ffi::SQLITE_DESERIALIZE_FREEONCLOSE | ffi::SQLITE_DESERIALIZE_RESIZEABLE) as _,
                );
                if rc != ffi::SQLITE_OK as c_int {
                    return Err(format!("the saved database could not be read ({rc})"));
                }
            }
            // a damaged file shows up on first use
            db.query("select count(*) from sqlite_master", &[]).map_err(|e| format!("the saved database is damaged: {e}"))?;
        }
        Ok(db)
    }

    /// The whole database as bytes (a standard SQLite file image).
    pub fn serialize(&self) -> Result<Vec<u8>, String> {
        unsafe {
            let mut n: i64 = 0;
            let p = ffi::sqlite3_serialize(self.raw, c"main".as_ptr().cast::<c_char>(), &mut n as *mut i64 as _, 0);
            if p.is_null() {
                return Err("could not serialize the database".into());
            }
            let v = std::slice::from_raw_parts(p, n as usize).to_vec();
            ffi::sqlite3_free(p as *mut c_void);
            Ok(v)
        }
    }

    pub fn exec(&self, sql: &str) -> Result<(), String> {
        let c = CString::new(sql).map_err(|e| e.to_string())?;
        let mut err: *mut c_char = std::ptr::null_mut();
        let rc = unsafe { ffi::sqlite3_exec(self.raw, c.as_ptr(), None, std::ptr::null_mut(), &mut err) };
        if rc != ffi::SQLITE_OK as c_int {
            let m = if err.is_null() { msg(self.raw) } else { unsafe { CStr::from_ptr(err).to_string_lossy().into_owned() } };
            if !err.is_null() {
                unsafe { ffi::sqlite3_free(err as *mut c_void) };
            }
            return Err(m);
        }
        Ok(())
    }

    fn run(&self, sql: &str, params: &[Val], collect: bool) -> Result<(Vec<Row>, usize), String> {
        let c = CString::new(sql).map_err(|e| e.to_string())?;
        let mut st = std::ptr::null_mut();
        let rc = unsafe { ffi::sqlite3_prepare_v2(self.raw, c.as_ptr(), -1, &mut st, std::ptr::null_mut()) };
        if rc != ffi::SQLITE_OK as c_int {
            return Err(format!("{}: {sql}", msg(self.raw)));
        }
        struct Finish(*mut ffi::sqlite3_stmt);
        impl Drop for Finish {
            fn drop(&mut self) {
                unsafe { ffi::sqlite3_finalize(self.0) };
            }
        }
        let _g = Finish(st);
        for (i, p) in params.iter().enumerate() {
            let n = (i + 1) as c_int;
            let rc = unsafe {
                match p {
                    Val::Null => ffi::sqlite3_bind_null(st, n),
                    Val::Int(v) => ffi::sqlite3_bind_int64(st, n, *v),
                    Val::Real(v) => ffi::sqlite3_bind_double(st, n, *v),
                    Val::Text(s) => ffi::sqlite3_bind_text(
                        st,
                        n,
                        s.as_ptr().cast::<c_char>(),
                        s.len() as c_int,
                        // SQLITE_TRANSIENT: sqlite copies the text
                        Some(std::mem::transmute::<isize, unsafe extern "C" fn(*mut c_void)>(-1isize)),
                    ),
                }
            };
            if rc != ffi::SQLITE_OK as c_int {
                return Err(msg(self.raw));
            }
        }
        let mut rows = vec![];
        loop {
            let rc = unsafe { ffi::sqlite3_step(st) };
            if rc == ffi::SQLITE_DONE as c_int {
                break;
            }
            if rc != ffi::SQLITE_ROW as c_int {
                return Err(msg(self.raw));
            }
            if !collect {
                continue;
            }
            let n = unsafe { ffi::sqlite3_column_count(st) };
            let mut row = Vec::with_capacity(n as usize);
            for i in 0..n {
                row.push(unsafe {
                    match ffi::sqlite3_column_type(st, i) as i64 {
                        x if x == ffi::SQLITE_INTEGER as i64 => Val::Int(ffi::sqlite3_column_int64(st, i)),
                        x if x == ffi::SQLITE_FLOAT as i64 => Val::Real(ffi::sqlite3_column_double(st, i)),
                        x if x == ffi::SQLITE_NULL as i64 => Val::Null,
                        _ => {
                            let p = ffi::sqlite3_column_text(st, i);
                            let len = ffi::sqlite3_column_bytes(st, i) as usize;
                            if p.is_null() {
                                Val::Text(String::new())
                            } else {
                                Val::Text(String::from_utf8_lossy(std::slice::from_raw_parts(p, len)).into_owned())
                            }
                        }
                    }
                });
            }
            rows.push(row);
        }
        let changes = unsafe { ffi::sqlite3_changes(self.raw) } as usize;
        Ok((rows, changes))
    }

    /// Run one statement; returns the number of rows it changed.
    pub fn execute(&self, sql: &str, params: &[Val]) -> Result<usize, String> {
        self.run(sql, params, false).map(|(_, n)| n)
    }

    pub fn query(&self, sql: &str, params: &[Val]) -> Result<Vec<Row>, String> {
        self.run(sql, params, true).map(|(r, _)| r)
    }

    /// Run `f` in a transaction; any error rolls everything back.
    pub fn transaction<T>(&self, f: impl FnOnce(&Db) -> Result<T, String>) -> Result<T, String> {
        self.exec("begin immediate")?;
        match f(self) {
            Ok(v) => {
                self.exec("commit")?;
                Ok(v)
            }
            Err(e) => {
                let _ = self.exec("rollback");
                Err(e)
            }
        }
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        unsafe { ffi::sqlite3_close(self.raw) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_serialize() {
        let db = Db::open(None).unwrap();
        db.exec("create table t(a integer, b text, c real)").unwrap();
        db.execute("insert into t values (?, ?, ?)", &[1i64.into(), "añb".into(), 0.5f64.into()]).unwrap();
        db.execute("insert into t values (?, ?, ?)", &[2i64.into(), Val::Null, 1.5f64.into()]).unwrap();
        let bytes = db.serialize().unwrap();
        let db2 = Db::open(Some(&bytes)).unwrap();
        let rows = db2.query("select a, b, c from t order by a", &[]).unwrap();
        assert_eq!(rows[0], vec![Val::Int(1), Val::Text("añb".into()), Val::Real(0.5)]);
        assert_eq!(rows[1][1], Val::Null);
    }

    #[test]
    fn transaction_rolls_back() {
        let db = Db::open(None).unwrap();
        db.exec("create table t(a integer primary key)").unwrap();
        let r: Result<(), String> = db.transaction(|d| {
            d.execute("insert into t values (1)", &[])?;
            d.execute("insert into t values (1)", &[])?;
            Ok(())
        });
        assert!(r.is_err());
        assert_eq!(db.query("select count(*) from t", &[]).unwrap()[0][0], Val::Int(0));
    }

    #[test]
    fn garbage_is_reported() {
        assert!(Db::open(Some(b"this is not a database file at all, sorry")).is_err());
    }
}
