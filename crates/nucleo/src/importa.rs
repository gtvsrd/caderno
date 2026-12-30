//! Importação de uma exportação do Notion (HTML ou Markdown e CSV).
use crate::{
    converte::{Alvo, Contexto, Conversor, InfoNo, junta_listas, resolve_url, texto_solto},
    data::{ler_data, ler_num},
    dom::{Dom, Id, decodifica_ent},
    modelo::*,
    texto::*,
    zipe::{Arquivo, expandir},
};
use rayon::prelude::*;
use regex::Regex;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        LazyLock,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
};

pub type Progresso<'a> = &'a (dyn Fn(&str, f64) + Sync);
pub struct Importado {
    pub paginas: Vec<Pagina>,
    pub anexos: Vec<(Anexo, Arquivo)>,
    pub relatorio: Relatorio,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Especie {
    Pagina,
    Banco,
    Pasta,
}
#[derive(Default)]
struct Fontes {
    html: Option<String>,
    md: Option<String>,
    csv: Option<String>,
    todas: Option<String>,
}
impl Fontes {
    fn textos(&self) -> impl Iterator<Item = &String> {
        [&self.html, &self.md, &self.csv, &self.todas].into_iter().flatten()
    }
}
struct No {
    chave: String,
    especie: Especie,
    titulo: String,
    h: Option<String>,
    filhos: Vec<usize>,
    pai: Option<usize>,
    f: Fontes,
    icone: Option<Result<String, String>>, // Ok: emoji; Err: endereço da imagem
}
struct Mundo {
    arqs: Vec<Arquivo>,
    no_de: Vec<Option<usize>>,
    por_caminho: HashMap<String, usize>,
    por_nome: HashMap<String, usize>,
    nos: Vec<No>,
    por_hash: HashMap<String, usize>,
    raizes: Vec<usize>,
}
static RE_TITULO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?s)<h1 class="page-title"[^>]*>(.*?)</h1>"#).unwrap());
static RE_ICONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?s)<div class="page-header-icon[^>]*>(.*?)</div>"#).unwrap());
static RE_SRC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<img[^>]*src="([^"]+)""#).unwrap());
static RE_BR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>").unwrap());
static RE_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
static RE_SO_BANCO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"class="page-body">\s*<table class="collection-content""#).unwrap());
static RE_BARRA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\([^\w\s])").unwrap());
static RE_REL: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(r"(?:^|, )((?:(?!, ).)*?) \(((?:https://www\.notion\.(?:so|com)/|(?:[^()\s]|\([^()\s]*\))*?\.(?:md|csv|html))[^()\s]*)\)").unwrap()
});
static RE_TEM_REL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" \([^\s]*\.(md|csv|html)\)|\(https://www\.notion\.(so|com)/").unwrap());
static RE_ARQS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.[0-9A-Za-z_]{2,5}(,|$)").unwrap());
static RE_NOMEADA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(status|tags?|tipo|type|categor|priori|etapa|stage|fase|área|area|gênero|genre)").unwrap());
static RE_COR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:select-value-color|status-value-color|value-color)-([0-9A-Za-z_]+)").unwrap());

fn corta_body(s: &str) -> &str {
    match s.find("<body").and_then(|i| s[i..].find('>').map(|k| i + k + 1)) {
        Some(i) => &s[i..],
        None => s,
    }
}
fn ler_doc(s: &str) -> Dom {
    let c = corta_body(s);
    let mut t = String::with_capacity(c.len() + 6);
    t.push_str("<body>");
    t.push_str(c);
    Dom::ler(&t)
}

impl Mundo {
    fn novo(arqs: Vec<Arquivo>, tick: Progresso) -> Result<Mundo, String> {
        let mut w = Mundo {
            no_de: vec![None; arqs.len()],
            por_caminho: arqs.iter().enumerate().map(|(i, a)| (a.path.clone(), i)).collect(),
            por_nome: arqs.iter().enumerate().map(|(i, a)| (base(&a.path).to_string(), i)).collect(),
            arqs,
            nos: vec![],
            por_hash: HashMap::new(),
            raizes: vec![],
        };
        let docs: Vec<usize> = (0..w.arqs.len()).filter(|&i| matches!(ext(&w.arqs[i].path).as_str(), "md" | "markdown" | "html" | "csv")).collect();
        let feitos = AtomicUsize::new(0);
        let textos: Vec<Result<String, String>> = docs.par_iter().map(|&i| {
            let t = w.arqs[i].texto();
            let k = feitos.fetch_add(1, Relaxed) + 1;
            if k % 50 == 0 { tick("Lendo as páginas…", k as f64 / docs.len() as f64) }
            t
        }).collect();
        let mut por_chave: HashMap<String, usize> = HashMap::new();
        let mut por_simples: HashMap<String, Vec<usize>> = HashMap::new();
        for (&i, t) in docs.iter().zip(textos) {
            let (t, path) = (t?, w.arqs[i].path.clone());
            let x = ext(&path);
            if base(&path) == "index.html" && !(t.contains("<article") && t.contains("class=\"page")) {
                continue; // índice gerado pelo Notion, não é uma página
            }
            let todas = x == "csv" && path.ends_with("_all.csv");
            let chave = if todas { &path[..path.len() - 8] } else { &path[..path.len() - x.len() - 1] };
            let n = match por_chave.get(chave) {
                Some(&n) => n,
                None => w.cria(chave, Especie::Pagina, &mut por_chave, &mut por_simples),
            };
            w.no_de[i] = Some(n);
            let f = &mut w.nos[n].f;
            *(if todas { &mut f.todas } else if x == "csv" { &mut f.csv } else if x == "html" { &mut f.html } else { &mut f.md }) = Some(t);
        }
        w.nos.par_iter_mut().for_each(|n| {
            if n.f.csv.is_some() || n.f.todas.is_some() { n.especie = Especie::Banco }
            if let Some(t) = &n.f.html {
                if let Some(a) = RE_TITULO.captures(t) {
                    let s = RE_BR.replace_all(&a[1], " ");
                    let s = um_espaco(&decodifica_ent(&RE_TAG.replace_all(&s, ""))); // negrito ou cor no meio do título não separa palavras
                    n.titulo = if s.is_empty() { "Sem título".into() } else { s };
                }
                if let Some(i) = RE_ICONE.captures(t) {
                    n.icone = Some(match RE_SRC.captures(&i[1]) {
                        Some(s) => Err(decodifica_ent(&s[1])),
                        None => Ok(apara(&decodifica_ent(&RE_TAG.replace_all(&i[1], " "))).to_string()),
                    });
                }
                if RE_SO_BANCO.is_match(t) { n.especie = Especie::Banco }
            } else if let Some(a) = n.f.md.as_ref().and_then(|t| t.trim_start().lines().next()).and_then(|l| l.strip_prefix("# ")) {
                n.titulo = apara(&RE_BARRA.replace_all(a, "$1")).to_string();
            }
        });
        let total = w.nos.len();
        for n in 0..total {
            w.anexa(n, &mut por_chave, &mut por_simples);
        }
        while w.raizes.len() == 1 && w.nos[w.raizes[0]].especie == Especie::Pasta {
            w.raizes = w.nos[w.raizes[0]].filhos.clone();
            for &r in &w.raizes {
                w.nos[r].pai = None;
            }
        }
        if w.nos.is_empty() {
            return Err("Não encontrei páginas do Notion aqui. Exporte em HTML ou em Markdown e CSV; a exportação em PDF não funciona.".into());
        }
        let nos = &w.nos;
        let ordem: Vec<Vec<usize>> = (0..nos.len()).into_par_iter().map(|i| w.ordena(&nos[i].filhos, Some(i))).collect();
        w.raizes = w.ordena(&w.raizes, None);
        for (n, o) in w.nos.iter_mut().zip(ordem) {
            n.filhos = o;
        }
        for i in 0..w.nos.len() {
            if let Some(h) = w.nos[i].h.clone() { w.por_hash.entry(h).or_insert(i); }
        }
        Ok(w)
    }
    fn cria(&mut self, chave: &str, especie: Especie, pc: &mut HashMap<String, usize>, ps: &mut HashMap<String, Vec<usize>>) -> usize {
        let b = base(chave);
        let t = sem_hash(b);
        let i = self.nos.len();
        pc.insert(chave.into(), i);
        ps.entry(chave.split('/').map(sem_hash).collect::<Vec<_>>().join("/")).or_default().push(i);
        self.nos.push(No { chave: chave.into(), especie, titulo: if t.is_empty() { "Sem título".into() } else { t.into() }, h: hash_final(b).map(|h| h.1), filhos: vec![], pai: None, f: Fontes::default(), icone: None });
        i
    }
    fn anexa(&mut self, n: usize, pc: &mut HashMap<String, usize>, ps: &mut HashMap<String, Vec<usize>>) {
        let dir = dir_de(&self.nos[n].chave).to_string();
        let dono = if dir.is_empty() {
            None
        } else if let Some(&d) = pc.get(&dir) {
            Some(d)
        } else {
            let c: Vec<usize> = ps.get(&dir.split('/').map(sem_hash).collect::<Vec<_>>().join("/")).into_iter().flatten().copied().filter(|&m| m != n).collect();
            if c.is_empty() {
                let p = self.cria(&dir, Especie::Pasta, pc, ps);
                self.anexa(p, pc, ps);
                Some(p)
            } else {
                let cita = self.nos[n].h.as_ref().filter(|_| c.len() > 1).and_then(|h| c.iter().copied().find(|&m| self.nos[m].f.textos().any(|t| t.contains(h.as_str()))));
                cita.or_else(|| c.iter().copied().find(|&m| self.nos[m].especie == Especie::Banco && self.nos[n].especie == Especie::Pagina)).or(Some(c[0]))
            }
        };
        self.nos[n].pai = dono;
        match dono {
            Some(d) => self.nos[d].filhos.push(n),
            None => self.raizes.push(n),
        }
    }
    /// Os filhos aparecem na ordem em que a página os cita; os demais, em ordem alfabética.
    fn ordena(&self, l: &[usize], dono: Option<usize>) -> Vec<usize> {
        let t = dono.map(|d| &self.nos[d]).filter(|d| d.especie == Especie::Pagina).and_then(|d| d.f.textos().next()).map_or("", |s| s.as_str());
        let mut v: Vec<(usize, usize)> = l.iter().map(|&n| {
            let no = &self.nos[n];
            let p = if t.is_empty() { None } else { t.find(&no.h.clone().unwrap_or_else(|| codifica(base(&no.chave)))) };
            (p.unwrap_or(usize::MAX), n)
        }).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| compara(&self.nos[a.1].titulo, &self.nos[b.1].titulo)));
        v.into_iter().map(|x| x.1).collect()
    }
    fn resolve(&self, href: &str, dir: &str) -> Alvo {
        let href = apara(href);
        if let Some(a) = resolve_url(href) {
            if let Alvo::Url(Some(u)) = &a {
                let l = u.to_ascii_lowercase();
                if let Some(r) = l.strip_prefix("https://") {
                    let host = r.split('/').next().unwrap_or("");
                    if ["notion.so", "notion.site", "notion.com"].iter().any(|d| host == *d || host.strip_suffix(d).is_some_and(|p| p.ends_with('.') && !p[..p.len() - 1].contains('.'))) {
                        if let Some(&n) = hash_final(l.split(['?', '#']).next().unwrap()).and_then(|h| self.por_hash.get(&h.1)) {
                            return Alvo::No(n);
                        }
                    }
                }
            }
            return a;
        }
        let dec = decodifica(href.split(['#', '?']).next().unwrap());
        let p = nfc(&dec);
        let junta = |d: &str| {
            let mut o: Vec<&str> = if d.is_empty() { vec![] } else { d.split('/').collect() };
            for s in p.split('/') {
                match s {
                    ".." => { o.pop(); }
                    "" | "." => {}
                    s => o.push(s),
                }
            }
            o.join("/")
        };
        let mut f = self.por_caminho.get(&junta(dir)).or_else(|| self.por_caminho.get(&junta("")));
        if f.is_none() {
            let b = base(&p);
            let b = b.rsplit_once('.').map_or(b, |x| x.0);
            if let Some(&n) = hash_final(b.strip_suffix("_all").unwrap_or(b)).and_then(|h| self.por_hash.get(&h.1)) {
                return Alvo::No(n);
            }
            f = self.por_nome.get(base(&p));
        }
        match f {
            Some(&f) => self.no_de[f].map_or(Alvo::Arq(f), Alvo::No),
            None => Alvo::Falta(p.into()),
        }
    }
}

