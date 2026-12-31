//! cmd.exe-style command shell for Xdos.
//!
//! Each Terminal owns a `ShellSession` (environment, working directory,
//! errorlevel). A command line runs on a kernel worker (`job`) so the
//! desktop keeps painting, PE output can stream live and Ctrl+C can abort.
//! Built-ins, pipelines, redirection, wildcards and batch files all share
//! the same execution core.

pub mod builtins;
pub mod exec;
pub mod io;
pub mod job;
pub mod parser;

use crate::rtc;
use crate::vfs;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

pub const VERSION: &str = crate::build::VERSION;

#[derive(Clone)]
pub struct LocalState {
    env: BTreeMap<String, String>,
    cwd: String,
    prompt_format: Option<String>,
    title: String,
    color_attr: u8,
}

#[derive(Clone)]
pub struct CallReturn {
    pub pc: usize,
    pub args: Vec<String>,
}

#[derive(Clone)]
pub struct BatchFrame {
    pub path: String,
    pub lines: Vec<String>,
    pub pc: usize,
    pub call_stack: Vec<CallReturn>,
}

#[derive(Clone)]
pub struct ShellSession {
    pub env: BTreeMap<String, String>,
    pub cwd: String,
    pub errorlevel: i32,
    /// `None` = default Linux/macOS-style `admin@xdos:~$` prompt.
    pub prompt_format: Option<String>,
    pub echo: bool,
    pub title: String,
    /// Console colour attribute, `bg << 4 | fg`, default 0x07.
    pub color_attr: u8,
    /// Current `%1..%9` batch arguments and `%0`.
    pub args: Vec<String>,
    pub arg0: String,
    pub batch_depth: usize,
    pub frames: Vec<BatchFrame>,
    pub locals: Vec<LocalState>,
    /// Active `for` loop variables, innermost last.
    pub for_vars: Vec<(char, String)>,
    pub pending_goto: Option<String>,
    pub pending_exit_batch: Option<i32>,
    pub pending_exit_shell: Option<i32>,
}

impl ShellSession {
    pub fn new() -> ShellSession {
        let mut env: BTreeMap<String, String> = BTreeMap::new();
        env.insert(
            String::from("PATH"),
            String::from("/home/admin;/home/admin/bin;/bin;/usr/bin"),
        );
        env.insert(String::from("HOME"), String::from(vfs::HOME));
        env.insert(String::from("USER"), String::from("admin"));
        env.insert(String::from("USERNAME"), String::from("admin"));
        env.insert(String::from("USERPROFILE"), String::from(vfs::HOME));
        env.insert(String::from("HOSTNAME"), String::from("xdos"));
        env.insert(String::from("COMPUTERNAME"), String::from("XDOS"));
        env.insert(String::from("TEMP"), String::from("/tmp"));
        env.insert(String::from("TMP"), String::from("/tmp"));
        env.insert(String::from("COMSPEC"), String::from("cmd"));
        env.insert(String::from("OS"), String::from("Xdos"));
        let mut s = ShellSession {
            env,
            cwd: String::from(vfs::HOME),
            errorlevel: 0,
            prompt_format: None,
            echo: true,
            title: String::from("Terminal"),
            color_attr: 0x07,
            args: Vec::new(),
            arg0: String::new(),
            batch_depth: 0,
            frames: Vec::new(),
            locals: Vec::new(),
            for_vars: Vec::new(),
            pending_goto: None,
            pending_exit_batch: None,
            pending_exit_shell: None,
        };
        s.refresh_meta();
        s
    }

    pub fn clear_control(&mut self) {
        self.pending_goto = None;
        self.pending_exit_batch = None;
        self.pending_exit_shell = None;
        self.for_vars.clear();
    }

    pub fn control_pending(&self) -> bool {
        self.pending_goto.is_some()
            || self.pending_exit_batch.is_some()
            || self.pending_exit_shell.is_some()
    }

    pub fn resolve(&self, input: &str) -> String {
        vfs::resolve_path(&self.cwd, input)
    }

    pub fn for_var(&self, c: char) -> Option<String> {
        for (k, v) in self.for_vars.iter().rev() {
            if k.eq_ignore_ascii_case(&c) {
                return Some(v.clone());
            }
        }
        None
    }

