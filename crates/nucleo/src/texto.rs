//! Funções de texto usadas pela importação e pela tela.
use regex::Regex;
use std::{borrow::Cow, cmp::Ordering, sync::LazyLock};
use unicode_normalization::UnicodeNormalization;

pub const CORES: [(&str, &str); 9] = [
    ("gray", "Cinza"), ("brown", "Marrom"), ("orange", "Laranja"), ("yellow", "Amarelo"), ("green", "Verde"),
    ("blue", "Azul"), ("purple", "Roxo"), ("pink", "Rosa"), ("red", "Vermelho"),
];

macro_rules! re {
    ($nome:ident, $padrao:expr) => {
        pub static $nome: LazyLock<Regex> = LazyLock::new(|| Regex::new($padrao).unwrap());
    };
}
/// `[título](endereço)`: um link dentro de um texto de célula.
pub const LINKTX: &str = r"\[((?:[^\[\]\n]|\[[^\[\]\n]*\])+)\]\((https?:[^\s()]+|mailto:[^\s()]+|tel:[^\s()]+|#[a-z0-9]{6,40}|/arquivo/[a-z0-9.]+)\)";
re!(RE_LINK, LINKTX);
re!(RE_PALAVRA, r"[\p{L}\p{N}]+");
re!(RE_ESQUEMA, r"(?i)^(https?://|mailto:|tel:)(www\.)?");
re!(RE_PRONTO, r"(?i)^(done|conclu|complet|feito|finaliz)");
re!(RE_A_FAZER, r"(?i)^(not started|não inici|a fazer|to.?do|backlog)");
re!(RE_FAZENDO, r"(?i)^(in progress|em andamento|fazendo|doing)");

