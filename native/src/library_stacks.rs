use crate::{library::File, library_sources::LibrarySources};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

/// A copy from a completed scan, including copies outside the loaded Library page.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFile {
    pub id: String,
    #[serde(flatten)]
    pub sources: LibrarySources,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DuplicateGroup {
    pub files: Vec<DuplicateFile>,
}

/// The first loaded file owns the tile geometry and opens when the tile is tapped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    pub anchor: usize,
    pub members: Vec<String>,
}

#[derive(Default)]
pub struct LibraryStacks {
    groups: Vec<DuplicateGroup>,
    by_file: HashMap<String, (usize, usize)>,
    loaded: HashMap<String, usize>,
}

impl LibraryStacks {
    pub fn replace(&mut self, groups: Vec<DuplicateGroup>) {
        self.by_file.clear();
        self.loaded.clear();
        self.groups = groups;
        for (group, copies) in self.groups.iter().enumerate() {
            if copies.files.len() < 2 {
                continue;
            }
            for (index, file) in copies.files.iter().enumerate() {
                self.by_file.insert(file.id.clone(), (group, index));
            }
        }
    }

    pub fn stacks(&mut self, files: &[File]) -> Vec<Stack> {
        self.loaded.clear();
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (anchor, file) in files.iter().enumerate() {
            let group = self.by_file.get(&file.id).map(|(group, _)| *group);
            if let Some(group) = group {
                self.loaded.insert(file.id.clone(), anchor);
                if !seen.insert(group) {
                    continue;
                }
                let mut members = vec![file.id.clone()];
                members.extend(
                    self.groups[group]
                        .files
                        .iter()
                        .filter(|copy| copy.id != file.id)
                        .map(|copy| copy.id.clone()),
                );
                out.push(Stack { anchor, members });
            } else {
                out.push(Stack {
                    anchor,
                    members: vec![file.id.clone()],
                });
            }
        }
        out
    }

    pub fn summary(&self, id: &str) -> Option<&DuplicateFile> {
        let &(group, index) = self.by_file.get(id)?;
        self.groups.get(group)?.files.get(index)
    }

    pub fn loaded_index(&self, id: &str) -> Option<usize> {
        self.loaded.get(id).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(id: &str) -> File {
        serde_json::from_value(json!({"id":id,"sha256":id,"path":id})).unwrap()
    }

    fn group(ids: &[&str]) -> DuplicateGroup {
        serde_json::from_value(json!({
            "key":"image:one",
            "files":ids.iter().map(|id| json!({
                "id":id, "folderId":"folder", "path":id, "mediaType":"IMAGE",
                "sizeBytes":10, "thumbUrl":format!("/thumbnails/{id}.jpg"),
                "favoriteProviders":["e621"]
            })).collect::<Vec<_>>()
        }))
        .unwrap()
    }

    fn stacks(groups: Vec<DuplicateGroup>) -> LibraryStacks {
        let mut stacks = LibraryStacks::default();
        stacks.replace(groups);
        stacks
    }

    #[test]
    fn first_loaded_copy_anchors_the_stack_and_off_page_copies_remain_available() {
        let mut stacks = stacks(vec![group(&["b", "a", "c"])]);
        let files = vec![file("a"), file("b"), file("other")];
        let tiles = stacks.stacks(&files);
        assert_eq!(tiles.len(), 2);
        assert_eq!(tiles[0].anchor, 0);
        assert_eq!(tiles[0].members, ["a", "b", "c"]);
        assert_eq!(tiles[1].anchor, 2);
        assert_eq!(stacks.loaded_index("b"), Some(1));
        assert_eq!(stacks.loaded_index("c"), None);
        let off_page = stacks.summary("c").unwrap();
        assert_eq!(off_page.sources.favorite_providers, ["e621"]);
        assert!(stacks.summary("other").is_none());
    }

    #[test]
    fn refresh_reanchors_to_the_first_loaded_copy() {
        let mut stacks = stacks(vec![group(&["b", "a", "c"])]);
        let old = stacks.stacks(&[file("a"), file("b")]);
        assert_eq!(old[0].members[0], "a");
        stacks.replace(vec![group(&["b", "a", "c"])]);
        let refreshed = stacks.stacks(&[file("other"), file("b")]);
        assert_eq!(refreshed[1].anchor, 1);
        assert_eq!(refreshed[1].members, ["b", "a", "c"]);
        stacks.replace(vec![group(&["b", "a"])]);
        assert!(stacks.summary("c").is_none());
        assert_eq!(stacks.stacks(&[file("b")])[0].members, ["b", "a"]);
    }

    #[test]
    fn singleton_groups_leave_tiles_separate() {
        let mut stacks = stacks(vec![group(&["a"])]);
        let tiles = stacks.stacks(&[file("a"), file("b")]);
        assert_eq!(tiles.len(), 2);
        assert_eq!(tiles[0].members, ["a"]);
        assert_eq!(tiles[1].members, ["b"]);
    }
}
