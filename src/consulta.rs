//! 2.3.0: Refined Storage 2's Grid search language.
//!
//! As in RS 2 (`GridQueryParser`): plain words search the name (and here the id too), and
//! - `&&` (AND), `||` (OR), `!` (NOT) and parentheses combine terms; terms side by side are
//!   joined with AND, as RS 2's parser does;
//! - `@` searches the mod (`@minecraft`), `#` a tag (`#logs`, `#c:ingots`), `$` the tooltip
//!   (`$sharpness`);
//! - `>`, `>=`, `<`, `<=` and `=` compare the amount (`>64`, `<=1k`).
//! Quoted text ("iron ingot") is one word with its spaces.
//!
//! An expression that does not parse (a lone `(`, `&&` at the end...) falls back to the plain
//! text search of the whole box, so typing never empties the grid halfway through a query.

/// A comparison of the amount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmp {
    Mayor,
    MayorIgual,
    Menor,
    MenorIgual,
    Igual,
}

/// A parsed query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nodo {
    /// Name or id contains (lowercase).
    Palabra(String),
    /// `@`: mod id contains.
    Modulo(String),
    /// `#`: in the tag.
    Etiqueta(String),
    /// `$`: the tooltip contains.
    Descripcion(String),
    Cantidad(Cmp, u64),
    Y(Box<Nodo>, Box<Nodo>),
    O(Box<Nodo>, Box<Nodo>),
    No(Box<Nodo>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Palabra(String),
    Y,
    O,
    No,
    Abre,
    Cierra,
    Prefijo(char),
    Cmp(Cmp),
}

fn lex(s: &str) -> Option<Vec<Tok>> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < c.len() {
        let ch = c[i];
        let next = c.get(i + 1).copied();
        match ch {
            ' ' | '\t' => i += 1,
            '&' => {
                i += if next == Some('&') { 2 } else { 1 };
                out.push(Tok::Y);
            }
            '|' => {
                i += if next == Some('|') { 2 } else { 1 };
                out.push(Tok::O);
            }
            '!' => {
                i += 1;
                out.push(Tok::No);
            }
            '(' => {
                i += 1;
                out.push(Tok::Abre);
            }
            ')' => {
                i += 1;
                out.push(Tok::Cierra);
            }
            '@' | '#' | '$' => {
                i += 1;
                out.push(Tok::Prefijo(ch));
            }
            '>' | '<' | '=' => {
                let eq = next == Some('=');
                let cmp = match (ch, eq) {
                    ('>', true) => Cmp::MayorIgual,
                    ('>', false) => Cmp::Mayor,
                    ('<', true) => Cmp::MenorIgual,
                    ('<', false) => Cmp::Menor,
                    _ => Cmp::Igual,
                };
                i += if eq || (ch == '=' && next == Some('=')) { 2 } else { 1 };
                out.push(Tok::Cmp(cmp));
            }
            '"' => {
                let start = i + 1;
                let end = (start..c.len()).find(|&j| c[j] == '"')?;
                out.push(Tok::Palabra(c[start..end].iter().collect()));
                i = end + 1;
            }
            _ => {
                let start = i;
                while i < c.len() && !" \t&|!()<>=\"".contains(c[i]) {
                    i += 1;
                }
                out.push(Tok::Palabra(c[start..i].iter().collect()));
            }
        }
    }
    Some(out)
}

