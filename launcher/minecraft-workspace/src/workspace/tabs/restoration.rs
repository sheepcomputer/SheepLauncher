use super::*;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io, path::Path};

const FILE: &str = "workspace-session-v1.json";

#[derive(Deserialize, Serialize)]
pub(in crate::workspace) struct Snapshot {
    tabs: Vec<SavedTab>,
    selected: usize,
}

#[derive(Deserialize, Serialize)]
struct SavedTab {
    title: Option<String>,
    root: SavedPane,
    focused: usize,
    zoomed: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SavedPane {
    Library {
        instance: Option<String>,
    },
    Split {
        axis: Axis,
        ratio: f32,
        first: Box<SavedPane>,
        second: Box<SavedPane>,
    },
}

impl Snapshot {
    pub(in crate::workspace) fn read(data: &Path) -> io::Result<Self> {
        let file = std::fs::File::open(data.join(FILE))?;
        Ok(serde_json::from_reader(io::BufReader::new(file))?)
    }

    pub(in crate::workspace) fn write(&self, data: &Path) -> io::Result<()> {
        let file = tempfile::NamedTempFile::new_in(data)?;
        serde_json::to_writer(file.as_file(), self)?;
        file.persist(data.join(FILE))?;
        Ok(())
    }

    pub(in crate::workspace) fn capture(
        tabs: &Tabs,
        instance: impl Fn(&Tab) -> Option<String>,
    ) -> Self {
        let mut saved = Vec::new();
        let mut selected = 0;
        for (index, entry) in tabs.entries.iter().enumerate() {
            if index == tabs.selected {
                selected = saved.len();
            }
            let Some(root) = SavedPane::capture(&entry.root, &instance) else {
                continue;
            };
            let mut leaves = Vec::new();
            entry.root.leaves(&mut leaves);
            let focused = leaves
                .into_iter()
                .filter(|tab| !matches!(tab, Tab::Console(_)))
                .position(|tab| *tab == entry.focused);
            saved.push(SavedTab {
                title: entry.title.clone(),
                root,
                focused: focused.unwrap_or_default(),
                zoomed: entry.zoomed && focused.is_some(),
            });
        }
        Self {
            tabs: saved,
            selected,
        }
    }

    pub(in crate::workspace) fn restore(self) -> Option<(Tabs, HashMap<u64, String>)> {
        if self.tabs.is_empty() {
            return None;
        }
        let mut tabs = Tabs::empty();
        let mut instances = HashMap::new();
        for entry in self.tabs {
            let root = entry.root.restore(&mut tabs, &mut instances);
            let mut leaves = Vec::new();
            root.leaves(&mut leaves);
            let focused = leaves
                .get(entry.focused)
                .copied()
                .unwrap_or(leaves[0])
                .clone();
            let zoomed = entry.zoomed && leaves.len() > 1;
            tabs.entries.push(Entry {
                id: tabs.next_entry,
                title: entry.title,
                root,
                focused,
                zoomed,
                floating: Vec::new(),
                layout_cache: RefCell::default(),
            });
            tabs.next_entry += 1;
        }
        tabs.selected = self.selected.min(tabs.entries.len() - 1);
        tabs.record_focus();
        Some((tabs, instances))
    }
}

impl SavedPane {
    fn capture(pane: &Pane, instance: &impl Fn(&Tab) -> Option<String>) -> Option<Self> {
        match pane {
            Pane::Leaf(Tab::Console(_)) => None,
            Pane::Leaf(tab) => Some(Self::Library {
                instance: instance(tab),
            }),
            Pane::Split {
                axis,
                ratio,
                first,
                second,
                ..
            } => {
                match (
                    Self::capture(first, instance),
                    Self::capture(second, instance),
                ) {
                    (Some(first), Some(second)) => Some(Self::Split {
                        axis: *axis,
                        ratio: *ratio,
                        first: Box::new(first),
                        second: Box::new(second),
                    }),
                    (first, second) => first.or(second),
                }
            }
        }
    }

    fn restore(self, tabs: &mut Tabs, instances: &mut HashMap<u64, String>) -> Pane {
        match self {
            Self::Library { instance } => {
                let id = tabs.next_library;
                let pane = tabs.library();
                if let Some(instance) = instance {
                    instances.insert(id, instance);
                }
                Pane::Leaf(pane)
            }
            Self::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let id = tabs.next_divider;
                tabs.next_divider += 1;
                Pane::Split {
                    id,
                    axis,
                    ratio: ratio.clamp(0., 1.),
                    first: Box::new(first.restore(tabs, instances)),
                    second: Box::new(second.restore(tabs, instances)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_tab_order_split_ratios_focus_and_instance_ids() {
        let mut tabs = Tabs::new();
        let first = tabs.selected().clone();
        let second = tabs.split(Direction::Right);
        let third = tabs.split(Direction::Down);
        assert!(tabs.resize(0, 0.37));
        let game = Tab::Game(PathBuf::from("temporary-game"));
        tabs.entries[0].replace(&third, game.clone());
        tabs.set_title(0, Some("Testing".into()));
        tabs.entries[0].zoomed = true;
        let active = tabs.add_library();
        assert!(tabs.select(active.clone()));
        let snapshot = Snapshot::capture(&tabs, |tab| {
            [
                (first.clone(), "first"),
                (second.clone(), "second"),
                (game.clone(), "third"),
                (active.clone(), "last"),
            ]
            .into_iter()
            .find_map(|(candidate, id)| (&candidate == tab).then(|| id.to_owned()))
        });

        let dir = tempfile::tempdir().unwrap();
        snapshot.write(dir.path()).unwrap();
        let (mut restored, instances) = Snapshot::read(dir.path()).unwrap().restore().unwrap();
        assert_eq!(restored.selected, 1);
        assert_eq!(restored.entries[0].title.as_deref(), Some("Testing"));
        assert_eq!(restored.entries[0].focused, Tab::Library(2));
        assert_eq!(restored.selected(), &Tab::Library(3));
        assert!(restored.entries[0].zoomed);
        assert!(matches!(restored.entries[0].root, Pane::Split {
            axis: Axis::Horizontal, ratio, ref second, ..
        } if ratio == 0.37 && matches!(**second, Pane::Split { axis: Axis::Vertical, .. })));
        assert_eq!(
            instances,
            HashMap::from([
                (0, "first".into()),
                (1, "second".into()),
                (2, "third".into()),
                (3, "last".into())
            ])
        );
        assert_eq!(restored.add_library(), Tab::Library(4));
    }
}
