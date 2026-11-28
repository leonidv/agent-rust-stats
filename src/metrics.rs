use std::ops::Range;

use quote::ToTokens;
use ra_ap_rustc_lexer::{TokenKind, tokenize};
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Block, FnArg, ForeignItem, ImplItem, Item, Meta, Signature, TraitItem};

mod control_flow;
use control_flow::ControlFlow;

#[derive(Debug, Clone)]
pub struct FileMetrics {
    pub path: String,
    pub total_lines: usize,
    pub code_loc: usize,
    pub non_test_loc: usize,
    pub test_loc: usize,
    pub embedded_test_loc: usize,
    pub functions: Vec<Function>,
}

#[derive(Debug, Clone)]
pub struct Function {
    pub name: String,
    pub start_line: usize,
    pub end_line: usize,
    pub code_loc: usize,
    pub role: &'static str,
    pub has_docs: bool,
    pub cyclomatic_complexity: usize,
    pub max_nesting_depth: usize,
    pub parameter_count: usize,
}

/// Recognize a direct `cfg(test)` gate, without evaluating Cargo configuration.
pub fn cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg")
            && a.parse_args_with(
                syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
            )
            .is_ok_and(|args| args.len() == 1 && args[0].is_ident("test"))
    })
}

fn case_attr(a: &Attribute) -> bool {
    let mut path = a.path().segments.iter().map(|s| &s.ident);
    match (path.next(), path.next(), path.next()) {
        (Some(name), None, None) => name == "test" || name == "rstest",
        (Some(ns), Some(name), None) => {
            (name == "test"
                && ["tokio", "async_std", "actix_rt", "actix_web"]
                    .iter()
                    .any(|&known| ns == known))
                || (ns == "rstest" && name == "rstest")
        }
        _ => false,
    }
}

// A fragment of a non-comment token on one physical line. `row` is a dense
// index over code lines, so subtracting two row indices skips all comment gaps.
struct Piece {
    bytes: Range<usize>,
    row: usize,
}

fn lex(source: &str, shebang_len: usize) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut line = 0;
    let mut last_line = None;
    let mut row = 0;
    let mut offset = shebang_len;
    if offset != 0 {
        pieces.push(Piece {
            bytes: 0..offset,
            row,
        });
        last_line = Some(0);
    }
    for token in tokenize(&source[offset..]) {
        let end = offset + token.len as usize;
        let text = &source[offset..end];
        if matches!(
            token.kind,
            TokenKind::Whitespace | TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
        ) {
            line += text.bytes().filter(|&b| b == b'\n').count();
            offset = end;
            continue;
        }
        for part in text.split_inclusive('\n') {
            if !part.trim().is_empty() {
                if last_line.is_some_and(|previous| previous != line) {
                    row += 1;
                }
                pieces.push(Piece {
                    bytes: offset..offset + part.len(),
                    row,
                });
                last_line = Some(line);
            }
            line += usize::from(part.ends_with('\n'));
            offset += part.len();
        }
    }
    pieces
}

struct Collector<'p> {
    pieces: &'p [Piece],
    // syn::parse_file strips the shebang (but leaves its newline) before parsing.
    span_offset: usize,
    count_try_operator: bool,
    context: Vec<String>,
    in_test: bool,
    tests: Vec<Range<usize>>,
    mod_links: Vec<Range<usize>>,
    functions: Vec<Function>,
}

impl Collector<'_> {
    fn bytes(&self, node: &impl Spanned) -> Range<usize> {
        let bytes = node.span().byte_range();
        self.span_offset + bytes.start..self.span_offset + bytes.end
    }

    fn scope<'ast, T: Spanned>(
        &mut self,
        node: &'ast T,
        attrs: &[Attribute],
        name: Option<String>,
        function: Option<(&Signature, &Block)>,
        walk: fn(&mut Self, &'ast T),
    ) {
        let parent_test = self.in_test;
        let case = function.is_some() && attrs.iter().any(case_attr);
        self.in_test |= case || cfg_test(attrs);
        if self.in_test && !parent_test {
            self.tests.push(self.bytes(node));
        }
        let named = name.is_some();
        if let Some(name) = name {
            self.context.push(name);
        }
        if let Some((signature, body)) = function {
            let flow = ControlFlow::measure(body, self.count_try_operator);
            let span = node.span();
            let bytes = span.byte_range();
            let first = self
                .pieces
                .partition_point(|p| p.bytes.end <= self.span_offset + bytes.start);
            let end = self
                .pieces
                .partition_point(|p| p.bytes.start < self.span_offset + bytes.end);
            let code_loc = if first < end {
                self.pieces[end - 1].row - self.pieces[first].row + 1
            } else {
                0
            };
            self.functions.push(Function {
                name: self.context.join("::"),
                start_line: span.start().line,
                end_line: span.end().line,
                code_loc,
                role: if case {
                    "test_case"
                } else if self.in_test {
                    "test_support"
                } else {
                    "non_test"
                },
                has_docs: attrs
                    .iter()
                    .any(|a| a.path().is_ident("doc") && matches!(a.meta, Meta::NameValue(_))),
                cyclomatic_complexity: flow.complexity,
                max_nesting_depth: flow.max_depth,
                parameter_count: signature
                    .inputs
                    .iter()
                    .filter(|arg| matches!(arg, FnArg::Typed(_)))
                    .count(),
            });
        }
        walk(self, node);
        if named {
            self.context.pop();
        }
        self.in_test = parent_test;
    }
}

impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_item(&mut self, item: &'ast Item) {
        let (attrs, name) = match item {
            Item::Const(i) => (&i.attrs, Some(i.ident.to_string())),
            Item::Enum(i) => (&i.attrs, Some(i.ident.to_string())),
            Item::ExternCrate(i) => (&i.attrs, None),
            Item::Fn(i) => (&i.attrs, Some(i.sig.ident.to_string())),
            Item::ForeignMod(i) => (&i.attrs, None),
            Item::Impl(i) => {
                let ty = i.self_ty.to_token_stream();
                let name = match &i.trait_ {
                    Some((_, path, _)) => format!("<{ty} as {}>", path.to_token_stream()),
                    None => ty.to_string(),
                };
                (&i.attrs, Some(name))
            }
            Item::Macro(i) => (&i.attrs, None),
            Item::Mod(i) => {
                if i.content.is_none() && (self.in_test || cfg_test(&i.attrs)) {
                    self.mod_links.push(self.bytes(item));
                }
                (&i.attrs, Some(i.ident.to_string()))
            }
            Item::Static(i) => (&i.attrs, Some(i.ident.to_string())),
            Item::Struct(i) => (&i.attrs, Some(i.ident.to_string())),
            Item::Trait(i) => (&i.attrs, Some(i.ident.to_string())),
            Item::TraitAlias(i) => (&i.attrs, None),
            Item::Type(i) => (&i.attrs, Some(i.ident.to_string())),
            Item::Union(i) => (&i.attrs, Some(i.ident.to_string())),
            Item::Use(i) => (&i.attrs, None),
            _ => return visit::visit_item(self, item),
        };
        let function = match item {
            Item::Fn(f) => Some((&f.sig, f.block.as_ref())),
            _ => None,
        };
        self.scope(item, attrs, name, function, visit::visit_item);
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        let (attrs, name) = match item {
            ImplItem::Const(i) => (&i.attrs, Some(i.ident.to_string())),
            ImplItem::Fn(i) => (&i.attrs, Some(i.sig.ident.to_string())),
            ImplItem::Macro(i) => (&i.attrs, None),
            ImplItem::Type(i) => (&i.attrs, Some(i.ident.to_string())),
            _ => return visit::visit_impl_item(self, item),
        };
        let function = match item {
            ImplItem::Fn(f) => Some((&f.sig, &f.block)),
            _ => None,
        };
        self.scope(item, attrs, name, function, visit::visit_impl_item);
    }

    fn visit_trait_item(&mut self, item: &'ast TraitItem) {
        let (attrs, name, body) = match item {
            TraitItem::Const(i) => (&i.attrs, Some(i.ident.to_string()), None),
            TraitItem::Fn(i) => (
                &i.attrs,
                Some(i.sig.ident.to_string()),
                i.default.as_ref().map(|body| (&i.sig, body)),
            ),
            TraitItem::Macro(i) => (&i.attrs, None, None),
            TraitItem::Type(i) => (&i.attrs, Some(i.ident.to_string()), None),
            _ => return visit::visit_trait_item(self, item),
        };
        self.scope(item, attrs, name, body, visit::visit_trait_item);
    }

    fn visit_foreign_item(&mut self, item: &'ast ForeignItem) {
        let attrs = match item {
            ForeignItem::Fn(i) => &i.attrs,
            ForeignItem::Macro(i) => &i.attrs,
            ForeignItem::Static(i) => &i.attrs,
            ForeignItem::Type(i) => &i.attrs,
            _ => return visit::visit_foreign_item(self, item),
        };
        self.scope(item, attrs, None, None, visit::visit_foreign_item);
    }
}

// Only outermost test ranges are collected. Module links are also disjoint.
// Walk each sorted set once, in lockstep with the lexer.
fn covers(ranges: &mut &[Range<usize>], byte: usize) -> bool {
    while ranges.first().is_some_and(|r| r.end <= byte) {
        *ranges = &ranges[1..];
    }
    ranges.first().is_some_and(|r| r.start <= byte)
}

/// `ast` must be parsed from `source` with source spans (e.g. `syn::parse_file`).
/// `external_test` indicates a test target or a file reached via a test-only module.
pub fn measure(
    path: String,
    source: &str,
    ast: &syn::File,
    external_test: bool,
    count_try_operator: bool,
) -> FileMetrics {
    let total_lines = source.lines().count();
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let span_offset = ast.shebang.as_ref().map_or(0, String::len);
    let pieces = lex(source, span_offset);
    let file_test = external_test || cfg_test(&ast.attrs);
    let mut collector = Collector {
        pieces: &pieces,
        span_offset,
        count_try_operator,
        context: Vec::new(),
        in_test: file_test,
        tests: Vec::new(),
        mod_links: Vec::new(),
        functions: Vec::new(),
    };
    collector.visit_file(ast);
    collector.tests.sort_unstable_by_key(|r| r.start);
    collector.mod_links.sort_unstable_by_key(|r| r.start);
    let mut tests = collector.tests.as_slice();
    let mut links = collector.mod_links.as_slice();
    let code_loc = pieces.last().map_or(0, |p| p.row + 1);
    let mut non_test_loc = 0;
    let mut embedded_test_loc = 0;
    for line in pieces.chunk_by(|a, b| a.row == b.row) {
        let mut production = false;
        let mut embedded = false;
        for piece in line {
            let byte = piece.bytes.start;
            if file_test || covers(&mut tests, byte) {
                embedded |= !external_test && !covers(&mut links, byte);
            } else {
                production = true;
            }
        }
        non_test_loc += usize::from(production);
        embedded_test_loc += usize::from(!production && embedded);
    }
    FileMetrics {
        path,
        total_lines,
        code_loc,
        non_test_loc,
        test_loc: code_loc - non_test_loc,
        embedded_test_loc,
        functions: collector.functions,
    }
}

#[cfg(test)]
mod tests;
