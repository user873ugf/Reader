//! The colours of code in a note: what each word of a block of code is, read with the grammar of its language, and which
//! language it is in when the block doesn't say. The grammars are those bat ships, some two hundred; code in a language none
//! of them knows shows as it is written.

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash as _, Hasher as _};
use std::ops::Range;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use egui::Color32;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

/// The longest block read for its colours; the rest of a longer one, and a line longer than [`LONGEST_LINE`], show plain.
const LONGEST: usize = 256 * 1024;
const LONGEST_LINE: usize = 4 * 1024;
/// How many blocks are kept read.
const KEPT: usize = 48;

static GRAMMARS: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

/// What a stretch of code is, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Word {
    Plain,
    Comment,
    Keyword,
    Text,
    Number,
    Function,
    Type,
    Name,
    Operator,
    Added,
    Removed,
}

impl Word {
    /// Its colour on a dark ground, and on a light one.
    fn rgb(self) -> Option<[[u8; 3]; 2]> {
        Some(match self {
            Word::Plain => return None,
            Word::Comment => [[0x8b, 0x93, 0x9e], [0x6a, 0x73, 0x7d]],
            Word::Keyword => [[0xd0, 0x8a, 0xd6], [0x8f, 0x2f, 0x9c]],
            Word::Text => [[0x9f, 0xc8, 0x82], [0x3a, 0x72, 0x26]],
            Word::Number => [[0xe0, 0xa8, 0x72], [0xa0, 0x52, 0x10]],
            Word::Function => [[0x7f, 0xb4, 0xee], [0x1f, 0x5f, 0xa8]],
            Word::Type => [[0xe3, 0xc8, 0x7e], [0x84, 0x5c, 0x08]],
            Word::Name => [[0xe8, 0x8e, 0x8e], [0xa8, 0x34, 0x3c]],
            Word::Operator => [[0x74, 0xc4, 0xc8], [0x12, 0x68, 0x74]],
            Word::Added => [[0x86, 0xcf, 0x94], [0x1c, 0x70, 0x34]],
            Word::Removed => [[0xf0, 0x90, 0x8c], [0xb0, 0x2a, 0x2a]],
        })
    }

    /// Its colour where ordinary words are `text` on `ground`.
    pub(super) fn ink(self, text: Color32, ground: Color32) -> Option<Color32> {
        let [r, g, b] = self.rgb()?[usize::from(ground.intensity() > 0.45)];
        Some(super::cite_look::legible(Color32::from_rgb(r, g, b), text, ground))
    }

    /// Its colour on the light ground of a web page.
    pub(super) fn on_paper(self) -> Option<[u8; 3]> {
        self.rgb().map(|[_, light]| light)
    }

    /// What a grammar's `scope` says a word is; `None` when it says nothing about its colour.
    fn of(scope: &str) -> Option<Self> {
        const NAMES: [(&str, Word); 48] = [
            ("comment", Word::Comment),
            ("punctuation.definition.comment", Word::Comment),
            ("markup.inserted", Word::Added),
            ("markup.deleted", Word::Removed),
            ("markup.heading", Word::Function),
            ("markup.raw", Word::Text),
            ("markup.quote", Word::Comment),
            ("markup.underline.link", Word::Operator),
            ("meta.diff.range", Word::Keyword),
            ("meta.diff.header", Word::Type),
            ("constant.character.escape", Word::Operator),
            ("constant.numeric", Word::Number),
            ("constant.language", Word::Number),
            ("constant.character", Word::Number),
            ("constant.other.placeholder", Word::Operator),
            ("constant", Word::Number),
            ("string.regexp", Word::Operator),
            ("string", Word::Text),
            ("punctuation.definition.string", Word::Text),
            ("entity.name.function", Word::Function),
            ("entity.name.tag", Word::Name),
            ("punctuation.definition.tag", Word::Name),
            ("entity.name.section", Word::Function),
            ("entity.name.label", Word::Function),
            ("entity.other.attribute-name", Word::Number),
            ("entity.other.inherited-class", Word::Type),
            ("entity.name", Word::Type),
            ("support.function", Word::Function),
            ("support.macro", Word::Function),
            ("support.type.property-name", Word::Function),
            ("support.constant", Word::Number),
            ("support", Word::Type),
            ("variable.function", Word::Function),
            ("variable.annotation", Word::Function),
            ("variable.language", Word::Name),
            ("variable.parameter", Word::Name),
            ("variable.other.constant", Word::Number),
            ("variable.other.readwrite.shell", Word::Name),
            ("punctuation.definition.variable", Word::Name),
            ("keyword.operator.word", Word::Keyword),
            ("keyword.operator.logical.python", Word::Keyword),
            ("keyword.operator", Word::Operator),
            ("keyword", Word::Keyword),
            ("storage.type.numeric", Word::Number),
            ("storage", Word::Keyword),
            ("meta.annotation", Word::Function),
            ("meta.preprocessor", Word::Keyword),
            ("meta.property-name", Word::Function),
        ];
        // What is written inside a string's `${…}` is code again.
        if scope.starts_with("meta.interpolation") || scope.starts_with("meta.template.expression") || scope.starts_with("source") {
            return Some(Word::Plain);
        }
        let starts = |name: &str| scope.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
        NAMES.iter().filter(|(name, _)| starts(name)).max_by_key(|(name, _)| name.len()).map(|(_, word)| *word)
    }
}

