// SPDX-License-Identifier: Apache-2.0

//! Port of `HashedArbitrationTest`, on `HashedJunkModelTest`'s test model.

mod common;

use common::{cs, decode, get_bytes, test_model};
use indexmap::IndexMap;
use tika_core::java::nio::charset::Charset;
use tika_ml_junkdetect::HashedJunkModel;
use tika_ml_junkdetect::hashed_arbitration::decide;

fn texts(entries: &[(&str, &str)]) -> IndexMap<Charset, String> {
    entries
        .iter()
        .map(|&(c, t)| (cs(c), t.to_string()))
        .collect()
}

/// The candidate with the highest pair value, first on ties.
fn champion(model: &HashedJunkModel, texts: &IndexMap<Charset, String>) -> Charset {
    let mut best: Option<Charset> = None;
    for (&c, t) in texts {
        if best.is_none_or(|b| model.pair_value(t) > model.pair_value(&texts[&b])) {
            best = Some(c);
        }
    }
    best.unwrap()
}

// Java: HashedArbitrationTest#championIsTheHighestPairValueAndTheLogitIsOverTheRunnerUp
#[test]
fn champion_is_the_highest_pair_value_and_the_logit_is_over_the_runner_up() {
    let model = test_model();
    let texts = texts(&[
        ("UTF-8", "Άρθρα του Ευρωπαϊκού"),
        ("windows-1252", "¶ρθρα του Ευρωπαϊκού"),
        ("ISO-8859-1", "Ά ρθρα"),
    ]);
    let d = decide(&model, &texts, None, None);
    let best = champion(&model, &texts);
    assert_eq!(best, d.get_champion());
    let mut runner = f64::NEG_INFINITY;
    let mut runner_text = None;
    for t in texts.values() {
        if *t != texts[&best] && model.pair_value(t) > runner {
            runner = model.pair_value(t);
            runner_text = Some(t);
        }
    }
    let runner_text = runner_text.unwrap();
    assert_eq!(
        model.pairwise_logit(&texts[&best], runner_text),
        d.get_logit()
    );
    assert_eq!(
        model.pairwise_difference(&texts[&best], runner_text),
        d.get_difference()
    );
    assert!(d.get_logit() >= 0.0);
    assert_eq!(None, d.get_anchor());
    assert_eq!(best, d.pick_at(f64::MAX));
}

// Java: HashedArbitrationTest#thinMarginDefersToTheStructuralAnchorThenTheDeclaredOne
#[test]
fn thin_margin_defers_to_the_structural_anchor_then_the_declared_one() {
    let model = test_model();
    let (utf8, w1252) = (cs("UTF-8"), cs("windows-1252"));
    let texts = texts(&[("UTF-8", "café"), ("windows-1252", "cafÃ©")]);
    let d = decide(&model, &texts, None, None);
    let loser = if d.get_champion() == utf8 {
        w1252
    } else {
        utf8
    };
    let s = decide(&model, &texts, Some(loser), Some(d.get_champion()));
    assert_eq!(Some(loser), s.get_anchor());
    assert_eq!(loser, s.pick_at(d.get_logit() + 1e-6));
    assert_eq!(d.get_champion(), s.pick_at(d.get_logit()));
    assert!(s.defers(d.get_logit() + 1.0));
    assert_eq!(
        Some(loser),
        decide(&model, &texts, None, Some(loser)).get_anchor()
    );
    // the model's own threshold
    assert_eq!(s.pick_at(f64::from(model.get_defer_threshold())), s.pick());
}

// Java: HashedArbitrationTest#declarationWithReplacementCharactersIsNotAnAnchor
/// From a CC page declared iso-8859-3 but written in Latin-1 with UTF-8
/// fragments: 0xC3 is undefined in ISO-8859-3.
#[test]
fn declaration_with_replacement_characters_is_not_an_anchor() {
    let model = test_model();
    let iso3 = cs("ISO-8859-3");
    let mut page = get_bytes(
        "Correo Electrónico. ¡Por favor, consulte la Composición Municipal y los Trámites Oficiales. ",
        "ISO-8859-1",
    );
    page.extend(get_bytes(
        "Información del municipio, días de atención.",
        "UTF-8",
    ));
    let by_decode = |bytes: &[u8]| -> IndexMap<Charset, String> {
        [
            (cs("windows-1252"), decode(bytes, "windows-1252")),
            (iso3, decode(bytes, "ISO-8859-3")),
        ]
        .into_iter()
        .collect()
    };
    let t = by_decode(&page);
    assert!(t[&iso3].contains('\u{FFFD}'));
    let d = decide(&model, &t, None, Some(iso3));
    assert_eq!(champion(&model, &t), d.get_champion());
    // the declared decode is an anchor only when it is the champion itself
    assert_eq!((d.get_champion() == iso3).then_some(iso3), d.get_anchor());
    assert_eq!(d.get_champion(), d.pick_at(f64::MAX));
    // a champion with as many replacement characters leaves the
    // declaration as the anchor
    let same = texts(&[
        ("windows-1252", "caf\u{FFFD} und mehr"),
        ("ISO-8859-3", "ca\u{FFFD}s und mehr"),
    ]);
    let b = decide(&model, &same, None, Some(iso3));
    if b.get_champion() != iso3 {
        assert_eq!(Some(iso3), b.get_anchor());
    }
    // one with fewer does not: 0x81 is undefined in windows-1252, a C1
    // control in ISO-8859-3
    let mut stray = get_bytes(
        "¡Bienvenidos al Ayuntamiento! ¿Necesita ayuda? ",
        "ISO-8859-1",
    );
    stray.extend(&page);
    stray.push(0x81);
    let fewer = by_decode(&stray);
    assert!(fewer[&cs("windows-1252")].contains('\u{FFFD}'));
    let f = decide(&model, &fewer, None, Some(iso3));
    assert_eq!(champion(&model, &fewer), f.get_champion());
    assert_eq!((f.get_champion() == iso3).then_some(iso3), f.get_anchor());
}

// Java: HashedArbitrationTest#identicalTextsHaveNoMarginAndNeverDefer
#[test]
fn identical_texts_have_no_margin_and_never_defer() {
    let model = test_model();
    let texts = texts(&[("windows-1252", "plain"), ("ISO-8859-1", "plain")]);
    let d = decide(&model, &texts, Some(cs("ISO-8859-1")), None);
    assert_eq!(cs("windows-1252"), d.get_champion());
    assert!(d.get_logit().is_nan());
    assert_eq!(0, d.get_difference());
    assert_eq!(cs("windows-1252"), d.pick_at(f64::MAX));
    let empty = IndexMap::new();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| decide(
            &model, &empty, None, None
        )))
        .is_err()
    );
}
