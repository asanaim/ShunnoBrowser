//! Tab groups: names, colours, and which tab is in which.

use super::*;

// ---------------------------------------------------------------- Tab groups
thread_local! {
    pub(crate) static GROUPS: std::cell::RefCell<Vec<state::TabGroup>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Tab id → group id.
    pub(crate) static TAB_GROUP: std::cell::RefCell<HashMap<usize, u32>> = std::cell::RefCell::new(HashMap::new());
}

pub(crate) fn tab_group(tab_id: usize) -> Option<u32> {
    TAB_GROUP.with(|m| m.borrow().get(&tab_id).copied())
}

pub(crate) fn set_tab_group(tab_id: usize, g: Option<u32>) {
    TAB_GROUP.with(|m| {
        let mut m = m.borrow_mut();
        match g {
            Some(g) => m.insert(tab_id, g),
            None => m.remove(&tab_id),
        };
    });
}

pub(crate) fn group_mut<R>(gid: u32, f: impl FnOnce(&mut state::TabGroup) -> R) -> Option<R> {
    GROUPS.with(|g| g.borrow_mut().iter_mut().find(|x| x.id == gid).map(f))
}

/// Groups that still have tabs (others are dropped), saved when that changes anything.
pub(crate) fn live_groups(tabs: &[BrowserTab]) -> Vec<state::TabGroup> {
    GROUPS.with(|g| {
        let mut g = g.borrow_mut();
        let before = g.len();
        let others = OTHER_TAB_IDS.with(|o| o.borrow().clone());
        let alive = |x: &state::TabGroup| tabs.iter().map(|t| t.id).chain(others.iter().copied()).any(|id| tab_group(id) == Some(x.id));
        if RESTORES_PENDING.with(|r| r.get()) > 0 {
            // Windows still being rebuilt hold tabs of these groups: show, but do not forget, them.
            return g.iter().filter(|x| alive(x)).cloned().collect();
        }
        g.retain(alive);
        if g.len() != before {
            BrowserStorage::save_tab_groups(&g);
        }
        g.clone()
    })
}

pub(crate) fn save_groups() {
    GROUPS.with(|g| BrowserStorage::save_tab_groups(&g.borrow()));
}

/// Make every group's tabs contiguous, keeping the active and split tabs selected.
pub(crate) fn regroup_tabs(tabs: &mut Vec<BrowserTab>, active: &mut usize, split: &mut Option<usize>) {
    let order = state::group_contiguous_order(&tabs.iter().map(|t| tab_group(t.id)).collect::<Vec<_>>());
    if order.iter().enumerate().all(|(i, &j)| i == j) {
        return;
    }
    let active_id = tabs.get(*active).map(|t| t.id);
    let split_id = split.and_then(|i| tabs.get(i)).map(|t| t.id);
    let mut slots: Vec<Option<BrowserTab>> = std::mem::take(tabs).into_iter().map(Some).collect();
    *tabs = order.into_iter().filter_map(|j| slots[j].take()).collect();
    if let Some(id) = active_id {
        *active = tabs.iter().position(|t| t.id == id).unwrap_or(0);
    }
    *split = split_id.and_then(|id| tabs.iter().position(|t| t.id == id));
}

/// Put tab `i` into group `gid` right after the group's last tab.
pub(crate) fn move_into_group(tabs: &mut Vec<BrowserTab>, i: usize, gid: u32, active: &mut usize, split: &mut Option<usize>) {
    if i >= tabs.len() {
        return;
    }
    set_tab_group(tabs[i].id, Some(gid));
    let active_id = tabs.get(*active).map(|t| t.id);
    let split_id = split.and_then(|k| tabs.get(k)).map(|t| t.id);
    let t = tabs.remove(i);
    let at = tabs.iter().rposition(|x| tab_group(x.id) == Some(gid)).map(|k| k + 1).unwrap_or(i.min(tabs.len()));
    tabs.insert(at, t);
    if let Some(aid) = active_id {
        *active = tabs.iter().position(|t| t.id == aid).unwrap_or(0);
    }
    *split = split_id.and_then(|sid| tabs.iter().position(|t| t.id == sid));
    regroup_tabs(tabs, active, split);
}

thread_local! {
    /// A group just made from the tab menu: the toolbar opens its name field once.
    pub(crate) static NEW_GROUP_TO_NAME: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}
