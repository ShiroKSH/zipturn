use super::Plan;
use crate::entities::Archive;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Path,
    Size,
    Packed,
    Date,
}

pub struct Row {
    pub id: usize,
    pub directory: Option<String>,
    pub members: Vec<usize>,
    pub size: u64,
    pub packed: u64,
    pub marked: usize,
    pub conflicts: usize,
}
impl Row {
    pub fn count(&self) -> usize {
        self.members.len().max(1)
    }
    pub fn is_dir(&self) -> bool {
        self.directory.is_some()
    }
    pub fn key<'a>(&'a self, zip: &'a Archive) -> &'a str {
        self.directory.as_deref().unwrap_or(&zip.items[self.id].key)
    }
}

pub struct Listing {
    pub rows: Vec<Row>,
    pub cwd: String,
    pub flat: bool,
    pub explicit: bool,
    anchor: Option<usize>,
    pub zip: Arc<Archive>,
    pub plan: Arc<Plan>,
    pub selected: Vec<bool>,
    pub visible: Vec<usize>,
    pub cursor: usize,
    pub filter: String,
    pub sort: Sort,
    pub descending: bool,
    pub replace: bool,
    pub only_conflicts: bool,
    pub count: usize,
    pub conflicts: usize,
    pub conflict_count: usize,
    present_folders: usize,
    pub size: u64,
    pub conflict_bytes: u64,
    pub visible_selected: usize,
}