/// What the words under `stack` are.
fn word_of(stack: &ScopeStack) -> Word {
    static KNOWN: LazyLock<Mutex<HashMap<Scope, Option<Word>>>> = LazyLock::new(Mutex::default);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut of = |scope: Scope| *known.entry(scope).or_insert_with(|| Word::of(&scope.build_string()));
    stack.as_slice().iter().rev().find_map(|scope| of(*scope)).unwrap_or(Word::Plain)
}

/// A line of code read: its text with the line break, what its words are, and how the grammar stands after it.
struct Read {
    line: String,
    words: Vec<(Range<usize>, Word)>,
    state: ParseState,
    stack: ScopeStack,
}

/// Code read with the grammar called `language`.
struct Kept {
    language: String,
    lines: Vec<Arc<Read>>,
}

/// The stretches of `code` that have a colour, in `language`, one a grammar is named by ([`named`]).
pub fn words(code: &str, language: &str) -> Vec<(Range<usize>, Word)> {
    static READ: Mutex<VecDeque<Kept>> = Mutex::new(VecDeque::new());
    let Some(grammar) = GRAMMARS.find_syntax_by_name(language) else { return Vec::new() };
    let mut kept = READ.lock().unwrap_or_else(PoisonError::into_inner);
    // Typing changes one line: what is above it was read before, and is read the same.
    let common = |k: &Kept| code.split_inclusive('\n').zip(&k.lines).take_while(|(line, read)| read.line == *line).count();
    let nearest = kept.iter().enumerate().filter(|(_, k)| k.language == language).map(|(n, k)| (common(k), n)).max();
    let mut lines: Vec<Arc<Read>> = nearest.map(|(same, n)| kept[n].lines[..same].to_vec()).unwrap_or_default();
    let whole = nearest.is_some_and(|(same, n)| same == kept[n].lines.len() && same == code.split_inclusive('\n').count());
    if !whole {
        let (mut state, mut stack) =
            lines.last().map_or_else(|| (ParseState::new(grammar), ScopeStack::new()), |r| (r.state.clone(), r.stack.clone()));
        let mut read = lines.iter().map(|r| r.line.len()).sum::<usize>();
        for line in code.split_inclusive('\n').skip(lines.len()) {
            read += line.len();
            let mut words = Vec::new();
            if read <= LONGEST && line.len() <= LONGEST_LINE {
                let Ok(steps) = state.parse_line(line, &GRAMMARS) else { break };
                let mut from = 0;
                for (at, step) in steps {
                    if at > from {
                        words.push((from..at, word_of(&stack)));
                        from = at;
                    }
                    if stack.apply(&step).is_err() {
                        break;
                    }
                }
                if from < line.len() {
                    words.push((from..line.len(), word_of(&stack)));
                }
                words.retain(|(_, word)| *word != Word::Plain);
            }
            lines.push(Arc::new(Read { line: line.to_owned(), words, state: state.clone(), stack: stack.clone() }));
        }
        // The same block as it is now, or one more.
        if let Some((_, n)) = nearest.filter(|(same, _)| *same > 0) {
            kept.remove(n);
        }
        kept.push_back(Kept { language: language.to_owned(), lines: lines.clone() });
        while kept.len() > KEPT {
            kept.pop_front();
        }
    }
    drop(kept);
    let mut start = 0;
    let mut out = Vec::new();
    for read in &lines {
        out.extend(read.words.iter().map(|(range, word)| (range.start + start..range.end + start, *word)));
        start += read.line.len();
    }
    out
}