/// `64`, `1k`, `2.5k`, `3m` as an amount.
fn amount(w: &str) -> Option<u64> {
    let w = w.trim().to_lowercase();
    let (num, mul) = match w.chars().last()? {
        'k' => (&w[..w.len() - 1], 1_000f64),
        'm' => (&w[..w.len() - 1], 1_000_000f64),
        'b' | 'g' => (&w[..w.len() - 1], 1_000_000_000f64),
        _ => (w.as_str(), 1f64),
    };
    let n: f64 = num.parse().ok()?;
    (n.is_finite() && n >= 0.0).then(|| (n * mul).round() as u64)
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }
    fn bump(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.at).cloned();
        self.at += 1;
        t
    }
    fn or(&mut self) -> Option<Nodo> {
        let mut left = self.and()?;
        while self.peek() == Some(&Tok::O) {
            self.bump();
            let right = self.and()?;
            left = Nodo::O(Box::new(left), Box::new(right));
        }
        Some(left)
    }
    fn and(&mut self) -> Option<Nodo> {
        let mut left = self.unary()?;
        loop {
            match self.peek() {
                Some(Tok::Y) => {
                    self.bump();
                }
                // Terms side by side: an implicit AND.
                Some(Tok::Palabra(_) | Tok::No | Tok::Abre | Tok::Prefijo(_) | Tok::Cmp(_)) => {}
                _ => break,
            }
            let right = self.unary()?;
            left = Nodo::Y(Box::new(left), Box::new(right));
        }
        Some(left)
    }
    fn unary(&mut self) -> Option<Nodo> {
        match self.bump()? {
            Tok::No => Some(Nodo::No(Box::new(self.unary()?))),
            Tok::Abre => {
                let n = self.or()?;
                (self.bump()? == Tok::Cierra).then_some(n)
            }
            Tok::Prefijo(p) => {
                let Tok::Palabra(w) = self.bump()? else { return None };
                let w = w.to_lowercase();
                if w.is_empty() {
                    return None;
                }
                Some(match p {
                    '@' => Nodo::Modulo(w),
                    '#' => Nodo::Etiqueta(w),
                    _ => Nodo::Descripcion(w),
                })
            }
            Tok::Cmp(c) => {
                let Tok::Palabra(w) = self.bump()? else { return None };
                Some(Nodo::Cantidad(c, amount(&w)?))
            }
            Tok::Palabra(w) => Some(Nodo::Palabra(w.to_lowercase())),
            _ => None,
        }
    }
}

/// The query in the search box: None for an empty box; for text that does not parse, a plain
/// search of the whole text.
pub fn parse(q: &str) -> Option<Nodo> {
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    let plain = || Some(Nodo::Palabra(q.to_lowercase()));
    let Some(toks) = lex(q) else { return plain() };
    if toks.is_empty() {
        return None;
    }
    let mut p = Parser { toks, at: 0 };
    match p.or() {
        Some(n) if p.at == p.toks.len() => Some(n),
        _ => plain(),
    }
}

/// Whether the text parses as a query (the search box writes it red otherwise, as RS 2).
pub fn valid(q: &str) -> bool {
    let q = q.trim();
    if q.is_empty() {
        return true;
    }
    let Some(toks) = lex(q) else { return false };
    let mut p = Parser { toks, at: 0 };
    p.or().is_some() && p.at == p.toks.len()
}

/// What a row answers to a query: its plain facts and, through the caller's caches, its tags
/// and tooltip.
pub trait Hechos {
    fn nombre(&self) -> &str;
    fn id(&self) -> &str;
    fn cantidad(&self) -> u64;
    /// Whether it is in the tag `t` (as typed, lowercase); false while unknown.
    fn etiqueta(&self, t: &str) -> bool;
    /// Whether its tooltip (plain lowercase text) contains `t`; false while unknown.
    fn descripcion(&self, t: &str) -> bool;
}

pub fn matches(n: &Nodo, h: &dyn Hechos) -> bool {
    match n {
        Nodo::Palabra(w) => h.nombre().to_lowercase().contains(w.as_str()) || h.id().contains(w.as_str()),
        Nodo::Modulo(m) => h.id().split(':').next().unwrap_or("minecraft").contains(m.as_str()),
        Nodo::Etiqueta(t) => h.etiqueta(t),
        Nodo::Descripcion(t) => h.descripcion(t),
        Nodo::Cantidad(c, v) => {
            let n = h.cantidad();
            match c {
                Cmp::Mayor => n > *v,
                Cmp::MayorIgual => n >= *v,
                Cmp::Menor => n < *v,
                Cmp::MenorIgual => n <= *v,
                Cmp::Igual => n == *v,
            }
        }
        Nodo::Y(a, b) => matches(a, h) && matches(b, h),
        Nodo::O(a, b) => matches(a, h) || matches(b, h),
        Nodo::No(a) => !matches(a, h),
    }
}

/// The tags (`#`) a query asks about.
pub fn tags(n: &Nodo, out: &mut Vec<String>) {
    match n {
        Nodo::Etiqueta(t) => {
            if !out.contains(t) {
                out.push(t.clone());
            }
        }
        Nodo::Y(a, b) | Nodo::O(a, b) => {
            tags(a, out);
            tags(b, out);
        }
        Nodo::No(a) => tags(a, out),
        _ => {}
    }
}

/// Whether a query reads tooltips (`$`).
pub fn wants_tooltips(n: &Nodo) -> bool {
    match n {
        Nodo::Descripcion(_) => true,
        Nodo::Y(a, b) | Nodo::O(a, b) => wants_tooltips(a) || wants_tooltips(b),
        Nodo::No(a) => wants_tooltips(a),
        _ => false,
    }
}

