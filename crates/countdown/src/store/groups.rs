//! Group names across entries: how many each has, rename and delete.
//! A group exists while an entry uses it; there is no group table.

use super::{Store, StoreResult};

impl Store {
    /// Each group in use outside the trash, with how many entries are
    /// in it, A to Z.
    pub fn group_counts(&self) -> StoreResult<Vec<(String, usize)>> {
        let mut stmt = self.conn.prepare(
            "SELECT group_name, count(*) FROM entries
             WHERE group_name IS NOT NULL AND state != 'trashed'
             GROUP BY group_name ORDER BY group_name COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)?)))?;
        rows.map(|r| r.map(|(name, n)| (name, usize::try_from(n).unwrap_or(0))))
            .collect::<rusqlite::Result<_>>()
            .map_err(Into::into)
    }

    /// Moves every entry in group `from` to group `to`, trashed ones
    /// too; returns how many moved.
    pub fn rename_group(&self, from: &str, to: &str) -> StoreResult<usize> {
        let sql = "UPDATE entries SET group_name = ?2 WHERE group_name = ?1";
        Ok(self.conn.execute(sql, [from, to])?)
    }

    /// Takes every entry out of group `name`; returns how many.
    pub fn delete_group(&self, name: &str) -> StoreResult<usize> {
        let sql = "UPDATE entries SET group_name = NULL WHERE group_name = ?1";
        Ok(self.conn.execute(sql, [name])?)
    }
}
