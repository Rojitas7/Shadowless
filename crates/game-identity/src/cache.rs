//! Bounded identity cache keyed by `(pid, process_start_time)` with TTL and PID-reuse safety.

use crate::GameIdentity;
use std::collections::BTreeMap;

/// Unique process identity key: a PID paired with its kernel start time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProcessKey {
    pub pid: u32,
    pub start_time: u64,
}

#[derive(Debug, Clone)]
struct CacheEntry {
    start_time: u64,
    inserted_at_ms: u64,
    identity: GameIdentity,
}

/// Bounded in-memory cache of resolved `GameIdentity` values.
///
/// Entries are keyed by `pid` and verified against `start_time` so PID reuse
/// never returns stale identity data. Entries expire after `ttl_ms`.
#[derive(Debug, Clone)]
pub struct IdentityCache {
    ttl_ms: u64,
    max_entries: usize,
    entries: BTreeMap<u32, CacheEntry>,
}

impl IdentityCache {
    pub fn new(ttl_ms: u64, max_entries: usize) -> Self {
        Self {
            ttl_ms,
            max_entries: max_entries.max(1),
            entries: BTreeMap::new(),
        }
    }

    /// Look up a cached identity for `(pid, start_time)` at `now_ms`.
    ///
    /// Returns `None` and evicts the entry if the PID was reused (`start_time`
    /// differs) or if the entry has exceeded `ttl_ms`.
    pub fn get(&mut self, key: ProcessKey, now_ms: u64) -> Option<GameIdentity> {
        let valid = match self.entries.get(&key.pid) {
            Some(entry) => {
                entry.start_time == key.start_time
                    && now_ms.saturating_sub(entry.inserted_at_ms) <= self.ttl_ms
            }
            None => return None,
        };

        if valid {
            self.entries.get(&key.pid).map(|e| e.identity.clone())
        } else {
            self.entries.remove(&key.pid);
            None
        }
    }

    /// Insert or replace the cached identity for `(pid, start_time)`.
    pub fn insert(&mut self, key: ProcessKey, identity: GameIdentity, now_ms: u64) {
        if !self.entries.contains_key(&key.pid) && self.entries.len() >= self.max_entries {
            self.evict_expired(now_ms);
        }
        if !self.entries.contains_key(&key.pid) && self.entries.len() >= self.max_entries {
            if let Some(oldest_pid) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.inserted_at_ms)
                .map(|(&pid, _)| pid)
            {
                self.entries.remove(&oldest_pid);
            }
        }
        self.entries.insert(
            key.pid,
            CacheEntry {
                start_time: key.start_time,
                inserted_at_ms: now_ms,
                identity,
            },
        );
    }

    pub fn invalidate(&mut self, pid: u32) {
        self.entries.remove(&pid);
    }

    pub fn evict_expired(&mut self, now_ms: u64) {
        let ttl = self.ttl_ms;
        self.entries
            .retain(|_, e| now_ms.saturating_sub(e.inserted_at_ms) <= ttl);
    }

    pub fn evict_dead(&mut self, is_alive: impl Fn(u32) -> bool) {
        self.entries.retain(|&pid, _| is_alive(pid));
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Default for IdentityCache {
    fn default() -> Self {
        Self::new(30_000, 256)
    }
}