    /// Look up an environment variable (case-insensitive) with a few
    /// cmd-style dynamic variables.
    pub fn var(&self, name: &str) -> Option<String> {
        let key = name.to_ascii_uppercase();
        match key.as_str() {
            "ERRORLEVEL" => Some(self.errorlevel.to_string()),
            "CD" => Some(self.cwd.clone()),
            "DATE" => Some(rtc::now().date_mdy()),
            "TIME" => Some(rtc::now().time_hms()),
            "RANDOM" => {
                let t = crate::pit::uptime_ms();
                let v = (t.wrapping_mul(1103515245).wrapping_add(12345) >> 16) & 0x7fff;
                Some(v.to_string())
            }
            _ => self.env.get(&key).cloned(),
        }
    }

    pub fn set_var(&mut self, name: &str, value: &str) {
        let key = name.to_ascii_uppercase();
        if key == "ERRORLEVEL" {
            self.errorlevel = value.trim().parse::<i32>().unwrap_or(0);
            self.env.insert(key, self.errorlevel.to_string());
            return;
        }
        if key == "PROMPT" {
            self.prompt_format = Some(String::from(value));
            self.refresh_prompt();
            return;
        }
        self.env.insert(key, String::from(value));
    }

    pub fn unset_var(&mut self, name: &str) {
        let key = name.to_ascii_uppercase();
        if key == "PROMPT" {
            self.prompt_format = None;
            self.refresh_prompt();
            return;
        }
        self.env.remove(&key);
    }

    pub fn render_prompt(&self) -> String {
        match &self.prompt_format {
            None => format!("admin@xdos:{}$ ", vfs::contract_home(&self.cwd)),
            Some(fmt) => render_custom_prompt(fmt, self),
        }
    }

    pub fn refresh_prompt(&mut self) {
        let p = self.render_prompt();
        self.env.insert(String::from("PROMPT"), p);
        self.env.insert(String::from("CD"), self.cwd.clone());
        self.env.insert(String::from("ERRORLEVEL"), self.errorlevel.to_string());
    }

    /// Recompute PROMPT/CD/ERRORLEVEL after any state change.
    pub fn refresh_meta(&mut self) {
        self.refresh_prompt();
    }
}

fn render_custom_prompt(fmt: &str, session: &ShellSession) -> String {
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '$' && i + 1 < chars.len() {
            let code = chars[i + 1];
            match code {
                'p' | 'P' => out.push_str(&session.cwd),
                'n' | 'N' => {}
                'g' | 'G' => out.push('>'),
                'l' | 'L' => out.push('<'),
                'b' | 'B' => out.push('|'),
                'q' | 'Q' => out.push('='),
                's' | 'S' => out.push(' '),
                '_' => out.push_str("\r\n"),
                't' | 'T' => out.push_str(&rtc::now().time_hms()),
                'd' | 'D' => out.push_str(&rtc::now().date_mdy()),
                'v' | 'V' => {
                    out.push_str(&format!("Xdos [Version {}]", VERSION));
                }
                'a' | 'A' => out.push('&'),
                'c' | 'C' => out.push('('),
                'f' | 'F' => out.push(')'),
                'u' | 'U' => out.push_str(
                    session
                        .env
                        .get("USER")
                        .map(|s| s.as_str())
                        .unwrap_or("admin"),
                ),
                'm' | 'M' => out.push_str(
                    session
                        .env
                        .get("HOSTNAME")
                        .map(|s| s.as_str())
                        .unwrap_or("xdos"),
                ),
                'h' | 'H' => {}
                'e' | 'E' => out.push('\x1b'),
                '~' => out.push_str(&vfs::contract_home(&session.cwd)),
                '$' => out.push('$'),
                other => {
                    out.push('$');
                    out.push(other);
                }
            }
            i += 2;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

// ---------------------------------------------------------------------
// Variable expansion
// ---------------------------------------------------------------------

fn is_var_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_var_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Expand `%VAR%` and active `%i` for-loop variables. Undefined `%NAME%`
/// sequences are left untouched, matching cmd.exe.
pub fn expand_vars(input: &str, session: &ShellSession) -> String {
    let chars: Vec<char> = input.chars().collect();
    let n = chars.len();
    let mut out = String::new();
    let mut i = 0usize;
    while i < n {
        if chars[i] != '%' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        // for-loop variable: a single letter bound in `session.for_vars`.
        if i + 1 < n {
            let c = chars[i + 1];
            let next_is_pct = i + 2 < n && chars[i + 2] == '%';
            if c.is_ascii_alphabetic() && !next_is_pct {
                if let Some(val) = session.for_var(c) {
                    out.push_str(&val);
                    i += 2;
                    continue;
                }
            }
        }
        // environment variable %NAME%.
        if i + 1 < n && is_var_start(chars[i + 1]) {
            let mut j = i + 1;
            while j < n && is_var_char(chars[j]) {
                j += 1;
            }
            if j < n && chars[j] == '%' {
                let name: String = chars[i + 1..j].iter().collect();
                if let Some(val) = session.var(&name) {
                    out.push_str(&val);
                } else {
                    for &ch in &chars[i..=j] {
                        out.push(ch);
                    }
                }
                i = j + 1;
                continue;
            }
        }
        // literal percent (preserve %% as typed outside batch files).
        out.push('%');
        i += 1;
        if i < n && chars[i] == '%' {
            out.push('%');
            i += 1;
        }
    }
    out
}

fn batch_arg(session: &ShellSession, n: usize) -> String {
    if n == 0 {
        session.arg0.clone()
    } else {
        session.args.get(n - 1).cloned().unwrap_or_default()
    }
}

fn split_dir_name(path: &str) -> (&str, &str) {
    match path.rfind(|c| c == '/' || c == '\\') {
        Some(idx) => {
            let dir = if idx == 0 { "/" } else { &path[..idx] };
            (&dir, &path[idx + 1..])
        }
        None => ("", path),
    }
}

fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(idx) if idx > 0 => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    }
}

