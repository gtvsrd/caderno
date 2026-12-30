//! Exportação em Markdown e CSV, no mesmo formato que o Notion usa.
use crate::{
    dom::{Dom, Id},
    limpeza::limpa,
    modelo::*,
    texto::*,
    valor::*,
};
use serde_json::Value;
use std::{collections::HashMap, rc::Rc};

pub trait Caderno {
    fn pagina(&self, id: &str) -> Option<Rc<Pagina>>;
    fn filhos(&self, id: &str) -> Vec<Rc<Pagina>>;
}
#[derive(Default, Debug)]
pub struct Saida {
    pub textos: Vec<(String, String)>,
    /// Caminho dentro do .zip e arquivo guardado.
    pub anexos: Vec<(String, String)>,
}
pub fn limpa_nome(s: &str) -> String {
    let t: String = s.chars().map(|c| if "/\\:*?\"<>|#%".contains(c) || c < ' ' { ' ' } else { c }).collect();
    let mut n = 0;
    let t: String = um_espaco(&t).chars().take_while(|c| {
        n += c.len_utf16();
        n <= 50
    }).collect();
    let t = t.trim();
    if t.is_empty() { "Sem título".into() } else { t.into() }
}
struct Onde<'a> {
    c: &'a dyn Caderno,
    cam: &'a HashMap<String, String>,
    dir: &'a str,
    pasta: &'a str,
    anexos: &'a mut Vec<(String, String)>,
}
fn relativo(de: &str, para: &str) -> String {
    let a: Vec<&str> = if de.is_empty() { vec![] } else { de.split('/').collect() };
    let b: Vec<&str> = para.split('/').collect();
    let mut i = 0;
    while i < a.len() && b.len() - i > 1 && a[i] == b[i] { i += 1 }
    let p: Vec<String> = a[i..].iter().map(|_| "..".to_string()).chain(b[i..].iter().map(|s| codifica(s))).collect();
    p.join("/")
}
impl Onde<'_> {
    fn nome(&self, id: &str) -> String {
        self.c.pagina(id).map_or("Sem título".into(), |p| p.nome().into())
    }
    fn pag(&self, id: &str) -> String {
        self.cam.get(id).map_or_else(|| format!("https://www.notion.so/{id}"), |c| relativo(self.dir, c))
    }
    fn arq(&mut self, f: &str, n: &str) -> String {
        let pre = format!("{}/", self.pasta);
        if let Some(k) = self.anexos.iter().find(|x| x.1 == f && x.0.starts_with(&pre)) {
            return relativo(self.dir, &k.0);
        }
        let n = if n.is_empty() { f } else { n };
        let tronco = match n.rfind('.') {
            Some(i) if n[i + 1..].chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && i + 1 < n.len() => &n[..i],
            _ => n,
        };
        let (b, e) = (limpa_nome(tronco), ext(f));
        let e = if e.is_empty() { e } else { format!(".{e}") };
        let mut i = 0;
        let k = loop {
            let k = if i == 0 { format!("{pre}{b}{e}") } else { format!("{pre}{b} {i}{e}") };
            if !self.anexos.iter().any(|x| x.0.to_lowercase() == k.to_lowercase()) {
                break k;
            }
            i += 1;
        };
        self.anexos.push((k.clone(), f.into()));
        relativo(self.dir, &k)
    }
}
fn tx(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\u{a0}' => o.push(' '),
            '\\' | '`' | '*' | '_' | '[' | ']' => o.extend(['\\', c]),
            '<' => o.push_str("&lt;"),
            c => o.push(c),
        }
    }
    o
}
/// Põe a marca em volta do texto, deixando os espaços das pontas do lado de fora.
fn envolve(m: &str, s: &str) -> String {
    let t = s.trim();
    if t.is_empty() {
        return s.into();
    }
    let i = s.len() - s.trim_start().len();
    format!("{}{m}{t}{m}{}", &s[..i], &s[i + t.len()..])
}
fn recuo(s: &str) -> String {
    s.split('\n').map(|l| if l.is_empty() { String::new() } else { format!("    {l}") }).collect::<Vec<_>>().join("\n")
}
struct Md<'a, 'b> {
    d: &'a Dom,
    o: &'a mut Onde<'b>,
}
impl Md<'_, '_> {
    fn at(&self, n: Id, k: &str) -> &str {
        self.d.attr(n, k).unwrap_or("")
    }
    fn linha(&mut self, ns: &[Id]) -> String {
        ns.iter().map(|&n| self.inl(n)).collect()
    }
    fn inl(&mut self, n: Id) -> String {
        let d = self.d;
        if let Some(t) = d.dado(n) {
            return tx(t);
        }
        let t = d.tag(n);
        if t.is_empty() {
            return String::new();
        }
        if t == "br" {
            return "  \n".into();
        }
        if d.tem(n, "eq") {
            return format!("${}$", self.at(n, "data-tex"));
        }
        if let Some(p) = d.attr(n, "data-page") {
            return format!("[{}]({})", tx(&d.conteudo(n)), self.o.pag(p));
        }
        let c = self.linha(d.filhos(n));
        if let Some(f) = d.attr(n, "data-f") {
            let a = self.o.arq(f, d.attr(n, "data-n").unwrap_or(""));
            return format!("[{c}]({a})");
        }
        match t {
            "a" => {
                let h = self.at(n, "href");
                let h = match h.strip_prefix('#') {
                    Some(p) if id_valido(p) => self.o.pag(p),
                    _ => h.into(),
                };
                format!("[{c}]({h})")
            }
            "code" => format!("`{}`", d.conteudo(n)),
            "b" | "strong" => envolve("**", &c),
            "i" | "em" => envolve("*", &c),
            "s" => envolve("~~", &c),
            _ => c,
        }
    }
    fn blocos(&mut self, ns: &[Id]) -> String {
        ns.iter().map(|&n| self.bloco(n)).filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n\n")
    }
    fn bloco(&mut self, n: Id) -> String {
        let d = self.d;
        if let Some(t) = d.dado(n) {
            return apara(&tx(t)).into();
        }
        let t = d.tag(n);
        let (f, nn) = (d.attr(n, "data-f"), d.attr(n, "data-n").unwrap_or(""));
        match t {
            "" => return String::new(),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => return format!("{} {}", "#".repeat(t[1..].parse().unwrap()), apara(&self.inl(n))),
            "p" => return apara(&self.linha(d.filhos(n))).into(),
            "hr" => return "---".into(),
            "ul" | "ol" => {
                let ini = d.attr(n, "start").and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
                let e_bloco = |x: Id| matches!(d.tag(x), "p" | "ul" | "ol" | "div" | "figure" | "pre" | "aside" | "blockquote" | "h1" | "h2" | "h3" | "h4" | "hr");
                let l: Vec<Id> = d.elementos(n).collect();
                return l.iter().enumerate().map(|(i, &li)| {
                    let (s, l): (Vec<Id>, Vec<Id>) = d.filhos(li).iter().partition(|&&x| e_bloco(x));
                    let m = if t == "ol" {
                        format!("{}. ", ini + i)
                    } else if d.tem(n, "todo") {
                        format!("- [{}]  ", if d.attr(li, "data-on").is_some_and(|v| !v.is_empty()) { 'x' } else { ' ' })
                    } else {
                        "- ".into()
                    };
                    let mut o = m + apara(&self.linha(&l));
                    if !s.is_empty() {
                        o.push_str(if s.iter().all(|&x| matches!(d.tag(x), "ul" | "ol")) { "\n" } else { "\n\n" });
                        o.push_str(&recuo(&self.blocos(&s)));
                    }
                    o
                }).collect::<Vec<_>>().join("\n");
            }
            "blockquote" => return self.blocos(d.filhos(n)).split('\n').map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n"),
            "pre" => {
                let c = d.conteudo(n);
                return format!("```{}\n{}\n```", self.at(n, "data-lang"), c.strip_suffix('\n').unwrap_or(&c));
            }
            "aside" => {
                let ico = d.busca(n, |d, x| d.tem(x, "ico")).map(|i| d.conteudo(i)).unwrap_or_default();
                let c = d.busca(n, |d, x| d.tem(x, "cb")).map(|c| self.blocos(d.filhos(c))).unwrap_or_default();
                return format!("<aside>\n{ico} {c}\n\n</aside>");
            }
            _ => {}
        }
        let tem = |c: &str| d.tem(n, c);
        if tem("tog") {
            let th = d.busca(n, |d, x| d.tem(x, "th")).map(|x| self.linha(d.filhos(x))).unwrap_or_default();
            let tb = d.busca(n, |d, x| d.tem(x, "tb")).map(|x| self.blocos(d.filhos(x))).unwrap_or_default();
            return format!("- {}\n\n{}", apara(&th), recuo(&tb));
        }
        if tem("img") {
            let c = d.conteudo(n);
            let a = match f {
                Some(f) => self.o.arq(f, nn),
                None => self.at(n, "data-u").into(),
            };
            return format!("![{}]({a})", tx(if c.is_empty() { nn } else { &c }));
        }
        if tem("fl") {
            let a = self.o.arq(f.unwrap_or(""), nn);
            return format!("[{}]({a})", tx(if nn.is_empty() { "arquivo" } else { nn }));
        }
        if tem("bm") {
            let (u, t) = (self.at(n, "data-u"), self.at(n, "data-t"));
            return format!("[{}]({u})", tx(if t.is_empty() { u } else { t }));
        }
        if tem("eq") {
            return format!("$$\n{}\n$$", self.at(n, "data-tex"));
        }
        for (c, k) in [("pl", "data-page"), ("dbe", "data-db")] {
            if tem(c) {
                let i = self.at(n, k);
                return format!("[{}]({})", tx(&self.o.nome(i)), self.o.pag(i));
            }
        }
        if tem("toc") {
            return String::new();
        }
        if tem("tw") {
            let trs = d.todos(n, |d, x| d.e(x, "tr"));
            let mut l: Vec<String> = vec![];
            for (i, &r) in trs.iter().enumerate() {
                let cs: Vec<Id> = d.elementos(r).filter(|&c| matches!(d.tag(c), "td" | "th")).collect();
                let v: Vec<String> = cs.iter().map(|&c| {
                    let s = self.inl(c);
                    let s = s.split('\n').collect::<Vec<_>>();
                    let k = s.len();
                    let s = s.iter().enumerate().map(|(i, x)| if i + 1 < k { x.trim_end() } else { x }).collect::<Vec<_>>().join("<br>");
                    apara(&s.replace('|', "\\|")).to_string()
                }).collect();
                l.push(format!("| {} |", v.join(" | ")));
                if i == 0 { l.push(format!("| {} |", cs.iter().map(|_| "---").collect::<Vec<_>>().join(" | "))) }
            }
            return l.join("\n");
        }
        if t == "div" || tem("cols") || tem("col") || tem("ind") {
            return self.blocos(d.filhos(n));
        }
        apara(&self.inl(n)).into()
    }
}
fn markdown(html: &str, o: &mut Onde) -> String {
    let d = Dom::ler(&format!("<body>{}", limpa(html)));
    let b = d.corpo();
    Md { d: &d, o }.blocos(d.filhos(b))
}
fn val(c: &Coluna, v: &Value, o: &mut Onde) -> String {
    let s = |x: &Value, k: &str| x[k].as_str().unwrap_or("").to_string();
    match c.tipo.as_str() {
        "check" => if *v == true { "Yes" } else { "No" }.into(),
        _ if vazia(c, v) => String::new(),
        "rel" => v.as_array().into_iter().flatten().map(|x| match (x["p"].as_str(), x["u"].as_str()) {
            (Some(p), _) => format!("{} ({})", o.nome(p), o.pag(p)),
            (_, Some(u)) => format!("{} ({u})", s(x, "t")),
            _ => s(x, "t"),
        }).collect::<Vec<_>>().join(", "),
        "file" => v.as_array().into_iter().flatten().map(|x| match (x["f"].as_str(), x["u"].as_str()) {
            (Some(f), _) => o.arq(f, &s(x, "t")),
            (_, Some(u)) => u.into(),
            _ => s(x, "t"),
        }).collect::<Vec<_>>().join(", "),
        "date" if v["a"].is_string() => ["a", "b"].iter().filter_map(|k| v[k].as_str()).map(|d| d.replace('T', " ")).collect::<Vec<_>>().join(" → "),
        "text" => texto_cru(v),
        _ => val_txt(c, v, &|i| o.nome(i)),
    }
}
fn csv(s: &str) -> String {
    if s.contains(['"', ',', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.into() }
}
pub fn exportar(c: &dyn Caderno, raizes: &[Rc<Pagina>]) -> Saida {
    let (mut cam, mut ps) = (HashMap::new(), vec![]);
    fn anda(c: &dyn Caderno, p: &Rc<Pagina>, d: &str, cam: &mut HashMap<String, String>, ps: &mut Vec<Rc<Pagina>>) {
        let k = format!("{d}{} {}", limpa_nome(&p.title), p.id);
        // Um ciclo entre páginas não pode virar uma exportação sem fim.
        if cam.insert(p.id.clone(), format!("{k}{}", if p.db.is_some() { ".csv" } else { ".md" })).is_some() {
            return;
        }
        ps.push(p.clone());
        for f in c.filhos(&p.id) {
            anda(c, &f, &format!("{k}/"), cam, ps)
        }
    }
    for r in raizes {
        anda(c, r, "", &mut cam, &mut ps)
    }
    let mut s = Saida::default();
    for p in &ps {
        let k = &cam[&p.id];
        let pasta = &k[..k.rfind('.').unwrap()];
        let mut o = Onde { c, cam: &cam, dir: dir_de(k), pasta, anexos: &mut s.anexos };
        let md = markdown(&p.html, &mut o);
        if let Some(db) = &p.db {
            let mut l = vec![std::iter::once(&db.titulo).chain(db.cols.iter().map(|c| &c.name)).map(|x| csv(x)).collect::<Vec<_>>().join(",")];
            for q in c.filhos(&p.id) {
                l.push(std::iter::once(q.title.clone()).chain(db.cols.iter().map(|c| val(c, q.prop(&c.id), &mut o))).map(|x| csv(&x)).collect::<Vec<_>>().join(","));
            }
            s.textos.push((k.clone(), format!("\u{feff}{}", l.join("\n"))));
            if !apara(&md).is_empty() { s.textos.push((format!("{pasta}.md"), format!("# {}\n\n{md}\n", p.nome()))) }
        } else {
            let mae = p.parent.as_ref().and_then(|m| c.pagina(m));
            let cols = mae.as_ref().and_then(|m| m.db.as_ref()).map_or(&[][..], |d| &d.cols);
            let mut props = String::new();
            for c in cols.iter().filter(|c| !vazia(c, p.prop(&c.id))) {
                props.push_str(&format!("{}: {}\n", c.name, val(c, p.prop(&c.id), &mut o)));
            }
            if !props.is_empty() { props.push('\n') }
            s.textos.push((k.clone(), format!("# {}\n\n{props}{md}\n", p.nome())));
        }
    }
    s
}
