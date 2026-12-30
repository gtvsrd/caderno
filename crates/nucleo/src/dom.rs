//! Árvore de HTML em memória, lida com html5ever (as mesmas regras dos navegadores).
use html5ever::{
    Attribute, LocalName, Namespace, ParseOpts, QualName, ns, parse_document,
    interface::{ElemName, ElementFlags, NodeOrText, QuirksMode, TreeSink},
    tendril::{StrTendril, TendrilSink},
};
use std::{borrow::Cow, cell::RefCell};

pub type Id = usize;
pub enum Tipo {
    Raiz,
    Texto(String),
    El(El),
    Outro,
}
pub struct El {
    pub tag: LocalName,
    pub attrs: Vec<(LocalName, String)>,
}
pub struct No {
    pub pai: Option<Id>,
    pub filhos: Vec<Id>,
    pub tipo: Tipo,
}
pub struct Dom {
    pub nos: Vec<No>,
}
impl Default for Dom {
    fn default() -> Self {
        Self { nos: vec![No { pai: None, filhos: vec![], tipo: Tipo::Raiz }] }
    }
}
const VAZIOS: [&str; 14] = ["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr", "param"];

impl Dom {
    pub fn ler(html: &str) -> Dom {
        let d = Leitor::default();
        parse_document(d, ParseOpts::default()).one(StrTendril::from(html))
    }
    /// O `<body>` do documento lido.
    pub fn corpo(&self) -> Id {
        self.busca(0, |d, n| d.e(n, "body")).unwrap_or(0)
    }
    pub fn novo(&mut self, tipo: Tipo) -> Id {
        self.nos.push(No { pai: None, filhos: vec![], tipo });
        self.nos.len() - 1
    }
    pub fn texto(&mut self, s: impl Into<String>) -> Id {
        self.novo(Tipo::Texto(s.into()))
    }
    pub fn el(&mut self, tag: &str, attrs: &[(&str, &str)], filhos: Vec<Id>) -> Id {
        let attrs = attrs.iter().filter(|a| !(a.0 == "class" && a.1.is_empty())).map(|(k, v)| (LocalName::from(*k), v.to_string())).collect();
        let n = self.novo(Tipo::El(El { tag: LocalName::from(tag), attrs }));
        self.poe(n, filhos);
        n
    }
    pub fn poe(&mut self, pai: Id, filhos: Vec<Id>) {
        for f in filhos {
            self.solta(f);
            self.nos[f].pai = Some(pai);
            self.nos[pai].filhos.push(f);
        }
    }
    pub fn poe_em(&mut self, pai: Id, mut i: usize, filhos: Vec<Id>) {
        for f in filhos {
            self.solta(f);
            self.nos[f].pai = Some(pai);
            self.nos[pai].filhos.insert(i, f);
            i += 1;
        }
    }
    pub fn solta(&mut self, n: Id) {
        if let Some(p) = self.nos[n].pai.take() {
            self.nos[p].filhos.retain(|&x| x != n);
        }
    }
    /// Troca um nó pelos filhos dele.
    pub fn desfaz(&mut self, n: Id) {
        if let (Some(p), Some(i)) = (self.nos[n].pai, self.indice(n)) {
            let k = self.nos[n].filhos.clone();
            self.solta(n);
            self.poe_em(p, i, k);
        }
    }
    pub fn indice(&self, n: Id) -> Option<usize> {
        self.nos[self.nos[n].pai?].filhos.iter().position(|&x| x == n)
    }
    pub fn filhos(&self, n: Id) -> &[Id] {
        &self.nos[n].filhos
    }
    pub fn pai(&self, n: Id) -> Option<Id> {
        self.nos[n].pai
    }
    pub fn elem(&self, n: Id) -> Option<&El> {
        if let Tipo::El(e) = &self.nos[n].tipo { Some(e) } else { None }
    }
    pub fn dado(&self, n: Id) -> Option<&str> {
        if let Tipo::Texto(t) = &self.nos[n].tipo { Some(t) } else { None }
    }
    pub fn dado_mut(&mut self, n: Id) -> Option<&mut String> {
        if let Tipo::Texto(t) = &mut self.nos[n].tipo { Some(t) } else { None }
    }
    pub fn tag(&self, n: Id) -> &str {
        self.elem(n).map_or("", |e| &e.tag)
    }
    pub fn e(&self, n: Id, tag: &str) -> bool {
        self.tag(n) == tag
    }
    pub fn attr(&self, n: Id, k: &str) -> Option<&str> {
        self.elem(n)?.attrs.iter().find(|a| &*a.0 == k).map(|a| a.1.as_str())
    }
    pub fn poe_attr(&mut self, n: Id, k: &str, v: &str) {
        if let Tipo::El(e) = &mut self.nos[n].tipo {
            match e.attrs.iter_mut().find(|a| &*a.0 == k) {
                Some(a) => a.1 = v.into(),
                None => e.attrs.push((LocalName::from(k), v.into())),
            }
        }
    }
    pub fn tira_attr(&mut self, n: Id, k: &str) {
        if let Tipo::El(e) = &mut self.nos[n].tipo {
            e.attrs.retain(|a| &*a.0 != k);
        }
    }
    pub fn classe(&self, n: Id) -> &str {
        self.attr(n, "class").unwrap_or("")
    }
    pub fn tem(&self, n: Id, classe: &str) -> bool {
        self.classe(n).split_ascii_whitespace().any(|c| c == classe)
    }
    pub fn elementos(&self, n: Id) -> impl Iterator<Item = Id> + '_ {
        self.nos[n].filhos.iter().copied().filter(|&c| self.elem(c).is_some())
    }
    /// Descendentes em ordem de documento, sem o próprio nó.
    pub fn dentro(&self, n: Id) -> Dentro<'_> {
        Dentro { dom: self, pilha: self.nos[n].filhos.iter().rev().copied().collect() }
    }
    pub fn busca(&self, n: Id, f: impl Fn(&Dom, Id) -> bool) -> Option<Id> {
        self.dentro(n).find(|&x| f(self, x))
    }
    pub fn todos(&self, n: Id, f: impl Fn(&Dom, Id) -> bool) -> Vec<Id> {
        self.dentro(n).filter(|&x| f(self, x)).collect()
    }
    /// O próprio nó ou o antepassado mais próximo que satisfaz a condição.
    pub fn perto(&self, n: Id, f: impl Fn(&Dom, Id) -> bool) -> Option<Id> {
        let mut a = Some(n);
        while let Some(x) = a {
            if f(self, x) {
                return Some(x);
            }
            a = self.nos[x].pai;
        }
        None
    }
    pub fn conteudo(&self, n: Id) -> String {
        if let Some(t) = self.dado(n) {
            return t.into();
        }
        self.dentro(n).filter_map(|x| self.dado(x)).collect()
    }
    pub fn vizinho(&self, n: Id, passo: isize) -> Option<Id> {
        let v: Vec<Id> = self.elementos(self.pai(n)?).collect();
        let i = v.iter().position(|&x| x == n)? as isize + passo;
        v.get(usize::try_from(i).ok()?).copied()
    }
    pub fn html(&self, n: Id) -> String {
        let mut o = String::new();
        self.escreve(n, &mut o);
        o
    }
    pub fn html_de_dentro(&self, n: Id) -> String {
        let mut o = String::new();
        for &c in &self.nos[n].filhos {
            self.escreve(c, &mut o);
        }
        o
    }
    fn escreve(&self, n: Id, o: &mut String) {
        match &self.nos[n].tipo {
            Tipo::Texto(t) => {
                let cru = self.pai(n).is_some_and(|p| matches!(self.tag(p), "style" | "script"));
                if cru { o.push_str(t) } else { escapa(t, false, o) }
            }
            Tipo::El(e) => {
                o.push('<');
                o.push_str(&e.tag);
                for (k, v) in &e.attrs {
                    o.push(' ');
                    o.push_str(k);
                    o.push_str("=\"");
                    escapa(v, true, o);
                    o.push('"');
                }
                o.push('>');
                if VAZIOS.contains(&&*e.tag) {
                    return;
                }
                // Uma quebra logo no começo de <pre> some na leitura seguinte; duas preservam a primeira.
                if &*e.tag == "pre" && self.nos[n].filhos.first().and_then(|&f| self.dado(f)).is_some_and(|t| t.starts_with('\n')) {
                    o.push('\n');
                }
                for &c in &self.nos[n].filhos {
                    self.escreve(c, o);
                }
                o.push_str("</");
                o.push_str(&e.tag);
                o.push('>');
            }
            _ => {
                for &c in &self.nos[n].filhos {
                    self.escreve(c, o);
                }
            }
        }
    }
}
fn escapa(s: &str, attr: bool, o: &mut String) {
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '\u{a0}' => o.push_str("&nbsp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' if attr => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
}
pub struct Dentro<'a> {
    dom: &'a Dom,
    pilha: Vec<Id>,
}
impl Iterator for Dentro<'_> {
    type Item = Id;
    fn next(&mut self) -> Option<Id> {
        let n = self.pilha.pop()?;
        self.pilha.extend(self.dom.nos[n].filhos.iter().rev());
        Some(n)
    }
}
/// Resolve entidades como `&amp;`.
pub fn decodifica_ent(s: &str) -> String {
    if !s.contains('&') {
        return s.into();
    }
    let d = Dom::ler(&format!("<body>{}", s.replace('<', "&lt;")));
    d.conteudo(d.corpo())
}

