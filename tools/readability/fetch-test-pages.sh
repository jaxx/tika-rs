#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
#
# Fetches Mozilla Readability's conformance pages (test/test-pages) at the
# commit Tika's tika-readability pins, for
# crates/tika-readability/tests/upstream_test_pages.rs. They land under
# target/ and are never committed.
set -eu
SHA=ab4027a8b37669745016869a37a504727992b2ba
SHA512=03d131a715ce83def1d3142b5c9946da0a92f99f982036caf03858e26b131b9d73526b29e653a0c39be9693c4735eaf522230c8990f68d409d53e56e0ebc07eb
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT="$ROOT/target/readability-upstream"
TGZ="$OUT/readability-$SHA.tar.gz"
mkdir -p "$OUT"
if [ ! -f "$TGZ" ]; then
  curl -fsSL -o "$TGZ.part" "https://codeload.github.com/mozilla/readability/tar.gz/$SHA"
  mv "$TGZ.part" "$TGZ"
fi
echo "$SHA512  $TGZ" | sha512sum -c -
tar -xzf "$TGZ" -C "$OUT" "readability-$SHA/test/test-pages"
echo "$OUT/readability-$SHA/test/test-pages"