/* ---- tabelas ---- */
#[derive(Clone, Default, Debug)]
struct Cel {
    t: String,
    o: Option<Vec<String>>,
    l: Option<Vec<(String, String)>>,
    check: bool,
    dir: Option<String>,
}
impl Cel {
    fn de(t: &str) -> Self {
        Cel { t: t.into(), ..Default::default() }
    }
}
#[derive(Clone, Default, Debug)]
struct Col {
    nome: String,
    dica: String,
    tipo: &'static str,
}
#[derive(Clone, Default)]
struct Lin {
    cels: Vec<Cel>,
    no: Option<usize>,
}
#[derive(Clone, Default)]
struct Tab {
    cols: Vec<Col>,
    lins: Vec<Lin>,
    cores: HashMap<String, String>,
    dir: String,
    tpos: usize,
}
pub fn ler_csv(s: &str) -> Vec<Vec<String>> {
    let (mut linhas, mut l, mut c, mut aspas) = (vec![], vec![], String::new(), false);
    let mut i = s.chars().peekable();
    while let Some(h) = i.next() {
        if aspas {
            if h != '"' {
                c.push(h)
            } else if i.next_if_eq(&'"').is_some() {
                c.push('"')
            } else {
                aspas = false
            }
        } else {
            match h {
                '"' => aspas = true,
                ',' => l.push(std::mem::take(&mut c)),
                '\n' => {
                    l.push(std::mem::take(&mut c));
                    linhas.push(std::mem::take(&mut l));
                }
                '\r' => {}
                h => c.push(h),
            }
        }
    }
    if !c.is_empty() || !l.is_empty() {
        l.push(c);
        linhas.push(l);
    }
    linhas
}
fn tipa(w: &Mundo, cols: &mut [Col], lins: &mut [Lin], dir: &str) {
    for i in 0..cols.len() {
        if i == 0 {
            cols[0].tipo = "title";
            continue;
        }
        if cols[i].tipo == "check" {
            continue;
        }
        let mut cs: Vec<&mut Cel> = lins.iter_mut().filter_map(|l| l.cels.get_mut(i)).filter(|c| !c.t.is_empty()).collect();
        cols[i].tipo = 'tipo: {
            if cs.iter().any(|c| c.o.is_some()) {
                break 'tipo if cs.iter().any(|c| c.o.as_ref().is_some_and(|o| o.len() > 1)) { "multi" } else { "select" };
            }
            if cs.iter().any(|c| c.l.is_some()) {
                break 'tipo "links";
            }
            if cs.is_empty() {
                break 'tipo "text";
            }
            if cs.iter().all(|c| c.t == "Yes" || c.t == "No") {
                break 'tipo "check";
            }
            if cs.iter().all(|c| ler_data(&c.t).is_some()) {
                break 'tipo "date";
            }
            if cs.iter().all(|c| ler_num(&c.t).is_some()) {
                break 'tipo "num";
            }
            if cs.iter().all(|c| e_http(&c.t)) {
                break 'tipo "url";
            }
            if cs.iter().any(|c| RE_TEM_REL.is_match(&c.t)) {
                let l: Vec<Vec<(String, String)>> = cs.iter().map(|c| RE_REL.captures_iter(&c.t).flatten().map(|m| (m[1].to_string(), m[2].to_string())).collect()).collect();
                if l.iter().any(|l| !l.is_empty()) {
                    for (c, l) in cs.iter_mut().zip(l) {
                        if !l.is_empty() { c.l = Some(l) }
                    }
                    break 'tipo "links";
                }
            }
            let partes = |t: &str| t.split(',').map(|h| h.trim_start().to_string()).collect::<Vec<_>>();
            if cs.iter().all(|c| RE_ARQS.is_match(&c.t) && partes(&c.t).iter().all(|h| matches!(w.resolve(h, dir), Alvo::Arq(_) | Alvo::Url(Some(_))))) {
                for c in &mut cs {
                    c.l = Some(partes(&c.t).into_iter().map(|h| (base(&decodifica(&h)).to_string(), h)).collect());
                }
                break 'tipo "files";
            }
            let ps: Vec<&str> = cs.iter().flat_map(|c| c.t.split(", ")).collect();
            let dp = ps.iter().collect::<HashSet<_>>().len();
            let dv = cs.iter().map(|c| &c.t).collect::<HashSet<_>>().len();
            let curto = ps.iter().all(|p| p.encode_utf16().count() <= 36) && !cs.iter().any(|c| c.t.contains('\n'));
            let nomeada = RE_NOMEADA.is_match(&cols[i].nome);
            if curto && cs.iter().any(|c| c.t.contains(", ")) && (nomeada || ps.len() as f64 >= dp as f64 * 1.6 && dp <= 60) {
                for c in &mut cs {
                    c.o = Some(c.t.split(", ").map(str::to_string).collect());
                }
                break 'tipo "multi";
            }
            if curto && (nomeada || cs.len() >= 4 && dv as f64 <= (cs.len() as f64 * 0.6).min(20.0)) {
                for c in &mut cs {
                    c.o = Some(vec![c.t.clone()]);
                }
                break 'tipo "select";
            }
            "text"
        };
    }
}
/// Texto de uma célula. O Notion às vezes põe `<br>` seguido de quebra de linha: é uma quebra só.
fn texto_cel(d: &Dom, n: Id, o: &mut String) {
    if let Some(t) = d.dado(n) {
        o.push_str(t);
        return;
    }
    let k = d.filhos(n);
    for (i, &c) in k.iter().enumerate() {
        if d.e(c, "br") {
            if !k.get(i + 1).and_then(|&x| d.dado(x)).is_some_and(|t| t.starts_with('\n')) { o.push('\n') }
        } else {
            texto_cel(d, c, o)
        }
    }
}
fn cel_html(d: &Dom, td: Id, cores: &mut HashMap<String, String>) -> Cel {
    let tx = |n: Id| {
        let mut o = String::new();
        texto_cel(d, n, &mut o);
        apara(&o).to_string()
    };
    let o: Vec<String> = d.todos(td, |d, n| d.tem(n, "selected-value") || d.tem(n, "status-value")).into_iter().map(|n| {
        let t = tx(n);
        if let Some(c) = RE_COR.captures(d.classe(n)) { cores.insert(t.clone(), c[1].into()); }
        t
    }).collect();
    if !o.is_empty() {
        return Cel { t: o.join(", "), o: Some(o), ..Default::default() };
    }
    if let Some(c) = d.busca(td, |d, n| d.tem(n, "checkbox")) {
        return Cel { t: if d.tem(c, "checkbox-on") { "Yes" } else { "No" }.into(), check: true, ..Default::default() };
    }
    let t = tx(td);
    if let Some(m) = d.busca(td, |d, n| d.e(n, "time")) {
        let m = tx(m);
        if m == t {
            return Cel::de(apara(m.strip_prefix('@').unwrap_or(&m)));
        }
    }
    let l: Vec<(String, String)> = d.todos(td, |d, n| d.e(n, "a") && d.attr(n, "href").is_some() || d.e(n, "img") && d.attr(n, "src").is_some()).into_iter()
        .filter(|&n| d.perto(n, |d, x| d.tem(x, "icon")).is_none() && !(d.e(n, "img") && d.perto(n, |d, x| d.e(x, "a")).is_some()))
        .map(|n| {
            let h = d.attr(n, "href").or(d.attr(n, "src")).unwrap_or("").to_string();
            let t = tx(n);
            (if t.is_empty() { base(&decodifica(&h)).to_string() } else { t }, h)
        }).collect();
    if l.is_empty() {
        return Cel::de(&t);
    }
    Cel { t: if t.is_empty() { l.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", ") } else { t }, l: Some(l), ..Default::default() }
}
fn dica_svg(d: &Dom, n: Id) -> String {
    d.busca(n, |d, x| d.e(x, "svg")).map(|s| d.classe(s).to_string()).unwrap_or_default()
}
fn celulas(d: &Dom, tr: Id) -> Vec<Id> {
    d.elementos(tr).filter(|&x| matches!(d.tag(x), "td" | "th")).collect()
}
fn tab_html(w: &Mundo, d: &Dom, t: Id, dir: &str) -> Tab {
    let mut r = Tab { dir: dir.into(), ..Default::default() };
    if let Some(h) = d.busca(t, |d, n| d.e(n, "thead")) {
        r.cols = d.todos(h, |d, n| d.e(n, "th")).into_iter().map(|n| Col { nome: apara(&d.conteudo(n)).into(), dica: dica_svg(d, n), tipo: "" }).collect();
    }
    let trs: Vec<Id> = d.todos(t, |d, n| d.e(n, "tr") && d.pai(n).is_some_and(|p| d.e(p, "tbody")));
    let ti = trs.first().and_then(|&tr| celulas(d, tr).iter().position(|&c| d.tem(c, "cell-title"))).unwrap_or(0);
    for tr in trs {
        let tds = celulas(d, tr);
        let mut cels: Vec<Cel> = tds.iter().map(|&c| cel_html(d, c, &mut r.cores)).collect();
        for (i, c) in cels.iter().enumerate() {
            if c.check && i < r.cols.len() { r.cols[i].tipo = "check" }
        }
        let no = tds.get(ti).and_then(|&c| d.busca(c, |d, n| d.e(n, "a") && d.attr(n, "href").is_some())).and_then(|a| match w.resolve(d.attr(a, "href").unwrap(), dir) {
            Alvo::No(n) => Some(n),
            _ => None,
        });
        if ti < cels.len() {
            cels[..=ti].rotate_right(1);
            cels[0].l = None;
        }
        r.lins.push(Lin { cels, no });
    }
    if ti < r.cols.len() { r.cols[..=ti].rotate_right(1) }
    r.tpos = ti;
    tipa(w, &mut r.cols, &mut r.lins, dir);
    r
}
/// Propriedades escritas no topo de uma página em Markdown, e o texto que vem depois delas.
fn cabeca_md(t: &str, cols: Option<&[Col]>) -> (Vec<(String, String)>, String) {
    let t = t.replace('\r', "");
    let l: Vec<&str> = t.split('\n').collect();
    let mut i = 0;
    let pula = |mut i: usize| {
        while i < l.len() && apara(l[i]).is_empty() { i += 1 }
        i
    };
    i = pula(i);
    if l.get(i).is_some_and(|x| x.starts_with("# ")) { i += 1 }
    i = pula(i);
    let mut p: Vec<(String, String)> = vec![];
    if let Some(cols) = cols {
        let s = i;
        while i < l.len() && !apara(l[i]).is_empty() {
            if let Some(c) = cols.iter().find(|c| l[i].strip_prefix(c.nome.as_str()).is_some_and(|r| r.starts_with(':'))) {
                p.push((c.nome.clone(), apara(&l[i][c.nome.len() + 1..]).into()));
            } else if let Some(u) = p.last_mut() {
                u.1.push('\n');
                u.1.push_str(l[i]);
            } else {
                break;
            }
            i += 1;
        }
        if p.is_empty() { i = s }
    }
    (p, l[i..].join("\n"))
}
fn tab_csv(w: &Mundo, n: usize, a: Option<&Tab>) -> Tab {
    let no = &w.nos[n];
    let dir = dir_de(&no.chave).to_string();
    let main = ler_csv(no.f.csv.as_ref().or(no.f.todas.as_ref()).unwrap());
    let cheia = if no.f.csv.is_some() { no.f.todas.as_ref().map(|t| ler_csv(t)) } else { None };
    let vazia = vec![];
    let h = main.first().unwrap_or(&vazia);
    let cheia = cheia.as_ref().unwrap_or(&main);
    let fh = cheia.first().unwrap_or(&vazia);
    let mut nomes: Vec<String> = h.clone();
    nomes.extend(fh.iter().filter(|x| !h.contains(x)).cloned());
    let (usa, uh) = if cheia.len() >= main.len() { (cheia, fh) } else { (&main, h) };
    let at: Vec<Option<usize>> = nomes.iter().map(|x| uh.iter().position(|y| y == x)).collect();
    let mut lins: Vec<Lin> = usa.iter().skip(1).filter(|r| r.len() > 1 || !r[0].is_empty()).map(|r| Lin { cels: at.iter().map(|k| Cel::de(apara(k.and_then(|k| r.get(k)).map_or("", |s| s)))).collect(), no: None }).collect();
    let mut livres: HashMap<String, Vec<usize>> = HashMap::new();
    for &k in no.filhos.iter().filter(|&&k| w.nos[k].especie == Especie::Pagina) {
        livres.entry(fold(&w.nos[k].titulo)).or_default().push(k);
    }
    // A coluna de título nem sempre é a primeira: vale a do HTML ou, sem ele, a que mais bate com os nomes das páginas.
    let ti = a.and_then(|a| a.cols.first()).and_then(|c| nomes.iter().position(|n| *n == c.nome)).unwrap_or_else(|| {
        let (mut melhor, mut ti) = (0, 0);
        for i in 0..nomes.len() {
            let q = lins.iter().filter(|r| !r.cels[i].t.is_empty() && livres.contains_key(&fold(&r.cels[i].t))).count();
            if q > melhor { (melhor, ti) = (q, i) }
        }
        ti
    });
    if !nomes.is_empty() {
        nomes[..=ti].rotate_right(1);
        for r in &mut lins {
            r.cels[..=ti].rotate_right(1)
        }
    }
    let mut cols: Vec<Col> = nomes.iter().map(|n| Col { nome: n.clone(), dica: a.and_then(|a| a.cols.iter().find(|c| c.nome == *n)).map(|c| c.dica.clone()).unwrap_or_default(), tipo: "" }).collect();
    for r in &mut lins {
        let t = fold(&r.cels[0].t);
        let k = if livres.get(&t).is_some_and(|c| !c.is_empty()) { t } else if t.is_empty() { if livres.contains_key("untitled") { "untitled".into() } else { "sem titulo".into() } } else { continue };
        let Some(c) = livres.get_mut(&k).filter(|c| !c.is_empty()) else { continue };
        let mut melhor = 0;
        if c.len() > 1 {
            let mut top = -1;
            for (i, &k) in c.iter().enumerate() {
                let Some(m) = &w.nos[k].f.md else { continue };
                let q = cabeca_md(m, Some(&cols)).0.iter().filter(|x| nomes.iter().position(|n| *n == x.0).is_some_and(|i| r.cels[i].t == x.1)).count() as i32;
                if q > top { (top, melhor) = (q, i) }
            }
        }
        r.no = Some(c.remove(melhor));
    }
    tipa(w, &mut cols, &mut lins, &dir);
    Tab { cols, lins, cores: HashMap::new(), dir, tpos: ti }
}