/// Apply `%~` argument modifiers (f/d/p/n/x) to a batch argument.
fn apply_arg_mods(target: &str, mods: &str) -> String {
    if mods.is_empty() {
        return String::from(target);
    }
    let mut t = target;
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t = &t[1..t.len() - 1];
    }
    let want_f = mods.contains('f');
    let want_d = mods.contains('d');
    let want_p = mods.contains('p');
    let want_n = mods.contains('n');
    let want_x = mods.contains('x');
    let (dir, name) = split_dir_name(t);
    let (stem, ext) = split_ext(name);

    let dir_sep = if dir.is_empty() {
        String::new()
    } else if dir == "/" {
        String::from("/")
    } else {
        format!("{}/", dir)
    };

    let mut out = String::new();
    if want_f {
        if want_n || want_x {
            out.push_str(&dir_sep);
            if want_n {
                out.push_str(stem);
            }
            if want_x {
                out.push_str(ext);
            }
        } else {
            out.push_str(&dir_sep);
            out.push_str(name);
        }
    } else if want_d || want_p {
        if want_d && t.starts_with('/') {
            out.push('/');
        }
        if want_p && !dir.is_empty() && dir != "/" {
            out.push_str(dir.trim_start_matches('/'));
            out.push('/');
        }
        if want_n {
            out.push_str(stem);
        }
        if want_x {
            out.push_str(ext);
        }
    } else {
        if want_n {
            out.push_str(stem);
        }
        if want_x {
            out.push_str(ext);
        }
    }
    out
}

