//! Generic tab set and navigation history helpers.

#[derive(Clone, Debug)]
pub struct TabEntry<T> {
    pub id: u64,
    pub title: String,
    pub state: T,
}

#[derive(Clone, Debug)]
pub struct Tabs<T> {
    entries: Vec<TabEntry<T>>,
    active: Option<u64>,
    next_id: u64,
}

impl<T> Default for Tabs<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            active: None,
            next_id: 1,
        }
    }
}

impl<T> Tabs<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, title: impl Into<String>, state: T) -> u64 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.entries.push(TabEntry {
            id,
            title: title.into(),
            state,
        });
        self.active = Some(id);
        id
    }

    pub fn active_id(&self) -> Option<u64> {
        self.active
    }

    pub fn active_entry(&self) -> Option<&TabEntry<T>> {
        let id = self.active?;
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn active_entry_mut(&mut self) -> Option<&mut TabEntry<T>> {
        let id = self.active?;
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    pub fn entry(&self, id: u64) -> Option<&TabEntry<T>> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn entry_mut(&mut self, id: u64) -> Option<&mut TabEntry<T>> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    pub fn entries(&self) -> &[TabEntry<T>] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn set_title(&mut self, id: u64, title: impl Into<String>) {
        if let Some(entry) = self.entry_mut(id) {
            entry.title = title.into();
        }
    }

    /// Remove a tab. If it was active, prefer the tab to its right, then the
    /// one to its left. Returns the removed entry.
    pub fn remove(&mut self, id: u64) -> Option<TabEntry<T>> {
        let index = self.entries.iter().position(|entry| entry.id == id)?;
        let removed = self.entries.remove(index);
        if self.active == Some(id) {
            let next = self
                .entries
                .get(index)
                .or_else(|| index.checked_sub(1).and_then(|prev| self.entries.get(prev)));
            self.active = next.map(|entry| entry.id);
        }
        Some(removed)
    }

    pub fn activate(&mut self, id: u64) -> bool {
        if self.entries.iter().any(|entry| entry.id == id) {
            self.active = Some(id);
            true
        } else {
            false
        }
    }

    pub fn activate_next(&mut self) -> Option<u64> {
        self.step(1)
    }

    pub fn activate_previous(&mut self) -> Option<u64> {
        self.step(-1)
    }

    fn step(&mut self, delta: isize) -> Option<u64> {
        if self.entries.is_empty() {
            return None;
        }
        let current = self
            .entries
            .iter()
            .position(|entry| Some(entry.id) == self.active)
            .unwrap_or(0) as isize;
        let len = self.entries.len() as isize;
        let next = (current + delta).rem_euclid(len) as usize;
        let id = self.entries[next].id;
        self.active = Some(id);
        Some(id)
    }
}

/// Back/forward stack shared by resource navigation.
#[derive(Clone, Debug)]
pub struct NavHistory<T> {
    back: Vec<T>,
    forward: Vec<T>,
}

impl<T> Default for NavHistory<T> {
    fn default() -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}

impl<T: PartialEq> NavHistory<T> {
    pub fn record(&mut self, current: T) {
        if self.back.last() != Some(&current) {
            self.back.push(current);
        }
        if self.back.len() > 100 {
            let excess = self.back.len() - 100;
            self.back.drain(..excess);
        }
        self.forward.clear();
    }

    pub fn back(&mut self, current: T) -> Option<T> {
        let previous = self.back.pop()?;
        self.forward.push(current);
        Some(previous)
    }

    pub fn forward(&mut self, current: T) -> Option<T> {
        let next = self.forward.pop()?;
        self.back.push(current);
        Some(next)
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_add_cycle_and_remove_with_neighbor_activation() {
        let mut tabs = Tabs::new();
        let first = tabs.add("Pods", "pods");
        let second = tabs.add("Services", "svcs");
        let third = tabs.add("Nodes", "nodes");
        assert_eq!(tabs.active_id(), Some(third));
        assert_eq!(tabs.activate_previous(), Some(second));
        assert_eq!(tabs.activate_next(), Some(third));
        assert_eq!(tabs.activate_next(), Some(first));
        assert!(tabs.activate(second));
        tabs.remove(second);
        assert_eq!(tabs.active_id(), Some(third));
        tabs.remove(third);
        assert_eq!(tabs.active_id(), Some(first));
        assert_eq!(tabs.len(), 1);
    }

    #[test]
    fn navigation_history_round_trips_back_and_forward() {
        let mut history = NavHistory::default();
        history.record("a");
        history.record("b");
        assert!(history.can_go_back());
        assert_eq!(history.back("c"), Some("b"));
        assert_eq!(history.back("b"), Some("a"));
        assert_eq!(history.back("a"), None);
        assert_eq!(history.forward("a"), Some("b"));
        assert_eq!(history.forward("b"), Some("c"));
        assert!(!history.can_go_forward());
        history.record("c");
        history.record("d");
        assert!(!history.can_go_forward());
        assert_eq!(history.back("e"), Some("d"));
    }
}
