//! 2.1.1: the mod's own text follows the game's language, with English as the default.
//!
//! Every line the player reads lives in `assets/refined_storage_horizon/lang/*.json` under a
//! `rsh.*` key. On the client, [`sync`] asks the game for each key in the selected language and
//! keeps the answers; [`tr!`] reads them, falling back to the English file built into the mod.
//!
//! The server does not know which language each player uses, so a line it sends (a panel's
//! status, an action-bar message) is built with [`trs!`]: a small token holding the key and its
//! arguments. The client turns it into text with [`show`], and an action bar carries it as a
//! translatable component made by [`text_of`], which the player's game resolves itself.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{ClientHost, Text};

/// The English lines, built into the mod: the fallback for any key the game does not give.
const EN_US: &str = include_str!("../assets/refined_storage_horizon/lang/en_us.json");

/// Start, argument separator and end of a server token.
const T_START: char = '\u{1}';
const T_SEP: char = '\u{1f}';
const T_END: char = '\u{2}';

/// How often (client ticks) the language is checked again.
const RECHECK_TICKS: u32 = 20;
/// How often (client ticks) every line is asked again, for a resource pack reload.
const REFILL_TICKS: u32 = 1200;

struct State {
    /// The English lines (`rsh.*` keys only), leaked once.
    en: HashMap<&'static str, &'static str>,
    /// The selected language's lines, as the game gave them.
    cur: HashMap<&'static str, &'static str>,
    /// The language `cur` was filled for.
    lang: Option<String>,
    ticks: u32,
    /// Constant tokens of keys without arguments, leaked once each.
    tokens: HashMap<&'static str, &'static str>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let s = g.get_or_insert_with(|| State {
        en: parse_lang(EN_US).into_iter().filter(|(k, _)| k.starts_with("rsh.")).map(|(k, v)| (leak(k), leak(v))).collect(),
        cur: HashMap::new(),
        lang: None,
        ticks: 0,
        tokens: HashMap::new(),
    });
    f(s)
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// Refills the lines when the player's language changed (checked every second), and every
/// minute in case a resource pack changed them. Call it from client hooks.
pub fn sync(host: &dyn ClientHost) {
    let due = with(|s| {
        s.ticks = s.ticks.wrapping_add(1);
        s.lang.is_none() || s.ticks % RECHECK_TICKS == 0
    });
    if !due {
        return;
    }
    let Some(lang) = host.client_session().client_language() else { return };
    let (changed, refill, keys) = with(|s| {
        let changed = s.lang.as_deref() != Some(lang.as_str());
        let refill = changed || s.ticks % REFILL_TICKS == 0;
        let keys: Vec<&'static str> = if refill { s.en.keys().copied().collect() } else { Vec::new() };
        (changed, refill, keys)
    });
    if !refill {
        return;
    }
    let got: Vec<(&'static str, String)> = keys.into_iter().filter_map(|k| host.translate(k).filter(|v| v != k).map(|v| (k, v))).collect();
    with(|s| {
        if changed {
            s.cur.clear();
        }
        for (k, v) in got {
            if s.cur.get(k).is_none_or(|old| *old != v) {
                s.cur.insert(k, leak(v));
            }
        }
        s.lang = Some(lang);
    });
}

/// The line of `key` in the player's language (English until the game answers).
pub fn get(key: &'static str) -> &'static str {
    with(|s| s.cur.get(key).or_else(|| s.en.get(key)).copied().unwrap_or(key))
}

/// The game's name for a block of the mod in the player's language (`block.<ns>.<path>`).
pub fn block_name(host: &dyn ClientHost, id: &str) -> Option<String> {
    let key = format!("block.{}", id.replacen(':', ".", 1));
    host.translate(&key).filter(|v| *v != key && !v.is_empty())
}

/// The line of `key` with its `%s` / `%1$s` filled from `args`.
pub fn fmt(key: &'static str, args: &[String]) -> String {
    format_line(get(key), args)
}

/// Fills a line's `%s`, `%N$s` and `%%`, as the game's translatable text does.
pub fn format_line(line: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(line.len() + 16);
    let mut next = 0usize;
    let mut it = line.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let rest = &line[i + 1..];
        if rest.starts_with('%') {
            out.push('%');
            it.next();
        } else if rest.starts_with('s') || rest.starts_with('d') {
            out.push_str(args.get(next).map_or("", String::as_str));
            next += 1;
            it.next();
        } else {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            let after = &rest[digits.len()..];
            if !digits.is_empty() && (after.starts_with("$s") || after.starts_with("$d")) {
                let n: usize = digits.parse().unwrap_or(0);
                out.push_str(args.get(n.wrapping_sub(1)).map_or("", String::as_str));
                for _ in 0..digits.len() + 2 {
                    it.next();
                }
            } else {
                out.push('%');
            }
        }
    }
    out
}

/// A server line without arguments, as a token (resolved by the client).
pub fn token0(key: &'static str) -> &'static str {
    with(|s| *s.tokens.entry(key).or_insert_with(|| leak(format!("{T_START}{key}{T_END}"))))
}

/// A server line with arguments, as a token (resolved by the client).
pub fn token(key: &'static str, args: &[String]) -> String {
    let mut out = String::new();
    out.push(T_START);
    out.push_str(key);
    for a in args {
        out.push(T_SEP);
        out.push_str(a);
    }
    out.push(T_END);
    out
}

/// One piece of a line that may hold tokens.
enum Piece {
    Plain(String),
    Token(String, Vec<String>),
}

/// Splits `s` into plain text and (outermost) tokens.
fn pieces(s: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != T_START {
            plain.push(chars[i]);
            i += 1;
            continue;
        }
        // Find the matching end, splitting the arguments at depth 1.
        let mut depth = 0;
        let mut parts: Vec<String> = vec![String::new()];
        let mut j = i;
        let mut closed = false;
        while j < chars.len() {
            let c = chars[j];
            if c == T_START {
                depth += 1;
                if depth > 1 {
                    parts.last_mut().map(|p| p.push(c));
                }
            } else if c == T_END {
                depth -= 1;
                if depth == 0 {
                    closed = true;
                    break;
                }
                parts.last_mut().map(|p| p.push(c));
            } else if c == T_SEP && depth == 1 {
                parts.push(String::new());
            } else {
                parts.last_mut().map(|p| p.push(c));
            }
            j += 1;
        }
        if !closed {
            // A cut token: keep what is readable.
            plain.extend(chars[i..].iter().filter(|c| **c != T_START && **c != T_SEP && **c != T_END));
            break;
        }
        if !plain.is_empty() {
            out.push(Piece::Plain(std::mem::take(&mut plain)));
        }
        let key = parts.remove(0);
        out.push(Piece::Token(key, parts));
        i = j + 1;
    }
    if !plain.is_empty() {
        out.push(Piece::Plain(plain));
    }
    out
}

fn line_of(key: &str) -> String {
    with(|s| s.cur.get(key).or_else(|| s.en.get(key)).map(|v| v.to_string()).unwrap_or_else(|| key.to_string()))
}

/// A line from the server in the player's language: its tokens resolved, the rest as it is.
pub fn show(s: &str) -> String {
    if !s.contains(T_START) {
        return s.to_string();
    }
    let mut out = String::new();
    for p in pieces(s) {
        match p {
            Piece::Plain(t) => out.push_str(&t),
            Piece::Token(key, args) => {
                let args: Vec<String> = args.iter().map(|a| show(a)).collect();
                out.push_str(&format_line(&line_of(&key), &args));
            }
        }
    }
    out
}

/// A line from the server as text the player's game translates itself (for the action bar).
pub fn text_of(s: &str) -> Text {
    if !s.contains(T_START) {
        return Text::literal(s);
    }
    let mut parts: Vec<Text> = pieces(s)
        .into_iter()
        .map(|p| match p {
            Piece::Plain(t) => Text::literal(t),
            Piece::Token(key, args) => Text::translate(key, args.iter().map(|a| text_of(a)).collect()),
        })
        .collect();
    if parts.len() == 1 {
        return parts.remove(0);
    }
    parts.into_iter().fold(Text::literal(""), Text::append)
}

/// The key of a server line, when it is one token.
pub fn key_of(s: &str) -> Option<String> {
    match pieces(s).as_slice() {
        [Piece::Token(k, _)] => Some(k.clone()),
        _ => None,
    }
}

/// A flat `"key": "value"` JSON object, as the lang files are.
pub fn parse_lang(src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut strings: Vec<String> = Vec::new();
    while i < b.len() {
        if b[i] != '"' {
            i += 1;
            continue;
        }
        i += 1;
        let mut s = String::new();
        while i < b.len() && b[i] != '"' {
            if b[i] == '\\' && i + 1 < b.len() {
                i += 1;
                match b[i] {
                    'n' => s.push('\n'),
                    't' => s.push('\t'),
                    'r' => s.push('\r'),
                    'b' => s.push('\u{8}'),
                    'f' => s.push('\u{c}'),
                    'u' => {
                        let hex: String = b[i + 1..(i + 5).min(b.len())].iter().collect();
                        let mut code = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
                        i += 4;
                        // A surrogate pair.
                        if (0xD800..0xDC00).contains(&code) && i + 6 < b.len() && b[i + 1] == '\\' && b[i + 2] == 'u' {
                            let lo: String = b[i + 3..i + 7].iter().collect();
                            if let Ok(lo) = u32::from_str_radix(&lo, 16) {
                                code = 0x10000 + ((code - 0xD800) << 10) + (lo.wrapping_sub(0xDC00) & 0x3FF);
                                i += 6;
                            }
                        }
                        s.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                    }
                    c => s.push(c),
                }
            } else {
                s.push(b[i]);
            }
            i += 1;
        }
        i += 1;
        strings.push(s);
        if strings.len() == 2 {
            let v = strings.pop().unwrap_or_default();
            let k = strings.pop().unwrap_or_default();
            out.push((k, v));
        }
    }
    out
}

/// A line of the mod in the player's language: `tr!("rsh.key")` is a `&'static str`,
/// `tr!("rsh.key", a, b)` a `String` with `%s` filled.
macro_rules! tr {
    ($k:literal) => {
        $crate::lang::get($k)
    };
    ($k:literal, $($a:expr),+ $(,)?) => {
        $crate::lang::fmt($k, &[$(::std::string::ToString::to_string(&$a)),+])
    };
}

/// A server line the client translates: `trs!("rsh.key")` is a `&'static str` token,
/// `trs!("rsh.key", a, b)` a `String` token.
macro_rules! trs {
    ($k:literal) => {
        $crate::lang::token0($k)
    };
    ($k:literal, $($a:expr),+ $(,)?) => {
        $crate::lang::token($k, &[$(::std::string::ToString::to_string(&$a)),+])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_the_game() {
        assert_eq!(format_line("%s / %s", &["1".into(), "2".into()]), "1 / 2");
        assert_eq!(format_line("%2$s: %1$s", &["a".into(), "b".into()]), "b: a");
        assert_eq!(format_line("100%% %s", &["x".into()]), "100% x");
    }

    #[test]
    fn english_by_default() {
        assert_eq!(tr!("rsh.inventory"), "Inventory");
        assert!(parse_lang(EN_US).iter().any(|(k, _)| k == "rsh.inventory"));
    }

    #[test]
    fn server_tokens_resolve() {
        let inner = trs!("rsh.waiting_for_machine");
        let t = trs!("rsh.paused", inner);
        assert_eq!(show(&t), "Paused: Waiting for machine");
        assert_eq!(key_of(&t).as_deref(), Some("rsh.paused"));
        assert_eq!(show("plain"), "plain");
        assert_eq!(show(&format!("§7{}", trs!("rsh.no_jobs"))), "§7No jobs");
    }
}
