//! One copy of a table that several owners read from sources of their own.
//!
//! The game and the world generator each load some tables from their own files, which hold the
//! same contents unless a mod or a data pack changes one of them. The owner that loads second
//! keeps the first one's table, but only when the contents compare equal at that load.
use std::sync::{Arc, Mutex, Weak};

/// The live tables of one kind. It keeps none of them alive.
pub struct SharedTables<T>(Mutex<Vec<Weak<T>>>);

impl<T> SharedTables<T> {
    pub const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }
    /// The live table `same` says equals `table`, else `table` itself.
    pub fn share(&self, table: T, same: impl Fn(&T, &T) -> bool) -> Arc<T> {
        let mut live = self.0.lock().unwrap_or_else(|e| e.into_inner());
        live.retain(|kept| kept.strong_count() > 0);
        if let Some(kept) = live
            .iter()
            .filter_map(Weak::upgrade)
            .find(|kept| same(kept, &table))
        {
            return kept;
        }
        let table = Arc::new(table);
        live.push(Arc::downgrade(&table));
        table
    }
}

impl<T> Default for SharedTables<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_tables_are_one_until_their_owners_drop_them() {
        let tables = SharedTables::new();
        let first = tables.share(vec![1, 2], |a, b| a == b);
        assert!(Arc::ptr_eq(
            &first,
            &tables.share(vec![1, 2], |a, b| a == b)
        ));
        let other = tables.share(vec![1, 3], |a, b| a == b);
        assert!(!Arc::ptr_eq(&first, &other));
        assert_eq!(*other, [1, 3]);
        let gone = Arc::downgrade(&first);
        drop(first);
        assert!(gone.upgrade().is_none());
        assert_eq!(*tables.share(vec![1, 2], |a, b| a == b), [1, 2]);
    }
}