/// Names people write after the fence that no grammar has as its own name or a file's extension.
const ALSO: [(&str, &str); 28] = [
    ("bash", "Bourne Again Shell (bash)"),
    ("shell", "Bourne Again Shell (bash)"),
    ("shellscript", "Bourne Again Shell (bash)"),
    ("console", "Bourne Again Shell (bash)"),
    ("csharp", "C#"),
    ("fsharp", "F#"),
    ("golang", "Go"),
    ("node", "JavaScript"),
    ("mjs", "JavaScript"),
    ("cjs", "JavaScript"),
    ("jsx", "TypeScriptReact"),
    ("jsonc", "JSON"),
    ("json5", "JSON"),
    ("objectivec", "Objective-C"),
    ("obj-c", "Objective-C"),
    ("py3", "Python"),
    ("python3", "Python"),
    ("asm", "x86_64 Assembly"),
    ("assembly", "x86_64 Assembly"),
    ("docker", "Dockerfile"),
    ("batch", "Batch File"),
    ("protobuf", "Protocol Buffer"),
    ("vue", "Vue Component"),
    ("fortran", "Fortran (Modern)"),
    ("regex", "Regular Expression"),
    ("svg", "XML"),
    ("vim", "VimL"),
    ("text", "Plain Text"),
];

/// The grammar for what a block says its language is: a name, a file's extension, or what people write for it.
pub fn named(said: &str) -> Option<&'static str> {
    let said = said.trim().trim_start_matches(['.', '{']).trim_end_matches('}');
    if said.is_empty() {
        return None;
    }
    let lower = said.to_lowercase();
    let known = ALSO.iter().find(|(name, _)| *name == lower).and_then(|(_, name)| GRAMMARS.find_syntax_by_name(name));
    let spaced = |name: &str| name.to_lowercase().replace(char::is_whitespace, "-");
    let by_name = || GRAMMARS.syntaxes().iter().find(|s| !s.hidden && spaced(&s.name) == spaced(&lower));
    known.or_else(by_name).or_else(|| GRAMMARS.find_syntax_by_token(said)).filter(|s| !s.hidden).map(|s| s.name.as_str())
}

/// The languages to choose from, by name, in order.
pub fn languages() -> &'static [&'static str] {
    static NAMES: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
        // Files of a system that are no language to write.
        const LEFT_OUT: [&str; 14] = [
            "Highlight non-printables",
            "Unit Test Report",
            "Private Key",
            "Authorized Keys",
            "Known Hosts",
            "MemInfo",
            "CpuInfo",
            "passwd",
            "group",
            "Git Link",
            "Command Help",
            "camlp4",
            "dir",
            "debsources",
        ];
        let mut names: Vec<&str> = GRAMMARS.syntaxes().iter().filter(|s| !s.hidden).map(|s| s.name.as_str()).collect();
        names.retain(|name| !LEFT_OUT.contains(name));
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        names
    });
    &NAMES
}

/// What is written after the fence for the grammar `name`, which other apps know it by too.
pub fn written(name: &str) -> String {
    let plain = match name {
        "Plain Text" => "text",
        "C++" => "cpp",
        "C#" => "csharp",
        "F#" => "fsharp",
        "Objective-C" => "objectivec",
        "Objective-C++" => "mm",
        "Bourne Again Shell (bash)" => "bash",
        "TypeScriptReact" => "tsx",
        "Batch File" => "batch",
        "x86_64 Assembly" => "asm",
        "Vue Component" => "vue",
        "Fortran (Modern)" => "fortran",
        "Regular Expression" => "regex",
        "Protocol Buffer" => "protobuf",
        "VimL" => "vim",
        _ => "",
    };
    if !plain.is_empty() {
        return plain.to_owned();
    }
    let lower = name.to_lowercase();
    let word = lower.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '+' | '#' | '.'));
    let extension = |s: &SyntaxReference| s.file_extensions.iter().find(|e| !e.contains(char::is_whitespace)).cloned();
    if word && named(&lower) == Some(name) {
        return lower;
    }
    let by_extension = GRAMMARS.find_syntax_by_name(name).and_then(extension).filter(|e| named(e) == Some(name));
    by_extension.unwrap_or_else(|| lower.replace(char::is_whitespace, "-"))
}

/// Whether `word` stands by itself somewhere in `line`.
fn has_word(line: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(word).any(|(at, _)| {
        let before = !word.starts_with(part) || !line[..at].ends_with(part);
        before && (!word.ends_with(part) || !line[at + word.len()..].starts_with(part))
    })
}

