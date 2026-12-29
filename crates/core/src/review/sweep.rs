//! What needs every file of the project, and not only the changed ones: who names what changed,
//! who still calls it as it was and what is a copy. Each file is read once for the three, which
//! in a large project is most of the time of a review.

use std::collections::HashSet;
use std::path::PathBuf;

use super::changed::Changed;
use super::words::Words;
use super::{Changes, api, calls, duplicates};
use crate::imports;
use crate::model::{ApiChange, Duplicate, FileId, Language, Project, Signal};

/// What the files of the project say about a change.
pub(super) struct Swept {
    pub api: Vec<ApiChange>,
    pub duplicates: Vec<Duplicate>,
    /// Calls that were left behind.
    pub calls: Vec<Signal>,
}

/// Looks for the three in all the files.
pub(super) fn sweep(
    project: &Project,
    changes: &Changes,
    changed: &[Changed<'_>],
    files: &[FileId],
) -> Swept {
    let api = api::changes(changed);
    let old = calls::changed(changed);
    let copies = duplicates::wanted(project, changes, files);
    let names = Words::new(api::names(&api).chain(calls::names(&old)));
    if names.is_empty() && copies.is_empty() {
        return Swept {
            api,
            duplicates: Vec::new(),
            calls: Vec::new(),
        };
    }
    let edited: HashSet<FileId> = changed.iter().filter_map(|it| it.file).collect();
    let read = imports::map_in_parallel(&project.files, |file| {
        if file.language == Language::Unknown {
            return Default::default();
        }
        let text = super::text(&project.root, &file.path);
        let said = names.said_in(&text);
        let is_edited = edited.contains(&file.id);
        (
            api::named(&api, &said),
            calls::in_file(project, file, &text, &said, &old, is_edited),
            duplicates::in_file(file, &text, &copies),
        )
    });
    let mut users: Vec<Vec<PathBuf>> = vec![Vec::new(); api.len()];
    let (mut called, mut places) = (Vec::new(), Vec::new());
    for (file, (named, calls, copied)) in project.files.iter().zip(read) {
        for index in named {
            users[index].push(file.path.clone());
        }
        called.push(calls);
        places.extend(copied);
    }
    Swept {
        calls: calls::left_behind(project, &old, &called),
        duplicates: duplicates::find(project, &copies, places),
        api: api::with_users(project, api, users),
    }
}