/* ---- importação ---- */
type Embutida = (usize, Id); // página e tabela onde o banco aparece por inteiro
struct Obra<'a> {
    w: &'a Mundo,
    ids: Vec<String>,
    anexos: Vec<Anexo>,
    usado: Vec<AtomicBool>,
    pgs: Vec<Pagina>,
    onde: HashMap<String, usize>,
    linhas_de: HashMap<String, Vec<usize>>,
    avisos: Vec<Aviso>,
    ja: HashSet<(String, String)>,
    atual: String,
    agora: f64,
}
struct Linha {
    no: Option<usize>,
    t: String,
    m: HashMap<String, Cel>,
    solta: bool,
}
fn dica_tipo(d: &str) -> Option<&'static str> {
    Some(match d.split(' ').next()? {
        "typesDate" => "date",
        "typesSelect" | "typesStatus" => "select",
        "typesMultipleSelect" => "multi",
        "typesCheckbox" => "check",
        "typesNumber" => "num",
        "typesUrl" => "url",
        "typesRelation" => "rel",
        "typesFile" => "file",
        _ => return None,
    })
}
fn nota_titulo(s: &str) -> String {
    let t = fold(s);
    if t == "untitled" || t == "sem titulo" { String::new() } else { apara(&t).to_string() }
}
impl Obra<'_> {
    fn aviso(&mut self, tipo: &str, texto: String) {
        if self.ja.insert((self.atual.clone(), texto.clone())) {
            self.avisos.push(Aviso { tipo: tipo.into(), texto, pagina: self.atual.clone() })
        }
    }
    fn arq(&self, a: usize) -> &Anexo {
        self.usado[a].store(true, Relaxed);
        &self.anexos[a]
    }
    fn nova(&mut self, p: Pagina) -> usize {
        self.onde.insert(p.id.clone(), self.pgs.len());
        self.pgs.push(Pagina { cr: self.agora, up: self.agora, ..p });
        self.pgs.len() - 1
    }
    fn vira_linha(&mut self, i: usize, banco: &str, ord: usize, props: Props) {
        let p = &mut self.pgs[i];
        if let (Some(v), Some(_)) = (&p.parent, &p.props) {
            if let Some(l) = self.linhas_de.get_mut(v) { l.retain(|&x| x != i) }
        }
        (p.parent, p.ord, p.props) = (Some(banco.into()), ord as f64, Some(props));
        self.linhas_de.entry(banco.into()).or_default().push(i);
    }
    /// Transforma uma tabela em banco de dados e liga cada linha à página dela.
    fn banco(&mut self, id: &str, d: Tab, no: Option<usize>, props: &[Vec<PropHtml>], b_csv: Option<Tab>) {
        let w = self.w;
        let dir = d.dir.clone();
        let titulo = d.cols.first().map_or("Nome", |c| &c.nome).to_string();
        let mut cores = d.cores;
        let mut cols: Vec<Col> = d.cols.into_iter().skip(1).collect();
        let n_lins = d.lins.len();
        let mut lins: Vec<Linha> = d.lins.into_iter().map(|r| {
            let mut c = r.cels.into_iter();
            let t = c.next().map(|c| c.t).unwrap_or_default();
            Linha { no: r.no, t, m: cols.iter().map(|c| c.nome.clone()).zip(c).collect(), solta: false }
        }).collect();
        let mut extra: Vec<Col> = vec![];
        if let Some(n) = no {
            let usados: HashSet<usize> = lins.iter().filter_map(|l| l.no).collect();
            for &k in &w.nos[n].filhos {
                if !usados.contains(&k) && w.nos[k].especie == Especie::Pagina {
                    let t = w.nos[k].titulo.clone();
                    self.aviso("banco", format!("“{t}” não estava na tabela exportada e foi incluída no banco de dados"));
                    lins.push(Linha { no: Some(k), t, m: HashMap::new(), solta: true });
                }
            }
        }
        fn por(l: &mut Linha, nome: &str, c: Cel, dica: &str, cols: &[Col], extra: &mut Vec<Col>) {
            if nome.is_empty() {
                return;
            }
            let tem = l.m.get(nome);
            if cols.iter().any(|x| x.nome == nome) {
                if tem.is_none_or(|x| x.t.is_empty() && x.l.is_none()) { l.m.insert(nome.into(), c); }
                return;
            }
            if !extra.iter().any(|x| x.nome == nome) { extra.push(Col { nome: nome.into(), dica: dica.into(), tipo: "" }) }
            if tem.is_none_or(|x| x.t.is_empty()) { l.m.insert(nome.into(), c); }
        }
        for l in &mut lins {
            let Some(k) = l.no else { continue };
            if w.nos[k].f.html.is_some() {
                let kd = dir_de(&w.nos[k].chave);
                for p in &props[k] {
                    cores.extend(p.cores.clone());
                    por(l, &p.nome, Cel { dir: Some(kd.into()), ..p.c.clone() }, &p.dica, &cols, &mut extra);
                }
            } else if let (true, Some(m)) = (l.solta, &w.nos[k].f.md) {
                for (n, t) in cabeca_md(m, Some(&cols)).0 {
                    por(l, &n, Cel::de(&t), "", &cols, &mut extra);
                }
            }
        }
        if let Some(b) = b_csv {
            // O CSV só completa colunas que o HTML não tem. Com nomes repetidos, a linha certa é a que mais coincide nas outras colunas.
            let novas: Vec<bool> = b.cols.iter().map(|c| !cols.iter().chain(&extra).any(|x| x.nome == c.nome)).collect();
            if novas.iter().skip(1).any(|&x| x) {
                let mut livres: Vec<usize> = (0..lins.len()).collect();
                for r in &b.lins {
                    let t = nota_titulo(&r.cels[0].t);
                    let cs: Vec<usize> = livres.iter().copied().filter(|&i| nota_titulo(&lins[i].t) == t).collect();
                    let Some(&prim) = cs.first() else { continue };
                    let mut certa = prim;
                    if cs.len() > 1 {
                        let notas: Vec<i32> = cs.iter().map(|&i| (1..b.cols.len()).filter(|&c| !novas[c]).map(|c| {
                            let h = lins[i].m.get(&b.cols[c].nome).map_or("", |x| &x.t);
                            let v = &r.cels[c].t;
                            if sem_espaco(h) == sem_espaco(v) { 1 } else if !h.is_empty() && v.starts_with(h) { 0 } else { -1 }
                        }).sum()).collect();
                        let m = *notas.iter().max().unwrap();
                        certa = cs[notas.iter().position(|&x| x == m).unwrap()];
                        if notas.iter().filter(|&&x| x == m).count() > 1 && (0..b.cols.len()).any(|c| novas[c] && !r.cels[c].t.is_empty()) {
                            let q: Vec<&str> = b.cols.iter().zip(&novas).filter(|x| *x.1).map(|x| x.0.nome.as_str()).collect();
                            self.aviso("banco", format!("Vários itens iguais chamados “{}”: confira a coluna {}", if r.cels[0].t.is_empty() { "Sem título" } else { &r.cels[0].t }, q.join(", ")));
                        }
                    }
                    livres.retain(|&i| i != certa);
                    for c in 1..b.cols.len() {
                        if novas[c] && !r.cels[c].t.is_empty() { por(&mut lins[certa], &b.cols[c].nome, Cel { l: r.cels[c].l.clone(), ..Cel::de(&r.cels[c].t) }, "", &cols, &mut extra) }
                    }
                }
            }
        }
        // O HTML do Notion duplica as quebras de linha das células; o CSV traz a contagem certa.
        if let Some(csv) = no.and_then(|n| w.nos[n].f.todas.as_ref().or(w.nos[n].f.csv.as_ref())) {
            if lins.iter().any(|l| l.m.values().any(|c| c.t.contains('\n'))) {
                let rs = ler_csv(csv);
                let mut certo = HashMap::new();
                for r in rs.iter().skip(1) {
                    for (i, v) in r.iter().enumerate().filter(|x| x.1.contains('\n')) {
                        if let Some(h) = rs[0].get(i) { certo.insert((apara(h).to_string(), sem_espaco(v)), apara(v).to_string()); }
                    }
                }
                for l in &mut lins {
                    for (n, c) in l.m.iter_mut().filter(|x| x.1.t.contains('\n')) {
                        if let Some(v) = certo.get(&(n.clone(), sem_espaco(&c.t))) { c.t = v.clone() }
                    }
                }
            }
        } else {
            let blocos = |t: &str| t.split(|c| c != '\n').map(str::len).filter(|&n| n > 0).collect::<Vec<_>>();
            let cel: Vec<&mut Cel> = lins.iter_mut().flat_map(|l| l.m.values_mut()).filter(|c| c.t.contains('\n')).collect();
            if !cel.is_empty() && cel.iter().all(|c| blocos(&c.t).iter().all(|n| n % 2 == 0)) {
                for c in cel {
                    c.t = c.t.replace("\n\n", "\n")
                }
            }
        }
        if !extra.is_empty() || lins.iter().any(|l| l.solta) {
            let quais = cols.len();
            let mut cs = vec![Col::default()];
            cs.extend(cols.iter().chain(&extra).map(|c| Col { tipo: "", ..c.clone() }));
            let mut rs: Vec<Lin> = lins.iter().map(|l| Lin { cels: cs.iter().enumerate().map(|(i, c)| if i == 0 { Cel::de(&l.t) } else { l.m.get(&c.nome).cloned().unwrap_or_default() }).collect(), no: None }).collect();
            for i in 1..cs.len() {
                if rs.iter().any(|r| r.cels[i].check) { cs[i].tipo = "check" }
            }
            tipa(w, &mut cs, &mut rs, &dir);
            for (l, r) in lins.iter_mut().zip(rs) {
                for (c, x) in cs.iter().zip(r.cels).skip(1) {
                    if let Some(m) = l.m.get_mut(&c.nome) { *m = x }
                }
            }
            cols = cs.split_off(1);
            debug_assert!(cols.len() == quais + extra.len());
        }
        let mut dbc: Vec<Coluna> = cols.iter().map(|c| {
            let mut t = match c.tipo { "links" => "rel", "files" => "file", "" | "title" => "text", t => t };
            let dica = dica_tipo(&c.dica);
            let vs: Vec<&Cel> = lins.iter().filter_map(|l| l.m.get(&c.nome)).filter(|x| !x.t.is_empty() || x.l.is_some()).collect();
            let texto = c.dica.contains("typesText");
            if texto && matches!(t, "select" | "multi" | "date" | "num") { t = "text" }
            if vs.is_empty() { t = dica.unwrap_or(t) }
            if t == "multi" && dica == Some("select") { t = "select" } else if t == "select" && dica == Some("multi") { t = "multi" }
            if t == "rel" && texto || ["typesPerson", "typesCreatedBy", "typesLastEditedBy"].iter().any(|k| c.dica.contains(k)) { t = "text" }
            if t == "rel" {
                let rs: Vec<Alvo> = vs.iter().flat_map(|x| x.l.iter().flatten().map(|l| w.resolve(&l.1, x.dir.as_deref().unwrap_or(&dir)))).collect();
                if !rs.iter().any(|r| matches!(r, Alvo::No(_))) {
                    let url = |x: &&Cel| x.l.as_ref().is_some_and(|l| l.len() == 1 && l[0].1.starts_with("http") && (dica == Some("url") || so_url(&l[0].0) == so_url(&l[0].1)));
                    t = if rs.iter().any(|r| matches!(r, Alvo::Arq(_))) { "file" } else if vs.iter().all(url) { "url" } else { "text" }
                }
            }
            Coluna { id: id_curto(), name: c.nome.clone(), tipo: t.into(), opts: None }
        }).collect();
        for (i, l) in lins.into_iter().enumerate() {
            let mut props = Props::new();
            for c in &dbc {
                if let Some(v) = l.m.get(&c.name).and_then(|x| self.valor(c, x, &dir)) { props.insert(c.id.clone(), v); }
            }
            let nosso = l.no.filter(|&k| no.is_none() || w.nos[k].pai == no || w.nos[k].pai.is_none_or(|p| w.nos[p].especie != Especie::Banco));
            let p = match nosso {
                Some(k) => self.onde[&self.ids[k]],
                None => self.nova(Pagina { id: novo_id(), title: l.t, ..Default::default() }),
            };
            self.vira_linha(p, id, i + 1, props);
        }
        let minhas = self.linhas_de.get(id).cloned().unwrap_or_default();
        for c in dbc.iter_mut().filter(|c| c.de_opcao()) {
            let mut vs: Vec<&str> = vec![];
            let mut vistos = HashSet::new();
            for &p in &minhas {
                let v = self.pgs[p].prop(&c.id);
                for x in v.as_str().into_iter().chain(v.as_array().into_iter().flatten().filter_map(|x| x.as_str())) {
                    if vistos.insert(x) { vs.push(x) }
                }
            }
            c.opts = Some(vs.into_iter().map(|v| Opcao { v: v.into(), c: cores.get(v).map_or_else(|| cor_auto(v), |c| cor_de(c)).into() }).collect());
        }
        if minhas.len() < n_lins { self.aviso("perda", format!("Banco de dados com {n_lins} linhas, mas só {} foram importadas", minhas.len())) }
        let visao = |name: &str, tipo: &str| Visao { id: id_curto(), name: name.into(), tipo: tipo.into(), ..Default::default() };
        let mut views = vec![visao("Tabela", "table")];
        // A exportação não diz qual era a visualização. Se quase todos os itens têm capa, o mais provável é uma galeria.
        let capas = minhas.iter().filter(|&&p| self.pgs[p].cover.is_some()).count();
        if capas >= 2 && capas * 4 >= minhas.len() * 3 { views.insert(0, visao("Galeria", "gal")) }
        let status = |n: &str| ["status", "etapa", "stage"].iter().any(|s| n.to_lowercase().contains(s));
        if let Some(g) = dbc.iter().find(|c| c.tipo == "select" && status(&c.name)) { views.push(Visao { group: Some(g.id.clone()), ..visao("Quadro", "board") }) }
        if let Some(g) = dbc.iter().find(|c| c.tipo == "date") { views.push(Visao { date: Some(g.id.clone()), ..visao("Calendário", "cal") }) }
        let i = self.onde[id];
        self.pgs[i].db = Some(Banco { titulo: if titulo.is_empty() { "Nome".into() } else { titulo }, tpos: Some(d.tpos).filter(|&t| t > 0), cols: dbc, views });
    }
    fn valor(&mut self, c: &Coluna, x: &Cel, dir: &str) -> Option<Value> {
        let w = self.w;
        let dir = x.dir.as_deref().unwrap_or(dir);
        if c.tipo == "check" {
            return (x.t == "Yes").then_some(Value::Bool(true));
        }
        if x.t.is_empty() && x.l.is_none() {
            return None;
        }
        Some(match c.tipo.as_str() {
            "select" => match &x.o {
                Some(o) if !o.is_empty() => json!(o.join(", ")),
                _ => json!(x.t),
            },
            "multi" => x.o.as_ref().map_or_else(|| json!(x.t.split(',').map(str::trim_start).collect::<Vec<_>>()), |o| json!(o)),
            "date" => match ler_data(&x.t) {
                Some(p) => {
                    let mut v = json!({ "a": p.a });
                    if let Some(b) = p.b { v["b"] = json!(b) }
                    let fuso = x.t.rfind('(').is_some_and(|i| x.t[i + 1..].trim_end().strip_suffix(')').is_some_and(|z| (2..=5).contains(&z.len()) && z.bytes().all(|b| b.is_ascii_uppercase())));
                    if fuso || x.t.contains("GMT") || x.t.contains("UTC") { v["raw"] = json!(x.t) }
                    v
                }
                None => json!({ "raw": x.t }),
            },
            t @ ("rel" | "file") => {
                let so = [(x.t.clone(), String::new())];
                let l: &[(String, String)] = x.l.as_deref().unwrap_or(&so);
                Value::Array(l.iter().map(|(n, h)| {
                    match if h.is_empty() { Alvo::Ancora } else { w.resolve(h, dir) } {
                        Alvo::No(k) if t == "rel" => json!({ "p": self.ids[k] }),
                        Alvo::Arq(a) => {
                            let a = self.arq(a);
                            json!({ "f": a.id, "t": a.name })
                        }
                        Alvo::Url(Some(u)) => json!({ "u": url_segura(&u).unwrap_or(u), "t": n }),
                        _ => {
                            if t == "file" || !h.is_empty() { self.aviso("falta", format!("{} “{n}” em “{}” não veio na exportação", if t == "rel" { "Relação" } else { "Arquivo" }, c.name)) }
                            json!({ "t": n })
                        }
                    }
                }).collect())
            }
            "url" => json!(x.l.as_ref().and_then(|l| l.first()).map_or(&x.t, |l| &l.1)),
            "text" => {
                // Mantém o título e o endereço de cada link: [título](endereço).
                let (mut s, mut de) = (x.t.clone(), 0);
                for (n, h) in x.l.iter().flatten() {
                    let u = match w.resolve(h, dir) {
                        Alvo::No(k) => format!("#{}", self.ids[k]),
                        Alvo::Arq(a) => format!("/arquivo/{}", self.arq(a).id),
                        Alvo::Url(Some(u)) => url_segura(&u).unwrap_or(u),
                        _ => continue,
                    };
                    let t = um_espaco(n);
                    if t.is_empty() || so_url(&t) == so_url(&u) || s.contains(&u) {
                        continue;
                    }
                    let e: String = u.chars().map(|c| match c { '(' => "%28".into(), ')' => "%29".into(), c if c.is_whitespace() => "%20".into(), c => c.to_string() }).collect();
                    let m = format!("[{t}]({e})");
                    let inteiro = RE_LINK.find(&m).is_some_and(|k| k.range() == (0..m.len()));
                    match s[de..].find(&t).filter(|_| inteiro) {
                        Some(k) => {
                            s.replace_range(de + k..de + k + t.len(), &m);
                            de += k + m.len();
                        }
                        None => s.push_str(&format!(" ({u})")),
                    }
                }
                json!(s)
            }
            _ => {
                let mut s = x.t.clone();
                for (_, h) in x.l.iter().flatten() {
                    if let Alvo::Url(Some(u)) = w.resolve(h, dir) {
                        if !s.contains(h.as_str()) && !s.contains(u.trim_start_matches("mailto:").trim_start_matches("tel:")) { s.push_str(&format!(" ({u})")) }
                    }
                }
                json!(s)
            }
        })
    }
}
#[derive(Clone)]
struct PropHtml {
    nome: String,
    dica: String,
    c: Cel,
    cores: HashMap<String, String>,
}
fn props_html(d: &Dom) -> Vec<PropHtml> {
    let Some(t) = d.busca(0, |d, n| d.e(n, "table") && d.tem(n, "properties")) else { return vec![] };
    d.todos(t, |d, n| d.e(n, "tr")).into_iter().filter_map(|r| {
        let td = d.busca(r, |d, n| d.e(n, "td"))?;
        let th = d.busca(r, |d, n| d.e(n, "th"));
        let mut cores = HashMap::new();
        let c = cel_html(d, td, &mut cores);
        Some(PropHtml { nome: th.map(|h| apara(&d.conteudo(h)).to_string()).unwrap_or_default(), dica: th.map(|h| dica_svg(d, h)).unwrap_or_default(), c, cores })
    }).collect()
}
fn e_colecao(d: &Dom, n: Id) -> bool {
    d.e(n, "table") && d.tem(n, "collection-content")
}

