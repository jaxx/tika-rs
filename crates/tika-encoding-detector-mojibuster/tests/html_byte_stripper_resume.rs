// SPDX-License-Identifier: Apache-2.0

//! Port of `HtmlByteStripperResumeTest`: chunked stripping with a carried
//! cursor equals one strip of the final buffer, for every chunking.

mod common;

use common::JavaRandom;
use tika_encoding_detector_mojibuster::html_byte_stripper::{
    Cursor, strip_tags, strip_tags_resume,
};

const SAMPLES: &[&str] = &[
    "plain text, no markup at all — even multibyte: čšž 中文 🚀",
    "<html><head><title>t</title></head><body>Hello <b>world</b></body></html>",
    "before<!-- a comment with <tags> inside -->after",
    "x<!-- unterminated comment...",
    "a<!DOCTYPE html>b<?xml version=\"1.0\"?>c",
    "<script>var a = '<div>'; // not a tag </script>text<style>.x{}</style>tail",
    "<img alt=\"seen text\" src=\"nope.png\" title='also seen'>body",
    "AT&T &amp; friends &#65; &#x42; &notanentity; &unterminated",
    "stray < less-than and << double and <3 hearts",
    "<a href=\"x\">link</a><ul><li>item</li></ul>",
    "<div class='q' aria-label=\"read me\">deep</div>",
    "čšž<em>中文</em>🚀<!--中-->done",
    "text</scripted>more<script>raw</script>end",
    "<!",
    "<!-",
    "<!--",
    "<!-->",
    "<!---->tail",
];

fn single_shot(src: &[u8]) -> (Vec<u8>, usize) {
    let mut dst = vec![0u8; src.len() + 16];
    let r = strip_tags(src, &mut dst);
    (dst[..r.length].to_vec(), r.tag_count)
}

fn check(src: &[u8], cuts: &[usize], want: &(Vec<u8>, usize), label: &str) {
    let mut dst = vec![0u8; src.len() + 16];
    let mut cursor = Cursor::new();
    let mut prev = 0;
    for &cut in cuts {
        let end = prev.max(cut);
        strip_tags_resume(&src[..end], &mut dst, &mut cursor, false);
        prev = end;
    }
    strip_tags_resume(src, &mut dst, &mut cursor, true);
    assert_eq!(want.1, cursor.tag_count(), "{label} cuts={cuts:?}");
    assert_eq!(
        want.0,
        dst[..cursor.content_length()],
        "{label} cuts={cuts:?}"
    );
}

// Java: HtmlByteStripperResumeTest#testEveryBoundaryEqualsSingleShot
#[test]
fn test_every_boundary_equals_single_shot() {
    for sample in SAMPLES {
        let src = sample.as_bytes();
        let want = single_shot(src);
        for cut in 0..=src.len() {
            check(src, &[cut], &want, sample);
        }
        for c1 in (0..=src.len()).step_by(3) {
            for c2 in (c1..=src.len()).step_by(3) {
                check(src, &[c1, c2], &want, sample);
            }
        }
    }
}

// Java: HtmlByteStripperResumeTest#testRandomChunkingsOnConcatenatedSamples
#[test]
fn test_random_chunkings_on_concatenated_samples() {
    let src: Vec<u8> = (0..50)
        .flat_map(|i| SAMPLES[i % SAMPLES.len()].bytes())
        .collect();
    let want = single_shot(&src);
    let mut random = JavaRandom::new(42);
    for trial in 0..200 {
        let n_cuts = 1 + random.next_usize(8);
        let mut cuts: Vec<usize> = (0..n_cuts)
            .map(|_| random.next_usize(src.len() + 1))
            .collect();
        cuts.sort_unstable();
        check(&src, &cuts, &want, &format!("concat trial {trial}"));
    }
}