/// What tells a language: something a line starts with (`^`), ends with (`$`) or holds as a word of its own, and how sure it
/// makes one.
type Sign = (&'static str, u32);

const SIGNS: [(&str, &[Sign]); 38] = [
    (
        "Python",
        &[
            ("^def ", 4),
            ("^import ", 1),
            ("^from ", 1),
            ("^elif ", 5),
            ("^class ", 1),
            ("$:", 1),
            ("self.", 2),
            ("print(", 2),
            ("None", 2),
            ("True", 1),
            ("False", 1),
            ("^except", 4),
            ("^with ", 1),
            ("lambda", 2),
            ("__init__", 6),
            ("__name__", 6),
            ("^async def ", 6),
            ("^#", 1),
            ("range(", 3),
            ("not in", 2),
        ],
    ),
    (
        "JavaScript",
        &[
            ("const ", 2),
            ("let ", 2),
            ("var ", 1),
            ("function ", 2),
            ("=>", 2),
            ("===", 4),
            ("!==", 4),
            ("console.log", 6),
            ("document.", 4),
            ("window.", 3),
            ("require(", 4),
            ("module.exports", 6),
            ("async ", 1),
            ("await ", 1),
            ("undefined", 3),
            ("$;", 1),
            ("export default", 4),
            ("typeof", 2),
        ],
    ),
    (
        "TypeScript",
        &[
            ("interface ", 3),
            (": string", 5),
            (": number", 5),
            (": boolean", 5),
            (": void", 3),
            (": any", 4),
            ("const ", 2),
            ("let ", 1),
            ("=>", 2),
            ("===", 3),
            ("export ", 2),
            ("import ", 1),
            ("readonly ", 4),
            ("^type ", 3),
            ("as const", 4),
            ("enum ", 1),
            ("console.log", 4),
            ("$;", 1),
        ],
    ),
    (
        "Rust",
        &[
            ("fn ", 4),
            ("let mut ", 7),
            ("impl ", 4),
            ("pub ", 2),
            ("println!", 7),
            ("&str", 5),
            ("->", 1),
            ("match ", 2),
            ("^use ", 2),
            ("::", 1),
            ("Vec<", 4),
            ("Option<", 4),
            ("Some(", 2),
            ("#[derive", 7),
            ("unwrap()", 4),
            ("&mut ", 5),
            ("let ", 1),
            ("$;", 1),
            ("mod ", 2),
            ("trait ", 3),
        ],
    ),
    (
        "Java",
        &[
            ("public class ", 6),
            ("public static void main", 8),
            ("System.out.print", 8),
            ("System.out.println", 8),
            ("private ", 2),
            ("public ", 2),
            ("protected ", 2),
            ("^import java", 8),
            ("^package ", 2),
            ("String ", 2),
            ("new ", 1),
            ("extends ", 2),
            ("implements ", 4),
            ("@Override", 7),
            ("final ", 1),
            ("throws ", 4),
            ("$;", 1),
            ("int ", 1),
        ],
    ),
    (
        "C#",
        &[
            ("^using System", 8),
            ("namespace ", 4),
            ("Console.Write", 8),
            ("Console.WriteLine", 8),
            ("public class ", 3),
            ("static void Main", 8),
            ("string ", 2),
            ("var ", 1),
            ("get;", 6),
            ("set;", 5),
            ("public ", 2),
            ("private ", 2),
            ("async Task", 7),
            ("$;", 1),
            ("foreach ", 3),
            ("^using ", 2),
            ("int ", 1),
        ],
    ),
    (
        "C++",
        &[
            ("^#include", 3),
            ("std::", 7),
            ("cout", 6),
            ("cin", 4),
            ("using namespace", 8),
            ("template<", 6),
            ("template <", 6),
            ("nullptr", 6),
            ("auto ", 1),
            ("class ", 1),
            ("->", 1),
            ("int ", 1),
            ("int main(", 3),
            ("const ", 1),
            ("$;", 1),
            ("vector<", 4),
            ("#include <iostream>", 8),
            ("virtual ", 4),
        ],
    ),
    (
        "C",
        &[
            ("^#include", 4),
            ("printf(", 5),
            ("scanf(", 6),
            ("malloc(", 6),
            ("int main(", 4),
            ("struct ", 2),
            ("char *", 5),
            ("void ", 2),
            ("^#define", 5),
            ("NULL", 3),
            ("sizeof(", 4),
            ("int ", 1),
            ("typedef ", 4),
            ("$;", 1),
            ("->", 1),
            ("unsigned ", 3),
            ("#include <stdio.h>", 8),
        ],
    ),
    (
        "Go",
        &[
            ("^package ", 4),
            ("func ", 4),
            (":=", 5),
            ("fmt.", 6),
            ("^import (", 6),
            ("defer ", 5),
            ("chan ", 4),
            ("go func", 6),
            ("err != nil", 8),
            ("nil", 1),
            ("^type ", 1),
            ("struct {", 3),
            ("interface {", 2),
            ("make(", 2),
        ],
    ),
    (
        "PHP",
        &[
            ("<?php", 20),
            ("echo ", 3),
            ("$this->", 9),
            ("function ", 1),
            ("->", 1),
            ("^$", 2),
            ("array(", 3),
            ("$;", 1),
            ("foreach (", 3),
            ("=>", 1),
            ("public function", 5),
        ],
    ),
    (
        "Ruby",
        &[
            ("^def ", 2),
            ("^end", 4),
            ("puts ", 6),
            ("^require ", 3),
            ("do |", 6),
            ("attr_accessor", 8),
            ("$ do", 4),
            ("nil", 1),
            ("elsif", 4),
            ("unless ", 3),
            ("^module ", 2),
            ("^class ", 1),
            (".each", 4),
            ("@", 1),
            (" => ", 1),
        ],
    ),
    (
        "Swift",
        &[
            ("func ", 2),
            ("let ", 1),
            ("var ", 1),
            ("import SwiftUI", 9),
            ("import UIKit", 9),
            ("import Foundation", 8),
            ("guard let", 9),
            ("if let", 3),
            ("print(", 1),
            ("->", 1),
            (": String", 3),
            (": Int", 3),
            ("some View", 9),
            ("struct ", 1),
            ("@State", 7),
            ("?? ", 2),
            ("extension ", 3),
        ],
    ),
    (
        "Kotlin",
        &[
            ("fun ", 6),
            ("val ", 4),
            ("var ", 1),
            ("println(", 3),
            (": String", 3),
            (": Int", 3),
            ("data class", 9),
            ("when (", 4),
            ("companion object", 9),
            ("override fun", 9),
            ("^package ", 1),
            ("^import ", 1),
            ("?.", 2),
            ("listOf(", 6),
        ],
    ),
    (
        "Scala",
        &[
            ("def ", 2),
            ("val ", 3),
            ("object ", 5),
            ("case class", 9),
            ("trait ", 3),
            ("extends ", 2),
            ("=>", 1),
            ("println(", 2),
            ("^import scala", 9),
            (": Unit", 7),
            ("implicit ", 6),
            ("match {", 3),
        ],
    ),
    (
        "Dart",
        &[
            ("^import 'package:", 10),
            ("void main()", 6),
            ("Widget ", 7),
            ("StatelessWidget", 9),
            ("@override", 7),
            ("final ", 1),
            ("print(", 1),
            ("$;", 1),
            ("String ", 1),
            ("^import 'dart:", 10),
            ("late ", 3),
        ],
    ),
    (
        "Bourne Again Shell (bash)",
        &[
            ("^echo ", 3),
            ("^sudo ", 7),
            ("^cd ", 5),
            ("^fi", 5),
            ("^done", 4),
            ("^if [", 6),
            ("^export ", 3),
            ("then", 3),
            ("^apt", 5),
            ("^git ", 6),
            ("^npm ", 6),
            ("^cargo ", 6),
            ("^pip ", 6),
            ("^docker ", 6),
            ("^curl ", 6),
            ("^mkdir ", 5),
            ("$(", 2),
            ("${", 2),
            ("^#", 1),
            ("^rm ", 5),
            ("^ls", 4),
            ("^chmod ", 6),
            ("grep ", 4),
            ("$ \\", 2),
            ("^cat ", 4),
            ("esac", 6),
            ("&&", 1),
        ],
    ),
    (
        "PowerShell",
        &[
            ("Write-Host", 9),
            ("Get-", 5),
            ("Set-", 3),
            ("param(", 4),
            ("^$", 2),
            ("-eq ", 5),
            ("New-Object", 9),
            ("ForEach-Object", 9),
            ("^function ", 1),
        ],
    ),
    (
        "Batch File",
        &[
            ("^@echo off", 12),
            ("^rem ", 5),
            ("^REM ", 6),
            ("^set ", 3),
            ("%~", 6),
            ("^goto ", 5),
            ("^pause", 5),
            ("^echo ", 1),
            ("if exist", 6),
            ("^:", 1),
        ],
    ),
    (
        "SQL",
        &[
            ("SELECT ", 6),
            ("FROM ", 3),
            ("WHERE ", 4),
            ("INSERT INTO", 9),
            ("CREATE TABLE", 9),
            ("UPDATE ", 3),
            ("DELETE FROM", 9),
            ("JOIN ", 5),
            ("GROUP BY", 6),
            ("ORDER BY", 6),
            ("VALUES", 4),
            ("ALTER TABLE", 9),
            ("PRIMARY KEY", 6),
            ("VARCHAR", 5),
        ],
    ),
    (
        "HTML",
        &[
            ("^<!DOCTYPE html", 20),
            ("^<!doctype html", 20),
            ("<html", 9),
            ("</div>", 7),
            ("<body", 7),
            ("<head", 6),
            ("</p>", 5),
            ("<script", 4),
            ("</a>", 5),
            ("<span", 4),
            ("</ul>", 6),
            ("</h1>", 6),
            ("<img ", 5),
            ("^<", 1),
            ("class=\"", 3),
            ("href=\"", 4),
        ],
    ),
    ("XML", &[("^<?xml", 20), ("^<", 2), ("xmlns", 9), ("/>", 2), ("^</", 2)]),
    (
        "CSS",
        &[
            ("$;", 1),
            ("$ {", 1),
            ("px;", 5),
            ("rem;", 5),
            ("em;", 3),
            ("color:", 5),
            ("margin:", 6),
            ("padding:", 6),
            ("display:", 6),
            ("font-size:", 7),
            ("background:", 5),
            ("^@media", 8),
            ("^.", 1),
            ("width:", 4),
            ("border:", 5),
            ("^:root", 7),
        ],
    ),
    (
        "SCSS",
        &[
            ("^@mixin", 10),
            ("^@include", 10),
            ("^$", 3),
            ("&:", 5),
            ("&.", 4),
            ("$;", 1),
            ("color:", 4),
            ("padding:", 4),
            ("^@use", 6),
            ("^@extend", 9),
        ],
    ),
    (
        "YAML",
        &[("^- ", 1), ("^---", 3), ("$:", 2), (": ", 2), ("^version:", 4), ("^name:", 4), ("^services:", 7), ("^apiVersion:", 10), ("^kind:", 6)],
    ),
    (
        "TOML",
        &[
            ("^[", 3),
            (" = \"", 3),
            (" = [", 3),
            ("^[[", 6),
            ("^version = ", 4),
            ("^name = ", 4),
            (" = true", 3),
            (" = false", 3),
            ("^[dependencies]", 12),
            ("^[package]", 12),
        ],
    ),
    ("INI", &[("^[", 3), ("^;", 2), ("=", 1)]),
    (
        "Lua",
        &[
            ("local ", 5),
            ("function ", 2),
            ("^end", 3),
            ("then", 2),
            ("print(", 1),
            ("nil", 1),
            ("elseif ", 3),
            ("~=", 6),
            ("^--", 2),
            ("..", 1),
            ("ipairs(", 9),
            ("pairs(", 7),
        ],
    ),
    (
        "Haskell",
        &[
            ("::", 2),
            ("^import qualified", 10),
            ("^module ", 3),
            ("where", 2),
            ("->", 1),
            ("<-", 3),
            ("putStrLn", 10),
            ("^data ", 3),
            ("^instance ", 5),
            ("deriving", 7),
            ("main = do", 10),
            ("main :: IO", 12),
        ],
    ),
    ("Elixir", &[("defmodule ", 12), ("^def ", 2), ("$ do", 4), ("|>", 5), ("IO.puts", 12), ("^end", 2), ("defp ", 9), ("@moduledoc", 10)]),
    (
        "R",
        &[
            ("<-", 4),
            ("library(", 8),
            ("function(", 2),
            ("c(", 3),
            ("data.frame", 9),
            ("ggplot(", 10),
            ("%>%", 10),
            ("print(", 1),
            ("TRUE", 2),
            ("FALSE", 2),
        ],
    ),
    (
        "Julia",
        &[
            ("function ", 2),
            ("^end", 3),
            ("println(", 3),
            ("^using ", 3),
            ("::", 1),
            ("struct ", 1),
            (".+", 3),
            ("^import Pkg", 10),
            ("Pkg.add", 10),
            ("Float64", 5),
            ("Int64", 3),
        ],
    ),
    (
        "MATLAB",
        &[
            ("^function ", 2),
            ("^end", 2),
            ("^%", 4),
            ("zeros(", 4),
            ("fprintf(", 5),
            ("disp(", 6),
            ("plot(", 3),
            ("$;", 1),
            (".*", 3),
            ("linspace(", 6),
        ],
    ),
    ("Perl", &[("^use strict", 12), ("^my ", 7), ("^sub ", 6), ("$_", 5), ("print ", 1), ("^use warnings", 12), ("=~", 5), ("$;", 1), ("@_", 6)]),
    (
        "LaTeX",
        &[("\\begin{", 8), ("\\end{", 6), ("\\documentclass", 14), ("\\usepackage", 12), ("\\section", 9), ("\\frac", 6), ("\\textbf", 7), ("^%", 1)],
    ),
    ("Dockerfile", &[("^FROM ", 6), ("^RUN ", 8), ("^CMD ", 7), ("^COPY ", 7), ("^WORKDIR ", 9), ("^ENV ", 5), ("^EXPOSE ", 8), ("^ENTRYPOINT ", 9)]),
    ("Makefile", &[("^.PHONY", 14), ("$(", 2), ("^all:", 7), ("^clean:", 8), ("^\t", 1), ("$(CC)", 9), (":=", 1)]),
    ("Diff", &[("^diff --git", 20), ("^@@ ", 12), ("^+++ ", 9), ("^--- ", 6), ("^+", 1), ("^-", 1)]),
    ("Markdown", &[("^# ", 2), ("^## ", 5), ("^### ", 5), ("](http", 6), ("**", 3), ("^- ", 1), ("^> ", 2), ("^```", 6)]),
];

/// How much of the code is looked at to tell its language.
const LOOKED_AT: usize = 200;

/// The language `code` is in, as far as its words tell; none when they don't.
pub fn detected(code: &str) -> Option<&'static str> {
    static TOLD: LazyLock<Mutex<HashMap<u64, Option<&'static str>>>> = LazyLock::new(Mutex::default);
    let mut hasher = std::hash::DefaultHasher::new();
    code.hash(&mut hasher);
    let key = hasher.finish();
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    if told.len() > 1024 {
        told.clear();
    }
    *told.entry(key).or_insert_with(|| told_from(code))
}