/// O que cada página precisa para ser convertida ao mesmo tempo que as outras.
struct Ctx<'a> {
    o: &'a Obra<'a>,
    dir: &'a str,
    dbs: &'a HashMap<Id, String>,
    avisos: Vec<(String, String)>,
}
impl Contexto for Ctx<'_> {
    fn resolve(&self, h: &str) -> Alvo {
        self.o.w.resolve(h, self.dir)
    }
    fn no(&self, n: usize) -> InfoNo {
        let k = &self.o.w.nos[n];
        InfoNo { id: self.o.ids[n].clone(), titulo: k.titulo.clone(), db: k.especie == Especie::Banco }
    }
    fn arq(&self, a: usize) -> Anexo {
        self.o.arq(a).clone()
    }
    fn aviso(&mut self, tipo: &str, texto: String) {
        self.avisos.push((tipo.into(), texto))
    }
    fn db(&mut self, t: Id) -> String {
        self.dbs.get(&t).cloned().unwrap_or_default()
    }
}
/// Texto que deveria existir na página, sem bancos de dados (conferidos à parte) nem fórmulas.
fn fora_da_conta(d: &Dom, n: Id) -> bool {
    matches!(d.tag(n), "style" | "script" | "nav" | "annotation") || e_colecao(d, n) || ["collection-title", "katex", "tex", "icon", "katex-error"].iter().any(|c| d.tem(n, c))
}
struct Pronta {
    html: String,
    avisos: Vec<(String, String)>,
}

