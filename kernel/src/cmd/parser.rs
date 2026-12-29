//! Command-line tokenizer and parser for the Xdos shell.
//!
//! Splits a line into `&`-chained pipelines (`&&` / `||` conditionals),
//! `|` pipelines, words, and I/O redirections. Quotes protect spaces and
//! operators; `^` escapes the next character. `%VAR%` expansion happens
//! per word after tokenization, so values containing operators stay data.

use super::{expand_vars, ShellSession};
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct Word {
    /// Value with quotes removed and variables expanded.
    pub text: String,
    /// Expansion that keeps quote characters (used by `echo`).
    pub display: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RedirKind {
    Out,
    OutAppend,
    In,
    ErrOut,
    ErrAppend,
    ErrToOut,
    OutToErr,
}

#[derive(Clone, Debug)]
pub struct Redirect {
    pub kind: RedirKind,
    pub target: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sep {
    Always,
    And,
    Or,
}

#[derive(Clone, Debug, Default)]
pub struct Pipeline {
    pub stages: Vec<Vec<Word>>,
    pub redirects: Vec<Redirect>,
}

#[derive(Clone, Debug)]
pub struct ChainItem {
    pub sep: Sep,
    pub pipeline: Pipeline,
}

#[derive(Clone, Debug, Default)]
pub struct ParsedLine {
    pub items: Vec<ChainItem>,
}

enum Tok {
    Word(Word),
    Pipe,
    Amp,
    And,
    Or,
    Redir(RedirKind),
    Dup(RedirKind),
}

fn syntax_err() -> String {
    String::from("The syntax of the command is incorrect.")
}

/// Split `line` into words/operators. Quotes are stripped from `text` and
/// retained in `display`; `^` escapes the following character.
fn tokenize(line: &str) -> Vec<Tok> {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut out: Vec<Tok> = Vec::new();
    let mut text = String::new();
    let mut disp = String::new();
    let mut has_word = false;
    let mut in_quotes = false;

    let flush = |out: &mut Vec<Tok>, text: &mut String, disp: &mut String, has_word: &mut bool| {
        if *has_word {
            out.push(Tok::Word(Word {
                text: core::mem::take(text),
                display: core::mem::take(disp),
            }));
            *has_word = false;
        } else {
            text.clear();
            disp.clear();
        }
    };

    let mut i = 0usize;
    while i < n {
        let c = chars[i];
        if in_quotes {
            if c == '"' {
                in_quotes = false;
                disp.push('"');
            } else {
                text.push(c);
                disp.push(c);
            }
            i += 1;
            continue;
        }
        match c {
            '^' => {
                if i + 1 < n {
                    text.push(chars[i + 1]);
                    disp.push(chars[i + 1]);
                    has_word = true;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            '"' => {
                in_quotes = true;
                disp.push('"');
                has_word = true;
                i += 1;
            }
            ' ' | '\t' => {
                flush(&mut out, &mut text, &mut disp, &mut has_word);
                i += 1;
            }
            '|' => {
                flush(&mut out, &mut text, &mut disp, &mut has_word);
                if i + 1 < n && chars[i + 1] == '|' {
                    out.push(Tok::Or);
                    i += 2;
                } else {
                    out.push(Tok::Pipe);
                    i += 1;
                }
            }
            '&' => {
                flush(&mut out, &mut text, &mut disp, &mut has_word);
                if i + 1 < n && chars[i + 1] == '&' {
                    out.push(Tok::And);
                    i += 2;
                } else {
                    out.push(Tok::Amp);
                    i += 1;
                }
            }
            '<' => {
                flush(&mut out, &mut text, &mut disp, &mut has_word);
                out.push(Tok::Redir(RedirKind::In));
                i += 1;
            }
            '>' => {
                // A bare leading "1" or "2" directly before `>` is a
                // stream handle prefix: `2>file`, `2>>file`, `2>&1`.
                let mut prefix_err = false;
                let mut had_prefix = false;
                if has_word && text == "2" && disp == "2" {
                    prefix_err = true;
                    had_prefix = true;
                } else if has_word && text == "1" && disp == "1" {
                    had_prefix = true;
                }
                if had_prefix {
                    text.clear();
                    disp.clear();
                    has_word = false;
                } else {
                    flush(&mut out, &mut text, &mut disp, &mut has_word);
                }
                if i + 1 < n && chars[i + 1] == '>' {
                    out.push(Tok::Redir(if prefix_err {
                        RedirKind::ErrAppend
                    } else {
                        RedirKind::OutAppend
                    }));
                    i += 2;
                } else if i + 2 < n && chars[i + 1] == '&' && (chars[i + 2] == '1' || chars[i + 2] == '2') {
                    let to_stderr = chars[i + 2] == '2';
                    if prefix_err {
                        if !to_stderr {
                            out.push(Tok::Dup(RedirKind::ErrToOut));
                        }
                    } else if to_stderr {
                        out.push(Tok::Dup(RedirKind::OutToErr));
                    }
                    i += 3;
                } else {
                    out.push(Tok::Redir(if prefix_err {
                        RedirKind::ErrOut
                    } else {
                        RedirKind::Out
                    }));
                    i += 1;
                }
            }
            _ => {
                text.push(c);
                disp.push(c);
                has_word = true;
                i += 1;
            }
        }
    }
    flush(&mut out, &mut text, &mut disp, &mut has_word);
    out
}

pub fn parse_line(line: &str, session: &ShellSession) -> Result<ParsedLine, String> {
    let raw = tokenize(line);
    let mut toks: Vec<Tok> = Vec::with_capacity(raw.len());
    for t in raw {
        match t {
            Tok::Word(w) => toks.push(Tok::Word(Word {
                text: expand_vars(&w.text, session),
                display: expand_vars(&w.display, session),
            })),
            other => toks.push(other),
        }
    }

    let mut items: Vec<ChainItem> = Vec::new();
    let mut pipeline = Pipeline::default();
    let mut stage: Vec<Word> = Vec::new();
    let mut sep = Sep::Always;
    let mut pending: Option<RedirKind> = None;
    let mut i = 0usize;
    while i < toks.len() {
        if let Some(kind) = pending.take() {
            match &toks[i] {
                Tok::Word(w) => {
                    if w.text.is_empty() {
                        return Err(syntax_err());
                    }
                    pipeline.redirects.push(Redirect {
                        kind,
                        target: w.text.clone(),
                    });
                    i += 1;
                    continue;
                }
                _ => return Err(syntax_err()),
            }
        }
        match &toks[i] {
            Tok::Word(w) => {
                stage.push(w.clone());
                i += 1;
            }
            Tok::Redir(kind) => {
                pending = Some(kind.clone());
                i += 1;
            }
            Tok::Dup(kind) => {
                pipeline.redirects.push(Redirect {
                    kind: kind.clone(),
                    target: String::new(),
                });
                i += 1;
            }
            Tok::Pipe => {
                if stage.is_empty() {
                    return Err(syntax_err());
                }
                pipeline.stages.push(core::mem::take(&mut stage));
                i += 1;
            }
            Tok::Amp | Tok::And | Tok::Or => {
                if stage.is_empty() {
                    return Err(syntax_err());
                }
                pipeline.stages.push(core::mem::take(&mut stage));
                items.push(ChainItem {
                    sep,
                    pipeline: core::mem::take(&mut pipeline),
                });
                sep = match &toks[i] {
                    Tok::Amp => Sep::Always,
                    Tok::And => Sep::And,
                    _ => Sep::Or,
                };
                i += 1;
            }
        }
    }
    if pending.is_some() {
        return Err(syntax_err());
    }
    if !stage.is_empty() {
        pipeline.stages.push(stage);
        items.push(ChainItem { sep, pipeline });
    } else if !pipeline.stages.is_empty() {
        return Err(syntax_err());
    } else if !pipeline.redirects.is_empty() {
        return Err(syntax_err());
    }
    Ok(ParsedLine { items })
}
