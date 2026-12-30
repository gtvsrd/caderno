//! Converte o HTML de uma página (do Notion ou colado) para o HTML do Caderno.
use crate::{
    dom::{Dom, Id},
    modelo::Anexo,
    texto::*,
};
use std::collections::HashSet;

/// Para onde um endereço aponta.
#[derive(Clone, Debug, PartialEq)]
pub enum Alvo {
    No(usize),
    Arq(usize),
    Url(Option<String>),
    Ancora,
    Falta(String),
}
pub struct InfoNo {
    pub id: String,
    pub titulo: String,
    pub db: bool,
}
pub trait Contexto {
    fn resolve(&self, href: &str) -> Alvo;
    fn no(&self, n: usize) -> InfoNo;
    fn arq(&self, a: usize) -> Anexo;
    fn aviso(&mut self, tipo: &str, texto: String);
    /// Página do banco de dados que corresponde a esta tabela.
    fn db(&mut self, tabela: Id) -> String;
}
/// Conteúdo colado de outro programa: não há arquivos nem páginas para ligar.
pub struct Colado;
impl Contexto for Colado {
    fn resolve(&self, href: &str) -> Alvo {
        resolve_url(href).unwrap_or_else(|| Alvo::Falta(href.into()))
    }
    fn no(&self, _: usize) -> InfoNo {
        InfoNo { id: String::new(), titulo: String::new(), db: false }
    }
    fn arq(&self, _: usize) -> Anexo {
        Anexo::default()
    }
    fn aviso(&mut self, _: &str, _: String) {}
    fn db(&mut self, _: Id) -> String {
        String::new()
    }
}
/// Resolve o que não depende dos arquivos da exportação: âncoras e endereços da internet.
pub fn resolve_url(href: &str) -> Option<Alvo> {
    let h = apara(href);
    if h.starts_with('#') {
        return Some(Alvo::Ancora);
    }
    let esquema = h.find(':').is_some_and(|i| i > 1 && h[..i].bytes().all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b)) && h.as_bytes()[0].is_ascii_alphabetic());
    let sobre = h.get(..6).is_some_and(|x| x.eq_ignore_ascii_case("about:"));
    (h.starts_with("//") || esquema && !sobre).then(|| Alvo::Url(url_segura(h).map(|_| h.to_string())))
}

pub fn e_bloco(t: &str) -> bool {
    matches!(t, "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "blockquote" | "figure" | "pre" | "table" | "nav" | "hr" | "details" | "aside" | "div"
        | "section" | "article" | "header" | "footer" | "video" | "audio" | "iframe" | "dl" | "figcaption")
}
fn e_linha(t: &str) -> bool {
    matches!(t, "b" | "strong" | "i" | "em" | "s" | "del" | "u" | "code" | "span" | "a" | "mark" | "sup" | "sub" | "time" | "font")
}
/// Texto com espaço entre blocos, para não grudar palavras vizinhas.
pub fn texto_solto(d: &Dom, n: Id, fora: &dyn Fn(&Dom, Id) -> bool, o: &mut String) {
    if let Some(t) = d.dado(n) {
        o.push_str(t);
        return;
    }
    if fora(d, n) {
        return;
    }
    let sep = !e_linha(d.tag(n));
    if sep { o.push(' ') }
    for &c in d.filhos(n) {
        texto_solto(d, c, fora, o);
    }
    if sep { o.push(' ') }
}
pub fn largura_px(s: &str, so_porcento: bool) -> Option<String> {
    let i = s.find("width:")?;
    let r = s[i + 6..].trim_start();
    let n = r.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(r.len());
    let u = &r[n..];
    if n == 0 {
        None
    } else if u.starts_with('%') {
        Some(if so_porcento { r[..n].into() } else { format!("{}%", &r[..n]) })
    } else if u.starts_with("px") && !so_porcento {
        Some(format!("{}px", &r[..n]))
    } else {
        None
    }
}
fn e_imagem_ext(s: &str) -> bool {
    matches!(ext(s).as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp" | "heic" | "tif" | "tiff")
}
pub fn icone_img(d: &Dom, n: Id) -> bool {
    d.e(n, "img") && !d.tem(n, "icon")
}

pub struct Conversor<'a> {
    e: &'a Dom,
    pub s: Dom,
    ctx: &'a mut dyn Contexto,
    /// A página veio de um arquivo Markdown.
    md: bool,
    ignora: HashSet<Id>,
}
type Fora<'b> = Option<&'b mut Vec<Id>>;

