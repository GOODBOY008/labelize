use labelize::job::coverage::{reconcile, Body, Scope, SymbolCheck, SymbolId, MAX_SYMBOLS};

fn intact(id: SymbolId) -> SymbolCheck {
    SymbolCheck::new(id, Body::Intact, None)
}

#[test]
fn unknown_zero_and_skipped_are_different() {
    for scope in [Scope::Unknown, Scope::NativeOnly, Scope::Document] {
        let report = reconcile(scope, &[], &[]).unwrap();
        assert_eq!(report.expected, (scope == Scope::Document).then_some(0));
        assert_eq!(report.checked, 0);
    }
    let id = SymbolId::single(2);
    let unchecked = SymbolCheck::new(id, Body::Unassessed, Some("source.unavailable"));
    let report = reconcile(Scope::Document, &[id], &[unchecked]).unwrap();
    assert_eq!(
        (report.expected, report.checked, report.unassessed),
        (Some(1), 0, 1)
    );
    let raw = reconcile(Scope::NativeOnly, &[id], &[intact(id)]).unwrap();
    assert_eq!((raw.expected, raw.checked), (None, 1));
    assert!(reconcile(Scope::Unknown, &[id], &[intact(id)]).is_err());
}

#[test]
fn equal_counts_do_not_prove_coverage() {
    let a = SymbolId::single(1);
    let b = SymbolId::single(3);
    for different in [
        a,
        SymbolId { page: 2, ..b },
        SymbolId { format: 2, ..b },
        SymbolId { copy: 2, ..b },
        SymbolId { instance: 2, ..b },
        SymbolId::single(4),
    ] {
        assert!(reconcile(Scope::Document, &[a, b], &[intact(a), intact(different)]).is_err());
        if different != a {
            let r = reconcile(
                Scope::Document,
                &[a, b, different],
                &[intact(different), intact(b), intact(a)],
            )
            .unwrap();
            assert_eq!(r.checked, 3);
        }
    }
    assert!(reconcile(Scope::Document, &[a, a], &[intact(a), intact(a)]).is_err());
    assert!(reconcile(Scope::Document, &[a], &[]).is_err());
    let zero = SymbolId::single(0);
    assert!(reconcile(Scope::Document, &[zero], &[intact(zero)]).is_err());
}

#[test]
fn every_non_intact_outcome_needs_a_reason() {
    let id = SymbolId::single(1);
    for body in [
        Body::Damaged,
        Body::Missing,
        Body::Uncertain,
        Body::Unassessed,
    ] {
        for reason in [None, Some(" ")] {
            assert!(reconcile(
                Scope::Document,
                &[id],
                &[SymbolCheck::new(id, body, reason)]
            )
            .is_err());
        }
        let check = SymbolCheck::new(id, body, Some("symbol.test"));
        let report = reconcile(Scope::Document, &[id], &[check]).unwrap();
        assert_eq!(report.checked, usize::from(body != Body::Unassessed));
    }
}

#[test]
fn never_drop_the_tail_of_a_large_inventory() {
    let ids: Vec<_> = (1..=MAX_SYMBOLS + 1).map(SymbolId::single).collect();
    let rows: Vec<_> = ids.iter().copied().map(intact).collect();
    assert!(reconcile(Scope::Document, &ids[..MAX_SYMBOLS], &rows[..MAX_SYMBOLS]).is_ok());
    assert!(reconcile(Scope::Document, &ids, &rows).is_err());
}
