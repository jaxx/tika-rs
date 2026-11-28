// SPDX-License-Identifier: Apache-2.0

//! `FastMarkdownTextRendererTest`: every tree renders identically through
//! the fast text path and through commonmark's stock one
//! ([`render_stock`]). Java's commonmark `Parser` is pulldown-cmark here
//! (with tables and strikethrough), its events built into a [`Tree`].

use pulldown_cmark::{Event, Options, Parser, Tag};

use super::node::{Kind, Tree};
use super::render::{render, render_stock};

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH
}

/// `PARSER.parse(markdown)`, for the node kinds these tests need.
fn parse(markdown: &str) -> Tree {
    let mut tree = Tree::new();
    let mut stack = vec![Tree::DOCUMENT];
    // a node per pushed level, popped by its end tag
    let mut depths: Vec<usize> = Vec::new();
    for event in Parser::new_ext(markdown, options()) {
        let top = *stack.last().unwrap();
        match event {
            Event::Start(tag) => {
                let before = stack.len();
                let kind = match tag {
                    Tag::Paragraph => Kind::Paragraph,
                    Tag::Heading { level, .. } => Kind::Heading(level as u8),
                    Tag::BlockQuote(_) => Kind::BlockQuote,
                    Tag::Emphasis => Kind::Emphasis,
                    Tag::Strong => Kind::StrongEmphasis,
                    Tag::Strikethrough => Kind::Strikethrough,
                    // titles are not kept: the tree's links have none
                    Tag::Link { dest_url, .. } => Kind::Link(dest_url.to_string()),
                    Tag::Image { dest_url, .. } => Kind::Image(dest_url.to_string()),
                    Tag::Table(_) => Kind::TableBlock,
                    Tag::TableHead => {
                        // commonmark: TableHead > TableRow > TableCell
                        let head = tree.create(Kind::TableHead);
                        tree.append_child(top, head);
                        stack.push(head);
                        Kind::TableRow
                    }
                    Tag::TableRow => {
                        // commonmark puts the body rows in a TableBody
                        let body = match tree.last_child(top) {
                            Some(b) if *tree.kind(b) == Kind::TableBody => b,
                            _ => {
                                let b = tree.create(Kind::TableBody);
                                tree.append_child(top, b);
                                b
                            }
                        };
                        stack.push(body);
                        Kind::TableRow
                    }
                    Tag::TableCell => {
                        let header = *tree.kind(tree.parent(top).unwrap()) == Kind::TableHead;
                        Kind::TableCell(header)
                    }
                    other => panic!("not needed by these tests: {other:?}"),
                };
                let parent = *stack.last().unwrap();
                let node = tree.create(kind);
                tree.append_child(parent, node);
                stack.push(node);
                depths.push(stack.len() - before);
            }
            Event::End(_) => {
                for _ in 0..depths.pop().unwrap() {
                    stack.pop();
                }
            }
            Event::Text(text) => match tree.last_child(top) {
                // commonmark merges adjacent text
                Some(last) if matches!(tree.kind(last), Kind::Text(_)) => {
                    if let Kind::Text(literal) = tree.kind_mut(last) {
                        literal.push_str(&text);
                    }
                }
                _ => {
                    let node = tree.create(Kind::Text(text.to_string()));
                    tree.append_child(top, node);
                }
            },
            Event::Code(code) => {
                let node = tree.create(Kind::Code(code.to_string()));
                tree.append_child(top, node);
            }
            Event::SoftBreak => {
                let node = tree.create(Kind::SoftLineBreak);
                tree.append_child(top, node);
            }
            Event::HardBreak => {
                let node = tree.create(Kind::HardLineBreak);
                tree.append_child(top, node);
            }
            other => panic!("not needed by these tests: {other:?}"),
        }
    }
    tree
}

fn assert_same_rendering_tree(tree: &Tree, label: &str) {
    assert_eq!(
        render_stock(tree, Tree::DOCUMENT),
        render(tree, Tree::DOCUMENT),
        "{label}"
    );
}

fn assert_same_rendering_md(markdown: &str) {
    assert_same_rendering_tree(&parse(markdown), &format!("diverged on: {markdown}"));
}

fn paragraphs(literals: &[&str]) -> Tree {
    let mut tree = Tree::new();
    let p = tree.create(Kind::Paragraph);
    tree.append_child(Tree::DOCUMENT, p);
    for literal in literals {
        let t = tree.create(Kind::Text(literal.to_string()));
        tree.append_child(p, t);
    }
    tree
}

fn fast(tree: &Tree) -> String {
    render(tree, Tree::DOCUMENT)
}

/// `instanceof Paragraph` on the parsed document's first child.
fn first_block_is_paragraph(markdown: &str) -> bool {
    matches!(
        Parser::new_ext(markdown, options()).next(),
        Some(Event::Start(Tag::Paragraph))
    )
}

// Java: FastMarkdownTextRendererTest#testLineStartEscapes
#[test]
fn test_line_start_escapes() {
    for literal in [
        "- not a list",
        "-not a list",
        "-",
        "* star",
        "# not a heading",
        "#hash",
        "#",
        "= not setext",
        "=",
        "1. not ordered",
        "12. also not",
        "123456789. limit",
        "1) paren",
        "1234567890. ten digits is not a marker",
        "12x. no",
        "> not a quote",
        " leading space",
        "\tleading tab",
        "  two spaces",
    ] {
        assert_same_rendering_tree(
            &paragraphs(&[literal]),
            &format!("diverged on literal: {literal}"),
        );
    }
}

