use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};

const MEMORY_PER_CONTAINER: usize = 4096;

#[derive(Debug, Default)]
pub struct TranscriptDiff {
    seen: HashMap<String, Memory>,
}

#[derive(Debug, Default)]
struct Memory {
    pairs: HashSet<u64>,
    order: VecDeque<u64>,
    lines: HashSet<u64>,
}

fn fingerprint(previous: &str, line: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    previous.hash(&mut hasher);
    line.hash(&mut hasher);
    hasher.finish()
}

impl TranscriptDiff {
    pub fn new_lines<'a>(&mut self, container: &str, lines: &[&'a str]) -> Vec<&'a str> {
        let memory = self.seen.entry(container.to_owned()).or_default();
        let mut fresh = Vec::new();
        let mut previous: Option<&str> = None;
        for line in lines
            .iter()
            .map(|line| line.trim())
            .filter(|line| !line.is_empty())
        {
            let alone = fingerprint("", line);
            let known_first_line = previous.is_none() && memory.lines.contains(&alone);
            let key = fingerprint(previous.unwrap_or(""), line);
            if !known_first_line && memory.pairs.insert(key) {
                memory.order.push_back(key);
                memory.lines.insert(alone);
                fresh.push(line);
                if memory.order.len() > MEMORY_PER_CONTAINER
                    && let Some(old) = memory.order.pop_front()
                {
                    memory.pairs.remove(&old);
                }
            }
            previous = Some(line);
        }
        fresh
    }

    pub fn forget(&mut self, container: &str) {
        self.seen.remove(container);
    }
}