fn told_from(code: &str) -> Option<&'static str> {
    let first = code.trim_start().lines().next()?;
    // A script says what runs it, and some files say what they are.
    if first.starts_with("#!") || first.starts_with("<?") {
        let found = GRAMMARS.find_syntax_by_first_line(first).filter(|s| !s.hidden && s.name != "Plain Text");
        if let Some(found) = found {
            return Some(&found.name);
        }
    }
    let trimmed = code.trim();
    let braced = (trimmed.starts_with('{') && trimmed.ends_with('}')) || (trimmed.starts_with('[') && trimmed.ends_with(']'));
    if braced && trimmed.len() > 2 && serde_json::from_str::<serde::de::IgnoredAny>(trimmed).is_ok() {
        return Some("JSON");
    }
    let mut scores = [0u32; SIGNS.len()];
    for line in code.lines().take(LOOKED_AT).filter(|l| l.len() <= LONGEST_LINE) {
        let (start, end) = (line.trim_start(), line.trim_end());
        for (score, (language, signs)) in scores.iter_mut().zip(&SIGNS) {
            for (sign, weight) in *signs {
                let shows = if let Some(sign) = sign.strip_prefix('^').filter(|s| !s.is_empty()) {
                    // A variable of PHP and the like, not the money of a sentence.
                    if sign == "$" {
                        start.starts_with('$') && start[1..].starts_with(|c: char| c.is_alphabetic())
                    } else {
                        start.starts_with(sign) || line.starts_with(sign)
                    }
                } else if let Some(sign) = sign.strip_prefix('$').filter(|s| matches!(*s, ";" | ":" | " do" | " {" | " \\")) {
                    end.ends_with(sign)
                } else {
                    has_word(line, sign) || (*language == "SQL" && has_word(&line.to_uppercase(), sign))
                };
                *score += if shows { *weight } else { 0 };
            }
        }
    }
    let best = scores.iter().enumerate().max_by_key(|(n, score)| (**score, std::cmp::Reverse(*n)))?;
    // A single weak sign, or a word of a sentence, says nothing.
    (*best.1 >= 5).then(|| SIGNS[best.0].0).and_then(named)
}