/// Expand `%0..%9`, `%*`, `%%` and `%~` modifiers inside batch files.
/// Single-letter `%i` loop variables are left for `expand_vars` later.
pub fn expand_batch_args(raw: &str, session: &ShellSession) -> String {
    if session.batch_depth == 0 {
        return String::from(raw);
    }
    let chars: Vec<char> = raw.chars().collect();
    let n = chars.len();
    let mut out = String::new();
    let mut i = 0usize;
    while i < n {
        if chars[i] != '%' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        if i + 1 >= n {
            out.push('%');
            i += 1;
            continue;
        }
        let c = chars[i + 1];
        if c == '%' {
            out.push('%');
            i += 2;
            continue;
        }
        if c == '*' {
            out.push_str(&session.args.join(" "));
            i += 2;
            continue;
        }
        if let Some(d) = c.to_digit(10) {
            out.push_str(&batch_arg(session, d as usize));
            i += 2;
            continue;
        }
        if c == '~' {
            let mut j = i + 2;
            let mut mods = String::new();
            while j < n && matches!(chars[j], 'f' | 'F' | 'd' | 'D' | 'p' | 'P' | 'n' | 'N' | 'x' | 'X')
            {
                mods.push(chars[j].to_ascii_lowercase());
                j += 1;
            }
            if j < n {
                let target = if chars[j] == '*' {
                    Some(session.args.join(" "))
                } else {
                    chars[j].to_digit(10).map(|d| batch_arg(session, d as usize))
                };
                if let Some(t) = target {
                    out.push_str(&apply_arg_mods(&t, &mods));
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push('%');
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------
// Wildcard helpers
// ---------------------------------------------------------------------

pub fn split_dir_leaf(pattern: &str) -> (&str, &str) {
    match pattern.rfind(|c| c == '/' || c == '\\') {
        Some(idx) => (&pattern[..=idx], &pattern[idx + 1..]),
        None => ("", pattern),
    }
}

pub fn join_abs(dir: &str, name: &str) -> String {
    if dir == "/" {
        format!("/{}", name)
    } else {
        format!("{}/{}", dir, name)
    }
}

/// Expand a wildcard pattern to absolute paths. A pattern with no
/// wildcard returns just its resolved path (even if missing).
pub fn expand_wildcards_abs(session: &ShellSession, pattern: &str) -> Vec<String> {
    let (dir_part, leaf) = split_dir_leaf(pattern);
    if !leaf.contains('*') && !leaf.contains('?') {
        return alloc::vec![session.resolve(pattern)];
    }
    let dir_abs = if dir_part.is_empty() {
        session.cwd.clone()
    } else {
        session.resolve(dir_part)
    };
    let Ok(entries) = vfs::list_dir(&dir_abs) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .into_iter()
        .filter(|e| vfs::wildcard_match(leaf, &e.name))
        .map(|e| e.name)
        .collect();
    names.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
    names
        .into_iter()
        .map(|n| join_abs(&dir_abs, &n))
        .collect()
}

/// Expand a pattern for `for %i in (...)`: returns names in the same
/// relative style as the pattern, sorted.
pub fn expand_for_pattern(session: &ShellSession, pattern: &str, dirs_only: bool) -> Vec<String> {
    let (dir_part, leaf) = split_dir_leaf(pattern);
    let dir_abs = if dir_part.is_empty() {
        session.cwd.clone()
    } else {
        session.resolve(dir_part)
    };
    let Ok(entries) = vfs::list_dir(&dir_abs) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in entries {
        if dirs_only && !e.is_dir {
            continue;
        }
        if vfs::wildcard_match(leaf, &e.name) {
            out.push(if dir_part.is_empty() {
                e.name
            } else {
                format!("{}{}", dir_part, e.name)
            });
        }
    }
    out.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
    out
}

// ---------------------------------------------------------------------
// Raw line execution (if / for / chains)
// ---------------------------------------------------------------------

pub fn split_first_word(line: &str) -> (&str, &str) {
    let trimmed = line.trim_start();
    match trimmed.find(|c: char| c.is_ascii_whitespace()) {
        Some(idx) => (&trimmed[..idx], trimmed[idx..].trim_start()),
        None => (trimmed, ""),
    }
}

pub fn unquote(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        String::from(&t[1..t.len() - 1])
    } else {
        String::from(t)
    }
}

/// Take the next raw token (quotes kept in the token) and return it with
/// the remaining text.
fn take_raw_token(s: &str) -> (String, &str) {
    let t = s.trim_start();
    if t.is_empty() {
        return (String::new(), t);
    }
    let mut chars = t.char_indices();
    let first = chars.next().unwrap().1;
    if first == '"' {
        let mut in_q = true;
        let mut end_idx = t.len();
        for (idx, c) in t.char_indices().skip(1) {
            if c == '"' {
                in_q = false;
                end_idx = idx + 1;
                break;
            }
        }
        if in_q {
            return (String::from(t), "");
        }
        let tok = &t[..end_idx];
        return (String::from(tok), t[end_idx..].trim_start());
    }
    match t.find(|c: char| c.is_ascii_whitespace()) {
        Some(idx) => (String::from(&t[..idx]), t[idx..].trim_start()),
        None => (String::from(t), ""),
    }
}

fn find_eq(s: &str) -> Option<(usize, usize)> {
    let bytes = s.as_bytes();
    let mut in_quotes = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_quotes = !in_quotes;
            i += 1;
            continue;
        }
        if !in_quotes && b == b'=' && i + 1 < bytes.len() && bytes[i + 1] == b'=' {
            return Some((i, i + 2));
        }
        i += 1;
    }
    None
}

fn strip_outer_parens(s: &str) -> Option<&str> {
    let t = s.trim();
    if !t.starts_with('(') {
        return None;
    }
    let mut depth = 0i32;
    let mut in_quotes = false;
    for (idx, c) in t.char_indices() {
        if c == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            continue;
        }
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth == 0 {
                if t[idx + 1..].trim().is_empty() {
                    return Some(t[1..idx].trim());
                }
                return None;
            }
        }
    }
    None
}

