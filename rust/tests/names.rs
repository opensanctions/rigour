//! Exercise the public library surface as a downstream crate.
use std::collections::HashSet;
use std::thread;

use rigour_core::names::{
    AnalyzeConfig, Name, NamePart, NamePartTag::*, NameTypeTag::*, Span, Symbol, SymbolCategory,
    analyze_names, consolidate_names,
};

#[test]
fn values_are_thread_safe() {
    fn check<T: Send + Sync>() {}
    check::<Name>();
    check::<NamePart>();
    check::<Span>();
    check::<AnalyzeConfig>();
}

#[test]
fn token_values_and_identity() {
    let mut part = NamePart::new("Петро́", 0, UNSET, true);
    assert_eq!(part.ascii.as_deref(), Some("Petro"));
    assert_eq!(part.metaphone.as_deref(), Some("PTR"));
    let parts = HashSet::from([part.clone()]);
    part.tag = GIVEN;
    assert!(parts.contains(&part));
    assert_ne!(part, NamePart::new("Петро́", 1, GIVEN, true));

    let arabic = NamePart::new("أسامة", 0, UNSET, true);
    assert_eq!(arabic.comparable, arabic.form);
    assert!(!arabic.latinize);
    let huge = NamePart::new("099999999999999999999", 0, UNSET, true);
    assert!(huge.numeric);
    assert_eq!(huge.integer, None);
    assert_eq!(huge.comparable, "99999999999999999999");
}

#[test]
fn annotations_resolve_by_position() {
    let mut name = Name::new("A A Milne", None, PER, false);
    let initial = Symbol::from_str(SymbolCategory::INITIAL, "a");
    assert!(name.apply_part(0, initial.clone()));
    assert!(name.apply_part(1, initial.clone()));
    assert!(!name.apply_part(1, initial.clone()));
    assert!(!name.apply_part(3, initial.clone()));
    assert_eq!(name.symbols(), HashSet::from([&initial]));
    let sym = Symbol::from_str(SymbolCategory::NAME, "test");
    name.apply_phrase("a milne", sym.clone());
    name.apply_phrase("a milne", sym);
    assert_eq!(name.spans.len(), 3);
    assert_eq!(name.spans[2].parts, [1, 2]);
    assert_eq!(name.spans[2].comparable(&name), "a milne");
    name.tag_text("A Milne", GIVEN, 1);
    assert_eq!(name.parts[1].tag, UNSET);
    assert_eq!(name.spans[2].parts(&name).last().unwrap().tag, GIVEN);
    name.tag_text("Milne", FAMILY, 1);
    assert_eq!(name.parts[2].tag, AMBIGUOUS);
}

#[test]
fn alias_order_and_separate_consolidation() {
    let input = ["John Smith", "", "John K Smith", "JOHN SMITH", "Alice"].map(String::from);
    let tags = [(GIVEN, vec!["John".into()]), (MIDDLE, vec!["John".into()])];
    let cfg = AnalyzeConfig {
        consolidate: false,
        ..Default::default()
    };
    let names = analyze_names(PER, &input, &tags, &cfg);
    assert_eq!(names.len(), 3);
    assert_eq!(names[0].original, "John Smith");
    assert_eq!(names[0].parts[0].tag, GIVEN);
    assert!(names[1].contains(&names[0]));
    let kept = consolidate_names(&names);
    assert_eq!(kept, [&names[1], &names[2]]);
    assert_eq!(
        analyze_names(PER, &input, &tags, &Default::default()),
        names[1..]
    );
    assert!(HashSet::from([names[0].clone()]).contains(&Name::new("JOHN SMITH", None, UNK, false)));
}

#[test]
fn configuration_and_inference() {
    let opts = AnalyzeConfig {
        infer_initials: true,
        phonetics: false,
        ..Default::default()
    };
    let names = analyze_names(PER, &["J Smith".into()], &[], &opts);
    assert!(
        names[0]
            .symbols()
            .contains(&Symbol::from_str(SymbolCategory::INITIAL, "j"))
    );
    assert!(names[0].parts[1].metaphone.is_none());

    let org = analyze_names(ENT, &["Acme LLC".into()], &[], &opts);
    assert_eq!(org[0].tag, ORG);
    assert_eq!(org[0].parts.last().unwrap().tag, LEGAL);

    let input = ["M/V Example 123456".to_string()];
    let opts = AnalyzeConfig {
        rewrite: false,
        numerics: false,
        ..opts
    };
    let names = analyze_names(OBJ, &input, &[], &opts);
    assert!(names[0].form.starts_with("m/v"));
    assert_eq!(names[0].parts.last().unwrap().tag, NUM);
    assert!(names[0].spans.is_empty());
    let opts = AnalyzeConfig {
        symbols: false,
        ..Default::default()
    };
    let names = analyze_names(ORG, &["Acme LLC 123456".into()], &[], &opts);
    assert!(names[0].spans.is_empty());
    assert_eq!(names[0].parts.last().unwrap().tag, NUM);
}

#[test]
fn threaded_analysis_matches_serial() {
    let input = [
        "Петро Іванов",
        "李小明",
        "John Doe",
        "Acme LLC",
        "Fund 123456",
    ]
    .map(String::from);
    let analyze = || analyze_names(ENT, &input, &[], &Default::default());
    let serial = analyze();
    thread::scope(|scope| {
        let workers: Vec<_> = (0..4).map(|_| scope.spawn(analyze)).collect();
        for worker in workers {
            let names = worker.join().unwrap();
            assert_eq!(names, serial);
            for (name, expected) in names.iter().zip(&serial) {
                assert_eq!(name.tag, expected.tag);
                assert_eq!(name.comparable, expected.comparable);
                assert_eq!(name.spans, expected.spans);
                assert!(
                    name.parts
                        .iter()
                        .map(|p| p.tag)
                        .eq(expected.parts.iter().map(|p| p.tag))
                );
            }
        }
    });
}
