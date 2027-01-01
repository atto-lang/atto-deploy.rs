//! What a disk can hold after the power was cut.
//!
//! The model follows what POSIX promises, which is less than most file systems do:
//! - What was written to a file is certain only after the file was flushed. Until then all of it, half of it or none
//!   of it may be there, or only the new length with zeros.
//! - A new, renamed or removed name is certain only after the directory was flushed. Until then any of these changes
//!   may be there without the others, but a rename happens as a whole.
//!
//! A killed process is the case in which everything is there.

use crate::trace::Event;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

pub type Files = BTreeMap<String, Rc<Vec<u8>>>;

/// More would take too long, and no store leaves as many names unflushed.
const MAX_UNFLUSHED_NAMES: usize = 12;

#[derive(Clone)]
enum Change {
    Resize(usize),
    Write(usize, Rc<Vec<u8>>),
}

impl Change {
    fn apply(&self, to: &mut Vec<u8>, part: Part) {
        match self {
            Self::Resize(size) => to.resize(*size, 0),
            Self::Write(at, data) => {
                let length = if part == Part::Half { data.len() / 2 } else { data.len() };
                to.resize(to.len().max(at + length), 0);
                if part == Part::Zeros {
                    to[*at..at + length].fill(0);
                } else {
                    to[*at..at + length].copy_from_slice(&data[..length]);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    All,
    Half,
    Zeros,
}

#[derive(Default)]
struct File {
    flushed: Rc<Vec<u8>>,
    unflushed: Vec<Change>,
}

impl File {
    fn now(&self) -> Rc<Vec<u8>> {
        self.with(self.unflushed.len(), Part::All)
    }

    /// The flushed content and the first `count` changes, of which `part` of the last one.
    fn with(&self, count: usize, part: Part) -> Rc<Vec<u8>> {
        if count == 0 {
            return self.flushed.clone();
        }
        let mut content = self.flushed.to_vec();
        for (i, change) in self.unflushed[..count].iter().enumerate() {
            change.apply(&mut content, if i + 1 == count || part == Part::Zeros { part } else { Part::All });
        }
        Rc::new(content)
    }

    fn possible(&self) -> Vec<Rc<Vec<u8>>> {
        let n = self.unflushed.len();
        let mut all = vec![self.flushed.clone()];
        if n > 0 {
            all.extend([self.with(n, Part::All), self.with(n.div_ceil(2), Part::Half), self.with(n, Part::Zeros)]);
        }
        all.sort();
        all.dedup();
        all
    }
}

enum Name {
    Put { name: String, file: usize, from: Option<String> },
    Remove(String),
}

pub struct Disk {
    files: Vec<File>,
    flushed: BTreeMap<String, usize>,
    unflushed: Vec<Name>,
    /// What the running program sees.
    now: BTreeMap<String, usize>,
    inodes: HashMap<u64, usize>,
    /// The flush that is taken to do nothing, counted from 1. Shows that the check can fail.
    ignored_flush: Option<usize>,
    pub flushes: usize,
}

impl Disk {
    pub fn new(before: Vec<(String, Vec<u8>)>, ignored_flush: Option<usize>) -> Self {
        let mut disk = Self {
            files: Vec::new(),
            flushed: BTreeMap::new(),
            unflushed: Vec::new(),
            now: BTreeMap::new(),
            inodes: HashMap::new(),
            ignored_flush,
            flushes: 0,
        };
        for (name, content) in before {
            let file = disk.files.len();
            disk.files.push(File { flushed: Rc::new(content), unflushed: Vec::new() });
            disk.flushed.insert(name.clone(), file);
            disk.now.insert(name, file);
        }
        disk
    }

    fn add(&mut self, inode: u64) -> usize {
        self.files.push(File::default());
        self.inodes.insert(inode, self.files.len() - 1);
        self.files.len() - 1
    }

    fn file(&mut self, inode: u64) -> Result<&mut File, String> {
        let file = *self.inodes.get(&inode).ok_or("the trace writes to a file that it did not open")?;
        Ok(&mut self.files[file])
    }

    pub fn apply(&mut self, event: &Event) -> Result<(), String> {
        if matches!(event, Event::SyncFile { .. } | Event::SyncNames) {
            self.flushes += 1;
            if self.ignored_flush == Some(self.flushes) {
                return Ok(());
            }
        }
        let missing = |name: &str| format!("the trace uses {name}, which does not exist at that point");
        match event {
            Event::Reply(_) => {}
            Event::Create { inode, name } => {
                let file = self.add(*inode);
                self.now.insert(name.clone(), file);
                self.unflushed.push(Name::Put { name: name.clone(), file, from: None });
            }
            Event::Open { inode, name } => {
                let file = *self.now.get(name).ok_or_else(|| missing(name))?;
                self.inodes.insert(*inode, file);
            }
            Event::Resize { inode, size } => self.file(*inode)?.unflushed.push(Change::Resize(*size)),
            Event::Write { inode, at, data } => {
                self.file(*inode)?.unflushed.push(Change::Write(*at, Rc::new(data.clone())));
            }
            Event::SyncFile { inode } => {
                let file = self.file(*inode)?;
                file.flushed = file.now();
                file.unflushed.clear();
            }
            Event::SyncNames => {
                self.flushed = self.now.clone();
                self.unflushed.clear();
            }
            Event::Rename { from, to } => {
                let file = self.now.remove(from).ok_or_else(|| missing(from))?;
                self.now.insert(to.clone(), file);
                self.unflushed.push(Name::Put { name: to.clone(), file, from: Some(from.clone()) });
            }
            Event::Remove { name } => {
                self.now.remove(name).ok_or_else(|| missing(name))?;
                self.unflushed.push(Name::Remove(name.clone()));
            }
        }
        Ok(())
    }

    /// What the running program sees, and what is left if it is killed.
    pub fn now(&self) -> Files {
        self.now.iter().map(|(name, &file)| (name.clone(), self.files[file].now())).collect()
    }

    /// Everything that the disk can hold if the power is cut now.
    pub fn after_power_cut(&self) -> Result<BTreeSet<Files>, String> {
        if self.unflushed.len() > MAX_UNFLUSHED_NAMES {
            return Err(format!("more than {MAX_UNFLUSHED_NAMES} names are not flushed"));
        }
        let mut all = BTreeSet::new();
        for chosen in 0..1_u32 << self.unflushed.len() {
            let mut names = self.flushed.clone();
            for (_, change) in self.unflushed.iter().enumerate().filter(|(i, _)| chosen >> i & 1 == 1) {
                match change {
                    Name::Put { name, file, from } => {
                        if let Some(from) = from {
                            names.remove(from);
                        }
                        names.insert(name.clone(), *file);
                    }
                    Name::Remove(name) => {
                        names.remove(name);
                    }
                }
            }
            let mut states = vec![Files::new()];
            for (name, file) in names {
                let contents = self.files[file].possible();
                states = states
                    .into_iter()
                    .flat_map(|state| {
                        let name = &name;
                        contents.iter().map(move |content| {
                            let mut state = state.clone();
                            state.insert(name.clone(), content.clone());
                            state
                        })
                    })
                    .collect();
            }
            all.extend(states);
        }
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create(inode: u64, name: &str, data: &str) -> Vec<Event> {
        vec![
            Event::Create { inode, name: name.into() },
            Event::Write { inode, at: 0, data: data.into() },
        ]
    }

    /// The contents of `name` that are possible after `events`; None: no such file.
    fn possible(name: &str, events: &[Event]) -> BTreeSet<Option<String>> {
        let mut disk = Disk::new(vec![("a".into(), b"old!".to_vec())], None);
        events.iter().for_each(|event| disk.apply(event).unwrap());
        let text = |files: Files| files.get(name).map(|c| String::from_utf8(c.to_vec()).unwrap());
        disk.after_power_cut().unwrap().into_iter().map(text).collect()
    }

    fn set(all: &[&str]) -> BTreeSet<Option<String>> {
        all.iter().map(|s| (*s != "-").then(|| s.to_string())).collect()
    }

    fn replace(flush_file: bool, flush_names: bool) -> Vec<Event> {
        let mut events = create(2, "b", "new!");
        events.extend(flush_file.then_some(Event::SyncFile { inode: 2 }));
        events.push(Event::Rename { from: "b".into(), to: "a".into() });
        events.extend(flush_names.then_some(Event::SyncNames));
        events
    }

    #[test]
    fn a_new_file_needs_both_flushes() {
        assert_eq!(possible("b", &create(2, "b", "new!")), set(&["-", "", "ne", "new!", "\0\0\0\0"]));
        let mut flushed = create(2, "b", "new!");
        flushed.push(Event::SyncFile { inode: 2 });
        assert_eq!(possible("b", &flushed), set(&["-", "new!"]));
        flushed.push(Event::SyncNames);
        assert_eq!(possible("b", &flushed), set(&["new!"]));
    }

    #[test]
    fn a_rename_shows_the_old_or_the_new_file_only_if_the_new_one_was_flushed() {
        assert_eq!(possible("a", &replace(true, false)), set(&["old!", "new!"]));
        assert_eq!(possible("a", &replace(true, true)), set(&["new!"]));
        assert_eq!(possible("a", &replace(false, true)), set(&["", "ne", "new!", "\0\0\0\0"]));
    }

    #[test]
    fn names_are_lost_independently() {
        let mut events = replace(true, true);
        events.extend(create(3, "c", ""));
        events.push(Event::Remove { name: "a".into() });
        let mut disk = Disk::new(vec![("a".into(), b"old!".to_vec())], None);
        events.iter().for_each(|event| disk.apply(event).unwrap());
        let names: BTreeSet<String> =
            disk.after_power_cut().unwrap().iter().map(|f| f.keys().cloned().collect::<Vec<_>>().join("+")).collect();
        assert_eq!(names, ["", "a", "a+c", "c"].map(String::from).into());
        assert_eq!(disk.now().into_keys().collect::<Vec<_>>(), ["c"]);
    }

    #[test]
    fn an_overwritten_file_can_be_cut_short() {
        let opened = Event::Open { inode: 1, name: "a".into() };
        let events = [opened, Event::Resize { inode: 1, size: 0 }, Event::Write { inode: 1, at: 0, data: b"new!".to_vec() }];
        // Half of two changes is the first one: the file is empty.
        assert_eq!(possible("a", &events), set(&["old!", "", "new!", "\0\0\0\0"]));
    }

    #[test]
    fn an_inode_can_be_used_again() {
        let mut events = vec![Event::Remove { name: "a".into() }, Event::SyncNames];
        events.extend(create(1, "b", "two"));
        events.extend([Event::SyncFile { inode: 1 }, Event::SyncNames]);
        assert_eq!(possible("b", &events), set(&["two"]));
        assert_eq!(possible("a", &events), set(&["-"]));
    }
}