impl<'a> Conversor<'a> {
    pub fn novo(e: &'a Dom, ctx: &'a mut dyn Contexto, md: bool) -> Self {
        Self { e, s: Dom::default(), ctx, md, ignora: HashSet::new() }
    }
    fn cor(&self, n: Id) -> String {
        for c in self.e.classe(n).split_ascii_whitespace() {
            if let Some(r) = c.strip_prefix("block-color-").or_else(|| c.strip_prefix("highlight-")) {
                let (k, fundo) = r.strip_suffix("_background").map_or((r, false), |k| (k, true));
                return if k == "default" { String::new() } else { format!("{}-{}", if fundo { "b" } else { "k" }, cor_de(k)) };
            }
        }
        String::new()
    }
    fn falta(&mut self, que: &str, nome: &str) {
        self.ctx.aviso("falta", format!("{que} não veio na exportação: {}", if nome.is_empty() { "sem nome" } else { nome }))
    }
    fn tex(&self, n: Id) -> String {
        match self.e.busca(n, |d, x| d.e(x, "annotation")) {
            Some(a) => self.e.conteudo(a),
            None if self.e.tem(n, "tex") => self.e.conteudo(n),
            None => String::new(),
        }
    }
    fn tx(&mut self, s: &str) -> Id {
        self.s.texto(s)
    }
    fn linhas(&mut self, n: Id, mut fora: Fora) -> Vec<Id> {
        let e = self.e;
        let mut v = vec![];
        for &c in e.filhos(n) {
            v.extend(self.inl(c, fora.as_deref_mut()));
        }
        v
    }
    fn inl(&mut self, n: Id, mut fora: Fora) -> Vec<Id> {
        let e = self.e;
        if let Some(t) = e.dado(n) {
            return vec![self.tx(t)];
        }
        if self.ignora.contains(&n) || e.elem(n).is_none() {
            return vec![];
        }
        let t = e.tag(n);
        match t {
            "br" => return vec![self.s.el("br", &[], vec![])],
            "style" | "script" | "svg" | "input" => return vec![],
            _ => {}
        }
        if e.tem(n, "notion-text-equation-token") || e.tem(n, "katex") || t == "span" && e.tem(n, "tex") {
            let x = self.tex(n);
            return if x.is_empty() { self.linhas(n, fora) } else { vec![self.s.el("span", &[("class", "eq"), ("data-tex", &x)], vec![])] };
        }
        let marca = match t {
            "b" | "strong" => "b",
            "i" | "em" => "i",
            "s" | "del" | "strike" => "s",
            "u" => "u",
            "code" => "code",
            "sup" => "sup",
            "sub" => "sub",
            _ => "",
        };
        if !marca.is_empty() {
            let k = self.linhas(n, fora);
            return vec![self.s.el(marca, &[], k)];
        }
        match t {
            "img" => {
                if ["icon", "user-icon", "notion-static-icon"].iter().any(|c| e.tem(n, c)) || e.perto(n, |d, x| d.tem(x, "icon")).is_some() {
                    let a = e.attr(n, "alt").unwrap_or("");
                    return if a.chars().any(e_emoji) { vec![self.tx(a)] } else { vec![] };
                }
                if let Some(f) = fora {
                    let i = self.imagem(n, None);
                    f.extend(i)
                }
                vec![]
            }
            "a" => {
                let Some(h) = e.attr(n, "href").filter(|h| !h.is_empty()) else { return self.linhas(n, fora) };
                match self.ctx.resolve(h) {
                    Alvo::No(a) => {
                        let mut tx = String::new();
                        for x in e.dentro(n) {
                            if let Some(t) = e.dado(x) {
                                if e.perto(x, |d, y| d.tem(y, "icon")).is_none() { tx.push_str(t) }
                            }
                        }
                        let l = apara(&tx).to_string();
                        let alvo = self.ctx.no(a);
                        let igual = |s: &str| um_espaco(&fold(s));
                        // Texto próprio é um link comum. Só a menção, que mostra o título da página, acompanha mudanças de nome.
                        if !l.is_empty() && igual(&l) != igual(&alvo.titulo) && !(alvo.titulo == "Sem título" && l.eq_ignore_ascii_case("untitled")) {
                            let k = self.linhas(n, fora);
                            return vec![self.s.el("a", &[("href", &format!("#{}", alvo.id))], k)];
                        }
                        let mut v = vec![];
                        if !l.is_empty() && tx.starts_with(char::is_whitespace) { v.push(self.tx(" ")) }
                        let k = self.tx(if l.is_empty() { &alvo.titulo } else { &l });
                        v.push(self.s.el("a", &[("data-page", &alvo.id)], vec![k]));
                        if !l.is_empty() && tx.ends_with(char::is_whitespace) { v.push(self.tx(" ")) }
                        v
                    }
                    Alvo::Arq(a) => {
                        if let Some(i) = e.busca(n, icone_img) {
                            if let Some(f) = fora {
                                let i = self.imagem(i, None);
                                f.extend(i)
                            }
                            return vec![];
                        }
                        let f = self.ctx.arq(a);
                        let k = self.linhas(n, fora);
                        vec![self.s.el("a", &[("data-f", &f.id), ("data-n", &f.name)], k)]
                    }
                    Alvo::Url(Some(u)) => {
                        let u = url_segura(&u).unwrap_or(u);
                        let k = self.linhas(n, fora);
                        vec![self.s.el("a", &[("href", &u)], k)]
                    }
                    Alvo::Ancora => self.linhas(n, fora),
                    r => {
                        let c: String = apara(&e.conteudo(n)).chars().take(60).collect();
                        let q = if let Alvo::Falta(m) = &r { m.clone() } else { h.to_string() };
                        self.falta("Destino do link", &format!("“{c}” ({q})"));
                        self.linhas(n, fora)
                    }
                }
            }
            "mark" | "span" => {
                let c = self.cor(n);
                let k = self.linhas(n, fora.as_deref_mut());
                if !c.is_empty() {
                    return vec![self.s.el("span", &[("class", &c)], k)];
                }
                if e.attr(n, "style").is_some_and(|s| s.replace(' ', "").contains("border-bottom:0.05emsolid")) {
                    return vec![self.s.el("u", &[], k)];
                }
                k
            }
            _ => self.linhas(n, fora),
        }
    }
    fn figura(&mut self, attrs: &[(&str, &str)], w: Option<String>) -> (Id, Id) {
        let cap = self.s.el("figcaption", &[], vec![]);
        let f = self.s.el("figure", &[("class", "img")], vec![cap]);
        for (k, v) in attrs {
            self.s.poe_attr(f, k, v);
        }
        if let Some(w) = w { self.s.poe_attr(f, "data-w", &w) }
        (f, cap)
    }
    fn anexo(&mut self, a: &Anexo, w: Option<String>) -> (Id, Option<Id>) {
        if tipo_de(&a.name) == "image" {
            let (f, c) = self.figura(&[("data-f", &a.id), ("data-n", &a.name)], w);
            (f, Some(c))
        } else {
            (self.s.el("div", &[("class", "fl"), ("data-f", &a.id), ("data-n", &a.name), ("data-s", &a.size.to_string())], vec![]), None)
        }
    }
    fn imagem(&mut self, m: Id, cap: Option<Id>) -> Vec<Id> {
        let e = self.e;
        let src = e.attr(m, "src").unwrap_or("");
        let w = e.attr(m, "style").and_then(|s| largura_px(s, false));
        let mut legenda = match cap {
            Some(c) => self.linhas(c, None),
            None => vec![],
        };
        if cap.is_none() {
            let a = apara(e.attr(m, "alt").unwrap_or("")).to_string();
            if !a.is_empty() && !e_imagem_ext(&a) && a != base(&decodifica(src)) { legenda = vec![self.tx(&a)] }
        }
        let (f, c) = match self.ctx.resolve(src) {
            Alvo::Arq(a) => {
                let a = self.ctx.arq(a);
                self.anexo(&a, w)
            }
            Alvo::Url(Some(u)) => {
                let (f, c) = self.figura(&[("data-u", &u)], w);
                self.ctx.aviso("externo", format!("Imagem que continua na internet: {u}"));
                (f, Some(c))
            }
            _ if src.starts_with("data:image/") => {
                let (f, c) = self.figura(&[("data-u", src)], w);
                (f, Some(c))
            }
            r => {
                let q = if let Alvo::Falta(m) = r { base(&m).to_string() } else { String::new() };
                self.falta("Imagem", &q);
                let mut k = vec![self.tx(&format!("[Imagem ausente: {q}]"))];
                if cap.is_some() || !legenda.is_empty() { k.push(self.tx(" ")) }
                k.extend(legenda);
                return vec![self.s.el("p", &[], k)];
            }
        };
        if let Some(c) = c { self.s.poe(c, legenda) }
        vec![f]
    }
    fn vazio(&self, ns: &[Id]) -> bool {
        ns.iter().all(|&n| self.s.dado(n).is_some_and(|t| apara(t).is_empty()) || self.s.e(n, "br"))
    }
    fn apara(&mut self, mut ns: Vec<Id>) -> Vec<Id> {
        let branco = |s: &Dom, n: Id| s.dado(n).is_some_and(|t| apara(t).is_empty());
        while ns.first().is_some_and(|&n| branco(&self.s, n)) {
            ns.remove(0);
        }
        while ns.last().is_some_and(|&n| branco(&self.s, n)) {
            ns.pop();
        }
        if let Some(t) = ns.first().and_then(|&n| self.s.dado_mut(n)) { *t = t.trim_start().into() }
        if let Some(t) = ns.last().and_then(|&n| self.s.dado_mut(n)) { *t = t.trim_end().into() }
        ns
    }
    pub fn corpo(&mut self, n: Id) -> Vec<Id> {
        self.corpo_de(self.e.filhos(n), "p", "")
    }
    /// Separa o texto direto de um elemento dos blocos aninhados nele.
    fn corpo_de(&mut self, ns: &[Id], tag: &str, cls: &str) -> Vec<Id> {
        let (mut o, mut run) = (vec![], vec![]);
        fn solta(c: &mut Conversor, run: &mut Vec<Id>, o: &mut Vec<Id>, tag: &str, cls: &str) {
            let x = c.apara(std::mem::take(run));
            if !c.vazio(&x) { o.push(c.s.el(tag, &[("class", cls)], x)) }
        }
        for &c in ns {
            if self.ignora.contains(&c) {
                continue;
            }
            if e_bloco(self.e.tag(c)) {
                solta(self, &mut run, &mut o, tag, cls);
                o.extend(self.bloco(c));
            } else {
                let mut fora = vec![];
                run.extend(self.inl(c, Some(&mut fora)));
                if !fora.is_empty() {
                    solta(self, &mut run, &mut o, tag, cls);
                    o.extend(fora);
                }
            }
        }
        solta(self, &mut run, &mut o, tag, cls);
        o
    }
    fn p_vazio(&mut self, cls: &str) -> Id {
        let b = self.s.el("br", &[], vec![]);
        self.s.el("p", &[("class", cls)], vec![b])
    }
    fn com_filhos(&mut self, v: Vec<Id>) -> Vec<Id> {
        if v.is_empty() { vec![self.p_vazio("")] } else { v }
    }
    /// A caixinha de um item de tarefa, no próprio item ou no primeiro parágrafo dele.
    fn caixinha(&self, li: Id) -> Option<Id> {
        let e = self.e;
        let caixa = |x: Id| e.e(x, "input") && e.attr(x, "type") == Some("checkbox");
        e.elementos(li).find(|&x| caixa(x) || e.tem(x, "checkbox")).or_else(|| e.elementos(li).next().filter(|&p| e.e(p, "p")).and_then(|p| e.elementos(p).find(|&x| caixa(x))))
    }
    fn item(&mut self, li: Id) -> Id {
        let e = self.e;
        let cor = self.cor(li);
        let novo = self.s.el("li", &[("class", &cor)], vec![]);
        if self.caixinha(li).is_some_and(|c| e.attr(c, "checked").is_some() || e.tem(c, "checkbox-on")) { self.s.poe_attr(novo, "data-on", "1") }
        let (mut run, mut texto) = (vec![], false);
        fn solta(c: &mut Conversor, run: &mut Vec<Id>, novo: Id, texto: &mut bool) {
            let x = c.apara(std::mem::take(run));
            if c.vazio(&x) {
                return;
            }
            if *texto {
                let p = c.s.el("p", &[], x);
                c.s.poe(novo, vec![p]);
            } else {
                c.s.poe(novo, x);
            }
            *texto = true;
        }
        for &k in e.filhos(li) {
            if e.tem(k, "checkbox") {
                continue;
            }
            if e.e(k, "p") && !texto && self.vazio(&run) {
                run.extend(self.linhas(k, None));
                let mut f = vec![];
                for m in e.todos(k, icone_img) {
                    f.extend(self.imagem(m, None));
                }
                solta(self, &mut run, novo, &mut texto);
                self.s.poe(novo, f);
            } else if e_bloco(e.tag(k)) {
                solta(self, &mut run, novo, &mut texto);
                let b = self.bloco(k);
                self.s.poe(novo, b);
            } else {
                let mut fora = vec![];
                run.extend(self.inl(k, Some(&mut fora)));
                if !fora.is_empty() {
                    solta(self, &mut run, novo, &mut texto);
                    self.s.poe(novo, fora);
                }
            }
        }
        solta(self, &mut run, novo, &mut texto);
        novo
    }
    fn alternante(&mut self, d: Id, cls: &str) -> Id {
        let e = self.e;
        let s = e.elementos(d).find(|&x| e.e(x, "summary"));
        let fs = s.and_then(|s| e.attr(s, "style")).and_then(|t| {
            let r = t[t.find("font-size:")? + 10..].trim_start();
            r[..r.find("em")?].parse::<f64>().ok()
        });
        let h = match fs {
            Some(f) if f >= 1.8 => " h1",
            Some(f) if f >= 1.4 => " h2",
            Some(f) if f >= 1.2 => " h3",
            _ => "",
        };
        let mut k = vec![];
        for &c in e.filhos(d) {
            if Some(c) == s || e.dado(c).is_some_and(|t| apara(t).is_empty()) {
                continue;
            }
            k.extend(if e_bloco(e.tag(c)) { self.bloco(c) } else { self.corpo_de(&[c], "p", "") });
        }
        let k = self.com_filhos(k);
        let tb = self.s.el("div", &[("class", "tb")], k);
        let t = match s {
            Some(s) => {
                let l = self.linhas(s, None);
                self.apara(l)
            }
            None => vec![],
        };
        let th = self.s.el("div", &[("class", &format!("th{h}"))], t);
        self.s.el("div", &[("class", format!("tog open {cls}").trim_end())], vec![th, tb])
    }
    fn link_bloco(&mut self, a: Option<Id>, href: &str, texto: &str) -> Vec<Id> {
        let e = self.e;
        let texto = apara(texto);
        if href.is_empty() && texto.is_empty() {
            return vec![]; // bloco de link que ficou vazio no Notion
        }
        let r = self.ctx.resolve(href);
        match r {
            Alvo::No(n) => {
                let i = self.ctx.no(n);
                vec![if i.db && self.md { self.s.el("div", &[("class", "dbe"), ("data-db", &i.id)], vec![]) } else { self.s.el("div", &[("class", "pl"), ("data-page", &i.id)], vec![]) }]
            }
            Alvo::Arq(f) => {
                let mut f = self.ctx.arq(f);
                if !texto.is_empty() && ext(texto) == ext(&f.name) && !texto.contains(['/', '\n']) { f.name = texto.into() }
                vec![self.anexo(&f, None).0]
            }
            Alvo::Url(Some(u)) => {
                let u = url_segura(&u).unwrap_or(u);
                let ti = a.and_then(|a| e.busca(a, |d, n| d.tem(n, "bookmark-title"))).map(|t| e.conteudo(t)).unwrap_or_else(|| texto.into());
                let b = self.s.el("div", &[("class", "bm"), ("data-u", &u), ("data-t", apara(&ti))], vec![]);
                if let Some(d) = a.and_then(|a| e.busca(a, |d, n| d.tem(n, "bookmark-description"))).map(|d| e.conteudo(d)).filter(|d| !apara(d).is_empty()) {
                    self.s.poe_attr(b, "data-d", apara(&d))
                }
                vec![b]
            }
            r => {
                self.falta("Arquivo ou página", if let Alvo::Falta(m) = &r { m } else { href });
                let t = self.tx(if texto.is_empty() { "[Item ausente]" } else { texto });
                vec![self.s.el("p", &[], vec![t])]
            }
        }
    }
    fn link_de(&mut self, a: Id) -> Vec<Id> {
        let e = self.e;
        self.link_bloco(Some(a), e.attr(a, "href").unwrap_or(""), &e.conteudo(a))
    }
    fn um(&mut self, n: Id, tag: &str) -> Vec<Id> {
        let c = self.cor(n);
        let l = self.linhas(n, None);
        let l = self.apara(l);
        vec![self.s.el(tag, &[("class", &c)], l)]
    }
    fn bloco(&mut self, n: Id) -> Vec<Id> {
        let e = self.e;
        let t = e.tag(n);
        let cor = self.cor(n);
        if e.tem(n, "collection-content") && (t == "table" || t == "div") {
            let tb = if t == "table" { Some(n) } else { e.busca(n, |d, x| d.e(x, "table") && d.tem(x, "collection-content")) };
            if let Some(tb) = tb {
                let id = self.ctx.db(tb);
                return vec![self.s.el("div", &[("class", "dbe"), ("data-db", &id)], vec![])];
            }
        }
        if e.tem(n, "collection-title") {
            let tem = e.pai(n).is_some_and(|p| e.busca(p, |d, x| d.e(x, "table") && d.tem(x, "collection-content")).is_some());
            return if tem { vec![] } else { self.um(n, "h3") };
        }
        if t == "aside" || e.tem(n, "callout") {
            let ic = e.busca(n, |d, x| d.tem(x, "icon"));
            let mut ico = self.s.el("span", &[("class", "ico")], vec![]);
            if let Some(i) = ic {
                let mut caixa = i;
                if let Some(p) = e.pai(i).filter(|&p| p != n && apara(&e.conteudo(p)) == apara(&e.conteudo(i)) && e.elementos(p).count() == 1) { caixa = p }
                self.ignora.insert(caixa);
                let img = if e.e(i, "img") { None } else { e.busca(i, |d, x| d.e(x, "img")) };
                let tx = match img {
                    Some(m) => {
                        if let Alvo::Arq(a) = self.ctx.resolve(e.attr(m, "src").unwrap_or("")) {
                            let f = self.ctx.arq(a).id;
                            ico = self.s.el("span", &[("class", "ico"), ("data-f", &f)], vec![]);
                            String::new()
                        } else {
                            e.attr(m, "alt").filter(|a| !a.is_empty()).unwrap_or("💡").to_string()
                        }
                    }
                    None => apara(&e.conteudo(i)).to_string(),
                };
                if !tx.is_empty() {
                    let k = self.tx(&tx);
                    self.s.poe(ico, vec![k]);
                }
            }
            let k = self.corpo(n);
            let k = self.com_filhos(k);
            let cb = self.s.el("div", &[("class", "cb")], k);
            return vec![self.s.el("aside", &[("class", if cor.is_empty() { "b-gray" } else { &cor })], vec![ico, cb])];
        }
        match t {
            "h1" | "h2" | "h3" => return self.um(n, t),
            "h4" | "h5" | "h6" => return self.um(n, "h4"),
            "p" => {
                let so = e.elementos(n).collect::<Vec<_>>();
                if self.md && so.len() == 1 && e.e(so[0], "a") && apara(&e.conteudo(n)) == apara(&e.conteudo(so[0])) && e.busca(n, icone_img).is_none() {
                    let vira = match self.ctx.resolve(e.attr(so[0], "href").unwrap_or("")) {
                        Alvo::No(_) | Alvo::Arq(_) => true,
                        Alvo::Url(Some(u)) => u == apara(&e.conteudo(so[0])),
                        _ => false,
                    };
                    if vira {
                        return self.link_de(so[0]);
                    }
                }
                let o = self.corpo_de(e.filhos(n), "p", &cor);
                return if o.is_empty() { vec![self.p_vazio(&cor)] } else { o };
            }
            "ul" | "ol" => {
                let lis: Vec<Id> = e.elementos(n).filter(|&x| e.e(x, "li")).collect();
                let det = |l: Id| e.elementos(l).count() == 1 && e.elementos(l).next().is_some_and(|d| e.e(d, "details"));
                if e.tem(n, "toggle") || !lis.is_empty() && lis.iter().all(|&l| det(l)) {
                    return lis.iter().map(|&l| {
                        let c = self.cor(l);
                        self.alternante(e.busca(l, |d, x| d.e(x, "details")).unwrap_or(l), &c)
                    }).collect();
                }
                let caixa = |s: &Self, l: Id| s.caixinha(l).is_some_and(|c| e.e(c, "input"));
                if !e.tem(n, "to-do-list") && lis.iter().any(|&l| caixa(self, l)) {
                    let mut gs: Vec<(bool, Vec<Id>)> = vec![];
                    for &l in &lis {
                        let k = caixa(self, l);
                        if gs.last().is_none_or(|g| g.0 != k) { gs.push((k, vec![])) }
                        let i = self.item(l);
                        gs.last_mut().unwrap().1.push(i);
                    }
                    return gs.into_iter().map(|(k, l)| self.s.el(t, &[("class", if k { "todo" } else { "" })], l)).collect();
                }
                let k = lis.iter().map(|&l| self.item(l)).collect();
                let l = self.s.el(t, &[("class", if e.tem(n, "to-do-list") { "todo" } else { "" })], k);
                if let Some(s) = e.attr(n, "start").and_then(|s| s.parse::<i64>().ok()).filter(|&s| t == "ol" && s > 1) { self.s.poe_attr(l, "start", &s.to_string()) }
                return vec![l];
            }
            "blockquote" => {
                let k = self.corpo(n);
                let k = self.com_filhos(k);
                return vec![self.s.el("blockquote", &[("class", &cor)], k)];
            }
            "pre" => {
                let k = e.busca(n, |d, x| d.e(x, "code")).unwrap_or(n);
                let l = e.classe(k).split_whitespace().find_map(|c| c.strip_prefix("language-")).unwrap_or("").to_lowercase();
                let c = e.conteudo(k);
                let x = self.tx(c.strip_suffix('\n').unwrap_or(&c));
                return vec![self.s.el("pre", &[("data-lang", &l)], vec![x])];
            }
            "hr" => return vec![self.s.el("hr", &[], vec![])],
            "details" => return vec![self.alternante(n, &cor)],
            "nav" => return vec![self.s.el("div", &[("class", "toc")], vec![])],
            _ => {}
        }
        if ["tex", "equation", "equation-container"].iter().any(|c| e.tem(n, c)) {
            let x = self.tex(n);
            if !x.is_empty() {
                return vec![self.s.el("div", &[("class", "eq"), ("data-tex", &x)], vec![])];
            }
        }
        match t {
            "table" => {
                let dono = |x: Id| e.perto(x, |d, y| d.e(y, "table")) == Some(n);
                let mut trs = vec![];
                for r in e.todos(n, |d, x| d.e(x, "tr")).into_iter().filter(|&r| dono(r)) {
                    let mut cs = vec![];
                    for x in e.elementos(r).filter(|&x| matches!(e.tag(x), "td" | "th")) {
                        let c = self.cor(x);
                        let l = self.linhas(x, None);
                        let l = self.apara(l);
                        let k = self.s.el(e.tag(x), &[("class", &c)], l);
                        if let Some(s) = e.attr(x, "colspan").filter(|s| s.parse::<u32>().is_ok_and(|s| s > 1)) { self.s.poe_attr(k, "colspan", s) }
                        cs.push(k);
                    }
                    let c = self.cor(r);
                    trs.push(self.s.el("tr", &[("class", &c)], cs));
                }
                let b = self.s.el("tbody", &[], trs);
                let b = self.s.el("table", &[], vec![b]);
                vec![self.s.el("div", &[("class", "tw")], vec![b])]
            }
            "video" | "audio" => {
                let s = e.attr(n, "src").or_else(|| e.busca(n, |d, x| d.e(x, "source")).and_then(|x| e.attr(x, "src"))).unwrap_or("");
                self.link_bloco(None, s, base(&decodifica(s)))
            }
            "iframe" => {
                let s = e.attr(n, "src").unwrap_or("");
                self.link_bloco(None, s, s)
            }
            _ if e.tem(n, "column-list") => {
                let mut cs = vec![];
                for k in e.elementos(n) {
                    let c = self.corpo(k);
                    let c = self.com_filhos(c);
                    let c = self.s.el("div", &[("class", "col")], c);
                    if let Some(w) = e.attr(k, "style").and_then(|s| largura_px(s, true)) { self.s.poe_attr(c, "data-w", &w) }
                    cs.push(c);
                }
                vec![self.s.el("div", &[("class", "cols")], cs)]
            }
            _ if e.tem(n, "indented") => {
                let k = self.corpo(n);
                vec![self.s.el("div", &[("class", "ind")], k)]
            }
            "figure" => {
                let cap = e.elementos(n).find(|&x| e.e(x, "figcaption"));
                let im = e.busca(n, |d, x| icone_img(d, x) && !d.tem(x, "bookmark-image") && !d.tem(x, "bookmark-icon"));
                let a = e.busca(n, |d, x| d.e(x, "a") && d.attr(x, "href").is_some());
                let site = e.busca(n, |d, x| d.e(x, "a") && d.tem(x, "bookmark")).is_some();
                if im.is_some() && !site && !(a.is_some() && e.busca(n, |d, x| d.e(x, "div") && d.tem(x, "bookmark")).is_some()) {
                    return self.imagem(im.unwrap(), cap);
                }
                if let Some(a) = a.filter(|&a| e.pai(a) == Some(n) || !e_bloco(e.tag(e.pai(a).unwrap_or(0))) || e.e(e.pai(a).unwrap_or(0), "div")) {
                    let mut v = self.link_de(a);
                    if let Some(c) = cap.filter(|&c| !apara(&e.conteudo(c)).is_empty()) {
                        let l = self.linhas(c, None);
                        v.push(self.s.el("p", &[], l));
                    }
                    return v;
                }
                self.corpo(n)
            }
            _ => self.corpo(n),
        }
    }
}
/// Junta listas vizinhas do mesmo tipo: o Notion exporta uma lista por item.
pub fn junta_listas(d: &mut Dom, raiz: Id) {
    for l in d.todos(raiz, |d, n| matches!(d.tag(n), "ol" | "ul")) {
        let Some(p) = d.pai(l).and_then(|p| {
            let i = d.indice(l)?;
            d.filhos(p)[..i].iter().rev().copied().find(|&x| d.elem(x).is_some())
        }) else { continue };
        let ini = |d: &Dom, n: Id| d.attr(n, "start").and_then(|s| s.parse::<usize>().ok()).unwrap_or(1);
        if d.tag(p) == d.tag(l) && d.classe(p) == d.classe(l) && (d.e(l, "ul") || ini(d, l) == ini(d, p) + d.elementos(p).count()) {
            let k = d.filhos(l).to_vec();
            d.poe(p, k);
            d.solta(l);
        }
    }
}
/// HTML colado de outro programa, já no formato do Caderno.
pub fn colado(html: &str) -> String {
    let mut d = Dom::ler(&format!("<body>{html}"));
    colado_dom(&mut d)
}
pub fn colado_md(s: &str) -> String {
    colado_dom(&mut crate::md::ler(s))
}
fn colado_dom(d: &mut Dom) -> String {
    let b = d.corpo();
    let est = |d: &Dom, n: Id| d.attr(n, "style").unwrap_or("").replace(' ', "").to_lowercase();
    for n in d.todos(b, |d, n| matches!(d.tag(n), "b" | "strong") && d.attr(n, "style").is_some()) {
        let s = est(d, n);
        if s.contains("font-weight:normal") || s.contains("font-weight:400") { d.desfaz(n) }
    }
    for n in d.todos(b, |d, n| d.e(n, "span") && d.attr(n, "style").is_some()) {
        let s = est(d, n);
        let forte = ["bold", "600", "700", "800", "900"].iter().any(|p| s.contains(&format!("font-weight:{p}")));
        for (t, sim) in [("b", forte && d.perto(n, |d, x| matches!(d.tag(x), "b" | "strong" | "h1" | "h2" | "h3" | "h4" | "th")).is_none()), ("i", s.contains("font-style:italic"))] {
            if sim {
                let k = d.filhos(n).to_vec();
                let g = d.el(t, &[], k);
                d.poe(n, vec![g]);
            }
        }
    }
    // As caixinhas das listas de tarefas saem na limpeza; antes disso, viram uma marca que ela mantém.
    for n in d.todos(b, |d, n| d.e(n, "input") && d.attr(n, "type") == Some("checkbox")) {
        let on = d.attr(n, "checked").is_some();
        let (Some(p), Some(i)) = (d.pai(n), d.indice(n)) else { continue };
        let li = d.perto(n, |d, x| d.e(x, "li"));
        let m = d.el("span", &[("class", if on { "checkbox checkbox-on" } else { "checkbox" })], vec![]);
        d.solta(n);
        match li {
            Some(li) => {
                d.poe_em(li, 0, vec![m]);
                if let Some(l) = d.pai(li) { d.poe_attr(l, "class", "to-do-list") }
            }
            None => d.poe_em(p, i, vec![m]),
        }
    }
    crate::limpeza::limpa_dom(d, b);
    for n in d.todos(b, |d, n| d.e(n, "span") && d.tem(n, "icon") && d.perto(n, |d, x| d.e(x, "aside")).is_none()) {
        d.solta(n)
    }
    let mut ctx = Colado;
    let mut c = Conversor::novo(d, &mut ctx, false);
    let k = c.corpo(b);
    let r = c.s.el("div", &[], vec![]);
    let k = k.into_iter().filter(|&x| !(c.s.e(x, "p") && c.s.conteudo(x).starts_with("[Imagem ausente:"))).collect();
    c.s.poe(r, k);
    junta_listas(&mut c.s, r);
    c.s.html_de_dentro(r)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn colar() {
        assert_eq!(colado("<p>oi <strong>b</strong></p><script>x</script>"), "<p>oi <b>b</b></p>");
        assert_eq!(colado("<b style=\"font-weight:normal\"><p>x</p></b>"), "<p>x</p>");
        assert_eq!(colado("<span style=\"font-weight:700\">x</span>"), "<p><b>x</b></p>");
        assert_eq!(colado_md("- [x] a\n- [ ] b"), "<ul class=\"todo\"><li data-on=\"1\">a</li><li>b</li></ul>");
        assert_eq!(colado("<img src=foto.png><p>k</p>"), "<p>k</p>");
        assert_eq!(colado("<a href=\"javascript:1\">k</a>"), "<p>k</p>");
        assert_eq!(colado("<ul><li>a</li></ul><ul><li>b</li></ul>"), "<ul><li>a</li><li>b</li></ul>");
    }
}