// Java: FastMarkdownTextRendererTest#testPlusAtLineStartIsEscaped
#[test]
fn test_plus_at_line_start_is_escaped() {
    // deliberate divergence: stock commonmark lets "+ x" become a bullet list
    for literal in ["+ plus", "+", "+1"] {
        let md = fast(&paragraphs(&[literal]));
        assert!(md.starts_with("\\+"), "{md}");
        assert!(first_block_is_paragraph(&md), "{md}");
    }
    assert_same_rendering_tree(
        &paragraphs(&["mid ", "+ plus"]),
        "diverged on hand-built AST",
    );
}

// Java: FastMarkdownTextRendererTest#testSecondTextNodeNotAtLineStart
#[test]
fn test_second_text_node_not_at_line_start() {
    assert_same_rendering_tree(
        &paragraphs(&["before ", "- mid", "# mid", "= mid", "12. mid"]),
        "diverged on hand-built AST",
    );
}

// Java: FastMarkdownTextRendererTest#testEscapableCharacters
#[test]
fn test_escapable_characters() {
    for literal in [
        "a[b]c",
        "a<b>c",
        "a`b`c",
        "a*b*c",
        "a_b_c",
        "a&b;c",
        "a\\b",
        "pipe | in text",
        "tilde ~~x~~",
        "",
        "plain text, no specials.",
        "text\nwith\nnewlines",
        "\n",
        "trailing newline\n",
        "*",
        "\\",
    ] {
        assert_same_rendering_tree(
            &paragraphs(&[literal]),
            &format!("diverged on literal: {literal}"),
        );
    }
}

// Java: FastMarkdownTextRendererTest#testBangBeforeLink
#[test]
fn test_bang_before_link() {
    let mut tree = Tree::new();
    let p = tree.create(Kind::Paragraph);
    tree.append_child(Tree::DOCUMENT, p);
    let see = tree.create(Kind::Text("see!".to_string()));
    tree.append_child(p, see);
    let link = tree.create(Kind::Link("http://example.com".to_string()));
    let here = tree.create(Kind::Text("here".to_string()));
    tree.append_child(link, here);
    tree.append_child(p, link);
    assert_same_rendering_tree(&tree, "bang before link");

    // bang NOT followed by a link needs no escape
    assert_same_rendering_tree(
        &paragraphs(&["no link here!"]),
        "diverged on hand-built AST",
    );
}

// Java: FastMarkdownTextRendererTest#testHeadingEscapeSet
#[test]
fn test_heading_escape_set() {
    for literal in ["plain", "with # hash", "with\nnewline", "a`b"] {
        let mut tree = Tree::new();
        let h = tree.create(Kind::Heading(2));
        tree.append_child(Tree::DOCUMENT, h);
        let t = tree.create(Kind::Text(literal.to_string()));
        tree.append_child(h, t);
        assert_same_rendering_tree(&tree, &format!("heading literal: {literal}"));
    }
}

// Java: FastMarkdownTextRendererTest#testParsedDocuments
#[test]
fn test_parsed_documents() {
    // Round-trips through the parser: escaped specials come back as raw Text
    for markdown in [
        "\\- not a list\n",
        "\\# not a heading\n",
        "12\\. not ordered\n",
        "para one\n\npara two with \\*stars\\* and \\[brackets\\]\n",
        "**bold** and _em_ and ~~strike~~\n",
        "a paragraph\nwith a soft break\n",
        "| a | b\\|c |\n|---|---|\n| d | *e* |\n",
        "# heading `code` and *em*\n",
        "> quoted \\> text\n",
        "[link](http://example.com \"ti\\\"tle\") and ![img](http://example.com/i.png)\n",
    ] {
        assert_same_rendering_md(markdown);
    }
}

/// `java.util.Random(seed)`'s `nextInt(bound)`.
struct JavaRandom(u64);

impl JavaRandom {
    const MULTIPLIER: u64 = 0x5DEECE66D;
    const MASK: u64 = (1 << 48) - 1;

    fn new(seed: i64) -> Self {
        JavaRandom((seed as u64 ^ Self::MULTIPLIER) & Self::MASK)
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.0 = (self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(0xB)) & Self::MASK;
        (self.0 >> (48 - bits)) as i32
    }

    fn next_int(&mut self, bound: i32) -> i32 {
        if bound & -bound == bound {
            return ((i64::from(bound) * i64::from(self.next(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let val = bits % bound;
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }
}

// Java: FastMarkdownTextRendererTest#testRandomizedDifferential
#[test]
fn test_randomized_differential() {
    // Java's char[]: UTF-16 units, so the emoji is two of them
    let alphabet: Vec<u16> = "abc XYZ \t\n-#=!*_[]<>&`\\|~.)0129é中😀"
        .encode_utf16()
        .collect();
    let mut checked = 0;
    for seed in 0..50 {
        let mut random = JavaRandom::new(seed);
        let len = 1 + random.next_int(80);
        let units: Vec<u16> = (0..len)
            .map(|_| alphabet[random.next_int(alphabet.len() as i32) as usize])
            .collect();
        // the alphabet splits astral chars into chars; skip broken pairs
        let Ok(literal) = String::from_utf16(&units) else {
            continue;
        };
        checked += 1;
        assert_same_rendering_tree(
            &paragraphs(&[&literal]),
            &format!("seed {seed} literal: {literal}"),
        );
    }
    assert!(checked > 0);
}

// Java: FastMarkdownTextRendererTest#testTableCellKeepsStockPath
#[test]
fn test_table_cell_keeps_stock_path() {
    // '|' inside a cell must come out escaped once, not twice
    let tree = parse("| a\\|b | *c* |\n|---|---|\n| \\|start | end\\| |\n");
    let stock = render_stock(&tree, Tree::DOCUMENT);
    let fast = fast(&tree);
    assert_eq!(stock, fast, "table cell rendering");
    assert!(
        fast.contains("a\\|b"),
        "single-escaped pipe expected: {fast}"
    );
}