impl Listing {
    pub fn new(zip: Arc<Archive>, plan: Arc<Plan>) -> Self {
        let n = zip.items.len();
        let mut view = Self {
            zip,
            plan,
            rows: Vec::new(),
            cwd: String::new(),
            flat: false,
            explicit: false,
            anchor: None,
            selected: vec![true; n],
            visible: Vec::new(),
            cursor: 0,
            filter: String::new(),
            sort: Sort::Path,
            descending: false,
            replace: false,
            only_conflicts: false,
            count: 0,
            conflicts: 0,
            conflict_count: 0,
            present_folders: 0,
            size: 0,
            conflict_bytes: 0,
            visible_selected: 0,
        };
        view.recount();
        view.rebuild();
        view
    }
    fn recount(&mut self) {
        self.present_folders = 0;
        self.count = 0;
        self.size = 0;
        self.conflicts = 0;
        self.conflict_count = 0;
        self.conflict_bytes = 0;
        for (i, s) in self.selected.iter().enumerate() {
            let conflict = self.plan.conflict(i);
            self.conflicts += conflict as usize;
            if *s {
                self.present_folders += self.plan.existing_folder(i) as usize;
                self.count += 1;
                self.size += self.zip.items[i].bytes;
                if conflict {
                    self.conflict_count += 1;
                    self.conflict_bytes += self.zip.items[i].bytes;
                }
            }
        }
    }
    pub fn change_plan(&mut self, plan: Arc<Plan>) {
        self.plan = plan;
        self.replace = false;
        self.only_conflicts = false;
        self.recount();
        self.rebuild();
    }
    pub fn will_write(&self) -> usize {
        self.count - self.present_folders - if self.replace { 0 } else { self.conflict_count }
    }
    pub fn bytes_out(&self) -> u64 {
        if self.replace {
            self.size
        } else {
            self.size - self.conflict_bytes
        }
    }
    fn refresh_checks(&mut self) {
        self.visible_selected = self.visible.iter().filter(|&&i| self.selected[i]).count();
        for row in &mut self.rows {
            row.marked = if row.is_dir() {
                row.members.iter().filter(|&&i| self.selected[i]).count()
            } else {
                self.selected[row.id] as usize
            };
        }
        self.recount();
    }
    pub fn toggle(&mut self, index: usize) {
        self.explicit = true;
        self.selected[index] = !self.selected[index];
        self.refresh_checks();
    }
    pub fn mark_row(&mut self, index: usize, only: bool) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let mark = only || !self.explicit || row.marked != row.count();
        if only || !self.explicit {
            self.selected.fill(false);
        }
        self.explicit = true;
        self.anchor = Some(index);
        if row.is_dir() {
            for &id in &row.members {
                self.selected[id] = mark;
            }
        } else {
            self.selected[row.id] = mark;
        }
        self.cursor = index;
        self.refresh_checks();
    }
    pub fn range(&mut self, to: usize) {
        if to >= self.rows.len() {
            return;
        }
        let anchor = *self.anchor.get_or_insert(self.cursor);
        self.selected.fill(false);
        for row in &self.rows[anchor.min(to)..=anchor.max(to)] {
            if row.is_dir() {
                for &i in &row.members {
                    self.selected[i] = true;
                }
            } else {
                self.selected[row.id] = true;
            }
        }
        self.explicit = true;
        self.cursor = to;
        self.refresh_checks();
    }
    pub fn select_on_screen(&mut self) {
        if self.explicit {
            self.toggle_visible();
        } else {
            self.select_matches();
        }
    }
    pub fn navigate(&mut self, path: String) {
        self.cwd = path;
        self.flat = false;
        self.filter.clear();
        self.only_conflicts = false;
        self.rebuild();
        self.cursor = 0;
        self.select_matches();
        self.explicit = false;
    }
    pub fn up(&mut self, depth: usize) {
        let prefix = self
            .cwd
            .split('/')
            .take(depth)
            .collect::<Vec<_>>()
            .join("/");
        let old = std::mem::take(&mut self.cwd);
        self.navigate(prefix);
        if let Some(i) = self.rows.iter().position(|row| {
            row.directory.as_ref().is_some_and(|p| {
                old == *p
                    || old
                        .strip_prefix(p)
                        .is_some_and(|tail| tail.starts_with('/'))
            })
        }) {
            self.cursor = i;
        }
    }
    pub fn toggle_visible(&mut self) {
        self.explicit = true;
        let mark = self.visible_selected != self.visible.len();
        for &i in &self.visible {
            self.selected[i] = mark;
        }
        self.refresh_checks();
    }
    pub fn select_matches(&mut self) {
        self.explicit = true;
        self.selected.fill(false);
        for &idx in &self.visible {
            self.selected[idx] = true;
        }
        self.refresh_checks();
    }
    pub fn set_order(&mut self, order: Sort) {
        self.descending = if self.sort == order {
            !self.descending
        } else {
            order != Sort::Path
        };
        self.sort = order;
        self.rebuild();
    }
    pub fn rebuild(&mut self) {
        self.anchor = None;
        let focused = self.rows.get(self.cursor).map(|r| r.id);
        let filter = self.filter.to_uppercase().replace('\\', "/");
        let flatten = self.flat || !filter.is_empty() || self.only_conflicts;
        let prefix = if self.cwd.is_empty() {
            String::new()
        } else {
            format!("{}/", self.cwd)
        };
        let items = &self.zip.items;
        let mut dirs = std::collections::HashMap::<&str, usize>::new();
        self.rows.clear();
        self.visible.clear();
        for (i, item) in items.iter().enumerate() {
            let Some(name) = item.path.strip_prefix(&prefix) else {
                continue;
            };
            if (self.only_conflicts && !self.plan.conflict(i)) || !item.key.contains(&filter) {
                continue;
            }
            self.visible.push(i);
            if !flatten && let Some((first, _)) = name.split_once('/') {
                let idx = *dirs.entry(first).or_insert_with(|| {
                    let pos = self.rows.len();
                    self.rows.push(Row {
                        id: i,
                        directory: Some(format!("{prefix}{first}")),
                        members: Vec::new(),
                        size: 0,
                        packed: 0,
                        marked: 0,
                        conflicts: 0,
                    });
                    pos
                });
                let row = &mut self.rows[idx];
                row.size += item.bytes;
                row.packed += item.packed;
                row.members.push(i);
                row.conflicts += self.plan.conflict(i) as usize;
            } else {
                self.rows.push(Row {
                    id: i,
                    directory: None,
                    members: Vec::new(),
                    size: item.bytes,
                    packed: item.packed,
                    marked: 0,
                    conflicts: self.plan.conflict(i) as usize,
                });
            }
        }
        let zip = &self.zip;
        self.rows.sort_unstable_by(|a, b| {
            let folders = b.is_dir().cmp(&a.is_dir());
            if !folders.is_eq() {
                return folders;
            }
            let by_name = || a.key(zip).cmp(b.key(zip));
            let order = match self.sort {
                Sort::Path => by_name(),
                Sort::Size => a.size.cmp(&b.size),
                Sort::Packed => a.packed.cmp(&b.packed),
                Sort::Date => items[a.id].modified.cmp(&items[b.id].modified),
            }
            .then_with(by_name);
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
        self.refresh_checks();
        self.cursor = focused
            .and_then(|id| self.rows.iter().position(|row| row.id == id))
            .unwrap_or(0);
    }
}
