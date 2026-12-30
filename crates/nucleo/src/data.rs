//! Datas e números escritos por pessoas.
use crate::texto::apara;
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Momento {
    pub ano: i64,
    pub mes: u32,
    pub dia: u32,
    pub hora: u32,
    pub min: u32,
}
pub const MESES: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];

/// Dias desde 1970-01-01 (calendário gregoriano).
pub fn dias(ano: i64, mes: u32, dia: i64) -> i64 {
    let y = if mes <= 2 { ano - 1 } else { ano };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((mes as i64 + 9) % 12) + 2) / 5 + dia - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
pub fn de_dias(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, (doy - (153 * mp + 2) / 5 + 1) as u32)
}
impl Momento {
    pub fn novo(ano: i64, mes: u32, dia: u32, hora: u32, min: u32) -> Self {
        let extra = (hora / 24) as i64;
        let (a, m, d) = de_dias(dias(ano, mes, dia as i64) + extra);
        Self { ano: a, mes: m, dia: d, hora: hora % 24, min }
    }
    pub fn iso(&self, com_hora: bool) -> String {
        let d = format!("{:04}-{:02}-{:02}", self.ano, self.mes, self.dia);
        if com_hora { format!("{d}T{:02}:{:02}", self.hora, self.min) } else { d }
    }
    pub fn ler(s: &str) -> Option<Self> {
        let (d, h) = s.split_once('T').unwrap_or((s, "0:0"));
        let mut p = d.split('-');
        let (a, m, k) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
        let mut q = h.split(':');
        if !(1..=12).contains(&m) {
            return None;
        }
        Some(Self::novo(a, m, k, q.next()?.parse().ok()?, q.next().unwrap_or("0").parse().ok()?))
    }
    pub fn dias(&self) -> i64 {
        dias(self.ano, self.mes, self.dia as i64)
    }
    pub fn minutos(&self) -> i64 {
        self.dias() * 1440 + (self.hora * 60 + self.min) as i64
    }
}
/// "2024-01-04T23:15" → "4 de jan. de 2024 23:15".
pub fn legivel(iso: &str) -> String {
    let Some(m) = Momento::ler(iso) else { return iso.into() };
    let abrev: String = MESES[m.mes as usize - 1].chars().take(3).collect();
    let d = format!("{} de {abrev}. de {}", m.dia, m.ano);
    if iso.contains('T') { format!("{d} {:02}:{:02}", m.hora, m.min) } else { d }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Periodo {
    pub a: String,
    pub b: Option<String>,
}
static RE_MDA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([A-Za-zç]{3,9})\.? ([0-9]{1,2}), ([0-9]{4})(.*)$").unwrap());
static RE_DMA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^([0-9]{1,2}) de ([a-zç]{3,9})\.? de ([0-9]{4})(.*)$").unwrap());
static RE_ISO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]{4})[-/]([0-9]{1,2})[-/]([0-9]{1,2})(.*)$").unwrap());
static RE_BAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^([0-9]{1,2})/([0-9]{1,2})/([0-9]{4})(.*)$").unwrap());
static RE_HORA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^[ T,]*(?:às )?([0-9]{1,2}):([0-9]{2})(?::[0-9][0-9])?\s*([AP]M)?").unwrap());

