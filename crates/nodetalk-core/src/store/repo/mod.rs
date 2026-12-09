//! Typed repositories. Plain functions over `&Connection` so they compose
//! inside one `Store::call` (and one transaction) and test directly.

pub mod drafts;
pub mod events;
pub mod messages;
pub mod peers;
pub mod reactions;
pub mod shares;
pub mod transfers;

/// Treats `NULL` and `''` alike (0.1.9 wrote empty strings for "unset").
pub(crate) fn non_empty(v: Option<String>) -> Option<String> {
    v.filter(|s| !s.is_empty())
}

/// SQLite integers are signed; sizes and offsets are stored as `i64`.
pub(crate) fn to_i64(v: u64) -> rusqlite::Result<i64> {
    i64::try_from(v).map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

pub(crate) fn get_u64(r: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<u64> {
    let v: i64 = r.get(idx)?;
    u64::try_from(v).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Integer, Box::new(e))
    })
}