/// Split `if` command part into (then, optional else) for simple
/// `( ... ) else ( ... )` blocks.
fn split_if_block(cmd: &str) -> (&str, Option<&str>) {
    let t = cmd.trim();
    if !t.starts_with('(') {
        return (t, None);
    }
    let mut depth = 0i32;
    let mut in_quotes = false;
    for (idx, c) in t.char_indices() {
        if c == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            continue;
        }
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth == 0 {
                let then_part = t[1..idx].trim();
                let rest = t[idx + 1..].trim_start();
                let rb = rest.as_bytes();
                if rb.len() >= 4 && rb[..4].eq_ignore_ascii_case(b"else") {
                    let after = rest[4..].trim_start();
                    // `else` must be followed by whitespace or `(`.
                    if after.len() != rest[4..].len()
                        || after.starts_with('(')
                        || rest[4..].starts_with('\t')
                    {
                        if let Some(ep) = strip_outer_parens(after) {
                            return (then_part, Some(ep));
                        }
                        return (then_part, Some(after));
                    }
                    return (then_part, None);
                }
                return (then_part, None);
            }
        }
    }
    (t, None)
}

fn handle_if(session: &mut ShellSession, io: &mut io::Io, rest: &str) {
    let expanded = expand_vars(rest, session);
    let mut s = expanded.trim_start();
    let mut ignore_case = false;
    let mut negate = false;
    loop {
        let (w, r) = split_first_word(s);
        if w.eq_ignore_ascii_case("/i") {
            ignore_case = true;
            s = r;
        } else if w.eq_ignore_ascii_case("not") {
            negate = true;
            s = r;
        } else {
            break;
        }
    }
    let (kw, after) = split_first_word(s);
    let cond: bool;
    let cmd: &str;
    if kw.eq_ignore_ascii_case("exist") {
        let (tok, r) = take_raw_token(after);
        let path = unquote(&tok);
        cond = !path.is_empty() && vfs::stat(&session.resolve(&path)).is_some();
        cmd = r;
    } else if kw.eq_ignore_ascii_case("errorlevel") {
        let (tok, r) = take_raw_token(after);
        let n: i32 = tok.parse().unwrap_or(0);
        cond = session.errorlevel >= n;
        cmd = r;
    } else if kw.eq_ignore_ascii_case("defined") {
        let (tok, r) = take_raw_token(after);
        cond = session
            .env
            .contains_key(&tok.to_ascii_uppercase());
        cmd = r;
    } else if let Some((eq_start, eq_end)) = find_eq(s) {
        let lhs = unquote(&s[..eq_start]);
        let (rhs_tok, r) = take_raw_token(&s[eq_end..]);
        let rhs = unquote(&rhs_tok);
        cond = if ignore_case {
            lhs.eq_ignore_ascii_case(&rhs)
        } else {
            lhs == rhs
        };
        cmd = r;
    } else {
        io.fail("The syntax of the command is incorrect.");
        return;
    }
    let cond = if negate { !cond } else { cond };
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return;
    }
    let (then_part, else_part) = split_if_block(cmd);
    if cond {
        if !then_part.is_empty() {
            execute_raw_line(session, io, then_part);
        }
    } else if let Some(ep) = else_part {
        if !ep.trim().is_empty() {
            execute_raw_line(session, io, ep);
        }
    }
}

