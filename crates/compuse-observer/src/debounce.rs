use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Debouncer<K: Ord + Clone> {
    quiet_ms: u64,
    max_wait_ms: u64,
    pending: BTreeMap<K, (u64, u64)>,
}

impl<K: Ord + Clone> Debouncer<K> {
    pub fn new(quiet_ms: u64, max_wait_ms: u64) -> Self {
        Self {
            quiet_ms,
            max_wait_ms: max_wait_ms.max(quiet_ms),
            pending: BTreeMap::new(),
        }
    }

    pub fn mark(&mut self, key: K, now_ms: u64) {
        self.pending
            .entry(key)
            .and_modify(|(_, last)| *last = now_ms)
            .or_insert((now_ms, now_ms));
    }

    pub fn due(&mut self, now_ms: u64) -> Vec<K> {
        let ready: Vec<K> = self
            .pending
            .iter()
            .filter(|(_, (first, last))| {
                now_ms >= last + self.quiet_ms || now_ms >= first + self.max_wait_ms
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in &ready {
            self.pending.remove(key);
        }
        ready
    }

    pub fn next_deadline(&self) -> Option<u64> {
        self.pending
            .values()
            .map(|(first, last)| (last + self.quiet_ms).min(first + self.max_wait_ms))
            .min()
    }

    pub fn is_idle(&self) -> bool {
        self.pending.is_empty()
    }
}
