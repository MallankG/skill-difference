//! Decides what happens to each skill when two computers changed things.
//!
//! These functions touch no files, so every case is easy to test.

use std::collections::{BTreeMap, BTreeSet};

/// A skill's name and the fingerprint of its content.
pub type Skills = BTreeMap<String, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Both sides are equal.
    Same,
    /// Only this computer changed it: put it in the backup.
    PushMine,
    /// Only this computer deleted it: take it out of the backup.
    DeleteTheirs,
    /// Only the backup changed: bring it here.
    TakeTheirs,
    /// Only the backup lost it: move it to the trash here.
    DeleteMine,
    /// Both sides changed it in different ways: the person decides.
    Conflict,
}

/// `base` is the content both sides had after the last backup. `None` means the
/// skill is not there.
pub fn decide(base: Option<&str>, mine: Option<&str>, theirs: Option<&str>) -> Action {
    if mine == theirs {
        Action::Same
    } else if theirs == base {
        if mine.is_some() { Action::PushMine } else { Action::DeleteTheirs }
    } else if mine == base {
        if theirs.is_some() { Action::TakeTheirs } else { Action::DeleteMine }
    } else {
        Action::Conflict
    }
}

/// Decides for every skill, except those in `skipped`: we could not read them,
/// and must not mistake that for a deletion.
pub fn plan(
    base: &Skills,
    mine: &Skills,
    theirs: &Skills,
    skipped: &BTreeSet<String>,
) -> BTreeMap<String, Action> {
    // A side with no skills at all is a new computer, an empty repository or a
    // disk that is not connected. It never means "delete everything", so we
    // forget what we knew and copy instead.
    let nothing = Skills::new();
    let one_side_empty = (mine.is_empty() && skipped.is_empty()) || theirs.is_empty();
    let base = if one_side_empty { &nothing } else { base };

    let names: BTreeSet<&String> = base.keys().chain(mine.keys()).chain(theirs.keys()).collect();
    names
        .into_iter()
        .filter(|name| !skipped.contains(*name))
        .map(|name| {
            let content = |side: &'_ Skills| side.get(name).cloned();
            let (base, mine, theirs) = (content(base), content(mine), content(theirs));
            (name.clone(), decide(base.as_deref(), mine.as_deref(), theirs.as_deref()))
        })
        .collect()
}

/// The same idea for one label. When both sides changed it, this computer wins:
/// the other text stays in the backup's history.
pub fn pick<T: PartialEq + Clone>(base: &T, mine: &T, theirs: &T) -> T {
    if mine == base { theirs.clone() } else { mine.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_every_combination() {
        use Action::*;
        let (a, b, c) = (Some("a"), Some("b"), Some("c"));
        let cases = [
            (None, None, None, Same),
            (a, a, a, Same),
            (None, a, a, Same), // the same new skill on both sides
            (a, b, b, Same),    // the same change on both sides
            (a, None, None, Same),
            (a, b, a, PushMine),
            (None, a, None, PushMine),
            (a, None, a, DeleteTheirs),
            (a, a, b, TakeTheirs),
            (None, None, a, TakeTheirs),
            (a, a, None, DeleteMine),
            (a, b, c, Conflict),
            (None, a, b, Conflict), // two different new skills with one name
            (a, b, None, Conflict), // changed here, deleted there
            (a, None, b, Conflict), // deleted here, changed there
        ];
        for (base, mine, theirs, expected) in cases {
            assert_eq!(decide(base, mine, theirs), expected, "{base:?} {mine:?} {theirs:?}");
        }
    }

    fn skills(names: &[&str]) -> Skills {
        names.iter().map(|name| (name.to_string(), format!("content of {name}"))).collect()
    }

    #[test]
    fn an_empty_side_never_deletes_everything() {
        let (some, none, skipped) = (skills(&["a", "b"]), Skills::new(), BTreeSet::new());
        let actions = plan(&some, &none, &some, &skipped);
        assert!(actions.len() == 2 && actions.values().all(|action| *action == Action::TakeTheirs));
        let actions = plan(&some, &some, &none, &skipped);
        assert!(actions.len() == 2 && actions.values().all(|action| *action == Action::PushMine));
    }

    #[test]
    fn one_deletion_among_others_is_followed() {
        let (both, one, skipped) = (skills(&["a", "b"]), skills(&["a"]), BTreeSet::new());
        assert_eq!(plan(&both, &one, &both, &skipped)["b"], Action::DeleteTheirs);
        assert_eq!(plan(&both, &both, &one, &skipped)["b"], Action::DeleteMine);
    }

    #[test]
    fn a_skill_that_could_not_be_read_is_left_alone() {
        let both = skills(&["a", "b"]);
        let skipped = BTreeSet::from(["b".to_string()]);
        let actions = plan(&both, &skills(&["a"]), &both, &skipped);
        assert_eq!(actions.into_iter().collect::<Vec<_>>(), [("a".to_string(), Action::Same)]);
        let skipped = BTreeSet::from(["a".to_string(), "b".to_string()]);
        assert!(plan(&both, &Skills::new(), &both, &skipped).is_empty());
    }

    #[test]
    fn labels_follow_the_side_that_changed() {
        assert_eq!(pick(&1, &1, &2), 2);
        assert_eq!(pick(&1, &3, &1), 3);
        assert_eq!(pick(&1, &3, &2), 3);
    }
}