/* ---- ligação com o html5ever ---- */
#[derive(Default)]
struct Leitor {
    dom: RefCell<Dom>,
}
#[derive(Clone)]
struct Alca {
    id: Id,
    nome: std::rc::Rc<QualName>,
}
#[derive(Debug)]
struct Nome<'a>(&'a QualName);
impl ElemName for Nome<'_> {
    fn ns(&self) -> &Namespace {
        &self.0.ns
    }
    fn local_name(&self) -> &LocalName {
        &self.0.local
    }
}
impl Leitor {
    fn alca(&self, id: Id) -> Alca {
        Alca { id, nome: std::rc::Rc::new(QualName::new(None, ns!(), LocalName::from(""))) }
    }
    fn liga(&self, pai: Id, i: Option<usize>, filho: NodeOrText<Alca>) {
        let mut d = self.dom.borrow_mut();
        match filho {
            NodeOrText::AppendNode(n) => match i {
                Some(i) => d.poe_em(pai, i, vec![n.id]),
                None => d.poe(pai, vec![n.id]),
            },
            NodeOrText::AppendText(t) => {
                let antes = match i {
                    Some(0) => None,
                    Some(i) => Some(d.nos[pai].filhos[i - 1]),
                    None => d.nos[pai].filhos.last().copied(),
                };
                if let Some(s) = antes.and_then(|a| d.dado_mut(a)) {
                    s.push_str(&t);
                    return;
                }
                let n = d.texto(t.to_string());
                match i {
                    Some(i) => d.poe_em(pai, i, vec![n]),
                    None => d.poe(pai, vec![n]),
                }
            }
        }
    }
}
impl TreeSink for Leitor {
    type Handle = Alca;
    type Output = Dom;
    type ElemName<'a> = Nome<'a>;
    fn finish(self) -> Dom {
        self.dom.into_inner()
    }
    fn parse_error(&self, _: Cow<'static, str>) {}
    fn get_document(&self) -> Alca {
        self.alca(0)
    }
    fn elem_name<'a>(&'a self, t: &'a Alca) -> Nome<'a> {
        Nome(&t.nome)
    }
    fn create_element(&self, nome: QualName, attrs: Vec<Attribute>, _: ElementFlags) -> Alca {
        let el = El { tag: nome.local.clone(), attrs: attrs.into_iter().map(|a| (a.name.local, a.value.to_string())).collect() };
        let id = self.dom.borrow_mut().novo(Tipo::El(el));
        Alca { id, nome: std::rc::Rc::new(nome) }
    }
    fn create_comment(&self, _: StrTendril) -> Alca {
        self.alca(self.dom.borrow_mut().novo(Tipo::Outro))
    }
    fn create_pi(&self, _: StrTendril, _: StrTendril) -> Alca {
        self.alca(self.dom.borrow_mut().novo(Tipo::Outro))
    }
    fn append(&self, pai: &Alca, filho: NodeOrText<Alca>) {
        self.liga(pai.id, None, filho)
    }
    fn append_based_on_parent_node(&self, el: &Alca, anterior: &Alca, filho: NodeOrText<Alca>) {
        let tem = self.dom.borrow().pai(el.id).is_some();
        if tem { self.append_before_sibling(el, filho) } else { self.append(anterior, filho) }
    }
    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}
    fn get_template_contents(&self, t: &Alca) -> Alca {
        t.clone()
    }
    fn same_node(&self, x: &Alca, y: &Alca) -> bool {
        x.id == y.id
    }
    fn set_quirks_mode(&self, _: QuirksMode) {}
    fn append_before_sibling(&self, irmao: &Alca, novo: NodeOrText<Alca>) {
        let (pai, i) = {
            let d = self.dom.borrow();
            (d.pai(irmao.id), d.indice(irmao.id))
        };
        if let Some(p) = pai {
            self.liga(p, i, novo)
        }
    }
    fn add_attrs_if_missing(&self, t: &Alca, attrs: Vec<Attribute>) {
        let mut d = self.dom.borrow_mut();
        for a in attrs {
            if d.attr(t.id, &a.name.local).is_none() {
                d.poe_attr(t.id, &a.name.local, &a.value);
            }
        }
    }
    fn remove_from_parent(&self, t: &Alca) {
        self.dom.borrow_mut().solta(t.id)
    }
    fn reparent_children(&self, n: &Alca, novo: &Alca) {
        let mut d = self.dom.borrow_mut();
        let k = d.nos[n.id].filhos.clone();
        d.poe(novo.id, k)
    }
}
