//! An indexed minimum queue with exactly one entry per eligible edge.
//! Equal priorities rise on insertion, but keep their places on removal.
//! This makes the collapse order reproducible even on regular grids.

use super::NONE;

#[derive(Clone, Copy)]
struct Entry {
    edge: u32,
    cost: f32,
}

pub(super) struct Queue {
    heap: Vec<Entry>,
    slots: Vec<u32>,
}

impl Queue {
    pub fn new(count: usize) -> Self {
        Self {
            heap: Vec::with_capacity(count),
            slots: vec![NONE; count],
        }
    }

    fn put(&mut self, i: usize, entry: Entry) {
        self.heap[i] = entry;
        self.slots[entry.edge as usize] = i as u32;
    }

    fn rise(&mut self, mut i: usize, entry: Entry) {
        while i != 0 {
            let parent = (i - 1) / 2;
            if self.heap[parent].cost < entry.cost {
                break;
            }
            self.put(i, self.heap[parent]);
            i = parent;
        }
        self.put(i, entry);
    }

    fn sink(&mut self, mut i: usize, entry: Entry) {
        while 2 * i + 1 < self.heap.len() {
            let left = 2 * i + 1;
            let right = left + 1;
            let child = if right < self.heap.len() && self.heap[right].cost < self.heap[left].cost {
                right
            } else {
                left
            };
            if self.heap[child].cost >= entry.cost {
                break;
            }
            self.put(i, self.heap[child]);
            i = child;
        }
        self.put(i, entry);
    }

    pub fn set(&mut self, edge: u32, cost: f32) {
        let entry = Entry { edge, cost };
        let slot = self.slots[edge as usize] as usize;
        if slot == NONE as usize {
            self.heap.push(entry);
            self.rise(self.heap.len() - 1, entry);
        } else if cost < self.heap[slot].cost {
            self.rise(slot, entry);
        } else if cost > self.heap[slot].cost {
            self.sink(slot, entry);
        }
    }

    pub fn deferred(&self, edge: u32) -> bool {
        let slot = self.slots[edge as usize] as usize;
        slot != NONE as usize && self.heap[slot].cost == f32::MAX
    }

    pub fn remove(&mut self, edge: u32) {
        let slot = self.slots[edge as usize] as usize;
        if slot == NONE as usize {
            return;
        }
        // Promote the removed edge, preserving the relative order of its ancestors.
        self.rise(
            slot,
            Entry {
                edge,
                cost: f32::NEG_INFINITY,
            },
        );
        self.slots[edge as usize] = NONE;
        let last = self.heap.pop().unwrap();
        if !self.heap.is_empty() {
            self.sink(0, last);
        }
    }

    pub fn next(&mut self) -> Option<u32> {
        let &Entry { edge, cost } = self.heap.first()?;
        if cost == f32::MAX {
            return None;
        }
        self.remove(edge);
        Some(edge)
    }
}