pub fn importar(entrada: Vec<Arquivo>, agora: f64, existe: &(dyn Fn(&str) -> bool + Sync), tick: Progresso) -> Result<Importado, String> {
    tick("Abrindo o arquivo…", 0.0);
    let w = Mundo::novo(expandir(entrada, true)?, tick)?;
    let w = &w;
    let mut vivos = vec![];
    let mut pilha: Vec<usize> = w.raizes.iter().rev().copied().collect();
    while let Some(n) = pilha.pop() {
        vivos.push(n);
        pilha.extend(w.nos[n].filhos.iter().rev());
    }
    let mut vistos = HashSet::new();
    let ids: Vec<String> = w.nos.iter().map(|n| n.h.clone().filter(|h| !existe(h) && vistos.insert(h.clone())).unwrap_or_else(novo_id)).collect();
    let anexos: Vec<Anexo> = w.arqs.iter().map(|a| {
        let e = ext_limpa(&a.path);
        Anexo { id: if e.is_empty() { novo_id() } else { format!("{}.{e}", novo_id()) }, name: base(&a.path).into(), size: a.tam as u64 }
    }).collect();
    let mut o = Obra { w, ids, usado: anexos.iter().map(|_| AtomicBool::new(false)).collect(), anexos, pgs: vec![], onde: HashMap::new(), linhas_de: HashMap::new(), avisos: vec![], ja: HashSet::new(), atual: String::new(), agora };

    // Árvores de HTML e propriedades, em paralelo.
    let mut doms: Vec<Option<Dom>> = w.nos.par_iter().map(|n| n.f.html.as_ref().map(|t| ler_doc(t))).collect();
    let props: Vec<Vec<PropHtml>> = doms.par_iter().map(|d| d.as_ref().map(props_html).unwrap_or_default()).collect();

    for &n in &vivos {
        let no = &w.nos[n];
        o.atual = o.ids[n].clone();
        let mut figura = |src: &str, que: &str| match w.resolve(src, dir_de(&no.chave)) {
            Alvo::Arq(a) => Some(Figura { f: Some(o.arq(a).id.clone()), ..Default::default() }),
            Alvo::Url(Some(u)) => Some(Figura { u: Some(u), ..Default::default() }),
            _ => {
                o.aviso("falta", que.into());
                None
            }
        };
        let icon = match &no.icone {
            Some(Ok(t)) if !t.is_empty() => Some(Figura { t: Some(t.clone()), ..Default::default() }),
            Some(Err(s)) => figura(s, &format!("Ícone não veio na exportação: {}", base(&decodifica(s)))),
            _ => None,
        };
        let capa = doms[n].as_ref().and_then(|d| d.busca(0, |d, n| d.e(n, "img") && d.tem(n, "page-cover-image")).and_then(|i| d.attr(i, "src")));
        let cover = capa.and_then(|s| figura(s, "Capa não veio na exportação"));
        let irmaos = no.pai.map_or(&w.raizes, |p| &w.nos[p].filhos);
        let ord = irmaos.iter().position(|&x| x == n).unwrap_or(0) as f64 + 1.0;
        let sem = matches!(fold(&no.titulo).as_str(), "sem titulo" | "untitled");
        let id = o.ids[n].clone();
        let parent = no.pai.map(|p| o.ids[p].clone());
        o.nova(Pagina { id, title: if sem { String::new() } else { no.titulo.clone() }, parent, ord, icon, cover, ..Default::default() });
    }

    // Um banco exportado só em CSV pode aparecer dentro de outra página, onde o HTML traz tipos, cores e ordem das colunas.
    let dbs: Vec<usize> = vivos.iter().copied().filter(|&n| w.nos[n].especie == Especie::Banco).collect();
    let mut embutida: HashMap<usize, (Embutida, usize)> = HashMap::new();
    if dbs.iter().any(|&n| w.nos[n].f.html.is_none()) {
        for &n in &vivos {
            let Some(d) = &doms[n] else { continue };
            for x in d.todos(0, |d, x| d.e(x, "div") && d.tem(x, "collection-content") && d.attr(x, "id").is_some()) {
                let Some(&k) = w.por_hash.get(&d.attr(x, "id").unwrap().replace('-', "")) else { continue };
                let Some(t) = d.busca(x, e_colecao) else { continue };
                let q = d.todos(t, |d, x| d.e(x, "tr")).len();
                if w.nos[k].especie == Especie::Banco && w.nos[k].f.html.is_none() && embutida.get(&k).is_none_or(|e| q > e.1) { embutida.insert(k, ((n, t), q)); }
            }
        }
    }
    let tabs: Vec<(Tab, Option<Tab>)> = dbs.par_iter().map(|&n| {
        let no = &w.nos[n];
        let mut a = doms[n].as_ref().and_then(|d| d.busca(0, e_colecao).map(|t| tab_html(w, d, t, dir_de(&no.chave))));
        if let (None, Some(((p, t), _))) = (&a, embutida.get(&n)) { a = Some(tab_html(w, doms[*p].as_ref().unwrap(), *t, dir_de(&w.nos[*p].chave))) }
        let csv = no.f.csv.is_some() || no.f.todas.is_some();
        let mut b = csv.then(|| tab_csv(w, n, a.as_ref()));
        // Com HTML e CSV, a tabela maior manda e a outra completa o que falta.
        let b_csv = (csv && (no.f.html.is_some() || embutida.contains_key(&n))).then(|| tab_csv(w, n, None));
        if let (Some(x), Some(y)) = (&a, &mut b) {
            if y.lins.len() > x.lins.len() {
                y.cores = x.cores.clone();
                for i in 0..y.cols.len() {
                    if y.cols[i].tipo == "text" && x.cols.iter().any(|c| c.nome == y.cols[i].nome && c.tipo == "select") {
                        y.cols[i].tipo = "select";
                        for l in &mut y.lins {
                            let c = &mut l.cels[i];
                            if !c.t.is_empty() { c.o = Some(vec![c.t.clone()]) }
                        }
                    }
                }
                a = None;
            }
        }
        let mut t = a.or(b).unwrap_or_else(|| Tab { dir: dir_de(&no.chave).into(), ..Default::default() });
        if t.cols.is_empty() { t.cols.push(Col { nome: "Nome".into(), ..Default::default() }) }
        (t, b_csv)
    }).collect();
    for (&n, (t, b)) in dbs.iter().zip(tabs) {
        o.atual = o.ids[n].clone();
        let id = o.ids[n].clone();
        o.banco(&id, t, Some(n), &props, b);
    }

    // Bancos que só existem como tabela dentro de uma página.
    let mut onde_db: Vec<HashMap<Id, String>> = w.nos.iter().map(|_| HashMap::new()).collect();
    for &n in &vivos {
        let Some(d) = &doms[n] else { continue };
        let corpo = d.busca(0, |d, x| d.tem(x, "page-body")).unwrap_or(0);
        for t in d.todos(corpo, e_colecao) {
            if w.nos[n].especie == Especie::Banco && d.pai(t) == Some(corpo) {
                continue;
            }
            let caixa = d.pai(t).and_then(|p| d.perto(p, |d, x| d.e(x, "div") && d.tem(x, "collection-content")));
            let ti = match caixa {
                Some(c) => d.busca(c, |d, x| d.tem(x, "collection-title")),
                None => d.vizinho(t, -1).filter(|&x| d.tem(x, "collection-title")),
            };
            let titulo = ti.map(|x| apara(&d.conteudo(x)).to_string()).unwrap_or_default();
            let c = caixa.unwrap_or(t);
            let h = d.attr(c, "id").or_else(|| d.pai(c).and_then(|p| d.attr(p, "id"))).unwrap_or("").replace('-', "");
            let mut tab = tab_html(w, d, t, dir_de(&w.nos[n].chave));
            let e_db = |x: &usize| w.nos[*x].especie == Especie::Banco;
            let com_no = tab.lins.iter().filter(|l| l.no.is_some()).count();
            let pais: Vec<usize> = tab.lins.iter().filter_map(|l| w.nos[l.no?].pai).filter(e_db).collect();
            let dono = w.por_hash.get(&h).copied().filter(e_db)
                .or_else(|| pais.first().copied().filter(|_| pais.len() * 2 >= com_no))
                .or_else(|| if pais.is_empty() || pais.len() * 2 < com_no { w.nos[n].filhos.iter().copied().find(|k| e_db(k) && w.nos[*k].titulo == titulo) } else { None });
            o.atual = o.ids[n].clone();
            let id = match dono {
                Some(x) => {
                    let id = o.ids[x].clone();
                    let q = o.linhas_de.get(&id).map_or(0, Vec::len);
                    if q < tab.lins.len() { o.aviso("perda", format!("A tabela “{titulo}” tem {} linhas na página e {q} no banco de dados", tab.lins.len())) }
                    id
                }
                None => {
                    let id = novo_id();
                    let parent = Some(o.ids[n].clone());
                    o.nova(Pagina { id: id.clone(), title: titulo, parent, ord: 1e6, ..Default::default() });
                    if tab.cols.is_empty() { tab.cols.push(Col { nome: "Nome".into(), ..Default::default() }) }
                    o.banco(&id, tab, None, &props, None);
                    id
                }
            };
            onde_db[n].insert(t, id);
        }
    }

    // Conversão das páginas, em paralelo.
    let mut subpaginas: HashMap<&str, Vec<&str>> = HashMap::new();
    for p in o.pgs.iter().filter(|p| p.props.is_none()) {
        if let Some(q) = &p.parent { subpaginas.entry(q).or_default().push(&p.id) }
    }
    let feitas = AtomicUsize::new(0);
    let vivo: HashSet<usize> = vivos.iter().copied().collect();
    let prontas: Vec<Option<Pronta>> = doms.par_iter_mut().enumerate().map(|(n, dom)| {
        if !vivo.contains(&n) {
            return None;
        }
        let k = feitas.fetch_add(1, Relaxed) + 1;
        if k % 50 == 0 { tick("Convertendo as páginas…", k as f64 / vivos.len() as f64) }
        let r = converte_pagina(&o, n, dom.take(), &props, &onde_db[n], &subpaginas);
        r
    }).collect();
    drop(subpaginas);
    for &n in &vivos {
        let Some(r) = &prontas[n] else { continue };
        o.atual = o.ids[n].clone();
        let i = o.onde[&o.ids[n]];
        o.pgs[i].html = r.html.clone();
        for (t, x) in &r.avisos {
            o.aviso(t, x.clone())
        }
    }

    // Nenhum anexo fica de fora: os que nenhuma página usa também são guardados.
    let (mut guarda, mut soltos) = (vec![], vec![]);
    for (i, a) in w.arqs.iter().enumerate() {
        let usado = o.usado[i].load(Relaxed);
        let doc = matches!(ext(&a.path).as_str(), "md" | "markdown" | "html" | "csv");
        if !usado && (w.no_de[i].is_some() || doc) {
            continue;
        }
        if !usado { soltos.push(o.anexos[i].clone()) }
        guarda.push((o.anexos[i].clone(), a.clone()));
    }
    let relatorio = Relatorio {
        nome: String::new(),
        quando: agora,
        paginas: o.pgs.iter().filter(|p| p.db.is_none() && p.props.is_none()).count(),
        bancos: o.pgs.iter().filter(|p| p.db.is_some()).count(),
        linhas: o.pgs.iter().filter(|p| p.props.is_some()).count(),
        arquivos: guarda.len(),
        avisos: o.avisos,
        soltos,
        raizes: w.raizes.iter().map(|&r| o.ids[r].clone()).collect(),
    };
    Ok(Importado { paginas: o.pgs, anexos: guarda, relatorio })
}
fn converte_pagina(o: &Obra, n: usize, dom: Option<Dom>, props: &[Vec<PropHtml>], dbs: &HashMap<Id, String>, subs: &HashMap<&str, Vec<&str>>) -> Option<Pronta> {
    let (w, id) = (o.w, &o.ids[n]);
    let no = &w.nos[n];
    let p = &o.pgs[o.onde[id]];
    let pl = |k: &str| format!("<div class=\"pl\" data-page=\"{k}\"></div>");
    if no.especie == Especie::Pasta {
        return Some(Pronta { html: no.filhos.iter().map(|&k| pl(&o.ids[k])).collect(), avisos: vec![] });
    }
    let html = dom.is_some();
    let (d, b) = if let Some(mut d) = dom {
        let desc = d.busca(0, |d, x| d.tem(x, "page-description")).filter(|&x| !apara(&d.conteudo(x)).is_empty());
        let b = match d.busca(0, |d, x| d.tem(x, "page-body")) {
            Some(b) => b,
            None => {
                if let Some(h) = d.busca(0, |d, x| d.e(x, "header")) { d.solta(h) }
                d.corpo()
            }
        };
        if let Some(x) = desc {
            let blocos = d.elementos(x).next().is_some_and(|f| matches!(d.tag(f), "p" | "div"));
            let k = if blocos { d.filhos(x).to_vec() } else { vec![x] };
            d.poe_em(b, 0, k);
        }
        if no.especie == Especie::Banco {
            let t = d.elementos(b).find(|&x| e_colecao(&d, x));
            if let Some(t) = t { d.solta(t) }
        }
        (d, b)
    } else if let Some(t) = &no.f.md {
        // Só as propriedades que são colunas do banco saem do texto.
        let cols: Option<Vec<Col>> = no.pai.filter(|&k| w.nos[k].especie == Especie::Banco).map(|k| {
            let db = o.pgs[o.onde[&o.ids[k]]].db.as_ref();
            db.map(|d| d.cols.iter().map(|c| Col { nome: c.name.clone(), ..Default::default() }).chain([Col { nome: d.titulo.clone(), ..Default::default() }]).collect()).unwrap_or_default()
        });
        let d = crate::md::ler(&cabeca_md(t, cols.as_deref()).1);
        let b = d.corpo();
        (d, b)
    } else {
        return None;
    };
    let mut fonte = String::new();
    // Num bloco de arquivo, o Notion escreve o caminho do anexo como texto. No Caderno aparece só o nome dele.
    let caminho = |d: &Dom, n: Id| d.e(n, "a") && d.attr(n, "href").is_some_and(|h| h.contains('/') && !h.contains("://") && [h, &decodifica(h)].contains(&apara(&d.conteudo(n))));
    texto_solto(&d, b, &|d, n| fora_da_conta(d, n) || caminho(d, n), &mut fonte);
    let mut ctx = Ctx { o, dir: dir_de(&no.chave), dbs, avisos: vec![] };
    let mut c = Conversor::novo(&d, &mut ctx, no.f.md.is_some());
    let mut k = c.corpo(b);
    if html && p.props.is_none() && !props[n].is_empty() {
        let trs = props[n].iter().map(|x| {
            let (a, b) = (c.s.texto(x.nome.as_str()), c.s.texto(x.c.t.as_str()));
            let l = vec![c.s.el("th", &[], vec![a]), c.s.el("td", &[], vec![b])];
            c.s.el("tr", &[], l)
        }).collect();
        let t = c.s.el("tbody", &[], trs);
        let t = c.s.el("table", &[], vec![t]);
        k.insert(0, c.s.el("div", &[("class", "tw")], vec![t]));
    }
    let mut s = std::mem::take(&mut c.s);
    drop(c);
    let r = s.el("div", &[], vec![]);
    s.poe(r, k);
    junta_listas(&mut s, r);
    // Confere, palavra por palavra, se o texto da página chegou inteiro.
    let mut fim = String::new();
    texto_solto(&s, r, &|_, _| false, &mut fim);
    let mut citadas = HashSet::new();
    for x in s.dentro(r) {
        for a in ["data-t", "data-d", "data-n", "data-u"] {
            if let Some(v) = s.attr(x, a) {
                fim.push(' ');
                fim.push_str(v);
            }
        }
        for v in ["data-page", "data-db"].iter().filter_map(|a| s.attr(x, a)) {
            citadas.insert(v);
            fim.push(' ');
            if let Some(&i) = o.onde.get(v) { fim.push_str(&o.pgs[i].title) }
        }
    }
    let mut tem: HashMap<String, i64> = HashMap::new();
    for x in palavras(&fim) {
        *tem.entry(x).or_default() += 1;
    }
    let perdeu: Vec<String> = palavras(&fonte).into_iter().filter(|x| match tem.get_mut(x) {
        Some(q) if *q > 0 => {
            *q -= 1;
            false
        }
        _ => true,
    }).collect();
    if !perdeu.is_empty() {
        let mut v: Vec<&str> = vec![];
        for x in &perdeu {
            if !v.contains(&x.as_str()) && v.len() < 12 { v.push(x) }
        }
        ctx.avisos.push(("perda".into(), format!("{} depois da conversão: {}", quantos(perdeu.len(), "palavra não foi encontrada", "palavras não foram encontradas"), v.join(", "))));
    }
    let mut h = s.html_de_dentro(r);
    if p.props.is_some() {
        for k in subs.get(id.as_str()).into_iter().flatten().filter(|k| !citadas.contains(**k)) {
            h.push_str(&pl(k))
        }
    }
    Some(Pronta { html: h, avisos: ctx.avisos })
}
