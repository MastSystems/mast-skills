//! TDD test for the `ConstraintItem` trait (mast/3 Prep 1).
//!
//! Exercises a `Constraint` THROUGH a `&dyn ConstraintItem` to prove the
//! trait exposes the constraint's shape (key, value segments, normative
//! prefix, position, key range, multiline flag) without leaking the
//! concrete struct.

use mast_lang_ast::{Constraint, ConstraintItem, Normative, Pos, Range, RuleSegment};

#[test]
fn constraint_item_accessors_through_dyn() {
    let c = Constraint {
        key: "success.parses".to_string(),
        value: vec![RuleSegment::text("the input round-trips", 0)],
        normative: Normative::Must,
        multiline: true,
        pos: Pos { line: 7, col: 3 },
        key_range: Range::new(Pos { line: 7, col: 3 }, Pos { line: 7, col: 11 }),
    };

    // Access strictly through the trait object — the concrete type is erased.
    let item: &dyn ConstraintItem = &c;

    assert_eq!(item.key(), "success.parses");
    assert_eq!(item.value_segments().len(), 1);
    assert!(matches!(item.value_segments()[0], RuleSegment::Text { .. }));
    assert_eq!(item.normative(), Normative::Must);
    assert_eq!(item.pos(), Pos { line: 7, col: 3 });
    assert_eq!(
        item.key_range(),
        Range::new(Pos { line: 7, col: 3 }, Pos { line: 7, col: 11 })
    );
    assert!(item.multiline());
}

#[test]
fn constraint_item_defaults_through_dyn() {
    let c = Constraint::default();
    let item: &dyn ConstraintItem = &c;

    assert_eq!(item.key(), "");
    assert!(item.value_segments().is_empty());
    assert_eq!(item.normative(), Normative::None);
    assert_eq!(item.pos(), Pos::default());
    assert!(item.key_range().is_zero());
    assert!(!item.multiline());
}