fn mes_de(s: &str) -> Option<u32> {
    let s = s.to_lowercase();
    ["jan", "feb|fev", "mar", "apr|abr", "may|mai", "jun", "jul", "aug|ago", "sep|set", "oct|out", "nov", "dec|dez"]
        .iter()
        .position(|m| m.split('|').any(|p| s.starts_with(p)))
        .map(|i| i as u32 + 1)
}
fn uma(t: &str) -> Option<String> {
    let t = apara(t);
    let t = t.strip_prefix('@').unwrap_or(t);
    if !t.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let n = |s: &str| s.parse::<i64>().unwrap_or(0);
    let (a, m, d, resto) = if let Some(c) = RE_MDA.captures(t) {
        (n(&c[3]), mes_de(&c[1])?, n(&c[2]), c.get(4)?.as_str())
    } else if let Some(c) = RE_DMA.captures(t) {
        (n(&c[3]), mes_de(&c[2])?, n(&c[1]), c.get(4)?.as_str())
    } else if let Some(c) = RE_ISO.captures(t) {
        (n(&c[1]), n(&c[2]) as u32, n(&c[3]), c.get(4)?.as_str())
    } else if let Some(c) = RE_BAR.captures(t) {
        let us = n(&c[2]) > 12;
        let (d, m) = if us { (n(&c[2]), n(&c[1])) } else { (n(&c[1]), n(&c[2])) };
        (n(&c[3]), m as u32, d, c.get(4)?.as_str())
    } else {
        return None;
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let h = RE_HORA.captures(resto);
    if h.is_none() && !apara(resto).is_empty() && !resto.trim_start().starts_with('(') {
        return None;
    }
    let (mut hh, mut mm) = (0, 0);
    if let Some(h) = &h {
        hh = n(&h[1]) as u32;
        mm = n(&h[2]) as u32;
        if let Some(p) = h.get(3) {
            hh = hh % 12 + if p.as_str().to_ascii_lowercase().starts_with('p') { 12 } else { 0 };
        }
    }
    Some(Momento::novo(a, m, d as u32, hh, mm.min(59)).iso(h.is_some()))
}
pub fn ler_data(s: &str) -> Option<Periodo> {
    let mut p = s.split('→');
    let a = uma(p.next()?)?;
    Some(Periodo { a, b: p.next().and_then(uma) })
}

static RE_NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[-+]?\s*(?:R\$|US\$|[$€£¥])?\s*-?[0-9][0-9.,\s]*%?$").unwrap());
static RE_MIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-?[0-9]{1,3}(,[0-9]{3})+$").unwrap());
pub fn ler_num(s: &str) -> Option<f64> {
    if !RE_NUM.is_match(s) {
        return None;
    }
    let mut t: String = s.chars().filter(|c| c.is_ascii_digit() || ".,-".contains(*c)).collect();
    t = match (t.rfind(','), t.rfind('.')) {
        (Some(c), Some(p)) if c > p => t.replace('.', "").replacen(',', ".", 1),
        (Some(_), Some(_)) => t.replace(',', ""),
        (Some(_), None) if RE_MIL.is_match(&t) => t.replace(',', ""),
        (Some(_), None) => t.replacen(',', ".", 1),
        _ => t,
    };
    // Lê o maior começo que seja um número, como o parseFloat.
    let mut fim = 0;
    let mut ponto = false;
    for (i, c) in t.char_indices() {
        match c {
            '-' if i == 0 => {}
            '.' if !ponto => ponto = true,
            c if c.is_ascii_digit() => fim = i + 1,
            _ => break,
        }
    }
    t[..fim].parse().ok()
}

#[cfg(test)]
mod testes {
    use super::*;
    fn d(s: &str) -> Option<(String, Option<String>)> {
        ler_data(s).map(|p| (p.a, p.b))
    }
    #[test]
    fn datas() {
        assert_eq!(d("January 4, 2023 11:15 PM"), Some(("2023-01-04T23:15".into(), None)));
        assert_eq!(d("@4 de março de 2024"), Some(("2024-03-04".into(), None)));
        assert_eq!(d("2024/02/31"), Some(("2024-03-02".into(), None)));
        assert_eq!(d("Mar 1, 2024 → Mar 3, 2024"), Some(("2024-03-01".into(), Some("2024-03-03".into()))));
        assert_eq!(d("13/12/2024 12:05 AM"), Some(("2024-12-13T00:05".into(), None)));
        assert_eq!(d("12/13/2024"), Some(("2024-12-13".into(), None)));
        assert_eq!(d("May 5, 2020 (GMT-3)"), Some(("2020-05-05".into(), None)));
        assert_eq!(d("May 5, 2020 em casa"), None);
        assert_eq!(d("texto 3"), None);
        assert_eq!(legivel("2023-01-04T23:15"), "4 de jan. de 2023 23:15");
        for z in [-1000, 0, 11016, 19782, 40000] {
            let (a, m, k) = de_dias(z);
            assert_eq!(dias(a, m, k as i64), z);
        }
    }
    #[test]
    fn numeros() {
        assert_eq!(ler_num("R$ 1.234,50"), Some(1234.5));
        assert_eq!(ler_num("$1,234.5"), Some(1234.5));
        assert_eq!(ler_num("12,345"), Some(12345.0));
        assert_eq!(ler_num("3,5"), Some(3.5));
        assert_eq!(ler_num("45%"), Some(45.0));
        assert_eq!(ler_num("1.2.3"), Some(1.2));
        assert_eq!(ler_num("abc"), None);
    }
}
