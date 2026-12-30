//! Só deixa passar HTML inofensivo. Tudo o que vai para a tela passa por aqui.
use crate::dom::{Dom, Id, Tipo};

const SOME: [&str; 22] = [
    "script", "style", "iframe", "object", "embed", "template", "noscript", "form", "button", "textarea", "select", "input", "svg", "math", "link",
    "meta", "title", "base", "frame", "frameset", "applet", "head",
];
const FICA: [&str; 56] = [
    "a", "abbr", "aside", "b", "blockquote", "br", "caption", "center", "cite", "code", "col", "colgroup", "dd", "del", "details", "div", "dl", "dt", "em",
    "figcaption", "figure", "h1", "h2", "h3", "h4", "h5", "h6", "hr", "i", "img", "ins", "kbd", "li", "mark", "nav", "ol", "p", "pre", "q", "s", "samp",
    "small", "span", "strike", "strong", "sub", "summary", "sup", "table", "tbody", "td", "tfoot", "th", "thead", "tr", "u",
];
const FICA2: [&str; 11] = ["ul", "time", "font", "section", "article", "header", "footer", "main", "tt", "var", "wbr"];

fn endereco(v: &str, imagem: bool) -> bool {
    let t: String = v.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>().to_ascii_lowercase();
    match t.find(':') {
        Some(i) if !t[..i].contains(['/', '?', '#']) => matches!(&t[..i], "http" | "https" | "mailto" | "tel") || imagem && t.starts_with("data:image/"),
        _ => true,
    }
}
fn largura(s: &str) -> Option<String> {
    let v = s.split(';').find_map(|p| p.trim().strip_prefix("width:"))?.trim();
    let n = v.trim_end_matches(|c: char| c == '%' || c.is_ascii_alphabetic());
    let u = &v[n.len()..];
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit() || b == b'.') && (u == "px" || u == "%")).then(|| format!("width:{n}{u}"))
}
pub fn limpa_dom(d: &mut Dom, raiz: Id) {
    for n in d.dentro(raiz).collect::<Vec<_>>() {
        let tag = d.tag(n).to_string();
        if tag.is_empty() {
            if matches!(d.nos[n].tipo, Tipo::Outro) { d.solta(n) }
            continue;
        }
        if SOME.contains(&tag.as_str()) {
            d.solta(n);
            continue;
        }
        if !FICA.contains(&tag.as_str()) && !FICA2.contains(&tag.as_str()) {
            d.desfaz(n);
            continue;
        }
        if let Tipo::El(e) = &mut d.nos[n].tipo {
            e.attrs.retain_mut(|(k, v)| match &**k {
                "class" | "alt" | "title" | "colspan" | "rowspan" | "start" | "datetime" | "lang" | "dir" | "target" | "rel" | "open" => true,
                "href" => endereco(v, false),
                "src" => tag == "img" && endereco(v, true),
                "style" => largura(v).map(|l| *v = l).is_some(),
                k => k.starts_with("data-") && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
            });
        }
    }
}
pub fn limpa(html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    let mut d = Dom::ler(&format!("<body>{html}"));
    let b = d.corpo();
    limpa_dom(&mut d, b);
    d.html_de_dentro(b)
}

#[cfg(test)]
mod testes {
    use super::limpa;
    #[test]
    fn perigos() {
        assert_eq!(limpa("<p onclick=\"x()\">a<script>b</script></p>"), "<p>a</p>");
        assert_eq!(limpa("<a href=\"java\tscript:alert(1)\">x</a>"), "<a>x</a>");
        assert_eq!(limpa("<img src=x onerror=alert(1)>"), "<img src=\"x\">");
        assert_eq!(limpa("<svg><a xlink:href=\"javascript:1\">k</a></svg>z"), "z");
        assert_eq!(limpa("<custom><b>oi</b></custom>"), "<b>oi</b>");
        assert_eq!(limpa("<table style=\"width:50%;position:fixed\"></table>"), "<table style=\"width:50%\"></table>");
        assert_eq!(limpa("<img src=\"data:text/html,x\">"), "<img>");
        assert_eq!(limpa("<pre>\n\na</pre>"), "<pre>\n\na</pre>");
        assert!(!limpa("<math><mtext><table><mglyph><style><img src onerror=alert(1)>").contains("onerror"));
    }
}
