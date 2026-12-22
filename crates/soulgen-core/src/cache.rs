//! Shared caches of expensive, immutable results (region tiles, continent plans): bounded,
//! sharded LRU maps whose entries are computed once, outside the lock
//! (`docs/ARCHITECTURE.md`, "Memory and speed").
//!
//! A lookup locks one shard for a hash lookup; the value is computed afterwards
//! through the entry's `OnceLock`: other threads asking for the same key wait for that one
//! computation, threads asking for other keys are not blocked. Evicting is always safe: a value
//! is a pure function of its key, so it is computed again when needed, and holders of the
//! evicted `Arc` keep using it.

use std::hash::{BuildHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use rustc_hash::FxHashMap;
use soulgen_noise::hash::mix64;

/// Entries per shard aimed for before the cache takes more shards.
const ENTRIES_PER_SHARD: usize = 8;
/// The most shards: enough for the server's generation threads to rarely meet.
const MAX_SHARDS: usize = 16;

/// A bounded map from keys to shared values, computed once per key while cached.
///
/// Memory: at most `capacity` values (plus evicted ones still held by callers) and about
/// 80 bytes per entry besides the key, kept twice: the LRU stamp, the shared slot and the
/// shard's index.
pub struct Cache<K, V> {
    shards: Box<[Mutex<Shard<K, V>>]>,
    per_shard: usize,
}

struct Shard<K, V> {
    entries: Vec<Entry<K, V>>,
    /// The position of each key in `entries`.
    index: FxHashMap<K, usize>,
    clock: u64,
}

struct Entry<K, V> {
    key: K,
    used: u64,
    slot: Arc<OnceLock<Arc<V>>>,
}

impl<K: Copy + Eq + Hash, V> Cache<K, V> {
    /// A cache keeping at most `capacity` values (at least one per shard).
    pub fn new(capacity: usize) -> Self {
        Self::with_shards(
            capacity,
            capacity.div_ceil(ENTRIES_PER_SHARD).clamp(1, MAX_SHARDS),
        )
    }

    /// A cache keeping exactly the `capacity` values used last, for few values so expensive that
    /// none may go while another shard has room.
    pub fn unsharded(capacity: usize) -> Self {
        Self::with_shards(capacity, 1)
    }

    fn with_shards(capacity: usize, shards: usize) -> Self {
        let per_shard = capacity.div_ceil(shards).max(1);
        Self {
            shards: (0..shards)
                .map(|_| {
                    Mutex::new(Shard {
                        entries: Vec::with_capacity(per_shard),
                        index: FxHashMap::default(),
                        clock: 0,
                    })
                })
                .collect(),
            per_shard,
        }
    }

    /// The most values kept.
    pub fn capacity(&self) -> usize {
        self.shards.len() * self.per_shard
    }

    /// The values cached now (computed or being computed).
    pub fn len(&self) -> usize {
        self.shards.iter().map(|s| lock(s).entries.len()).sum()
    }

    /// Whether nothing is cached.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The value of `key`: cached, or made by `compute` (once, even if several threads ask at
    /// the same time) and cached, evicting the least recently used value of its shard.
    pub fn get_or_compute(&self, key: K, compute: impl FnOnce() -> V) -> Arc<V> {
        let slot = self.slot(key);
        Arc::clone(slot.get_or_init(|| Arc::new(compute())))
    }

    /// The slot of `key`, inserted if missing; the shard is locked only for this.
    fn slot(&self, key: K) -> Arc<OnceLock<Arc<V>>> {
        let index = shard_index(&key, self.shards.len());
        let Some(shard) = self.shards.get(index) else {
            // Unreachable (the index is reduced modulo the length); an uncached slot is correct.
            return Arc::new(OnceLock::new());
        };
        let mut shard = lock(shard);
        let shard = &mut *shard;
        shard.clock += 1;
        let now = shard.clock;
        if let Some(entry) = shard
            .index
            .get(&key)
            .and_then(|&i| shard.entries.get_mut(i))
        {
            entry.used = now;
            return Arc::clone(&entry.slot);
        }
        let entry = Entry {
            key,
            used: now,
            slot: Arc::new(OnceLock::new()),
        };
        let slot = Arc::clone(&entry.slot);
        if shard.entries.len() < self.per_shard {
            shard.index.insert(key, shard.entries.len());
            shard.entries.push(entry);
        } else if let Some((i, oldest)) = shard
            .entries
            .iter_mut()
            .enumerate()
            .min_by_key(|(_, e)| e.used)
        {
            shard.index.remove(&oldest.key);
            shard.index.insert(key, i);
            *oldest = entry;
        }
        slot
    }
}

impl<K, V> std::fmt::Debug for Cache<K, V> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cache")
            .field("shards", &self.shards.len())
            .field("per_shard", &self.per_shard)
            .finish_non_exhaustive()
    }
}

/// A shard's lock. A thread that panicked while holding it left the entry list consistent
/// (no update spans a panic point), so poisoning is ignored.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn shard_index<K: Hash>(key: &K, shards: usize) -> usize {
    let h = MixState.hash_one(key);
    // Multiply-shift onto 0..shards: uses the well-mixed high bits.
    let shards = shards as u64;
    usize::try_from((h >> 32).wrapping_mul(shards) >> 32).unwrap_or(0)
}

/// A small deterministic hasher for shard selection: keys are a few integers.
#[derive(Clone, Copy)]
struct MixState;

impl BuildHasher for MixState {
    type Hasher = MixHasher;

    fn build_hasher(&self) -> MixHasher {
        MixHasher(0)
    }
}

struct MixHasher(u64);

impl Hasher for MixHasher {
    fn finish(&self) -> u64 {
        mix64(self.0)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = mix64(self.0 ^ v).wrapping_add(v);
    }

    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }

    fn write_i32(&mut self, v: i32) {
        self.write_u64(u64::from(v.cast_unsigned()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn computes_once_and_returns_the_cached_value() {
        let cache = Cache::new(16);
        let calls = AtomicUsize::new(0);
        let compute = |v: i32| {
            calls.fetch_add(1, Ordering::Relaxed);
            v * 2
        };
        assert_eq!(*cache.get_or_compute((1, 2), || compute(21)), 42);
        assert_eq!(*cache.get_or_compute((1, 2), || compute(0)), 42);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn stays_within_capacity_and_evicts_the_least_recently_used() {
        let cache = Cache::new(4);
        assert_eq!(cache.capacity(), 4);
        for k in 0..4 {
            cache.get_or_compute(k, || k);
        }
        // Use 0 again, then add one more: 1 is the oldest and goes.
        cache.get_or_compute(0, || 100);
        cache.get_or_compute(9, || 9);
        assert_eq!(cache.len(), 4);
        assert_eq!(*cache.get_or_compute(0, || 100), 0);
        assert_eq!(*cache.get_or_compute(1, || 100), 100);
        for k in 0..1000 {
            cache.get_or_compute(k, || k);
        }
        assert!(cache.len() <= cache.capacity());
    }

    #[test]
    fn concurrent_requests_compute_once() {
        let cache = Cache::new(1024);
        let calls = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for k in 0..32_i32 {
                        let v = cache.get_or_compute(k, || {
                            calls.fetch_add(1, Ordering::Relaxed);
                            k + 1
                        });
                        assert_eq!(*v, k + 1);
                    }
                });
            }
        });
        assert_eq!(calls.load(Ordering::Relaxed), 32);
    }

    #[test]
    fn a_zero_capacity_still_works() {
        let cache = Cache::new(0);
        assert_eq!(*cache.get_or_compute(1, || 5), 5);
        assert_eq!(cache.capacity(), 1);
    }
}