/// The language a block of `code` shows in: the one its fence `says`, else the one it seems to be in, and whether it was
/// told from the code.
pub fn language(says: &str, code: &str) -> Option<(&'static str, bool)> {
    if !says.is_empty() {
        return named(says).map(|name| (name, false));
    }
    detected(code).map(|name| (name, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(code: &str, language: &str, word: &str) -> Word {
        let from = code.find(word).unwrap();
        words(code, language).into_iter().find(|(range, _)| range.contains(&from)).map_or(Word::Plain, |(_, w)| w)
    }

    #[test]
    fn words_get_the_colour_of_what_they_are() {
        let rust = "// Adds.\nfn add(a: u32) -> u32 {\n    let name = \"x\";\n    a + 42\n}\n";
        assert_eq!(at(rust, "Rust", "Adds"), Word::Comment);
        assert_eq!(at(rust, "Rust", "add(a"), Word::Function);
        assert_eq!(at(rust, "Rust", "\"x\""), Word::Text);
        assert_eq!(at(rust, "Rust", "42"), Word::Number);
        let python = "def f():\n    return 'a'  # note\n";
        assert_eq!(at(python, "Python", "return"), Word::Keyword);
        assert_eq!(at(python, "Python", "note"), Word::Comment);
    }

    /// A line typed over a block that was read already is read as the whole block would be.
    #[test]
    fn a_change_is_read_as_the_whole_block_would_be() {
        let before = "a = 1\nb = 2\nc = 'x'\n";
        assert_eq!(at(before, "Python", "2"), Word::Number);
        let after = "a = 1\n\"\"\"\nb = 2\nc = 'x'\n";
        assert_ne!(at(after, "Python", "2"), Word::Number, "it is inside a string now");
        assert_eq!(at(before, "Python", "2"), Word::Number, "and out of it again");
    }

    #[test]
    fn the_language_is_told_from_the_code() {
        for (code, language) in [
            ("def main():\n    print('hi')\n", "Python"),
            ("fn main() {\n    let mut x = 1;\n    println!(\"{x}\");\n}", "Rust"),
            ("const a = 1;\nconsole.log(a === 2);", "JavaScript"),
            ("interface A {\n  name: string;\n  size: number;\n}", "TypeScript"),
            ("#include <stdio.h>\nint main() {\n  printf(\"hi\");\n}", "C"),
            ("#include <iostream>\nint main() {\n  std::cout << 1;\n}", "C++"),
            ("public class A {\n  public static void main(String[] a) {\n    System.out.println(1);\n  }\n}", "Java"),
            ("using System;\nclass A { static void Main() { Console.WriteLine(1); } }", "C#"),
            ("package main\nimport \"fmt\"\nfunc main() {\n  fmt.Println(1)\n}", "Go"),
            ("select name from users where id = 1", "SQL"),
            ("<div class=\"a\">\n  <p>hi</p>\n</div>", "HTML"),
            (".a {\n  color: red;\n  margin: 0 4px;\n}", "CSS"),
            ("{ \"a\": [1, 2] }", "JSON"),
            ("#!/usr/bin/env python3\nx = 1", "Python"),
            ("sudo apt install x\ncd /tmp", "Bourne Again Shell (bash)"),
            ("<?php\necho $a;", "PHP"),
            ("SELECT 1;\nINSERT INTO a VALUES (1);", "SQL"),
        ] {
            assert_eq!(detected(code), Some(language), "{code}");
        }
        assert_eq!(detected("An ordinary sentence with nothing to tell."), None);
        assert_eq!(detected(""), None);
    }

    /// Every language that can be chosen is one the block finds again by what is written after its fence.
    #[test]
    fn a_language_chosen_is_the_one_read_back() {
        for name in languages() {
            assert_eq!(named(&written(name)), Some(*name), "{name} is written {}", written(name));
        }
    }

    /// Any text at all is read in any language, without a fall.
    #[test]
    fn odd_code_is_read_in_every_language() {
        let odd = "\u{0}\\ \"'`${<%{{[[((/*#\n\t\u{202e}é漢字🙂 \"\n'''\n```\n-->";
        for name in languages() {
            assert!(words(odd, name).iter().all(|(range, _)| odd.get(range.clone()).is_some()), "{name}");
        }
        assert!(words(odd, "No such language").is_empty());
    }
}
