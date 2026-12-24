//! Remembers results that are slow to calculate.

use std::collections::BTreeMap;

/// Keeps results that are slow to calculate, and forgets what was not used for the
/// longest time.
pub struct Cache<K, V> {
    entries: BTreeMap<K, Entry<V>>,
    bytes: usize,
    max_bytes: usize,
    /// Counts up with every use.
    time: u64,
}

struct Entry<V> {
    value: V,
    bytes: usize,
    last_use: u64,
}

impl<K: Ord + Copy, V: Clone> Cache<K, V> {
    pub const fn new(max_bytes: usize) -> Self {
        Self {
            entries: BTreeMap::new(),
            bytes: 0,
            max_bytes,
            time: 0,
        }
    }

    pub fn get(&mut self, key: K) -> Option<V> {
        self.time += 1;
        let entry = self.entries.get_mut(&key)?;
        entry.last_use = self.time;
        Some(entry.value.clone())
    }

    pub fn insert(&mut self, key: K, value: V, bytes: usize) {
        self.time += 1;
        self.remove(key);
        self.bytes += bytes;
        let entry = Entry {
            value,
            bytes,
            last_use: self.time,
        };
        self.entries.insert(key, entry);
        while self.bytes > self.max_bytes
            && let Some((oldest, _)) = self.entries.iter().min_by_key(|(_, entry)| entry.last_use)
        {
            self.remove(*oldest);
        }
    }

    fn remove(&mut self, key: K) {
        if let Some(entry) = self.entries.remove(&key) {
            self.bytes -= entry.bytes;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_values_are_forgotten() {
        let mut cache = Cache::new(300);
        for key in 0..3 {
            cache.insert(key, "value", 100);
        }
        assert!(cache.get(0).is_some());
        cache.insert(3, "value", 100);
        assert!(cache.entries.keys().eq(&[0, 2, 3]));
        assert_eq!(cache.bytes, 300);
    }
}
