//! Zerlegt G-Code-Text in Befehle, so streng wie möglich.

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    /// Zeile in der Datei, ab 1
    pub line: usize,
    /// Ganzer Befehl ohne Kommentar
    pub raw: String,
    pub code: Code,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Code {
    Known {
        letter: char,
        num: u32,
        sub: u32,
        /// Bei Textbefehlen (M0, M117, M862.x) leer
        words: Vec<(char, Option<f64>)>,
        text: String,
    },
    /// Konnte nicht gelesen werden
    Malformed,
}

impl Command {
    pub fn is(&self, l: char, n: u32) -> bool {
        matches!(self.code, Code::Known { letter, num, .. } if letter == l && num == n)
    }
    pub fn word(&self, w: char) -> Option<f64> {
        match &self.code {
            Code::Known { words, .. } => words.iter().find(|(c, _)| *c == w).and_then(|(_, v)| *v),
            Code::Malformed => None,
        }
    }
}

pub fn parse(text: &str) -> Vec<Command> {
    text.lines()
        .enumerate()
        .filter_map(|(i, line)| {
            let raw = line.split(';').next().unwrap_or("").trim();
            (!raw.is_empty()).then(|| Command {
                line: i + 1,
                raw: raw.to_string(),
                code: parse_command(raw).unwrap_or(Code::Malformed),
            })
        })
        .collect()
}

fn digits(s: &str) -> (&str, &str) {
    s.split_at(s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()))
}

fn parse_command(raw: &str) -> Option<Code> {
    let mut s = raw;
    // Zeilennummer überspringen, wie es die Firmware auch tut
    if let Some(rest) = s.strip_prefix(['N', 'n']) {
        let (n, rest) = digits(rest.trim_start());
        if n.is_empty() {
            return None;
        }
        s = rest.trim_start();
    }
    let letter = s.chars().next()?.to_ascii_uppercase();
    if !letter.is_ascii_uppercase() {
        return None;
    }
    let (n, mut rest) = digits(s[1..].trim_start());
    let num = n.parse().ok()?;
    let mut sub = 0;
    if let Some(r) = rest.strip_prefix('.') {
        let (n, r) = digits(r);
        sub = n.parse().ok()?;
        rest = r;
    }
    let text = rest.trim().to_string();
    let textual = letter == 'M' && matches!(num, 0 | 1 | 117 | 118 | 862);
    let words = if textual {
        Vec::new()
    } else {
        parse_words(&text)?
    };
    Some(Code::Known {
        letter,
        num,
        sub,
        words,
        text,
    })
}

fn parse_words(mut s: &str) -> Option<Vec<(char, Option<f64>)>> {
    let mut words: Vec<(char, Option<f64>)> = Vec::new();
    while let Some(c) = s.chars().next() {
        let c = c.to_ascii_uppercase();
        // Doppelte Angaben sind mehrdeutig
        if !c.is_ascii_uppercase() || words.iter().any(|(w, _)| *w == c) {
            return None;
        }
        let r = s[1..].trim_start();
        let end = r
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))
            .unwrap_or(r.len());
        let (n, r) = r.split_at(end);
        let value = if n.is_empty() {
            None
        } else {
            Some(n.parse::<f64>().ok()?)
        };
        words.push((c, value));
        s = r.trim_start();
    }
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schreibweisen() {
        for s in ["G28", "g28", "G028", "G 28", "N12 G28 ; x", "G28.0"] {
            assert!(parse(s)[0].is('G', 28), "{s}");
        }
        let c = &parse("g1x10Y-2.5 F600;E5")[0];
        assert_eq!(c.word('X'), Some(10.0));
        assert_eq!(c.word('Y'), Some(-2.5));
        assert_eq!(c.word('E'), None);
        for s in ["G1 X1 X2", "G1 X1.2.3", "{farbe}", "G", "G1 X5*33"] {
            assert_eq!(parse(s)[0].code, Code::Malformed, "{s}");
        }
        assert!(parse("; nur Kommentar\n\n").is_empty());
    }
}
