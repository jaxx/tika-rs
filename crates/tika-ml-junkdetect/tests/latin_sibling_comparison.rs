// SPDX-License-Identifier: Apache-2.0

//! Port of `LatinSiblingComparisonTest`: `JunkDetector::compare` picks
//! windows-1252 over its Latin single-byte siblings on Western European
//! prose.

mod common;

use common::{decode, get_bytes};
use tika_core::quality::TextQualityDetector;
use tika_ml_junkdetect::JunkDetector;

const WRONG_CHARSETS: [&str; 3] = ["IBM850", "IBM852", "x-MacRoman"];

/// Prose that survives a windows-1252 round trip, with the discriminating
/// letters.
const PROBES: [(&str, &str); 7] = [
    (
        "finnish",
        "Talven ensimmäinen pakkasaamu Hausjärven jäällä oli häikäisevän kirkas. Lapset ihmettelevät, miksi vesi muuttuu yhtäkkiä kovaksi, ja äiti selittää miten lämpötila vaikuttaa järven pintaan koko talven ajan.",
    ),
    (
        "french-euro",
        "Le spécialiste propose une consultation à 115 € pour les nouveaux clients. Après un premier échange, il prépare un devis détaillé qui précise les différentes étapes du projet et les délais associés.",
    ),
    (
        "german-umlauts",
        "Für Anfänger empfehlen wir den Grundkurs, in dem die wichtigsten Regeln erklärt werden. Sie können jederzeit Fragen stellen, und unsere Lehrkräfte gehen gerne auf alle Schwierigkeiten ein. Die nächste Stunde beginnt am Montag um neun Uhr.",
    ),
    (
        "portuguese",
        "As sprites fêmeas do novo jogo trazem habilidades especiais que não existiam na versão anterior. Cada personagem possui uma história própria e o jogador pode escolher o estilo de combate que prefere antes de iniciar a primeira missão.",
    ),
    (
        "spanish-acutes",
        "Para obtener más información sobre el tamaño del archivo, consulte la sección correspondiente en la dirección indicada y éntrela en el formulario. Si tiene dudas, envíe un correo electrónico al equipo de soporte técnico.",
    ),
    (
        "spanish-names",
        "José Canalda escribió una novela de ficción y fantasía ambientada en Alcalá, donde un grupo de jóvenes investiga una serie de fenómenos extraños. La obra recibió críticas muy favorables en revistas especializadas.",
    ),
    (
        "spanish-guillemets",
        "Garcilaso de la Vega, conocido como »El Inca«, escribió sobre la historia de los pueblos andinos antes y después de la conquista. Sus textos combinan testimonio personal con relatos transmitidos por la tradición oral.",
    ),
];

// Java: LatinSiblingComparisonTest#junkDetectorPicksWindows1252OverLatinSiblings
#[test]
fn junk_detector_picks_windows1252_over_latin_siblings() {
    let detector = JunkDetector::load_from_classpath().unwrap();
    let mut failures = Vec::new();
    for (name, text) in PROBES {
        let bytes = get_bytes(text, "windows-1252");
        let as_win1252 = decode(&bytes, "windows-1252");
        for wrong in WRONG_CHARSETS {
            let cmp = detector.compare("windows-1252", &as_win1252, wrong, &decode(&bytes, wrong));
            if cmp.winner() != "windows-1252" {
                failures.push(format!(
                    "FAIL {name:<20} vs {wrong:<12} winner={:<12} delta={:.3}",
                    cmp.winner(),
                    cmp.delta()
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