/// Remove acentos e caixa, para comparar textos.
pub fn fold(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    s.nfd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect::<String>().to_lowercase()
}
pub fn nfc(s: &str) -> Cow<'_, str> {
    if unicode_normalization::is_nfc(s) { Cow::Borrowed(s) } else { Cow::Owned(s.nfc().collect()) }
}
/// `trim` com as mesmas regras do JavaScript (inclui a marca BOM).
pub fn apara(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}
pub fn um_espaco(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
pub fn sem_espaco(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}
pub fn base(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}
pub fn dir_de(p: &str) -> &str {
    p.rfind('/').map_or("", |i| &p[..i])
}
pub fn ext(p: &str) -> String {
    let b = base(p);
    match b.rfind('.') {
        Some(i) if i + 1 < b.len() => b[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}
pub fn mime(e: &str) -> &'static str {
    match e {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "mp4" | "mov" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "pdf" => "application/pdf",
        _ => "",
    }
}
/// Arquivos que dá para ler como texto.
pub fn e_legivel(e: &str) -> bool {
    matches!(e, "txt" | "json" | "log" | "csv" | "md" | "yml" | "yaml" | "js" | "ts" | "py" | "css" | "xml" | "html")
}
/// Documentos que podem ser entregues a outro programa. Nada que possa ser executado entra aqui.
pub fn abre_fora(f: &str) -> bool {
    matches!(tipo_de(f), "image" | "video" | "audio")
        || matches!(ext(f).as_str(), "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp" | "rtf" | "epub" | "txt" | "md" | "csv")
}
/// `image`, `video`, `audio`, `application` ou vazio.
pub fn tipo_de(p: &str) -> &'static str {
    mime(&ext(p)).split('/').next().unwrap_or("")
}
pub fn tamanho(n: f64) -> String {
    if n < 1e3 {
        format!("{n} B")
    } else if n < 1e6 {
        format!("{} KB", (n / 1e3).round())
    } else {
        let s = format!("{:.1}", n / 1e6).replace('.', ",");
        format!("{} MB", s.strip_suffix(",0").unwrap_or(&s))
    }
}
/// Extensão segura para o nome interno de um anexo.
pub fn ext_limpa(p: &str) -> String {
    ext(p).chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).take(10).collect()
}
pub fn url_segura(u: &str) -> Option<String> {
    let b = u.get(..8.min(u.len())).unwrap_or("").to_ascii_lowercase();
    if ["http:", "https:", "mailto:", "tel:"].iter().any(|p| b.starts_with(p)) {
        Some(u.into())
    } else if u.starts_with("//") {
        Some(format!("https:{u}"))
    } else {
        None
    }
}
pub fn e_http(s: &str) -> bool {
    (s.starts_with("http://") || s.starts_with("https://")) && !s.ends_with("//") && !s.contains(char::is_whitespace)
}
pub fn sem_link(s: &str) -> Cow<'_, str> {
    if s.contains("](") { RE_LINK.replace_all(s, "$1") } else { Cow::Borrowed(s) }
}
pub fn so_url(s: &str) -> String {
    let t = RE_ESQUEMA.replace(apara(s), "");
    t.strip_suffix('/').unwrap_or(&t).to_string()
}
pub fn cor_de(k: &str) -> &'static str {
    let k = match k {
        "default" | "translucentGray" | "lightGray" => "gray",
        "uiBlue" => "blue",
        "teal" => "green",
        k => k,
    };
    CORES.iter().find(|c| c.0 == k).map_or("gray", |c| c.0)
}
pub fn cor_auto(t: &str) -> &'static str {
    if RE_PRONTO.is_match(t) {
        return "green";
    }
    if RE_A_FAZER.is_match(t) {
        return "gray";
    }
    if RE_FAZENDO.is_match(t) {
        return "blue";
    }
    // A soma acompanha a versão anterior, para as cores continuarem as mesmas.
    let h = t.chars().fold(7u32, |h, c| ((h as f64 * 31.0 + c as u32 as f64) % 4294967296.0) as u32);
    CORES[h as usize % CORES.len()].0
}
pub fn palavras(s: &str) -> Vec<String> {
    let s = nfc(s).to_lowercase();
    RE_PALAVRA.find_iter(&s).map(|m| m.as_str().to_string()).collect()
}
pub fn decodifica(s: &str) -> String {
    let b = s.as_bytes();
    if !b.contains(&b'%') {
        return s.into();
    }
    let (mut o, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'%' {
            match b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(v) => {
                    o.push(v);
                    i += 3;
                    continue;
                }
                None => return s.into(),
            }
        }
        o.push(b[i]);
        i += 1;
    }
    String::from_utf8(o).unwrap_or_else(|_| s.into())
}
pub fn codifica(s: &str) -> String {
    let mut o = String::new();
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { o.push(b as char) } else { o.push_str(&format!("%{b:02X}")) }
    }
    o
}
pub fn novo_id() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("sem fonte de números aleatórios");
    b.iter().map(|x| format!("{x:02x}")).collect()
}
pub fn id_curto() -> String {
    novo_id()[..8].into()
}
/// Identificador de página: 6 a 40 letras minúsculas ou dígitos.
pub fn id_valido(s: &str) -> bool {
    (6..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}
/// Os 32 dígitos que o Notion põe no fim dos nomes, e onde eles começam.
pub fn hash_final(s: &str) -> Option<(usize, String)> {
    let i = s.len().checked_sub(32)?;
    let h = s.get(i..)?;
    h.bytes().all(|b| b.is_ascii_hexdigit()).then(|| (i, h.to_ascii_lowercase()))
}
pub fn sem_hash(s: &str) -> &str {
    match hash_final(s) {
        Some((i, _)) if i > 0 && s.as_bytes()[i - 1] == b' ' => &s[..i - 1],
        _ => s,
    }
}
/// Emoji com que o texto começa, junto com modificadores e sequências.
pub fn emoji_inicial(s: &str) -> Option<usize> {
    let mut fim = 0;
    let mut junta = true;
    let mut bandeira = 0;
    for (i, c) in s.char_indices() {
        let u = c as u32;
        let regional = (0x1F1E6..=0x1F1FF).contains(&u);
        let extra = matches!(u, 0xFE0F | 0x20E3 | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F);
        if c == '\u{200d}' && fim > 0 {
            junta = true;
        } else if extra && fim > 0 {
        } else if regional && (junta || bandeira == 1) {
            bandeira += 1;
            junta = false;
        } else if e_emoji(c) && junta {
            junta = false;
        } else {
            break;
        }
        fim = i + c.len_utf8();
    }
    (fim > 0).then_some(fim)
}
pub fn e_emoji(c: char) -> bool {
    matches!(c as u32, 0xA9 | 0xAE | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x2194..=0x21AA | 0x231A..=0x23FF | 0x24C2 | 0x25AA..=0x25FE
        | 0x2600..=0x27BF | 0x2934 | 0x2935 | 0x2B05..=0x2B55 | 0x3030 | 0x303D | 0x3297 | 0x3299 | 0x1F000..=0x1F1E5 | 0x1F200..=0x1FAFF)
}
/// Ordem alfabética sem diferenciar acentos e tratando números como números.
pub fn compara(a: &str, b: &str) -> Ordering {
    fn classe(c: char) -> u8 {
        if c.is_whitespace() { 0 } else if c.is_ascii_punctuation() { 1 } else if c.is_numeric() { 3 } else if c.is_alphabetic() { 4 } else { 2 }
    }
    let (x, y) = (fold(a), fold(b));
    let (mut p, mut q) = (x.chars().peekable(), y.chars().peekable());
    loop {
        match (p.peek().copied(), q.peek().copied()) {
            (None, None) => return a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| b.cmp(a)),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let num = |i: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = i.next_if(|c| c.is_ascii_digit()) {
                        if !(s.is_empty() && c == '0') { s.push(c) }
                    }
                    s
                };
                let (m, n) = (num(&mut p), num(&mut q));
                let o = m.len().cmp(&n.len()).then_with(|| m.cmp(&n));
                if o.is_ne() {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = classe(c).cmp(&classe(d)).then(c.cmp(&d));
                if o.is_ne() {
                    return o;
                }
                p.next();
                q.next();
            }
        }
    }
}
pub fn milhar(n: usize) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { o.push('.') }
        o.push(c);
    }
    o
}
/// "1 item" ou "3 itens".
pub fn quantos(n: usize, um: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { um } else { varios })
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn basicos() {
        assert_eq!(fold("Não Início"), "nao inicio");
        assert_eq!(tamanho(1500000.0), "1,5 MB");
        assert_eq!(tamanho(2000000.0), "2 MB");
        assert_eq!(sem_hash("Página 0123456789abcdef0123456789abcdef"), "Página");
        assert_eq!(decodifica("a%20b%C3%A7"), "a bç");
        assert_eq!(decodifica("100%"), "100%");
        assert_eq!(sem_link("veja [um [x]](https://a.b) e"), "veja um [x] e");
        assert_eq!(compara("item 2", "Item 10"), Ordering::Less);
        assert_eq!(compara("água", "bola"), Ordering::Less);
        assert_eq!(emoji_inicial("👨‍👩‍👧 x").map(|i| &"👨‍👩‍👧 x"[..i]), Some("👨‍👩‍👧"));
        assert_eq!(emoji_inicial("💡💡"), Some(4));
        assert_eq!(emoji_inicial("a"), None);
        assert!(url_segura("javascript:alert(1)").is_none());
        assert!(url_segura("é").is_none());
        assert_eq!(milhar(1234567), "1.234.567");
    }
}
