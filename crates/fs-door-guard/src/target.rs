//! What a guard is bound to.
//!
//! Pattern: Value Object - private fields, built only from already-checked parts.

use fs_core_value::{CommandWord, KindName, ModuleName, ObjectId};

use crate::MarkName;

/// Pattern: Value Object - what a word is called at the door: the module that owns it and the word.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Capability {
    module: ModuleName,
    word: CommandWord,
}

impl Capability {
    /// The word `word` of the module `module`.
    #[must_use]
    pub fn new(module: ModuleName, word: CommandWord) -> Self {
        Self { module, word }
    }

    /// The module that owns the word.
    #[must_use]
    pub fn module(&self) -> &ModuleName {
        &self.module
    }

    /// The word.
    #[must_use]
    pub fn word(&self) -> &CommandWord {
        &self.word
    }
}

/// Pattern: Value Object - the target of a binding and of a pass: a capability on a kind (`Capability`), or on one object of
/// that kind (`Object`: its id and its marks). There is no public struct literal; the two constructors take parts that were
/// checked already, so a target never holds a bare string.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Target {
    capability: Capability,
    kind: KindName,
    object: Option<ObjectTarget>,
}

/// The object part of an object target.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ObjectTarget {
    id: ObjectId,
    marks: Vec<MarkName>,
}

impl Target {
    /// The capability `capability` on the kind `kind`.
    #[must_use]
    pub fn capability(capability: Capability, kind: KindName) -> Self {
        Self {
            capability,
            kind,
            object: None,
        }
    }

    /// The capability on the object `id` of `kind` carrying `marks` (sorted, each once: two spellings of one set are equal). Two
    /// objects with the same marks are two targets, so a pass for one never opens the other.
    #[must_use]
    pub fn object(
        capability: Capability,
        kind: KindName,
        id: ObjectId,
        mut marks: Vec<MarkName>,
    ) -> Self {
        marks.sort();
        marks.dedup();
        Self {
            capability,
            kind,
            object: Some(ObjectTarget { id, marks }),
        }
    }

    /// The id of the object of an object target; `None` for a capability target.
    #[must_use]
    pub fn object_id(&self) -> Option<&ObjectId> {
        self.object.as_ref().map(|o| &o.id)
    }

    /// The capability.
    #[must_use]
    pub fn capability_word(&self) -> &Capability {
        &self.capability
    }

    /// The kind.
    #[must_use]
    pub fn kind(&self) -> &KindName {
        &self.kind
    }

    /// The marks of an object target; `None` for a capability target.
    #[must_use]
    pub fn marks(&self) -> Option<&[MarkName]> {
        self.object.as_ref().map(|o| o.marks.as_slice())
    }
}

/// A capability from the short test form `note.update` (module `fs-module-note`, word `update`).
#[cfg(test)]
pub(crate) fn cap_for_tests(text: &str) -> Capability {
    use fs_core_value::CheckedName;
    let (module, word) = text.split_once('.').expect("module.word");
    Capability::new(
        ModuleName::parse(&format!("fs-module-{module}")).expect("a module"),
        CommandWord::parse(word).expect("a word"),
    )
}

#[cfg(test)]
mod tests {
    use fs_core_value::CheckedName;

    use super::*;

    fn id(last: u8) -> ObjectId {
        let mut bytes = [0_u8; 16];
        bytes[6] = 0x70;
        bytes[8] = 0x80;
        bytes[15] = last;
        ObjectId::from_bytes(bytes).expect("an object id")
    }

    fn target(marks: &[&str]) -> Target {
        target_of(1, marks)
    }

    fn target_of(object: u8, marks: &[&str]) -> Target {
        let marks = marks
            .iter()
            .map(|m| MarkName::parse(m).expect("a mark"))
            .collect();
        Target::object(
            cap_for_tests("note.update"),
            KindName::parse("Note").expect("a kind"),
            id(object),
            marks,
        )
    }

    #[test]
    fn two_objects_with_the_same_marks_are_two_targets() {
        assert_ne!(target_of(1, &["a"]), target_of(2, &["a"]));
        assert_eq!(target_of(1, &["a"]).object_id(), Some(&id(1)));
    }

    #[test]
    fn two_spellings_of_one_set_of_marks_are_one_target() {
        assert_eq!(target(&["b", "a", "a"]), target(&["a", "b"]));
        assert_ne!(target(&["a"]), target(&["b"]));
    }

    #[test]
    fn a_capability_target_has_no_marks() {
        let t = Target::capability(
            cap_for_tests("note.update"),
            KindName::parse("Note").expect("a kind"),
        );
        assert!(t.marks().is_none());
        assert_ne!(t, target(&[]));
    }
}