/// The full tag names a typed tag may mean: `c:ingots` as is; `ingots` in the common (`c:`) and
/// vanilla (`minecraft:`) namespaces. 2.3.1: alongside [`partial_tag_hit`], which reads the tags
/// the SDK lists for an entry (this stays for a tag the listing does not give).
pub fn tag_names(t: &str) -> Vec<String> {
    let t = t.trim_start_matches('#');
    if t.contains(':') { vec![t.to_string()] } else { vec![format!("c:{t}"), format!("minecraft:{t}")] }
}

/// 2.3.1: RS 2's partial tag match: whether any of `names` (full tag names, lowercase) holds
/// the typed tag `t` (`ingot` in `c:ingots/iron`; `c:ingots` in `c:ingots/iron`).
pub fn partial_tag_hit(names: &[String], t: &str) -> bool {
    let t = t.trim_start_matches('#');
    !t.is_empty() && names.iter().any(|n| n.contains(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct R(&'static str, &'static str, u64, &'static [&'static str], Option<&'static str>);
    impl Hechos for R {
        fn nombre(&self) -> &str {
            self.0
        }
        fn id(&self) -> &str {
            self.1
        }
        fn cantidad(&self) -> u64 {
            self.2
        }
        fn etiqueta(&self, t: &str) -> bool {
            self.3.contains(&t)
        }
        fn descripcion(&self, t: &str) -> bool {
            self.4.is_some_and(|d| d.contains(t))
        }
    }

    fn hit(q: &str, r: &R) -> bool {
        parse(q).is_none_or(|n| matches(&n, r))
    }

    #[test]
    fn grid_query_language() {
        let iron = R("Iron Ingot", "minecraft:iron_ingot", 128, &["ingots"], Some("iron ingot\nminecraft"));
        let disk = R("1k Storage Disk", "refined_storage_horizon:disco_1k", 3, &[], Some("stored: 0"));
        assert!(hit("", &iron));
        assert!(hit("iron", &iron) && !hit("iron", &disk));
        assert!(hit("@minecraft", &iron) && !hit("@minecraft", &disk));
        assert!(hit("@refined", &disk));
        assert!(hit("#ingots", &iron) && !hit("#ingots", &disk));
        assert!(hit("$stored", &disk) && !hit("$stored", &iron));
        assert!(hit(">64", &iron) && !hit(">64", &disk));
        assert!(hit("<=3", &disk) && hit("=3", &disk) && !hit(">=4", &disk));
        assert!(hit(">=1k", &R("x", "a:x", 1000, &[], None)));
        assert!(hit("iron || disk", &iron) && hit("iron || disk", &disk));
        assert!(hit("iron && @minecraft", &iron) && !hit("iron && @refined", &iron));
        assert!(hit("iron ingot", &iron), "side by side is AND");
        assert!(hit("!iron", &disk) && !hit("!iron", &iron));
        assert!(hit("(iron || disk) && >100", &iron) && !hit("(iron || disk) && >100", &disk));
        assert!(hit("\"iron ingot\"", &iron));
        // Half-typed queries fall back to a plain search instead of failing.
        assert!(!valid("iron &&"));
        assert!(!valid("(iron"));
        assert!(valid("iron && (disk || !gold)"));
        assert_eq!(parse("(iron"), Some(Nodo::Palabra("(iron".into())));
    }

    #[test]
    fn partial_tags() {
        let names = vec!["c:ingots".to_string(), "c:ingots/iron".to_string(), "minecraft:beacon_payment_items".to_string()];
        assert!(partial_tag_hit(&names, "ingot"));
        assert!(partial_tag_hit(&names, "#c:ingots/ir"));
        assert!(partial_tag_hit(&names, "beacon"));
        assert!(!partial_tag_hit(&names, "logs"));
        assert!(!partial_tag_hit(&names, ""));
    }

    #[test]
    fn tag_names_take_common_namespaces() {
        assert_eq!(tag_names("ingots"), vec!["c:ingots".to_string(), "minecraft:ingots".to_string()]);
        assert_eq!(tag_names("minecraft:logs"), vec!["minecraft:logs".to_string()]);
        let mut t = Vec::new();
        tags(&parse("#logs || !#planks").unwrap(), &mut t);
        assert_eq!(t, vec!["logs".to_string(), "planks".to_string()]);
        assert!(wants_tooltips(&parse("a && $b").unwrap()));
    }
}
