pub type PaneId = u64;
pub type TabId = u64;
pub type SplitId = u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// Side by side.
    Horizontal,
    /// Stacked top to bottom.
    Vertical,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Layout {
    Pane(PaneId),
    Split {
        /// Stable identity for the split's resize state, even as children change.
        id: SplitId,
        axis: Axis,
        first: Box<Layout>,
        second: Box<Layout>,
    },
}

impl Layout {
    pub fn split_ids(&self) -> Vec<SplitId> {
        match self {
            Self::Pane(_) => Vec::new(),
            Self::Split {
                id, first, second, ..
            } => {
                let mut ids = vec![*id];
                ids.extend(first.split_ids());
                ids.extend(second.split_ids());
                ids
            }
        }
    }

    pub fn panes(&self) -> Vec<PaneId> {
        match self {
            Self::Pane(id) => vec![*id],
            Self::Split { first, second, .. } => {
                let mut ids = first.panes();
                ids.extend(second.panes());
                ids
            }
        }
    }

    fn split(&mut self, target: PaneId, new: PaneId, axis: Axis) -> bool {
        match self {
            Self::Pane(id) if *id == target => {
                *self = Self::Split {
                    // Pane IDs are allocated monotonically. Use the new leaf's
                    // ID in the separate split namespace, without extra allocation.
                    id: new,
                    axis,
                    first: Box::new(Self::Pane(target)),
                    second: Box::new(Self::Pane(new)),
                };
                true
            }
            Self::Pane(_) => false,
            Self::Split { first, second, .. } => {
                first.split(target, new, axis) || second.split(target, new, axis)
            }
        }
    }

    /// Remove a leaf and collapse its parent, preserving the sibling subtree.
    fn without(self, target: PaneId) -> Option<Self> {
        match self {
            Self::Pane(id) => (id != target).then_some(Self::Pane(id)),
            Self::Split {
                id,
                axis,
                first,
                second,
            } => match (first.without(target), second.without(target)) {
                (Some(first), Some(second)) => Some(Self::Split {
                    id,
                    axis,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (Some(remaining), None) | (None, Some(remaining)) => Some(remaining),
                (None, None) => None,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Tab {
    pub id: TabId,
    pub layout: Layout,
    pub active_pane: PaneId,
}

#[derive(Default, Debug)]
pub struct Workspace {
    tabs: Vec<Tab>,
    active_tab: usize,
    next_id: u64,
}

impl Workspace {
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }

    pub fn active(&self) -> Option<&Tab> {
        self.tabs.get(self.active_tab)
    }

    /// Reserve IDs before spawning a terminal. Failed spawns never mutate layout.
    pub fn allocate_pane(&mut self) -> PaneId {
        self.next_id += 1;
        self.next_id
    }

    pub fn new_tab(&mut self, pane: PaneId) {
        self.next_id += 1;
        self.tabs.push(Tab {
            id: self.next_id,
            layout: Layout::Pane(pane),
            active_pane: pane,
        });
        self.active_tab = self.tabs.len() - 1;
    }

    pub fn select_tab(&mut self, id: TabId) -> bool {
        if let Some(index) = self.tabs.iter().position(|tab| tab.id == id) {
            self.active_tab = index;
            true
        } else {
            false
        }
    }

    pub fn cycle_tab(&mut self, forward: bool) {
        if self.tabs.is_empty() {
            return;
        }
        let count = self.tabs.len();
        self.active_tab = (self.active_tab + if forward { 1 } else { count - 1 }) % count;
    }

    pub fn focus_pane(&mut self, pane: PaneId) -> bool {
        if let Some(tab) = self.tabs.get_mut(self.active_tab)
            && tab.layout.panes().contains(&pane)
        {
            tab.active_pane = pane;
            return true;
        }
        false
    }

    pub fn cycle_pane(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            let panes = tab.layout.panes();
            let index = panes
                .iter()
                .position(|id| *id == tab.active_pane)
                .unwrap_or(0);
            tab.active_pane = panes[(index + 1) % panes.len()];
        }
    }

    pub fn split_active(&mut self, new: PaneId, axis: Axis) -> bool {
        if let Some(tab) = self.tabs.get_mut(self.active_tab)
            && tab.layout.split(tab.active_pane, new, axis)
        {
            tab.active_pane = new;
            return true;
        }
        false
    }

    pub fn close_pane(&mut self, pane: PaneId) -> bool {
        let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.layout.panes().contains(&pane))
        else {
            return false;
        };
        if let Some(layout) = self.tabs[index].layout.clone().without(pane) {
            let tab = &mut self.tabs[index];
            if tab.active_pane == pane {
                tab.active_pane = layout.panes()[0];
            }
            tab.layout = layout;
        } else {
            self.remove_tab(index);
        }
        true
    }

    pub fn close_tab(&mut self, id: TabId) -> Vec<PaneId> {
        let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
            return Vec::new();
        };
        let panes = self.tabs[index].layout.panes();
        self.remove_tab(index);
        panes
    }

    fn remove_tab(&mut self, index: usize) {
        self.tabs.remove(index);
        if index < self.active_tab {
            self.active_tab -= 1;
        }
        self.active_tab = self.active_tab.min(self.tabs.len().saturating_sub(1));
    }
}