fn split_list_items(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut cur = String::new();
    let mut in_quotes = false;
    for &c in &chars {
        if c == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if !in_quotes && (c.is_ascii_whitespace() || c == ',' || c == ';') {
            if !cur.is_empty() {
                out.push(core::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

struct ForHead {
    var: char,
    items_str: String,
    body: String,
}

fn parse_for_head(s: &str) -> Option<ForHead> {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < 2 || chars[0] != '%' {
        return None;
    }
    let var = chars[1];
    let after_var: String = chars[2..].iter().collect();
    let t = after_var.trim_start();
    let (kw, after_in) = split_first_word(t);
    if !kw.eq_ignore_ascii_case("in") {
        return None;
    }
    let a = after_in.trim_start();
    if !a.starts_with('(') {
        return None;
    }
    let mut depth = 0i32;
    let mut in_quotes = false;
    let mut close = None;
    for (idx, c) in a.char_indices() {
        if c == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if in_quotes {
            continue;
        }
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
            if depth == 0 {
                close = Some(idx);
                break;
            }
        }
    }
    let close = close?;
    let items_str = String::from(&a[1..close]);
    let after_items = a[close + 1..].trim_start();
    let (do_kw, body_raw) = split_first_word(after_items);
    if !do_kw.eq_ignore_ascii_case("do") {
        return None;
    }
    Some(ForHead {
        var,
        items_str,
        body: String::from(body_raw.trim()),
    })
}

fn handle_for(session: &mut ShellSession, io: &mut io::Io, rest: &str) {
    let expanded = expand_vars(rest, session);
    let mut s = expanded.trim_start();
    let mut dirs_only = false;
    let mut files_mode = false;
    loop {
        if s.starts_with('/') || s.starts_with('-') {
            let (w, r) = split_first_word(s);
            if w.eq_ignore_ascii_case("/d") {
                dirs_only = true;
                s = r;
            } else if w.eq_ignore_ascii_case("/f") {
                files_mode = true;
                s = r;
            } else {
                io.fail("The syntax of the command is incorrect.");
                return;
            }
        } else {
            break;
        }
    }
    if files_mode {
        handle_for_f(session, io, s);
        return;
    }
    let Some(head) = parse_for_head(s) else {
        io.fail("The syntax of the command is incorrect.");
        return;
    };
    let body = strip_outer_parens(&head.body)
        .map(|b| String::from(b))
        .unwrap_or(head.body);
    let mut items: Vec<String> = Vec::new();
    for tok in split_list_items(&head.items_str) {
        if tok.contains('*') || tok.contains('?') {
            items.extend(expand_for_pattern(session, &tok, dirs_only));
        } else {
            items.push(tok);
        }
    }
    for item in items {
        if io.cancelled() || session.control_pending() {
            break;
        }
        session.for_vars.push((head.var, item));
        execute_raw_line(session, io, &body);
        session.for_vars.pop();
        session.errorlevel = io.exit_code;
    }
}

fn handle_for_f(session: &mut ShellSession, io: &mut io::Io, s: &str) {
    // Optional "options" in quotes.
    let mut rest = s.trim_start();
    let mut options = String::new();
    if rest.starts_with('"') {
        if let Some(end) = rest[1..].find('"') {
            options = String::from(&rest[1..1 + end]);
            rest = rest[2 + end..].trim_start();
        }
    }
    let Some(head) = parse_for_head(rest) else {
        io.fail("The syntax of the command is incorrect.");
        return;
    };
    let mut delims = String::from(" \t");
    let mut tokens_spec = String::from("1");
    let mut skip = 0usize;
    let mut eol: Option<char> = Some(';');
    let mut literal = false;
    for part in options.split(|c: char| c.is_ascii_whitespace()) {
        if part.is_empty() {
            continue;
        }
        let lower = part.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("delims=") {
            delims = String::from(v);
        } else if let Some(v) = lower.strip_prefix("tokens=") {
            tokens_spec = String::from(v);
        } else if let Some(v) = lower.strip_prefix("skip=") {
            skip = v.parse().unwrap_or(0);
        } else if let Some(v) = lower.strip_prefix("eol=") {
            eol = v.chars().next();
        } else if lower == "usebackq" {
            literal = true;
        }
    }
    let _ = literal;
    let src = head.items_str.trim();
    let mut lines: Vec<String> = Vec::new();
    if src.len() >= 2 && src.starts_with('"') && src.ends_with('"') {
        // Quoted literal string.
        lines.push(String::from(&src[1..src.len() - 1]));
    } else {
        for file_tok in split_list_items(src) {
            let path = session.resolve(&file_tok);
            match io::read_vfs_file(&path) {
                Ok(data) => {
                    let text = io::bytes_to_string(&data);
                    for l in text.split('\n') {
                        lines.push(String::from(l.strip_suffix('\r').unwrap_or(l)));
                    }
                }
                Err(msg) => {
                    io.err_line(msg);
                }
            }
        }
    }
    let body = strip_outer_parens(&head.body)
        .map(|b| String::from(b))
        .unwrap_or(head.body);
    let mut seen = 0usize;
    for line in lines {
        if io.cancelled() || session.control_pending() {
            break;
        }
        if eol.is_some() && line.starts_with(eol.unwrap()) {
            continue;
        }
        if seen < skip {
            seen += 1;
            continue;
        }
        let toks: Vec<&str> = if delims.is_empty() {
            alloc::vec![line.as_str()]
        } else {
            line.split(|c| delims.contains(c))
                .filter(|t| !t.is_empty())
                .collect()
        };
        let value = if tokens_spec == "*" {
            let t = line.trim_start_matches(|c| delims.contains(c));
            String::from(t)
        } else if let Ok(n) = tokens_spec.parse::<usize>() {
            toks.get(n.saturating_sub(1)).copied().unwrap_or("").to_string()
        } else {
            toks.first().copied().unwrap_or("").to_string()
        };
        session.for_vars.push((head.var, value));
        execute_raw_line(session, io, &body);
        session.for_vars.pop();
        session.errorlevel = io.exit_code;
    }
}

/// Execute one raw line: handles `if`, `for`, comments, then parses and
/// runs chains/pipelines.
pub fn execute_raw_line(session: &mut ShellSession, io: &mut io::Io, line: &str) {
    let mut s = line.trim_start();
    if let Some(rest) = s.strip_prefix('@') {
        s = rest.trim_start();
    }
    if s.is_empty() {
        return;
    }
    if s.starts_with("::") {
        return;
    }
    let (first, rest) = split_first_word(s);
    if first.eq_ignore_ascii_case("rem") {
        return;
    }
    if first.eq_ignore_ascii_case("if") {
        handle_if(session, io, rest);
        return;
    }
    if first.eq_ignore_ascii_case("for") {
        handle_for(session, io, rest);
        return;
    }
    match parser::parse_line(s, session) {
        Err(msg) => {
            io.fail(&msg);
        }
        Ok(parsed) => {
            for item in &parsed.items {
                if session.control_pending() || io.cancelled() {
                    break;
                }
                let prev_ok = io.exit_code == 0;
                match item.sep {
                    parser::Sep::And if !prev_ok => continue,
                    parser::Sep::Or if prev_ok => continue,
                    _ => {}
                }
                exec::run_pipeline(session, io, &item.pipeline);
                session.errorlevel = io.exit_code;
                session.env.insert(
                    String::from("ERRORLEVEL"),
                    session.errorlevel.to_string(),
                );
            }
        }
    }
    session.errorlevel = io.exit_code;
    session.refresh_prompt();
}

/// Entry point for a whole command line inside a Terminal job.
pub fn run_command_line(session: &mut ShellSession, io: &mut io::Io, line: &str) {
    execute_raw_line(session, io, line);
    session.errorlevel = io.exit_code;
    session.refresh_meta();
}

// ---------------------------------------------------------------------
// Batch files
// ---------------------------------------------------------------------

fn pop_call(session: &mut ShellSession) -> bool {
    let Some(frame) = session.frames.last_mut() else {
        return false;
    };
    let Some(cr) = frame.call_stack.pop() else {
        return false;
    };
    frame.pc = cr.pc;
    session.args = cr.args;
    true
}

fn find_label(session: &ShellSession, label: &str) -> Option<usize> {
    let frame = session.frames.last()?;
    for (idx, line) in frame.lines.iter().enumerate() {
        let t = line.trim_start();
        if t.starts_with(':') && !t.starts_with("::") {
            let name = t[1..].trim();
            if name.eq_ignore_ascii_case(label) {
                return Some(idx);
            }
        }
    }
    None
}

/// Run a `.bat`/`.cmd` script. Returns the script's exit code.
pub fn run_batch_file(
    session: &mut ShellSession,
    io: &mut io::Io,
    path: &str,
    args: &[String],
) -> i32 {
    let data = match io::read_vfs_file(path) {
        Ok(d) => d,
        Err(msg) => {
            io.err_line(msg);
            io.exit_code = 1;
            return 1;
        }
    };
    let text = io::bytes_to_string(&data);
    let lines: Vec<String> = text
        .split('\n')
        .map(|l| String::from(l.strip_suffix('\r').unwrap_or(l)))
        .collect();

    let saved_echo = session.echo;
    let saved_args = core::mem::replace(&mut session.args, args.to_vec());
    let saved_arg0 = core::mem::replace(&mut session.arg0, String::from(path));
    let saved_local_depth = session.locals.len();
    session.batch_depth += 1;
    session.frames.push(BatchFrame {
        path: String::from(path),
        lines,
        pc: 0,
        call_stack: Vec::new(),
    });

    let ret: i32 = 'run: loop {
        if session.pending_exit_shell.is_some() {
            break 'run session.errorlevel;
        }
        if let Some(code) = session.pending_exit_batch.take() {
            // `exit /b` inside a called label returns to the caller within
            // this batch file; at top level it ends the whole script.
            if pop_call(session) {
                io.exit_code = code;
                session.errorlevel = code;
                session.env.insert(String::from("ERRORLEVEL"), code.to_string());
                continue;
            }
            break 'run code;
        }
        if let Some(label) = session.pending_goto.take() {
            if label.eq_ignore_ascii_case(":eof") || label.eq_ignore_ascii_case("eof") {
                if pop_call(session) {
                    continue;
                }
                break 'run session.errorlevel;
            }
            let target = label.trim_start_matches(':');
            match find_label(session, target) {
                Some(pc) => {
                    if let Some(f) = session.frames.last_mut() {
                        f.pc = pc;
                    }
                    continue;
                }
                None => {
                    io.err_line(&format!(
                        "The system cannot find the batch label specified - {}",
                        target
                    ));
                    session.errorlevel = 1;
                    break 'run 1;
                }
            }
        }
        let next = {
            let Some(frame) = session.frames.last_mut() else {
                break 'run 0;
            };
            if frame.pc >= frame.lines.len() {
                None
            } else {
                let l = frame.lines[frame.pc].clone();
                frame.pc += 1;
                Some(l)
            }
        };
        let Some(raw) = next else {
            if pop_call(session) {
                continue;
            }
            break 'run session.errorlevel;
        };
        if io.cancelled() {
            break 'run 130;
        }
        execute_batch_line(session, io, &raw);
        session.errorlevel = io.exit_code;
        session.refresh_prompt();
    };

    while session.locals.len() > saved_local_depth {
        if let Some(l) = session.locals.pop() {
            session.apply_local(l);
        }
    }
    session.frames.pop();
    session.batch_depth -= 1;
    session.echo = saved_echo;
    session.args = saved_args;
    session.arg0 = saved_arg0;
    session.errorlevel = ret;
    session.refresh_meta();
    ret
}

impl ShellSession {
    pub fn push_local(&mut self) {
        self.locals.push(LocalState {
            env: self.env.clone(),
            cwd: self.cwd.clone(),
            prompt_format: self.prompt_format.clone(),
            title: self.title.clone(),
            color_attr: self.color_attr,
        });
    }

    pub fn pop_local(&mut self) -> bool {
        match self.locals.pop() {
            Some(l) => {
                self.apply_local(l);
                true
            }
            None => false,
        }
    }

    fn apply_local(&mut self, l: LocalState) {
        self.env = l.env;
        self.cwd = l.cwd;
        self.prompt_format = l.prompt_format;
        self.title = l.title;
        self.color_attr = l.color_attr;
        self.refresh_meta();
    }
}

fn execute_batch_line(session: &mut ShellSession, io: &mut io::Io, raw: &str) {
    let mut s = raw.trim_start();
    if s.is_empty() {
        return;
    }
    let mut suppress_echo = false;
    if let Some(rest) = s.strip_prefix('@') {
        suppress_echo = true;
        s = rest.trim_start();
    }
    if s.is_empty() || s.starts_with("::") {
        return;
    }
    if s.starts_with(':') {
        return;
    }
    let (first, _) = split_first_word(s);
    if first.eq_ignore_ascii_case("rem") {
        return;
    }
    let expanded = expand_batch_args(s, session);
    if session.echo && !suppress_echo {
        let prompt = session.render_prompt();
        io.out.write_str(&prompt);
        io.out.write_str(&expanded);
        io.out.write_str("\r\n");
    }
    execute_raw_line(session, io, &expanded);
}
