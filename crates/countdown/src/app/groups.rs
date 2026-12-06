//! Managing groups: renaming one (which can merge it into another) and
//! deleting one, which ungroups its entries but keeps them.

use super::input::group;
use super::{App, AppError, AppResult};

impl App {
    /// Each group in use outside the trash with its entry count, A to Z.
    pub fn group_counts(&self) -> AppResult<Vec<(String, usize)>> {
        Ok(self.db().group_counts()?)
    }

    /// Renames group `from` to `to` (trimmed). Renaming to a group that
    /// exists merges the two. Returns how many entries moved.
    pub fn rename_group(&self, from: &str, to: &str) -> AppResult<usize> {
        let to = group(Some(to.to_string()))?
            .ok_or_else(|| AppError::new("invalid_group", "a group needs a name"))?;
        Ok(self.db().rename_group(from, &to)?)
    }

    /// Deletes group `name`: its entries stay, ungrouped.
    pub fn delete_group(&self, name: &str) -> AppResult<usize> {
        Ok(self.db().delete_group(name)?)
    }
}
