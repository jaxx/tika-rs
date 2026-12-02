// SPDX-License-Identifier: Apache-2.0

//! Port of `IdenticalDecodingsTest`, through the module's test classpath
//! chain (tika-core, Mojibuster, the junk filter).

mod common;

use common::{detect_default, get_bytes};

// Java: IdenticalDecodingsTest#identicalLatinDecodesPickMostFrequent
/// E1 is á in windows-1252, windows-1250 and ISO-8859-2 alike: the most
/// frequent charset wins.
#[test]
fn identical_latin_decodes_pick_most_frequent() {
    let results = detect_default(&get_bytes("the name is ándre", "ISO-8859-1"));
    assert_eq!("windows-1252", results[0].get_charset().name());
}
