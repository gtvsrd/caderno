//! Editor de blocos. O conteúdo salvo é HTML simples; os blocos especiais ("ilhas") guardam só atributos.
use crate::{banco::ver_banco, base::*, com, u::*};
use math_core::{LatexToMathML, MathCoreConfig, MathDisplay};
use nucleo::{
    converte::{colado, colado_md},
    modelo::*,
    realce::realca,
    texto::*,
};
use regex::Regex;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::LazyLock,
};
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::*;

const ILHA: &str = ".img,.fl,.bm,.eq,.pl,.dbe,.toc,.ico,a[data-page],hr";
const ILHA_TXT: &str = ".fl,.bm,.eq,.pl,.dbe,.toc,.ico,a[data-page],hr";
const FOLHA: &str = "p,h1,h2,h3,h4,li,.th,pre,td,th,figcaption";
const CAIXA: &str = ".ed,.cb,.tb,.ind,.col,blockquote";
/// Blocos que o cursor não atravessa: são selecionados inteiros.
const INTEIRO: &str = ".img,.fl,.bm,.eq,.pl,.dbe,.toc,hr";

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = document, js_name = execCommand)]
    fn comando_js(c: &str, tela: bool, v: &str) -> bool;
}
fn comando(c: &str, v: &str) {
    comando_js(c, false, v);
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Pos {
    i: usize,
    o: u32,
}
type Passo = (String, Option<Pos>);
struct Ed {
    pg: String,
    el: H,
    pilha: Vec<Passo>,
    volta: Vec<Passo>,
    sel: Option<H>,
    cur: Option<H>,
}
/// Onde um bloco arrastado vai cair em relação ao bloco sob o mouse.
#[derive(Clone, Copy, PartialEq)]
enum Lado {
    Antes,
    Depois,
    Direita,
}
#[derive(Clone)]
struct Cmd {
    m: Rc<Menu>,
    f: H,
    p: Pos,
}
thread_local! {
    static ED: RefCell<Option<Ed>> = const { RefCell::new(None) };
    static T_GRAVAR: Cell<i32> = const { Cell::new(0) };
    static CMD: RefCell<Option<Cmd>> = const { RefCell::new(None) };
    static MATE: LatexToMathML = LatexToMathML::new(MathCoreConfig::default(), vec![]).unwrap();
    static ARRASTA: RefCell<Option<H>> = const { RefCell::new(None) };
    static ALCA_B: RefCell<Option<H>> = const { RefCell::new(None) };
    static GUIA_A: RefCell<Option<(H, Lado)>> = const { RefCell::new(None) };
    static ALCA: H = faz_alca();
    static GUIA: H = { let g = el("div.guia"); g.set_hidden(true); g };
    static BORDA: H = faz_borda();
    static BORDA_C: RefCell<Option<H>> = const { RefCell::new(None) };
    static BS: H = faz_barra();
}
fn ed<T>(f: impl FnOnce(&mut Ed) -> T) -> Option<T> {
    ED.with_borrow_mut(|e| e.as_mut().map(f))
}
fn raiz() -> Option<H> {
    ed(|e| e.el.clone())
}
fn pagina() -> String {
    ed(|e| e.pg.clone()).unwrap_or_default()
}
pub fn aberto() -> bool {
    ED.with_borrow(|e| e.is_some())
}
pub fn fecha() {
    BS.with(|b| b.set_hidden(true));
    ALCA.with(|a| a.set_hidden(true));
    BORDA.with(|b| b.set_hidden(true));
    ED.set(None)
}
pub fn borda() -> H {
    BORDA.with(Clone::clone)
}
pub fn alca() -> H {
    ALCA.with(Clone::clone)
}
pub fn guia() -> H {
    GUIA.with(Clone::clone)
}
pub fn esconde_barra() {
    BS.with(|b| b.set_hidden(true))
}

/* ---- gravar e montar ---- */
fn serial(n: &Node) -> Option<Node> {
    let d = inerte();
    if e_texto(n) {
        return Some(d.create_text_node(&n.node_value().unwrap_or_default()).into());
    }
    let e = elem(n)?;
    let c: H = d.import_node(n).ok()?.unchecked_into();
    for a in ["contenteditable", "draggable", "data-ph", "tabindex", "spellcheck", "title", "role"] {
        c.remove_attribute(a).unwrap()
    }
    if e.perto("table").is_none() { c.remove_attribute("style").unwrap() }
    c.class_list().remove_2("sel", "cur").unwrap();
    if c.class_name().is_empty() { c.remove_attribute("class").unwrap() }
    let texto = |c: &H, t: &str| c.set_text_content(Some(t));
    let filhos_ = |c: &Node, de: &H| {
        for k in nos(de) {
            if let Some(k) = serial(&k) { c.append_child(&k).unwrap(); }
        }
    };
    let tag = e.tag_name();
    if e.m(".img") {
        let g = el_inerte("figcaption");
        if let Some(f) = e.q("figcaption") { filhos_(&g, &f) }
        c.append_child(&g).unwrap();
    } else if e.m(".ico") {
        if e.d("f").is_none() { texto(&c, &e.t()) }
    } else if e.m("a[data-page]") {
        texto(&c, &e.d("txt").filter(|t| !t.is_empty()).unwrap_or_else(|| e.t()));
        for a in ["href", "data-txt", "class"] {
            c.remove_attribute(a).unwrap()
        }
    } else if e.m(ILHA) {
    } else if tag == "PRE" {
        texto(&c, &e.t())
    } else if tag == "SPAN" && e.class_name().is_empty() || tag == "FONT" {
        let f = d.create_document_fragment();
        filhos_(&f, &e);
        return Some(f.into());
    } else {
        filhos_(&c, &e)
    }
    Some(c.into())
}
fn serializar(raiz: &H) -> String {
    let d = el_inerte("div");
    for k in nos(raiz) {
        if let Some(k) = serial(&k) { d.append_child(&k).unwrap(); }
    }
    interno(&d)
}
fn fixo(e: &H) {
    e.set_attribute("contenteditable", "false").unwrap()
}
fn formula(e: &H, x: &str) {
    let modo = if e.tag_name() == "DIV" { MathDisplay::Block } else { MathDisplay::Inline };
    if let Ok(r) = MATE.with(|m| m.convert_with_local_state(x, modo).map(|r| r.mathml)) { e.set_inner_html(&r) }
}
/// Dá vida aos blocos especiais de um trecho.
pub fn montar(raiz: &H) {
    for e in raiz.qa(".img") {
        fixo(&e);
        let cap = e.q("figcaption").unwrap_or_else(|| el("figcaption")).a("contenteditable", "true").a("data-ph", "Legenda");
        let u = e.d("f").map(|f| url_arq(&f)).or_else(|| e.d("u").filter(|u| e_http(u) || u.starts_with("data:image/"))).unwrap_or_default();
        let n = e.dd("n");
        let t = cap.t();
        let i = el("img").a("alt", if t.is_empty() { &n } else { &t }).a("loading", "lazy").a("src", &u).a("referrerpolicy", "no-referrer").a("draggable", "false");
        if let Some(w) = e.d("w") { estilo(&i, "width", &w) }
        let nu = if n.is_empty() { e.dd("u") } else { n };
        ouvir(&i, "error", com!(i; move |_: Event| troca(&i, &[el("div.lost").c(format!("Imagem indisponível: {nu}"))])));
        e.so(vec![i, cap])
    }
    for e in raiz.qa(".fl") {
        fixo(&e);
        let (f, n) = (e.dd("f"), e.d("n").filter(|n| !n.is_empty()).unwrap_or_else(|| e.dd("f")));
        match tipo_de(&f) {
            k @ ("video" | "audio") => e.so(el(k).a("controls", "").a("preload", "metadata").a("src", &url_arq(&f))),
            _ => {
                let s = e.d("s").and_then(|s| s.parse().ok()).map(tamanho).unwrap_or_default();
                e.so(el("button.file").svg("file").c(el("span").c(&n)).c(el("small").c(s)).clique(move |_| abrir_arquivo(&f, &n)))
            }
        }
    }
    for e in raiz.qa(".bm") {
        fixo(&e);
        let u = url_segura(&e.dd("u")).unwrap_or_default();
        let t = e.dd("t");
        let i = el("div.bookmark-info").c(el("div").c(if t.is_empty() { &u } else { &t })).c(e.d("d").filter(|d| !d.is_empty()).map(|d| el("div.bookmark-description").c(d))).c(el("div.bookmark-href").c(&u));
        e.so(el("a.bookmark").a("href", &u).a("target", "_blank").a("rel", "noopener noreferrer").c(i))
    }
    for e in raiz.qa(".eq") {
        fixo(&e);
        let x = e.dd("tex");
        e.set_text_content(Some(if x.is_empty() { "Equação vazia" } else { &x }));
        e.set_title("Clique para editar");
        e.set_onclick(Some(&cb(com!(e; move |_: Event| if aberto() { spawn(editar_eq(e.clone())) }))));
        if !x.is_empty() { formula(&e, &x) }
    }
    for e in raiz.qa(".pl") {
        fixo(&e);
        let p = pg(&e.dd("page"));
        e.set_hidden(p.as_ref().is_some_and(|p| !viva(p)));
        e.so(match p {
            Some(p) => el("a").a("href", &format!("#{}", p.id)).a("draggable", "false").c(icone(Some(&p))).c(el("span").c(p.nome())),
            None => el("span.lost").c("Página apagada"),
        })
    }
    for e in raiz.qa("a[data-page]") {
        fixo(&e);
        let p = pg(&e.dd("page")).filter(|p| viva(p));
        if e.d("txt").is_none() { e.poe_d("txt", &e.t()) }
        match p {
            Some(p) => {
                e.set_attribute("href", &format!("#{}", p.id)).unwrap();
                e.set_class_name("mention");
                e.so(icone(Some(&p)));
                p.nome().poe(&e)
            }
            None => e.set_class_name("mention morta"),
        }
    }
    for e in raiz.qa("a[data-f]") {
        let (f, n) = (e.dd("f"), e.dd("n"));
        e.set_attribute("href", &url_arq(&f)).unwrap();
        e.set_onclick(Some(&cb(move |x: Event| {
            x.prevent_default();
            abrir_arquivo(&f, &n)
        })))
    }
    for e in raiz.qa("a[href]:not([data-page]):not([data-f])") {
        if e.get_attribute("href").is_some_and(|h| h.starts_with('#')) {
            e.remove_attribute("target").unwrap()
        } else {
            e.clone().a("rel", "noopener noreferrer").a("target", "_blank");
        }
        if e.perto(".bm").is_none() { e.set_title("Ctrl + clique para abrir") }
    }
    for e in raiz.qa(".dbe") {
        fixo(&e);
        if e.first_child().is_none() {
            let i = e.dd("db");
            if pg(&i).is_some_and(|p| p.db.is_some()) { ver_banco(&i, true) } else { el("p.count").c("Este banco de dados não existe mais.") }.poe(&e)
        }
    }
    for e in raiz.qa(".ico") {
        fixo(&e);
        if let Some(f) = e.d("f") { e.so(el("img").a("src", &url_arq(&f)).a("alt", "")) }
        e.set_onclick(Some(&cb(com!(e; move |_: Event| if aberto() {
            icone_destaque(&e, &e)
        }))))
    }
    raiz.qa("hr").iter().for_each(fixo);
    raiz.qa(".cols").iter().for_each(ajusta_cols);
    for e in raiz.qa("pre") {
        e.set_attribute("spellcheck", "false").unwrap();
        pintar_codigo(&e)
    }
    raiz.qa(".toc").iter().for_each(fixo);
    sumario(raiz)
}
fn sumario(raiz: &H) {
    for t in raiz.qa(".toc") {
        let hs: Vec<H> = raiz.qa("h1,h2,h3,.th.h1,.th.h2,.th.h3").into_iter().filter(|h| !apara(&h.t()).is_empty()).collect();
        if hs.is_empty() {
            t.so(el("span.vz").c("Os títulos da página aparecem aqui."));
            continue;
        }
        t.so(hs.into_iter().map(|h| {
            let n = (1..=3).find(|n| h.tag_name() == format!("H{n}") || h.tem(&format!("h{n}"))).unwrap_or(1);
            let b = bt("", h.t(), move |_| {
                let o = ScrollIntoViewOptions::new();
                o.set_block(ScrollLogicalPosition::Start);
                o.set_behavior(ScrollBehavior::Smooth);
                h.scroll_into_view_with_scroll_into_view_options(&o)
            });
            px(&b, "margin-left", (n - 1) as f64 * 20.0);
            b
        }).collect::<Vec<_>>())
    }
}
fn pintar_codigo(p: &H) {
    let l = p.dd("lang");
    if l.is_empty() || l.starts_with("plain") || selecao().and_then(|s| s.anchor_node()).is_some_and(|n| p.contains(Some(&n))) {
        return;
    }
    if let Some(h) = realca(&p.t(), &l) {
        // O leitor de HTML ignora a primeira quebra de linha de um <pre>, mas não aqui: innerHTML entra já dentro dele.
        p.set_inner_html(&h)
    }
}
async fn editar_eq(e: H) {
    let Some(v) = perguntar("Equação (LaTeX)", Perg { valor: &e.dd("tex"), dica: "E = mc^2", longo: true, ..Default::default() }).await else { return };
    match apara(&v) {
        "" => tira(&e),
        v => {
            e.poe_d("tex", v);
            if let Some(m) = e.mae() { montar(&m) }
        }
    }
    gravar()
}

/* ---- cursor ---- */
fn selecao() -> Option<Selection> {
    jan().get_selection().ok().flatten()
}
fn faixa_nova() -> Range {
    doc().create_range().unwrap()
}
fn seleciona_faixa(r: &Range) {
    if let Some(s) = selecao() {
        s.remove_all_ranges().unwrap();
        s.add_range(r).unwrap()
    }
}
fn tam(t: &Node) -> u32 {
    t.unchecked_ref::<Text>().length()
}
fn folhas() -> Vec<H> {
    raiz().map(|r| r.qa(FOLHA).into_iter().filter(|f| f.perto(".dbe").is_none()).collect()).unwrap_or_default()
}
fn anda_textos(n: &Node) -> Vec<Text> {
    let w = doc().create_tree_walker_with_what_to_show(n, 4).unwrap();
    let mut o = vec![];
    while let Ok(Some(t)) = w.next_node() {
        o.push(t.unchecked_into())
    }
    o
}
/// Textos que pertencem a uma folha, sem os de listas aninhadas nem os de ilhas.
fn textos(f: &H) -> Vec<Text> {
    anda_textos(f).into_iter().filter(|t| dono(t).is_some_and(|p| p.perto(FOLHA).is_some_and(|x| igual(&x, f)) && p.perto(ILHA_TXT).is_none())).collect()
}
fn texto_de_folha(f: &H) -> String {
    textos(f).iter().map(|t| t.data()).collect()
}
fn folha_de(n: Option<&Node>) -> Option<H> {
    let f = dono(n?)?.perto(FOLHA)?;
    (raiz()?.contains(Some(&f)) && f.perto(".dbe").is_none()).then_some(f)
}
fn faixa() -> Option<Range> {
    let (s, r) = (selecao()?, raiz()?);
    if s.range_count() == 0 {
        return None;
    }
    let f = s.get_range_at(0).ok()?;
    (r.contains(Some(&f.common_ancestor_container().ok()?)) && dono(&ini(&f).0)?.perto(".dbe").is_none()).then_some(f)
}
fn ini(r: &Range) -> (Node, u32) {
    (r.start_container().unwrap(), r.start_offset().unwrap())
}
fn fim(r: &Range) -> (Node, u32) {
    (r.end_container().unwrap(), r.end_offset().unwrap())
}
fn folha_atual() -> Option<H> {
    folha_de(Some(&ini(&faixa()?).0))
}
fn posicao() -> Option<Pos> {
    let r = faixa()?;
    let (n, k) = ini(&r);
    let f = folha_de(Some(&n))?;
    let i = folhas().iter().position(|x| igual(x, &f))?;
    let mut o = 0;
    for t in textos(&f) {
        if igual(&t, &n) {
            return Some(Pos { i, o: o + k });
        }
        if r.compare_point(&t, 0).unwrap_or(1) >= 0 {
            break;
        }
        o += tam(&t)
    }
    Some(Pos { i, o })
}
const FIM: u32 = u32::MAX;
fn cursor(f: &H, mut o: u32) {
    let r = faixa_nova();
    let ts = textos(f);
    let mut ok = false;
    for t in &ts {
        let n = tam(t);
        if o <= n {
            r.set_start(t, o).unwrap();
            ok = true;
            break;
        }
        if o != FIM { o -= n }
    }
    if !ok {
        match ts.last() {
            Some(t) => r.set_start(t, tam(t)).unwrap(),
            None => r.set_start(f, 0).unwrap(),
        }
    }
    r.collapse_with_to_start(true);
    if f.tag_name() == "FIGCAPTION" { foca(f) } else if let Some(r) = raiz() { foca(&r) }
    seleciona_faixa(&r)
}
fn trecho(f: &H, r: &Range) -> Range {
    let x = faixa_nova();
    let (n, o) = ini(r);
    x.set_start(f, 0).unwrap();
    x.set_end(&n, o).unwrap();
    x
}
fn no_inicio(f: &H, r: &Range) -> bool {
    if !r.collapsed() {
        return false;
    }
    let x = trecho(f, r);
    String::from(x.to_string()).is_empty() && x.clone_contents().unwrap().query_selector("br,[data-page],.eq").unwrap().is_none()
}
fn no_fim(f: &H, r: &Range) -> bool {
    let x = faixa_nova();
    x.select_node_contents(f).unwrap();
    let (n, o) = fim(r);
    x.set_start(&n, o).unwrap();
    let c = x.clone_contents().unwrap();
    lista(c.query_selector_all("ul,ol,p")).iter().for_each(|e| tira(e));
    apara(&c.text_content().unwrap_or_default()).is_empty()
}
fn vazio_f(f: &H) -> bool {
    !textos(f).iter().any(|t| t.length() > 0) && f.q(":scope>[data-page],:scope>.eq,:scope>img").is_none()
}
fn bloco_de(n: Option<&Node>) -> Option<H> {
    let r = raiz()?;
    let mut e = dono(n?);
    while let Some(x) = e.filter(|x| !igual(x, &r)) {
        let em_banco = x.perto(".dbe").is_some() && !x.m(".dbe");
        if !em_banco && (x.tag_name() == "LI" || x.mae().is_some_and(|m| m.m(CAIXA))) {
            return Some(x);
        }
        e = x.mae()
    }
    None
}
fn com_br(e: H) -> H {
    if e.first_child().is_none() { e.c(el("br")) } else { e }
}
fn novo_p(ns: &[Node]) -> H {
    com_br(el("p").cs(ns.iter()))
}
fn p_vazio() -> H {
    novo_p(&[])
}

/* ---- histórico de desfazer ---- */
pub fn gravar() {
    cancela(T_GRAVAR.replace(0));
    let Some(r) = raiz() else { return };
    arrumar();
    let (h, p) = (serializar(&r), posicao());
    let novo = ed(|e| {
        if let Some(t) = e.pilha.last_mut().filter(|t| t.0 == h) {
            t.1 = p.or(t.1);
            return false;
        }
        e.pilha.push((h.clone(), p));
        if e.pilha.len() > 200 { e.pilha.remove(0); }
        e.volta.clear();
        true
    });
    if novo == Some(true) {
        mudar(&pagina(), |p| p.html = h);
        sumario(&r)
    }
}
fn gravar_logo() {
    cancela(T_GRAVAR.replace(depois(350, gravar)))
}
/// Grava agora se houver algo digitado que ainda não foi gravado.
pub fn gravar_ja() {
    if T_GRAVAR.get() != 0 { gravar() }
}
fn aplicar(x: Passo) {
    let Some(r) = raiz() else { return };
    r.so(nos(&limpo(&x.0)));
    montar(&r);
    // Os blocos são outros: a alça e a faixa de largura voltam quando o mouse se mexer.
    ALCA.with(|a| a.set_hidden(true));
    BORDA.with(|b| b.set_hidden(true));
    arrumar();
    mudar(&pagina(), |p| p.html = x.0);
    if let Some((p, f)) = x.1.and_then(|p| Some((p, folhas().get(p.i)?.clone()))) { cursor(&f, p.o) }
}
fn desfazer() {
    gravar();
    let x = ed(|e| {
        if e.pilha.len() < 2 {
            return None;
        }
        let u = e.pilha.pop()?;
        e.volta.push(u);
        e.pilha.last().cloned()
    });
    if let Some(x) = x.flatten() { aplicar(x) }
}
fn refazer() {
    gravar_ja();
    let x = ed(|e| {
        let x = e.volta.pop()?;
        e.pilha.push(x.clone());
        Some(x)
    });
    if let Some(x) = x.flatten() { aplicar(x) }
}
/// Mantém a estrutura válida: nada solto fora de um bloco, nenhuma caixa vazia.
fn arrumar() {
    let Some(r) = raiz() else { return };
    let mut cs = vec![r.clone()];
    cs.extend(r.qa(".cb,.tb,.ind,.col,blockquote").into_iter().filter(|c| c.perto(".dbe").is_none()));
    for c in cs {
        let mut p: Option<H> = None;
        for n in nos(&c) {
            let solto = match elem(&n) {
                Some(e) => matches!(e.tag_name().as_str(), "B" | "I" | "U" | "S" | "A" | "SPAN" | "CODE" | "BR" | "FONT" | "EM" | "STRONG" | "SUP" | "SUB"),
                None => e_texto(&n) && !apara(&n.node_value().unwrap_or_default()).is_empty(),
            };
            if solto {
                let q = p.get_or_insert_with(|| {
                    let q = el("p");
                    antes(&n, &q);
                    q
                });
                let onde = faixa().map(|f| ini(&f)).filter(|x| igual(&x.0, &n));
                q.append_child(&n).unwrap();
                if let (Some((n, o)), Some(s)) = (onde, selecao()) { let _ = s.collapse_with_offset(Some(&n), o); }
                continue;
            }
            p = None;
            match elem(&n) {
                None => tira(&n),
                Some(e) if e.tag_name() == "DIV" && e.class_name().is_empty() => troca(&e, &[novo_p(&nos(&e))]),
                _ => {}
            }
        }
        if c.pri().is_none() { p_vazio().poe(&c) }
    }
    for l in r.qa("ul,ol") {
        if l.child_element_count() == 0 && l.perto(".dbe").is_none() { tira(&l) }
    }
    if !r.ult().is_some_and(|u| u.m("p")) { p_vazio().poe(&r) }
}

/* ---- transformar blocos ---- */
fn casca(e: &H) -> H {
    let n: H = e.clone_node().unwrap().unchecked_into();
    n
}
fn e_lista(e: &H) -> bool {
    matches!(e.tag_name().as_str(), "UL" | "OL")
}
fn sub_bloco(e: &H) -> bool {
    matches!(e.tag_name().as_str(), "UL" | "OL" | "P" | "DIV" | "FIGURE" | "PRE" | "ASIDE" | "BLOCKQUOTE")
}
fn inicio_ol(l: &H) -> i32 {
    l.get_attribute("start").and_then(|s| s.parse().ok()).unwrap_or(1)
}
fn poe_inicio(l: &H, n: i32) {
    if n > 1 { l.set_attribute("start", &n.to_string()).unwrap() } else { l.remove_attribute("start").unwrap() }
}
/// Sobe até o bloco que está direto numa caixa.
fn soltar_nivel(l: &H) -> H {
    let mut e = l.clone();
    while let Some(m) = e.mae().filter(|m| !m.m(CAIXA)) {
        e = m
    }
    e
}
/// Tira um item da lista e devolve um marcador no lugar dele.
fn soltar_item(li: &H) -> H {
    let l = li.mae().unwrap();
    let (m, resto) = (el("p"), casca(&l));
    while let Some(n) = li.next_sibling() {
        resto.append_child(&n).unwrap();
    }
    if l.tag_name() == "OL" { poe_inicio(&resto, inicio_ol(&l) + l.child_element_count() as i32 - 1) }
    let em_item = l.mae().is_some_and(|m| m.tag_name() == "LI");
    let onde = if em_item { soltar_nivel(&l) } else { l.clone() };
    depois_de(&onde, &m);
    if resto.child_element_count() > 0 { depois_de(&m, &resto) }
    for s in li.els().into_iter().filter(sub_bloco).rev() {
        depois_de(&m, &s)
    }
    tira(li);
    if l.child_element_count() == 0 { tira(&l) }
    m
}
/// Conteúdo de linha de uma folha, sem os blocos aninhados.
fn conteudo(f: &H) -> Vec<Node> {
    let c: Vec<Node> = nos(f).into_iter().filter(|n| !elem(n).is_some_and(|e| matches!(e.tag_name().as_str(), "UL" | "OL" | "DIV" | "FIGURE" | "PRE" | "P"))).collect();
    let nada = c.iter().all(|n| match elem(n) {
        None => n.node_value().unwrap_or_default().is_empty(),
        Some(e) => e.tag_name() == "BR" || e.t().is_empty() && !e.m(".eq,[data-page]") && e.q(".eq,[data-page]").is_none(),
    });
    if nada { vec![] } else { c.into_iter().filter(|n| !e_texto(n) || tam(n) > 0).collect() }
}
fn transformar(f: &H, tipo: &str, inicio: i32) {
    let toggle = f.m(".th");
    let mut b = if toggle { f.mae().unwrap() } else { f.clone() };
    let cs: Vec<Node> = if f.tag_name() == "PRE" { vec![doc().create_text_node(&f.t()).into()] } else { conteudo(f) };
    let mut extra: Vec<Node> = if toggle { f.prox().map(|t| nos(&t)).unwrap_or_default() } else { vec![] };
    if f.tag_name() == "LI" { b = soltar_item(f) }
    let foco;
    let n = match tipo {
        "h1" | "h2" | "h3" => {
            foco = com_br(el(tipo).cs(cs));
            foco.clone()
        }
        "ul" | "ol" | "todo" => {
            foco = com_br(el("li").cs(cs));
            let l = el(match tipo { "ol" => "ol", "todo" => "ul.todo", _ => "ul" }).c(&foco);
            if inicio > 1 { poe_inicio(&l, inicio) }
            l
        }
        "tog" | "tog1" | "tog2" | "tog3" => {
            foco = com_br(el("div.th").cs(cs));
            if let Some(n) = tipo.strip_prefix("tog").filter(|n| !n.is_empty()) { foco.cl(&format!("h{n}"), true) }
            let d = std::mem::take(&mut extra);
            el("div.tog.open").c(&foco).c(el("div.tb").c(if d.is_empty() { vec![p_vazio().into()] } else { d }))
        }
        "quote" => {
            foco = novo_p(&cs);
            el("blockquote").c(&foco)
        }
        "callout" => {
            foco = novo_p(&cs);
            el("aside.b-gray").c(el("span.ico").c("💡")).c(el("div.cb").c(&foco))
        }
        "pre" => {
            let t: String = cs.iter().filter_map(|c| c.text_content()).collect();
            foco = el("pre").a("data-lang", "").c(if t.is_empty() { "\n" } else { &t });
            foco.clone()
        }
        _ => {
            foco = novo_p(&cs);
            foco.clone()
        }
    };
    let mut l = vec![n.clone().unchecked_into::<Node>()];
    l.extend(extra);
    troca(&b, &l);
    if e_lista(&n) {
        // Emenda com as listas vizinhas do mesmo tipo.
        let par = |a: &H, b: &H| a.tag_name() == b.tag_name() && a.class_name() == b.class_name();
        if let Some(a) = n.ant().filter(|a| par(a, &n)) {
            let d = n.prox();
            nos(&n).iter().for_each(|k| k.poe(&a));
            tira(&n);
            if let Some(d) = d.filter(|d| par(d, &a)) {
                nos(&d).iter().for_each(|k| k.poe(&a));
                tira(&d)
            }
        }
    }
    if let Some(c) = if n.is_connected() { n.mae() } else { foco.perto(CAIXA) } { montar(&c) }
    cursor(&foco, 0)
}
/// Coloca um bloco no lugar da folha vazia, ou logo depois dela.
fn inserir(f: Option<&H>, no: &H, foco: Option<&H>) {
    let Some(r) = raiz() else { return };
    let f = f.filter(|f| f.is_connected());
    let mut b = f.and_then(|f| bloco_de(Some(f)));
    if let Some(x) = b.as_ref().filter(|b| b.tag_name() == "LI") { b = Some(soltar_nivel(x)) }
    match (f, b) {
        (Some(f), _) if f.tag_name() == "P" && vazio_f(f) => troca(f, &[no]),
        (_, Some(b)) => depois_de(&b, no),
        _ => no.poe(&r),
    }
    if no.prox().is_none() { depois_de(no, &p_vazio()) }
    if let Some(m) = no.mae() { montar(&m) }
    match foco {
        Some(f) => cursor(f, 0),
        None => {
            if let Some(s) = no.prox().filter(|s| s.m(FOLHA)) { cursor(&s, 0) }
        }
    }
    gravar()
}
enum Faz_ {
    Vira(&'static str),
    Insere(fn(H)),
}
struct Comando {
    t: &'static str,
    ic: &'static str,
    k: &'static str,
    d: &'static str,
    f: Faz_,
}
fn comandos() -> Vec<Comando> {
    let v = |t, ic, k, tr, d| Comando { t, ic, k, d, f: Faz_::Vira(tr) };
    let c = |t, ic, k, d, f| Comando { t, ic, k, d, f: Faz_::Insere(f) };
    vec![
        v("Texto", "texto", "paragrafo", "p", ""),
        v("Título 1", "texto", "h1 cabecalho", "h1", "#"),
        v("Título 2", "texto", "h2", "h2", "##"),
        v("Título 3", "texto", "h3", "h3", "###"),
        v("Lista com marcadores", "lista", "bullet", "ul", "-"),
        v("Lista numerada", "lista", "numero", "ol", "1."),
        v("Lista de tarefas", "ok", "todo checklist checkbox afazeres", "todo", "[]"),
        v("Alternante", "chev", "toggle recolher", "tog", ">"),
        v("Título alternante", "chev", "toggle heading", "tog2", ""),
        v("Citação", "texto", "quote", "quote", "\""),
        v("Destaque", "star", "callout aviso", "callout", ""),
        v("Código", "code", "code", "pre", "```"),
        c("Página", "page", "subpagina page", "", |f| {
            let p = criar(nova(Some(&pagina())));
            inserir(Some(&f), &el("div.pl").a("data-page", &p.id), None);
            ir(&p.id)
        }),
        c("Link para página", "link", "vincular mencionar", "", |f| escolher_pagina(&f.clone(), Busca::default(), move |p| inserir(Some(&f), &el("div.pl").a("data-page", &p.id), None))),
        c("Banco de dados", "db", "tabela database quadro calendario galeria", "", |f| {
            let p = criar_banco(nova(Some(&pagina())));
            inserir(Some(&f), &el("div.dbe").a("data-db", &p.id), None)
        }),
        c("Banco de dados existente", "db", "vinculado linked", "", |f| {
            escolher_pagina(&f.clone(), Busca { so_bancos: true, titulo: Some("Buscar banco de dados"), ..Default::default() }, move |p| inserir(Some(&f), &el("div.dbe").a("data-db", &p.id), None))
        }),
        c("Imagem", "img", "foto image", "", |f| escolher_arquivo("image/*", true, move |l| por_arquivos(Some(f.clone()), l))),
        c("Arquivo, vídeo ou áudio", "file", "anexo pdf file video audio", "", |f| escolher_arquivo("", true, move |l| por_arquivos(Some(f.clone()), l))),
        c("Tabela simples", "db", "table", "", |f| {
            let t = el("table").c(el("tbody").cs((0..3).map(|i| el("tr").cs((0..3).map(|_| com_br(el(if i == 0 { "th" } else { "td" })))))));
            let foco = t.q("th");
            inserir(Some(&f), &el("div.tw").c(t), foco.as_ref())
        }),
        c("2 colunas", "wide", "colunas", "", |f| colunas(&f, 2)),
        c("3 colunas", "wide", "colunas", "", |f| colunas(&f, 3)),
        c("Divisor", "menu", "linha hr", "---", |f| inserir(Some(&f), &el("hr"), None)),
        c("Site salvo", "link", "bookmark link favorito", "", |f| spawn(async move {
            let Some(u) = perguntar("Endereço do site", Perg { dica: "https://", ..Default::default() }).await else { return };
            let u = u.trim();
            let Some(s) = url_segura(&if u.contains(':') { u.to_string() } else { format!("https://{u}") }).filter(|_| !u.is_empty()) else { return toast("Endereço inválido.") };
            inserir(Some(&f), &el("div.bm").a("data-u", &s).a("data-t", &s), None)
        })),
        c("Equação", "code", "latex formula matematica", "", |f| spawn(async move {
            if let Some(v) = perguntar("Equação (LaTeX)", Perg { dica: "E = mc^2", longo: true, ..Default::default() }).await.filter(|v| !v.trim().is_empty()) { inserir(Some(&f), &el("div.eq").a("data-tex", v.trim()), None) }
        })),
        c("Sumário", "lista", "indice toc", "", |f| inserir(Some(&f), &el("div.toc"), None)),
    ]
}
fn colunas(f: &H, n: usize) {
    let c = el("div.cols").cs((0..n).map(|_| el("div.col").c(p_vazio())));
    let foco = c.q("p");
    inserir(Some(f), &c, foco.as_ref())
}
async fn por_arquivos(f: Option<H>, l: Vec<File>) -> Res<()> {
    let mut f = f;
    for x in l {
        let a = subir(&x).await?;
        let e = if tipo_de(&a.name) == "image" { el("figure.img").a("data-f", &a.id).a("data-n", &a.name).c(el("figcaption")) } else { el("div.fl").a("data-f", &a.id).a("data-n", &a.name).a("data-s", &a.size.to_string()) };
        inserir(f.as_ref(), &e, None);
        f = Some(e)
    }
    Ok(())
}
fn guarda_arquivos(f: Option<H>, l: Vec<File>) {
    spawn(async move {
        if let Err(e) = por_arquivos(f, l).await { toast(&format!("Não consegui guardar o arquivo: {}", e.msg)) }
    })
}

/* ---- menu "/" e "@" ---- */
fn abrir_cmd(barra: bool) {
    let (Some(r), Some(f), Some(q)) = (faixa(), folha_atual(), posicao()) else { return };
    let ret = r.get_client_rects().and_then(|l| l.item(0)).unwrap_or_else(|| f.ret());
    // Apaga o que foi digitado para chamar o menu e devolve a folha.
    let tira_ = Rc::new(com!(f; move || -> H {
        let p = posicao();
        let g = if f.is_connected() { f.clone() } else { folhas().get(q.i).cloned().unwrap_or_else(|| f.clone()) };
        let x = faixa_nova();
        cursor(&g, q.o - 1);
        let a = ini(&selecao().unwrap().get_range_at(0).unwrap());
        cursor(&g, p.filter(|p| p.i == q.i).map_or(q.o, |p| p.o).max(q.o));
        let b = ini(&selecao().unwrap().get_range_at(0).unwrap());
        x.set_start(&a.0, a.1).unwrap();
        x.set_end(&b.0, b.1).unwrap();
        x.delete_contents().unwrap();
        if vazio_f(&g) && g.q("br").is_none() { el("br").poe(&g) }
        g
    }));
    let itens = if barra {
        comandos().into_iter().map(|c| {
            let f = c.f;
            it(c.t, c.ic, com!(tira_; move || {
                CMD.set(None);
                let g = tira_();
                match &f {
                    Faz_::Vira(t) => {
                        transformar(&g, t, 1);
                        gravar()
                    }
                    Faz_::Insere(f) => f(g),
                }
            })).dica(c.d).chaves(c.k)
        }).collect()
    } else {
        let mut l: Vec<_> = todas().into_iter().filter(|p| viva(p)).collect();
        l.sort_by(|a, b| b.up.total_cmp(&a.up));
        l.iter().map(|p| It::pagina(p, com!(p, tira_; move || {
            CMD.set(None);
            tira_();
            let a = el("a").a("data-page", &p.id).c(p.nome());
            let s = selecao().unwrap();
            s.get_range_at(0).unwrap().insert_node(&a).unwrap();
            let e = doc().create_text_node("\u{a0}");
            depois_de(&a, &e);
            if let Some(m) = a.mae() { montar(&m) }
            let _ = s.collapse_with_offset(Some(&e), 1);
            gravar()
        }))).collect()
    };
    let m = menu_com(&ret, itens, Mop { foco: false, fim: Some(Box::new(|| CMD.set(None))), ..Default::default() });
    CMD.set(Some(Cmd { m, f, p: q }))
}
fn cmd() -> Option<Cmd> {
    CMD.with_borrow(Clone::clone)
}
/// Texto da folha entre duas posições (contadas como o navegador conta).
fn entre(t: &str, a: u32, b: u32) -> String {
    String::from_utf16_lossy(&t.encode_utf16().skip(a as usize).take(b.saturating_sub(a) as usize).collect::<Vec<_>>())
}
fn seguir_cmd(c: &Cmd) {
    let Some(p) = posicao().filter(|p| p.i == c.p.i && p.o >= c.p.o) else { return fechar_pop() };
    let t = entre(&texto_de_folha(&c.f), c.p.o, p.o);
    if t.starts_with(char::is_whitespace) || t.contains("  ") || c.m.filtrar(&t) == 0 && t.chars().count() > 2 { fechar_pop() }
}

/* ---- formatação ---- */
/// Textos dentro da seleção, cortados nas pontas.
fn pedacos(r: &Range) -> Vec<Text> {
    let Some(raiz) = raiz() else { return vec![] };
    let c = r.common_ancestor_container().unwrap();
    let c: Node = if e_texto(&c) { c.parent_node().unwrap() } else { c };
    let ts: Vec<Text> = anda_textos(&c).into_iter().filter(|t| r.intersects_node(t).unwrap_or(false) && raiz.contains(Some(t)) && dono(t).is_some_and(|p| p.perto(ILHA_TXT).is_none()) && folha_de(Some(t)).is_some()).collect();
    let (a, b) = (ini(r), fim(r));
    let ts: Vec<(Text, u32, u32)> = ts.into_iter().map(|t| {
        let i = if igual(&t, &a.0) { a.1 } else { 0 };
        let f = if igual(&t, &b.0) { b.1 } else { t.length() };
        (t, i, f)
    }).filter(|x| x.2 > x.1).collect();
    ts.into_iter().map(|(t, i, f)| {
        if f < t.length() { t.split_text(f).unwrap(); }
        if i > 0 { t.split_text(i).unwrap() } else { t }
    }).collect()
}
/// Tira a marca `a` só de cima do texto `t`, mantendo-a no resto.
fn isolar(t: &Text, a: &H) {
    let r = faixa_nova();
    let (b, c) = (casca(a), casca(a));
    r.set_start(a, 0).unwrap();
    r.set_end_before(t).unwrap();
    b.append_child(&r.extract_contents().unwrap()).unwrap();
    if !b.t().is_empty() { antes(a, &b) }
    r.set_start_after(t).unwrap();
    r.set_end(a, a.child_nodes().length()).unwrap();
    c.append_child(&r.extract_contents().unwrap()).unwrap();
    if !c.t().is_empty() { depois_de(a, &c) }
    troca(a, &nos(a))
}
fn marcar(sel: &str, mk: Option<&dyn Fn() -> H>, forcar: bool) {
    let (Some(r), Some(raiz)) = (faixa(), raiz()) else { return };
    if r.collapsed() {
        return;
    }
    let ts = pedacos(&r);
    let (Some(p), Some(u)) = (ts.first(), ts.last()) else { return };
    let todos = !forcar && ts.iter().all(|t| dono(t).and_then(|p| p.perto(sel)).is_some_and(|a| raiz.contains(Some(&a))));
    for t in &ts {
        while let Some(a) = dono(t).and_then(|p| p.perto(sel)).filter(|a| raiz.contains(Some(a)) && !a.m(FOLHA)) {
            isolar(t, &a)
        }
    }
    if let Some(mk) = mk.filter(|_| !todos) {
        for t in &ts {
            let m = mk();
            troca(t, &[&m]);
            t.poe(&m)
        }
    }
    let n = faixa_nova();
    n.set_start(p, 0).unwrap();
    n.set_end(u, u.length()).unwrap();
    seleciona_faixa(&n);
    for f in ts.iter().filter_map(|t| folha_de(Some(t))) {
        for e in f.qa("b,i,u,s,code,span:not([data-tex]),a:not([data-page])") {
            if e.t().is_empty() && e.q(".eq,br").is_none() { tira(&e) }
        }
    }
    gravar();
    barra_sel()
}
fn formatar(k: &'static str) {
    let Some(r) = faixa() else { return };
    let (sel, js) = match k {
        "b" => ("b,strong", "bold"),
        "i" => ("i,em", "italic"),
        "u" => ("u", "underline"),
        "s" => ("s,strike,del", "strikeThrough"),
        _ => ("code", ""),
    };
    if !r.collapsed() { marcar(sel, Some(&|| el(k)), false) } else if !js.is_empty() { comando(js, "") }
}
const LINK: &str = "a:not([data-page])";
fn novo_link(u: &str) -> H {
    let a = el("a").a("href", u).a("title", "Ctrl + clique para abrir");
    if u.starts_with('#') { a } else { a.a("target", "_blank").a("rel", "noopener noreferrer") }
}
/// Transforma o que a pessoa digitou num endereço que pode ser aberto.
fn endereco(v: &str) -> Option<String> {
    let v = v.trim();
    if let Some(p) = v.strip_prefix('#').filter(|p| pg(p).is_some()) {
        return Some(format!("#{p}"));
    }
    let l = v.to_lowercase();
    if ["http:", "https:", "mailto:", "tel:"].iter().any(|p| l.starts_with(p)) {
        url_segura(v)
    } else if v.contains('@') && !v.contains([' ', '/']) {
        Some(format!("mailto:{v}"))
    } else {
        Some(format!("https://{v}"))
    }
}
async fn por_link() {
    let Some(r) = faixa().filter(|r| !r.collapsed()).map(|r| r.clone_range()) else { return };
    let a = dono(&ini(&r).0).and_then(|p| p.perto("a[href]:not([data-page])")).and_then(|a| a.get_attribute("href")).unwrap_or_default();
    let Some(v) = perguntar("Link", Perg { valor: &a, dica: "https:// (vazio remove o link)", ..Default::default() }).await else { return };
    volta_para(&r);
    if v.trim().is_empty() {
        return marcar(LINK, None, true);
    }
    match endereco(&v) {
        Some(u) => marcar(LINK, Some(&|| novo_link(&u)), true),
        None => toast("Endereço inválido."),
    }
}
fn volta_para(r: &Range) {
    if let Some(e) = raiz() { foca(&e) }
    seleciona_faixa(r)
}
fn menu_cor(a: impl Into<Anc>, f: impl Fn(String) + 'static) {
    let f = Rc::new(f);
    let um = |t: String, c: String| {
        let cl = c.clone();
        it(t, "", com!(f; move || f(c.clone()))).no(move || {
            let s = el("span.am").c("A");
            s.cl(&cl, true);
            s
        })
    };
    let mut l = vec![it("Cor padrão", "x", com!(f; move || f(String::new()))), cabeca("Texto")];
    l.extend(CORES.iter().map(|(k, t)| um(t.to_string(), format!("k-{k}"))));
    l.push(cabeca("Fundo"));
    l.extend(CORES.iter().map(|(k, t)| um(format!("Fundo {}", t.to_lowercase()), format!("b-{k}"))));
    menu(a, l);
}
fn faz_barra() -> H {
    let b = |h: H, r: &str, f: fn(MouseEvent)| {
        let x = bt("", h, f).a("title", r).a("aria-label", r);
        x.on("mousedown", |e: Event| e.prevent_default())
    };
    let s = el("div.bs").a("role", "toolbar").a("aria-label", "Formatação")
        .c(b(el("b").c("B"), "Negrito (Ctrl+B)", |_| formatar("b")))
        .c(b(el("i").c("I"), "Itálico (Ctrl+I)", |_| formatar("i")))
        .c(b(el("u").c("U"), "Sublinhado (Ctrl+U)", |_| formatar("u")))
        .c(b(el("s").c("S"), "Tachado (Ctrl+Shift+S)", |_| formatar("s")))
        .c(b(ico("code"), "Código (Ctrl+E)", |_| formatar("code")))
        .c(b(ico("link"), "Link (Ctrl+K)", |_| spawn(por_link())))
        .c(b(ico("cor"), "Cor", |e| {
            let r = faixa().map(|r| r.clone_range());
            menu_cor(&deste(&e), move |c| {
                let Some(r) = &r else { return };
                volta_para(r);
                let mk = || {
                    let s = el("span");
                    s.set_class_name(&c);
                    s
                };
                marcar(r#"span[class^="k-"],span[class^="b-"]"#, if c.is_empty() { None } else { Some(&mk) }, true)
            })
        }));
    s.set_hidden(true);
    s
}
fn barra_sel() {
    let b = BS.with(Clone::clone);
    let r = faixa().filter(|r| !r.collapsed() && !apara(&String::from(r.to_string())).is_empty() && ARRASTA.with_borrow(|a| a.is_none()));
    let Some(r) = r.filter(|_| !folha_atual().is_some_and(|f| f.tag_name() == "PRE")) else { return b.set_hidden(true) };
    b.set_hidden(false);
    let q = r.get_bounding_client_rect();
    let (w, h) = (b.offset_width() as f64, b.offset_height() as f64);
    px(&b, "left", q.left().min(largura_janela() - w - 8.0).max(8.0));
    px(&b, "top", if q.top() - h - 8.0 > 8.0 { q.top() - h - 8.0 } else { q.bottom() + 8.0 })
}
fn mudou_selecao() {
    if !aberto() {
        return;
    }
    let f = folha_atual();
    let velha = ed(|e| e.cur.clone()).flatten();
    let mesma = match (&f, &velha) {
        (Some(a), Some(b)) => igual(a, b),
        (None, None) => true,
        _ => false,
    };
    if !mesma {
        ed(|e| e.cur = f.clone());
        if let Some(v) = &velha {
            v.cl("cur", false);
            if v.tag_name() == "PRE" && v.is_connected() { pintar_codigo(v) }
        }
        if let Some(f) = &f { f.cl("cur", true) }
    }
    barra_sel()
}

/* ---- teclado ---- */
fn sel_ilha(i: Option<H>) {
    if let Some(s) = ed(|e| std::mem::replace(&mut e.sel, i.clone())).flatten() { s.cl("sel", false) }
    if let Some(i) = i {
        i.cl("sel", true);
        if let Some(s) = selecao() { let _ = s.remove_all_ranges(); }
    }
}
fn ilha() -> Option<H> {
    ed(|e| e.sel.clone()).flatten()
}
fn apagar_ilha() {
    let (Some(i), Some(r)) = (ed(|e| e.sel.take()).flatten(), raiz()) else { return };
    let v = i.prox().or_else(|| i.ant());
    if i.m(".dbe") {
        let k = i.dd("db");
        if pg(&k).is_some_and(|p| p.parent == Some(pagina())) && r.qa(&format!(r#".dbe[data-db="{k}"]"#)).len() < 2 {
            lixeira(&k, true);
            toast_acao("Banco de dados movido para a lixeira.", "Desfazer", move || {
                lixeira(&k, false);
                desfazer()
            })
        }
    }
    tira(&i);
    arrumar();
    gravar();
    if let Some(f) = v.filter(|v| v.is_connected() && v.m(FOLHA)).or_else(|| folhas().pop()) { cursor(&f, 0) }
}
fn celula_tab(f: &H) -> bool {
    matches!(f.tag_name().as_str(), "TD" | "TH")
}
fn cor_classe(f: &H) -> String {
    f.class_name().split_whitespace().filter(|c| *c != "cur").collect::<Vec<_>>().join(" ")
}
fn enter() -> bool {
    let Some(mut r) = faixa() else { return false };
    if !r.collapsed() {
        if !apagar_selecao() { r.delete_contents().unwrap() }
        match faixa() {
            Some(x) => r = x,
            None => return false,
        }
    }
    let (n0, o0) = ini(&r);
    let Some(f) = folha_de(Some(&n0)) else { return false };
    let tag = f.tag_name();
    if tag == "PRE" {
        let o = String::from(trecho(&f, &r).to_string()).encode_utf16().count() as u32;
        let t = f.t();
        let a = entre(&t, 0, o);
        let b = &t[a.len()..];
        let linha = a.rsplit('\n').next().unwrap_or("");
        let rec: String = linha.chars().take_while(|c| matches!(c, ' ' | '\t')).collect();
        f.set_text_content(Some(&format!("{a}\n{rec}{}", if b.is_empty() { "\n" } else { b })));
        cursor(&f, o + 1 + rec.len() as u32);
        return true;
    }
    if celula_tab(&f) {
        comando("insertLineBreak", "");
        return true;
    }
    if tag == "FIGCAPTION" {
        let b = f.perto(".img").unwrap();
        if !b.prox().is_some_and(|p| p.m("p")) { depois_de(&b, &p_vazio()) }
        cursor(&b.prox().unwrap(), 0);
        return true;
    }
    let x = faixa_nova();
    x.select_node_contents(&f).unwrap();
    x.set_start(&n0, o0).unwrap();
    if f.m(".th") {
        let p = novo_p(&nos(&x.extract_contents().unwrap()));
        let g = f.mae().unwrap();
        com_br(f.clone());
        match f.prox().filter(|_| g.tem("open")) {
            Some(tb) => match tb.pri().filter(|q| q.tag_name() == "P" && vazio_f(q) && tb.child_element_count() == 1) {
                Some(q) => troca(&q, &[&p]),
                None => no_comeco(&tb, &p),
            },
            None => depois_de(&g, &p),
        }
        cursor(&p, 0);
        return true;
    }
    if tag == "LI" {
        if vazio_f(&f) && f.q("ul,ol,p,div").is_none() {
            if f.mae().and_then(|l| l.mae()).is_some_and(|m| m.tag_name() == "LI") { recuar(&f) } else { transformar(&f, "p", 1) }
            return true;
        }
        let n = el("li");
        let c = cor_classe(&f);
        if !c.is_empty() { n.set_class_name(&c) }
        if no_inicio(&f, &r) && !vazio_f(&f) {
            antes(&f, &com_br(n));
            return true;
        }
        let pk = f.els().into_iter().find(sub_bloco);
        if let Some(pk) = &pk { x.set_end_before(pk).unwrap() }
        n.append_child(&x.extract_contents().unwrap()).unwrap();
        if n.t().is_empty() && n.q(".eq,a").is_none() { n.so(el("br")) }
        if textos(&f).is_empty() && f.q(".eq,a").is_none() { no_comeco(&f, &el("br")) }
        match pk.filter(|p| e_lista(p) && vazio_f(&n) && f.mae().is_some_and(|l| l.class_name() == p.class_name())) {
            Some(p) => no_comeco(&p, &n),
            None => depois_de(&f, &n),
        }
        cursor(&n, 0);
        return true;
    }
    let cx = f.mae().unwrap();
    if vazio_f(&f) && tag == "P" && cx.m("blockquote,.cb,.tb,.ind") && cx.ult().is_some_and(|u| igual(&u, &f)) {
        let b = if cx.m(".cb,.tb") { cx.mae().unwrap() } else { cx.clone() };
        if cx.child_element_count() > 1 || cx.m(".tb") {
            depois_de(&b, &f);
            if cx.child_element_count() == 0 { p_vazio().poe(&cx) }
        } else {
            troca(&b, &[&f])
        }
        cursor(&f, 0);
        return true;
    }
    let n = novo_p(&nos(&x.extract_contents().unwrap()));
    let c = cor_classe(&f);
    if tag == "P" && (c.contains("k-") || c.contains("b-")) { n.set_class_name(&c) }
    if n.t().is_empty() && n.q(".eq,a").is_none() { n.so(el("br")) }
    if f.t().is_empty() && f.q(".eq,a,br").is_none() { el("br").poe(&f) }
    depois_de(&f, &n);
    cursor(&n, 0);
    true
}
fn sem_br_final(e: &H) {
    if let Some(u) = e.last_child().filter(|u| u.node_name() == "BR") { tira(&u) }
}
/// Backspace no começo de um bloco. Devolve falso para deixar o navegador agir.
fn apagar_inicio(f: &H) -> bool {
    let tag = f.tag_name();
    if matches!(tag.as_str(), "H1" | "H2" | "H3" | "H4") || tag == "PRE" && apara(&f.t()).is_empty() || f.m(".th") {
        transformar(f, "p", 1);
        return true;
    }
    if tag == "LI" {
        if f.mae().and_then(|l| l.mae()).is_some_and(|m| m.tag_name() == "LI") { recuar(f) } else { transformar(f, "p", 1) }
        return true;
    }
    if tag != "P" {
        return celula_tab(f) || tag == "FIGCAPTION";
    }
    let cx = f.mae().unwrap();
    if cx.tag_name() == "LI" {
        return false;
    }
    let Some(a) = f.ant() else {
        if cx.m("blockquote,.cb,.ind") {
            let b = if cx.m(".cb") { cx.mae().unwrap() } else { cx.clone() };
            troca(&b, &nos(&cx));
            cursor(f, 0)
        } else if cx.m(".col") {
            if vazio_f(f) { apagar_na_coluna(f, &cx) }
        } else if cx.m(".tb") {
            let h = cx.ant().unwrap();
            let o = h.unchecked_ref::<Node>().text_content().unwrap_or_default().encode_utf16().count() as u32;
            sem_br_final(&h);
            conteudo(f).iter().for_each(|n| n.poe(&h));
            com_br(h.clone());
            if cx.child_element_count() > 1 { tira(f) } else { f.so(el("br")) }
            cursor(&h, o)
        }
        return true;
    };
    if a.m(INTEIRO) {
        sel_ilha(Some(a));
        return true;
    }
    if a.m(".tw,.cols") {
        if vazio_f(f) && f.prox().is_some() { tira(f) }
        if let Some(c) = a.qa(FOLHA).pop() { cursor(&c, FIM) }
        return true;
    }
    let alvo = if a.m(FOLHA) { Some(a) } else if a.m(".tog:not(.open)") { a.q(".th") } else { a.qa(FOLHA).into_iter().filter(|x| x.perto(".dbe").is_none()).next_back() };
    let Some(alvo) = alvo else { return true };
    let o = textos(&alvo).iter().map(|t| t.length()).sum();
    let cs = conteudo(f);
    if !cs.is_empty() { sem_br_final(&alvo) }
    if alvo.tag_name() == "PRE" {
        f.t().poe(&alvo)
    } else {
        let sub = alvo.els().into_iter().find(e_lista);
        for n in &cs {
            match &sub {
                Some(s) => antes(s, n),
                None => n.poe(&alvo),
            }
        }
    }
    tira(f);
    cursor(&alvo, o);
    true
}
/// Blocos aninhados numa folha (as sublistas de um item, por exemplo).
fn subs(f: &H) -> Vec<H> {
    f.els().into_iter().filter(sub_bloco).collect()
}
/// Remove uma folha sem levar junto o que está aninhado nela.
fn tira_folha(f: &H) {
    let l = subs(f);
    if f.m(".th") {
        let t = f.mae().unwrap();
        return troca(&t, &f.prox().map(|b| nos(&b)).unwrap_or_default());
    }
    if f.tag_name() == "LI" && l.iter().all(e_lista) {
        // As sublistas sobem para o lugar do item.
        return troca(f, &l.iter().flat_map(|u| nos(u)).collect::<Vec<_>>());
    }
    if f.tag_name() == "LI" && !l.is_empty() {
        conteudo(f).iter().for_each(tira);
        return no_comeco(f, &el("br"));
    }
    tira(f)
}
/// Apaga uma seleção que atravessa blocos. Devolve falso se ela está dentro de um bloco só, caso que o navegador resolve bem.
fn apagar_selecao() -> bool {
    let (Some(r), Some(rz)) = (faixa().filter(|r| !r.collapsed()), raiz()) else { return false };
    let (i, f) = (ini(&r), fim(&r));
    let (a, b) = (folha_de(Some(&i.0)), folha_de(Some(&f.0)));
    if let (Some(a), Some(b)) = (&a, &b) {
        if igual(a, b) {
            return false;
        }
    }
    let todas = folhas();
    let e = |x: &Option<H>, y: &H| x.as_ref().is_some_and(|x| igual(x, y));
    let tudo = todas.first().is_some_and(|x| a.is_none() || e(&a, x)) && todas.last().is_some_and(|x| b.is_none() || e(&b, x)) && rz.pri().is_some_and(|p| r.intersects_node(&p).unwrap_or(false));
    let toca = |n: &H| r.intersects_node(n).unwrap_or(false);
    let meio: Vec<H> = todas.into_iter().filter(|x| toca(x) && !e(&a, x) && !e(&b, x)).collect();
    let dentro_ = |n: &H| {
        let x = faixa_nova();
        x.select_node(n).unwrap();
        r.compare_boundary_points(Range::START_TO_START, &x).unwrap_or(1) <= 0 && r.compare_boundary_points(Range::END_TO_END, &x).unwrap_or(-1) >= 0
    };
    let fora = |l: Vec<H>| l.into_iter().filter(|x| x.mae().is_some_and(|m| m.perto(".dbe").is_none()));
    let inteiros: Vec<H> = fora(rz.qa(INTEIRO)).chain(fora(rz.qa(".tw"))).filter(|x| dentro_(x)).collect();
    let o = posicao().map_or(0, |p| p.o);
    // Pontas: apaga só o trecho selecionado de cada uma.
    if let Some(a) = &a {
        let x = faixa_nova();
        x.set_start(&i.0, i.1).unwrap();
        match subs(a).first() {
            Some(s) => x.set_end_before(s).unwrap(),
            None => x.set_end(a, a.child_nodes().length()).unwrap(),
        }
        x.delete_contents().unwrap()
    }
    if let Some(b) = &b {
        let x = faixa_nova();
        x.set_start(b, 0).unwrap();
        x.set_end(&f.0, f.1).unwrap();
        x.delete_contents().unwrap()
    }
    inteiros.iter().for_each(|x| tira(x));
    let solta = |x: &H| celula_tab(x) || x.tag_name() == "FIGCAPTION";
    if let (Some(a), Some(b)) = (&a, &b) {
        if !solta(a) && !solta(b) && a.is_connected() && b.is_connected() {
            let cs = conteudo(b);
            if a.tag_name() == "PRE" {
                b.t().poe(a);
                cs.iter().for_each(tira)
            } else {
                if !cs.is_empty() { sem_br_final(a) }
                let s = subs(a).into_iter().next();
                for n in &cs {
                    match &s {
                        Some(s) => antes(s, n),
                        None => n.poe(a),
                    }
                }
            }
            if !b.contains(Some(a)) { tira_folha(b) }
        }
    }
    for m in meio.iter().rev().filter(|m| rz.contains(Some(m))) {
        if solta(m) { m.so(el("br")) } else { tira_folha(m) }
    }
    // Caixas que ficaram sem nada dentro.
    loop {
        let v: Vec<H> = fora(rz.qa("ul,ol,blockquote,.ind,.tb,.cb,.cols,tbody,table,.tw")).filter(|c| c.child_element_count() == 0 || c.m(".cols") && c.els().iter().all(|k| k.child_element_count() == 0)).collect();
        if v.is_empty() { break }
        for c in v {
            let c = if c.m(".tb,.cb") { c.mae().unwrap() } else { c };
            tira(&c)
        }
    }
    for x in [&a, &b].into_iter().flatten().filter(|x| x.is_connected() && vazio_f(x) && x.q("br").is_none()) {
        no_comeco(x, &el("br"))
    }
    let viva_ = |x: &Option<H>| x.clone().filter(|x| x.is_connected());
    if tudo && [&a, &b].into_iter().flatten().all(|x| !x.is_connected() || vazio_f(x) && !solta(x)) { rz.so(p_vazio()) }
    arrumar();
    match viva_(&a) {
        Some(a) => cursor(&a, o),
        None => {
            if let Some(x) = viva_(&b).or_else(|| folhas().first().cloned()) { cursor(&x, 0) }
        }
    }
    true
}
/// Backspace com o cursor no começo de um bloco. Devolve verdadeiro se já resolveu.
fn volta_no_inicio() -> bool {
    let (Some(r), Some(f)) = (faixa(), folha_atual()) else { return false };
    let feito = no_inicio(&f, &r) && apagar_inicio(&f);
    if feito && ilha().is_none() { gravar() }
    feito
}
fn avancar(li: &H) {
    let Some(a) = li.ant() else { return };
    let (p, l) = (posicao(), li.mae().unwrap());
    let s = a.ult().filter(|s| s.tag_name() == l.tag_name() && s.class_name() == l.class_name()).unwrap_or_else(|| {
        let s = casca(&l);
        s.remove_attribute("start").unwrap();
        s.poe(&a);
        a.ult().unwrap()
    });
    li.poe(&s);
    cursor(li, p.map_or(0, |p| p.o))
}
fn recuar(li: &H) {
    let l = li.mae().unwrap();
    let Some(a) = l.mae().filter(|a| a.tag_name() == "LI") else { return };
    let p = posicao();
    if li.prox().is_some() {
        let s = casca(&l);
        s.remove_attribute("start").unwrap();
        while let Some(n) = li.next_sibling() {
            s.append_child(&n).unwrap();
        }
        s.poe(li)
    }
    depois_de(&a, li);
    if l.child_element_count() == 0 { tira(&l) }
    cursor(li, p.map_or(0, |p| p.o))
}
fn atalho(f: &H) -> bool {
    let tag = f.tag_name();
    let Some(r) = faixa().filter(|_| tag == "P" || tag == "LI") else { return false };
    let x = trecho(f, &r);
    let t = String::from(x.to_string()).replace('\u{a0}', " ");
    let Some(k) = t.strip_suffix(' ') else { return false };
    let num = k.strip_suffix(['.', ')']).filter(|n| (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())).and_then(|n| n.parse::<i32>().ok());
    let tipo = match k {
        "#" => "h1",
        "##" => "h2",
        "###" => "h3",
        "-" | "*" | "+" => "ul",
        "[]" | "[ ]" | "[x]" | "[X]" => "todo",
        ">" => "tog",
        "\"" | "“" | "|" => "quote",
        _ if num.is_some() => "ol",
        _ => return false,
    };
    if tag == "LI" && (tipo != "todo" || f.mae().is_some_and(|l| l.m(".todo"))) {
        return false;
    }
    x.delete_contents().unwrap();
    transformar(f, tipo, num.unwrap_or(1));
    if k.eq_ignore_ascii_case("[x]") {
        if let Some(li) = selecao().and_then(|s| folha_de(s.anchor_node().as_ref())) { li.poe_d("on", "1") }
    }
    gravar();
    true
}
fn alterna_tarefa(li: &H) {
    if li.d("on").is_some() { li.tira_d("on") } else { li.poe_d("on", "1") }
    gravar()
}
fn alterna_aberto(t: &H) {
    let _ = t.class_list().toggle("open");
    gravar()
}
fn teclado(e: &KeyboardEvent) {
    if let Some(c) = cmd() {
        if c.m.tecla(e) {
            return;
        }
    }
    // No WebKitGTK, Shift+Tab chega sem o nome da tecla.
    let (modo, tecla) = (e.ctrl_key() || e.meta_key(), if e.code() == "Tab" { "Tab".into() } else { e.key() });
    let k = tecla.to_lowercase();
    let para = || e.prevent_default();
    if let Some(s) = ilha() {
        if tecla == "Backspace" || tecla == "Delete" {
            para();
            return apagar_ilha();
        }
        if !modo {
            sel_ilha(None);
            if tecla == "Enter" || tecla == "ArrowDown" {
                para();
                if !s.prox().is_some_and(|p| p.m("p")) { depois_de(&s, &p_vazio()) }
                return cursor(&s.prox().unwrap(), 0);
            }
        }
    }
    if modo && !e.alt_key() {
        let shift = e.shift_key();
        match k.as_str() {
            "z" => {
                para();
                return if shift { refazer() } else { desfazer() };
            }
            "y" => {
                para();
                return refazer();
            }
            "a" if !shift && !folha_atual().is_some_and(|f| f.tag_name() == "FIGCAPTION") => {
                // Sozinho, o navegador deixa de fora os bancos de dados e as imagens das pontas.
                para();
                sel_ilha(None);
                let (Some(e), r) = (raiz(), faixa_nova()) else { return };
                r.select_node_contents(&e).unwrap();
                return seleciona_faixa(&r);
            }
            "b" | "i" | "u" | "e" if !shift => {
                para();
                return formatar(match k.as_str() { "b" => "b", "i" => "i", "u" => "u", _ => "code" });
            }
            "s" if shift => {
                para();
                return formatar("s");
            }
            "k" if faixa().is_some_and(|r| !r.collapsed()) => {
                para();
                e.stop_propagation();
                return spawn(por_link());
            }
            "d" => {
                para();
                if let Some(b) = faixa().and_then(|r| bloco_de(Some(&ini(&r).0))) { duplicar_bloco(&b) }
                return;
            }
            "enter" => {
                let Some(f) = folha_atual() else { return };
                if f.mae().is_some_and(|m| m.m(".todo")) {
                    para();
                    alterna_tarefa(&f)
                } else if f.m(".th") {
                    para();
                    alterna_aberto(&f.mae().unwrap())
                }
                return;
            }
            "arrowup" | "arrowdown" if shift => {
                para();
                if let Some(b) = faixa().and_then(|r| bloco_de(Some(&ini(&r).0))) {
                    let p = posicao();
                    mover_bloco(&b, k == "arrowup");
                    if let Some(f) = if b.m(FOLHA) { Some(b.clone()) } else { b.q(FOLHA) } { cursor(&f, p.map_or(0, |p| p.o)) }
                }
                return;
            }
            _ => {}
        }
    }
    // O WebKit não avisa antes de apagar um bloco vazio, então isto não pode esperar o "beforeinput".
    if matches!(tecla.as_str(), "Backspace" | "Delete") && !e.is_composing() {
        if apagar_selecao() {
            gravar();
            return para();
        }
        if tecla == "Backspace" && !modo && volta_no_inicio() {
            return para();
        }
    }
    if tecla == "Tab" {
        para();
        let Some(f) = folha_atual() else { return };
        if celula_tab(&f) {
            let t = f.perto("table").unwrap();
            let cs = t.qa("td,th");
            let i = cs.iter().position(|c| igual(c, &f)).unwrap_or(0) as i32 + if e.shift_key() { -1 } else { 1 };
            match usize::try_from(i).ok().and_then(|i| cs.get(i)) {
                Some(c) => cursor(c, FIM),
                None if !e.shift_key() => {
                    linha_tab(&f, true);
                    if let Some(c) = t.qa("tr").pop().and_then(|r| r.pri()) { cursor(&c, 0) }
                }
                None => {}
            }
        } else if f.tag_name() == "PRE" {
            comando("insertText", "  ")
        } else if f.tag_name() == "LI" {
            if e.shift_key() { recuar(&f) } else { avancar(&f) }
            gravar()
        }
        return;
    }
    if tecla.starts_with("Arrow") && !modo && !e.shift_key() {
        if let (Some(r), Some(f)) = (faixa().filter(|r| r.collapsed()), folha_atual().filter(|f| f.tag_name() == "P")) {
            let sobe = tecla == "ArrowUp" || tecla == "ArrowLeft";
            let v = if sobe { f.ant() } else { f.prox() };
            if let Some(v) = v.filter(|v| v.m(INTEIRO) && if sobe { no_inicio(&f, &r) } else { no_fim(&f, &r) }) {
                para();
                sel_ilha(Some(v))
            }
        }
    }
    if tecla == "Enter" && e.shift_key() && !folha_atual().is_some_and(|f| f.tag_name() == "PRE") {
        para();
        comando("insertLineBreak", "")
    }
}
fn antes_de_digitar(e: &InputEvent) {
    let t = e.input_type();
    if ilha().is_some() && t.starts_with("insert") {
        return e.prevent_default();
    }
    match t.as_str() {
        "historyUndo" => {
            e.prevent_default();
            desfazer()
        }
        "historyRedo" => {
            e.prevent_default();
            refazer()
        }
        "insertParagraph" => {
            if enter() {
                e.prevent_default();
                gravar();
                if let Some(f) = folha_atual() { ver(&f, ScrollLogicalPosition::Nearest) }
            }
        }
        t if t.starts_with("delete") && apagar_selecao() => {
            e.prevent_default();
            gravar()
        }
        "insertText" if !e.is_composing() && apagar_selecao() => {
            e.prevent_default();
            comando("insertText", &e.data().unwrap_or_default())
        }
        "deleteContentBackward" => {
            if volta_no_inicio() { e.prevent_default() }
        }
        t if t.starts_with("format") && !faixa().is_some_and(|r| r.collapsed()) => e.prevent_default(),
        _ => {}
    }
}
fn digitou(e: &InputEvent) {
    let mut f = folha_atual();
    if f.is_none() {
        arrumar();
        // O navegador pode ter deixado o cursor fora de qualquer bloco.
        if let (None, Some((n, o))) = (folha_atual(), faixa().map(|r| ini(&r))) {
            let b = elem(&n).and_then(|n| n.els().get(o as usize).cloned().or_else(|| n.ult()));
            if let Some(g) = b.and_then(|b| if b.m(FOLHA) { Some(b) } else { b.q(FOLHA) }) { cursor(&g, 0) }
        }
        f = folha_atual()
    }
    if let Some(f) = f.filter(|_| e.input_type() == "insertText") {
        let d = e.data().unwrap_or_default();
        if d == " " && atalho(&f) {
            return;
        }
        let (t, o) = (texto_de_folha(&f), posicao().map_or(0, |p| p.o));
        if d == "`" && f.tag_name() == "P" && t == "```" {
            f.esvazia();
            transformar(&f, "pre", 1);
            return gravar();
        }
        if d == "-" && f.tag_name() == "P" && t == "---" {
            f.so(el("br"));
            return inserir(Some(&f), &el("hr"), None);
        }
        if (d == "/" || d == "@") && f.tag_name() != "PRE" && (o == 1 || entre(&t, o.saturating_sub(2), o.saturating_sub(1)).contains(char::is_whitespace)) { abrir_cmd(d == "/") }
    }
    if let Some(c) = cmd() { seguir_cmd(&c) }
    gravar_logo()
}

/* ---- colar e soltar ---- */
static RE_MD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(#{1,3} |[-*] |\d+\. |```|> |\|)").unwrap());
fn colar(e: &ClipboardEvent) {
    let Some(d) = e.clipboard_data() else { return };
    e.prevent_default();
    let f = folha_atual();
    let dado = |t: &str| d.get_data(t).unwrap_or_default();
    let (tx, h, meu) = (dado("text/plain"), dado("text/html"), dado("text/x-caderno"));
    let fs = arquivos(d.files());
    if !fs.is_empty() && h.is_empty() {
        return guarda_arquivos(f, fs);
    }
    let puro = || comando("insertText", &tx);
    let (Some(r), Some(f)) = (faixa(), f) else { return puro() };
    if celula_tab(&f) || matches!(f.tag_name().as_str(), "PRE" | "FIGCAPTION") {
        return puro();
    }
    if !r.collapsed() && e_http(tx.trim()) {
        return marcar(LINK, Some(&|| novo_link(tx.trim())), true);
    }
    let bs: Vec<Node> = if !meu.is_empty() {
        nos(&limpo(&meu))
    } else if !h.is_empty() || tx.contains('\n') && RE_MD.is_match(&tx) {
        nos(&limpo(&if h.is_empty() { colado_md(&tx) } else { colado(&h) }))
    } else {
        let l: Vec<&str> = tx.lines().filter(|l| !l.trim().is_empty()).collect();
        if l.len() < 2 { vec![] } else { l.iter().map(|x| el("p").c(*x).into()).collect() }
    };
    if bs.is_empty() {
        return puro();
    }
    if !r.collapsed() && !apagar_selecao() { r.delete_contents().unwrap() }
    let f = if f.is_connected() { f } else { folha_atual().unwrap_or(f) };
    let um_p = if bs.len() == 1 { elem(&bs[0]).filter(|e| e.m("p")) } else { None };
    if um_p.is_some() || bs.iter().all(e_texto) {
        let g = doc().create_document_fragment();
        for n in um_p.map(|p| nos(&p)).unwrap_or(bs) {
            g.append_child(&n).unwrap();
        }
        let u = g.last_child();
        if f.child_nodes().length() == 1 { sem_br_final(&f) }
        if let Some(x) = faixa() { x.insert_node(&g).unwrap() } else { g.poe(&f) }
        if let Some(u) = u {
            let y = faixa_nova();
            y.set_start_after(&u).unwrap();
            y.collapse_with_to_start(true);
            seleciona_faixa(&y)
        }
    } else if let Some(mut b) = bloco_de(Some(&f)) {
        if b.tag_name() == "LI" { b = soltar_nivel(&b) }
        let v = f.tag_name() == "P" && vazio_f(&f);
        for n in bs.iter().rev() {
            depois_de(&b, n)
        }
        if v { tira(&f) }
        let u = bs.iter().filter_map(elem).next_back();
        if let Some(g) = u.and_then(|u| if u.m(FOLHA) { Some(u) } else { u.qa(FOLHA).pop() }) { cursor(&g, FIM) }
    }
    if let Some(r) = raiz() { montar(&r) }
    gravar()
}
static RE_BLOCO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<(p|h[1-6]|ul|ol|div|aside|blockquote|pre|figure)").unwrap());
fn copiar(e: &ClipboardEvent) {
    let (Some(r), Some(c)) = (faixa().filter(|r| !r.collapsed()), e.clipboard_data()) else { return };
    let d = el("div");
    d.append_child(&r.clone_contents().unwrap()).unwrap();
    let h = serializar(&d);
    let corta = e.type_() == "cut";
    let blocos = RE_BLOCO.is_match(&h);
    if !blocos && !corta {
        return;
    }
    e.prevent_default();
    if blocos { let _ = c.set_data("text/x-caderno", &h); }
    let _ = c.set_data("text/html", &h);
    let _ = c.set_data("text/plain", &selecao().map(|s| String::from(s.to_string())).unwrap_or_default());
    if corta {
        if !apagar_selecao() { comando("delete", "") }
        arrumar();
        gravar()
    }
}

/* ---- alça do bloco: mover, menu ---- */
fn faz_alca() -> H {
    let mais = btn("plus", "Adicionar bloco abaixo", "", |_| {
        let Some(mut b) = ALCA_B.with_borrow(Clone::clone) else { return };
        if b.tag_name() == "LI" { b = soltar_nivel(&b) }
        let p = p_vazio();
        depois_de(&b, &p);
        cursor(&p, 0);
        comando("insertText", "/")
    });
    let puxa = btn("grip", "Arraste para mover, clique para opções", "", |e| if let Some(b) = ALCA_B.with_borrow(Clone::clone) { menu_bloco(&deste(&e), &b) }).a("draggable", "true")
        .on("dragstart", |e: DragEvent| {
            gravar_ja();
            let b = ALCA_B.with_borrow(Clone::clone);
            if let (Some(b), Some(d)) = (&b, e.data_transfer()) {
                let _ = d.set_data("text/x-bloco", "1");
                d.set_effect_allowed("move");
                d.set_drag_image(b, 0, 0)
            }
            ARRASTA.set(b)
        })
        .on("dragend", |_: Event| {
            ARRASTA.set(None);
            GUIA.with(|g| g.set_hidden(true))
        });
    let a = el("div.alca").c(mais).c(puxa);
    a.set_hidden(true);
    a
}
/// O elemento mais próximo de uma altura da tela.
fn mais_perto(l: Vec<H>, y: f64) -> Option<H> {
    let d = |e: &H| {
        let q = e.ret();
        (q.top() - y).max(y - q.bottom()).max(0.0)
    };
    l.into_iter().filter(|e| e.ret().height() > 0.0).min_by(|a, b| d(a).total_cmp(&d(b)))
}
/// O bloco em um ponto da tela. Nos espaços vazios vale o mais próximo; no vão entre colunas, o da coluna à direita.
pub fn achar_bloco(x: f64, y: f64) -> Option<H> {
    let r = raiz()?;
    let q = r.ret();
    if y < q.top() || y > q.bottom() {
        return None;
    }
    let x = x.max(q.left() + 3.0).min(q.right() - 3.0);
    let l = doc().elements_from_point(x as f32, y as f32);
    let n = l.iter().map(|e| e.unchecked_into::<H>()).find(|e| r.contains(Some(e)) && !igual(e, &r));
    let mut b = n.and_then(|n| bloco_de(Some(&n))).or_else(|| mais_perto(r.els(), y))?;
    while b.m(".cols") {
        let na_altura = |c: &H| {
            let q = c.ret();
            y >= q.top() && y <= q.bottom()
        };
        let mut cs = b.els();
        if cs.iter().any(na_altura) { cs.retain(na_altura) }
        let Some(c) = cs.iter().find(|c| x <= c.ret().right()).or(cs.last()) else { break };
        let Some(k) = mais_perto(c.els(), y) else { break };
        b = k
    }
    if e_lista(&b) { mais_perto(b.els(), y).or(Some(b)) } else { Some(b) }
}
/// O mouse está entre o bloco e a alça dele? Nesse trecho pode haver outro bloco, como a coluna ao lado ou o item de fora
/// de uma lista, e trocar para ele tiraria a alça de baixo do mouse.
fn a_caminho(a: &H, x: f64, y: f64) -> bool {
    let Some(b) = ALCA_B.with_borrow(Clone::clone).filter(|b| !a.hidden() && b.is_connected()) else { return false };
    let (a, b) = (a.ret(), b.ret());
    x >= a.left() - 6.0 && x < b.left() && y >= a.top().min(b.top()) - 6.0 && y <= a.bottom().max(b.bottom()) + 6.0
}
/* ---- colunas ---- */
/// Largura relativa de cada coluna. As que não têm largura guardada recebem a média das outras.
fn pesos(g: &H) -> Vec<f64> {
    let v: Vec<Option<f64>> = g.els().iter().map(|c| c.d("w").and_then(|w| w.trim_end_matches('%').parse().ok()).filter(|w: &f64| *w > 0.0)).collect();
    let (n, soma) = v.iter().flatten().fold((0.0, 0.0), |(n, s), w| (n + 1.0, s + w));
    v.iter().map(|w| w.unwrap_or(if n > 0.0 { soma / n } else { 1.0 })).collect()
}
fn ajusta_cols(g: &H) {
    for (c, w) in g.els().iter().zip(pesos(g)) {
        estilo(c, "flex-grow", &w.to_string())
    }
}
fn poe_pesos(g: &H, v: &[f64]) {
    let soma: f64 = v.iter().sum();
    for (c, w) in g.els().iter().zip(v) {
        c.poe_d("w", &((w / soma * 10000.0).round() / 100.0).to_string())
    }
    ajusta_cols(g)
}
/// Depois de criar ou tirar uma coluna: se havia larguras escolhidas, a soma volta a 100.
fn acerta_pesos(g: &H) {
    if g.els().iter().any(|c| c.d("w").is_some()) { poe_pesos(g, &pesos(g)) } else { ajusta_cols(g) }
}
fn nova_coluna(c: &H, depois: bool, k: &H) -> H {
    let n = el("div.col").c(k);
    if depois { depois_de(c, &n) } else { antes(c, &n) }
    acerta_pesos(&c.mae().unwrap());
    n
}
/// Tira uma coluna. Quando sobra só uma, o conteúdo dela volta a ocupar a página toda.
fn tira_coluna(c: &H) {
    let g = c.mae().unwrap();
    tira(c);
    match g.els().as_slice() {
        [] => tira(&g),
        [u] => troca(&g, &nos(u)),
        _ => acerta_pesos(&g),
    }
}
fn tira_se_vazia(c: Option<H>) {
    if let Some(c) = c.filter(|c| c.is_connected() && c.child_element_count() == 0) { tira_coluna(&c) }
}
/// Backspace em um parágrafo vazio no topo de uma coluna.
fn apagar_na_coluna(f: &H, c: &H) {
    let folhas = |e: H| e.qa(FOLHA).into_iter().filter(|x| x.perto(".dbe").is_none()).collect::<Vec<_>>();
    if let Some(p) = f.prox() {
        tira(f);
        if p.m(FOLHA) { cursor(&p, 0) } else if let Some(k) = folhas(p).first() { cursor(k, 0) }
        return;
    }
    let (a, p) = (c.ant().and_then(|a| folhas(a).pop()), c.prox().and_then(|p| folhas(p).into_iter().next()));
    tira_coluna(c);
    if let Some(a) = a { cursor(&a, FIM) } else if let Some(p) = p { cursor(&p, 0) }
}
fn menu_coluna(anc: &H, c: &H) {
    let g = c.mae().unwrap();
    let mut l = vec![];
    for (t, ic, dep) in [("Coluna à esquerda", "left", false), ("Coluna à direita", "right", true)] {
        l.push(it(t, ic, com!(c; move || {
            let p = p_vazio();
            nova_coluna(&c, dep, &p);
            cursor(&p, 0);
            gravar()
        })))
    }
    for (t, ic, v, dep) in [("Mover coluna para a esquerda", "back", c.ant(), false), ("Mover coluna para a direita", "chev", c.prox(), true)] {
        let Some(v) = v else { continue };
        l.push(it(t, ic, com!(c; move || {
            if dep { depois_de(&v, &c) } else { antes(&v, &c) }
            gravar()
        })))
    }
    if g.els().iter().any(|c| c.d("w").is_some()) { l.push(it("Igualar larguras", "wide", com!(g; move || igualar(&g)))) }
    l.push(sep());
    l.push(it("Texto acima das colunas", "up", com!(g; move || texto_fora(&g, false))));
    l.push(it("Texto abaixo das colunas", "down", com!(g; move || texto_fora(&g, true))));
    l.push(it("Desfazer colunas", "menu", com!(g; move || {
        troca(&g, &g.els().iter().flat_map(|c| nos(c)).collect::<Vec<_>>());
        gravar()
    })));
    l.push(it("Excluir coluna", "lixo", com!(c; move || {
        tira_coluna(&c);
        gravar()
    })).perigo());
    menu(anc, l);
}
fn igualar(g: &H) {
    g.els().iter().for_each(|c| c.tira_d("w"));
    ajusta_cols(g);
    gravar()
}
fn texto_fora(g: &H, depois: bool) {
    let p = p_vazio();
    if depois { depois_de(g, &p) } else { antes(g, &p) }
    cursor(&p, 0);
    gravar()
}
/// Faixa entre duas colunas, para mudar a largura delas. Fica junto da coluna da esquerda: o resto do vão é da alça.
fn faz_borda() -> H {
    const MENOR: f64 = 100.0;
    let g = el("div.borda").a("title", "Arraste para mudar a largura; dois cliques para igualar");
    g.set_hidden(true);
    // Posição inicial do mouse, larguras de todas as colunas e qual delas está à esquerda da faixa.
    type Puxa = (f64, Vec<f64>, usize, Option<Vec<f64>>);
    let ini: Rc<RefCell<Option<Puxa>>> = Rc::default();
    ouvir(&g, "pointerdown", com!(g, ini; move |e: PointerEvent| {
        let Some(a) = BORDA_C.with_borrow(Clone::clone).filter(|_| e.button() == 0) else { return };
        e.prevent_default();
        let _ = g.set_pointer_capture(e.pointer_id());
        let cs = a.mae().unwrap().els();
        let Some(i) = cs.iter().position(|c| igual(c, &a)) else { return };
        ini.replace(Some((e.client_x() as f64, cs.iter().map(|c| c.ret().width()).collect(), i, None)));
    }));
    ouvir(&g, "pointermove", com!(g, ini; move |e: PointerEvent| {
        let mut ini = ini.borrow_mut();
        let (Some((x, w, i, fim)), Some(a)) = (ini.as_mut(), BORDA_C.with_borrow(Clone::clone)) else { return };
        let (l, r) = (w[*i], w[*i + 1]);
        let d = (e.client_x() as f64 - *x).min(r - MENOR).max(MENOR - l);
        if d == 0.0 && fim.is_none() || l + r < 2.0 * MENOR { return }
        let mut n = w.clone();
        n[*i] += d;
        n[*i + 1] -= d;
        for (c, w) in a.mae().unwrap().els().iter().zip(&n) {
            estilo(c, "flex-grow", &w.to_string())
        }
        *fim = Some(n);
        poe_borda(&g, &a)
    }));
    for ev in ["pointerup", "pointercancel"] {
        ouvir(&g, ev, com!(ini; move |_: PointerEvent| {
            let Some((_, _, _, Some(n))) = ini.take() else { return };
            let Some(m) = BORDA_C.with_borrow(Clone::clone).and_then(|a| a.mae()) else { return };
            poe_pesos(&m, &n);
            gravar()
        }))
    }
    ouvir(&g, "dblclick", |_: Event| if let Some(m) = BORDA_C.with_borrow(Clone::clone).and_then(|a| a.mae()) { igualar(&m) });
    g
}
fn poe_borda(g: &H, a: &H) {
    let vw = id("view");
    let (v, p) = (vw.ret(), a.ret());
    px(g, "left", p.right() - 4.0 - v.left() + vw.scroll_left() as f64);
    px(g, "top", p.top() - v.top() + vw.scroll_top() as f64);
    px(g, "height", p.height())
}
fn pos_borda(t: &H, x: f64, y: f64) {
    let g = borda();
    if igual(t, &g) {
        return;
    }
    let par = t.perto(".cols").filter(|c| c.perto(".ed").is_some()).and_then(|c| {
        let cs = c.els();
        cs.windows(2).find(|w| {
            let (p, q) = (w[0].ret(), w[1].ret());
            y >= p.top() && y <= p.bottom() && q.left() > p.right() && x >= p.right() - 4.0 && x <= p.right() + 6.0
        }).map(|w| w[0].clone())
    });
    g.set_hidden(par.is_none());
    if let Some(a) = &par { poe_borda(&g, a) }
    BORDA_C.set(par)
}

/// Borda esquerda a partir da qual a alça de um bloco fica livre: fora do destaque e da citação, para não cobrir o ícone
/// nem a barra. O segundo valor diz se a alça saiu de um deles.
fn margem(b: &H) -> (f64, bool) {
    let (mut l, mut saiu, mut e) = (b.ret().left(), false, b.clone());
    while let Some(m) = e.mae().filter(|m| !m.m(".ed")) {
        if m.m("aside,blockquote") { (l, saiu) = (m.ret().left(), true) }
        // Da segunda coluna em diante, a alça fica no vão.
        if m.m(".col") && m.ant().is_some_and(|a| (a.ret().top() - m.ret().top()).abs() < 1.0) { break }
        e = m
    }
    (l, saiu)
}
fn pos_alca(e: &MouseEvent) {
    let a = alca();
    let Some(t) = alvo(e).filter(|t| aberto() && ARRASTA.with_borrow(|a| a.is_none()) && pop_aberto().is_none() && e.buttons() == 0 && !a.contains(Some(t))) else { return };
    pos_borda(&t, e.client_x() as f64, e.client_y() as f64);
    if a_caminho(&a, e.client_x() as f64, e.client_y() as f64) {
        return;
    }
    let Some(b) = achar_bloco(e.client_x() as f64, e.client_y() as f64) else {
        if t.perto(".page").is_none() { a.set_hidden(true) }
        return;
    };
    // Destaque de um bloco só: a alça é do destaque.
    let b = b.mae().filter(|m| m.m(".cb") && m.child_element_count() == 1).and_then(|m| m.mae()).unwrap_or(b);
    let vw = id("view");
    let (v, q, (esq, saiu)) = (vw.ret(), b.ret(), margem(&b));
    let titulo = matches!(b.tag_name().as_str(), "H1" | "H2" | "H3" | "H4");
    let junto = b.perto(".col").is_some();
    // Números de dois ou mais algarismos ocupam mais espaço antes do item.
    let numero = b.mae().filter(|l| l.tag_name() == "OL").map_or(0.0, |l| ((inicio_ol(&l) + indice(&b) as i32).to_string().len() - 1) as f64 * 9.0);
    a.cl("junto", junto);
    a.set_hidden(false);
    px(&a, "left", (esq - v.left() + vw.scroll_left() as f64 - if b.tag_name() == "LI" && !saiu { 72.0 + numero } else { 50.0 } + if junto { 6.0 } else { 0.0 }).max(0.0));
    px(&a, "top", q.top() - v.top() + vw.scroll_top() as f64 + if titulo { 4.0 } else if b.tag_name() == "ASIDE" { 12.0 } else { 0.0 });
    ALCA_B.set(Some(b))
}
fn sobre_bloco(e: &DragEvent) {
    let Some(ar) = ARRASTA.with_borrow(Clone::clone) else { return };
    let g = guia();
    let (x, y) = (e.client_x() as f64, e.client_y() as f64);
    let Some(b) = achar_bloco(x, y).filter(|b| !ar.contains(Some(b))) else {
        g.set_hidden(true);
        return GUIA_A.set(None);
    };
    e.prevent_default();
    let vw = id("view");
    let v = vw.ret();
    let poe = |l: f64, t: f64, w: f64, h: f64| {
        g.set_hidden(false);
        px(&g, "left", l - v.left() + vw.scroll_left() as f64);
        px(&g, "top", t - v.top() + vw.scroll_top() as f64);
        px(&g, "width", w);
        px(&g, "height", h)
    };
    // Na borda de cima ou de baixo de um grupo de colunas, o bloco sai dele.
    let fora = b.perto(".cols").filter(|c| !ar.contains(Some(c))).filter(|c| {
        let q = c.ret();
        y < q.top() + 6.0 || y > q.bottom() - 6.0
    });
    // Perto da borda direita, o bloco vira uma coluna nova ao lado.
    let topo = if b.tag_name() == "LI" { soltar_nivel(&b) } else { b.clone() };
    let lado = topo.mae().filter(|_| fora.is_none() && !topo.contains(Some(&ar)) && !ar.m(".cols") && ar.q(".cols").is_none()).and_then(|m| {
        let c = if m.m(".col") { m } else if m.m(".ed") { topo.clone() } else { return None };
        let q = c.ret();
        (x > q.right() - (q.width() * 0.2).min(48.0)).then_some(c)
    });
    if let Some(c) = lado {
        let q = c.ret();
        poe(q.right() + if c.m(".col") { 23.0 } else { 4.0 }, q.top(), 3.0, q.height());
        return GUIA_A.set(Some((c, Lado::Direita)));
    }
    let a = fora.unwrap_or(if ar.tag_name() == "LI" { b } else { topo });
    let q = a.ret();
    let depois = y > q.top() + q.height() / 2.0;
    poe(q.left(), if depois { q.bottom() } else { q.top() } - 1.0, q.width(), 3.0);
    GUIA_A.set(Some((a, if depois { Lado::Depois } else { Lado::Antes })))
}
/// Termina o arraste de um bloco. Devolve falso se nenhum bloco estava sendo arrastado.
pub fn soltar_bloco(e: &DragEvent) -> bool {
    let Some(mut b) = ARRASTA.with_borrow(Clone::clone) else { return false };
    let g = guia();
    let Some((a, lado)) = GUIA_A.take().filter(|_| !g.hidden()) else { return true };
    e.prevent_default();
    let l = b.mae().unwrap();
    let de = b.perto(".col");
    if b.tag_name() == "LI" && a.tag_name() != "LI" {
        let n = casca(&l);
        n.remove_attribute("start").unwrap();
        b.poe(&n);
        b = n
    }
    match lado {
        Lado::Antes => antes(&a, &b),
        Lado::Depois => depois_de(&a, &b),
        Lado::Direita if a.m(".col") => {
            nova_coluna(&a, true, &b);
        }
        Lado::Direita => {
            let c = el("div.col");
            let g = el("div.cols").c(&c);
            antes(&a, &g);
            a.poe(&c);
            nova_coluna(&c, true, &b);
        }
    }
    if e_lista(&l) && l.child_element_count() == 0 { tira(&l) }
    tira_se_vazia(de);
    ARRASTA.set(None);
    g.set_hidden(true);
    arrumar();
    gravar();
    true
}
fn mover_bloco(b: &H, sobe: bool) {
    if sobe {
        let Some(v) = b.ant() else { return };
        antes(&v, b)
    } else {
        let Some(v) = b.prox() else { return };
        depois_de(&v, b)
    }
    gravar()
}
fn duplicar_bloco(b: &H) {
    let d = el("div");
    d.append_child(&b.clone_node_with_deep(true).unwrap()).unwrap();
    if let Some(n) = limpo(&serializar(&d)).pri() {
        depois_de(b, &n);
        if let Some(m) = b.mae() { montar(&m) }
        gravar()
    }
}
fn linha_tab(c: &H, depois: bool) {
    let r = c.mae().unwrap();
    let n = el("tr").cs(r.els().iter().map(|_| com_br(el("td"))));
    if depois { depois_de(&r, &n) } else { antes(&r, &n) }
    gravar()
}
fn indice(c: &H) -> usize {
    c.mae().and_then(|r| r.els().iter().position(|x| igual(x, c))).unwrap_or(0)
}
fn col_tab(c: &H, depois: bool) {
    let i = indice(c);
    for r in c.perto("table").unwrap().qa("tr") {
        let cs = r.els();
        let Some(x) = cs.get(i.min(cs.len().saturating_sub(1))) else { continue };
        let n = com_br(el(&x.tag_name().to_lowercase()));
        if depois { depois_de(x, &n) } else { antes(x, &n) }
    }
    gravar()
}
const LINGUAS: [&str; 19] = ["", "javascript", "typescript", "python", "html", "css", "sql", "bash", "json", "java", "c", "cpp", "csharp", "php", "ruby", "go", "rust", "yaml", "markdown"];
fn pinta(a: &H, c: String) {
    let mut v: Vec<String> = a.class_name().split_whitespace().filter(|x| !x.starts_with("k-") && !x.starts_with("b-") && *x != "cur").map(Into::into).collect();
    if !c.is_empty() { v.push(c) }
    a.set_class_name(&v.join(" "));
    gravar()
}
fn icone_destaque(anc: &H, i: &H) {
    escolher_icone(anc, false, com!(i; move |n| {
        i.tira_d("f");
        i.set_text_content(Some(&n.and_then(|n| n.t).unwrap_or_default()));
        gravar()
    }))
}
fn menu_destaque(anc: &H, d: &H) {
    let mut l = vec![];
    if let Some(i) = d.q(".ico") { l.push(it("Ícone", "star", com!(anc; move || icone_destaque(&anc, &i)))) }
    l.push(it("Cor do destaque", "cor", com!(anc, d; move || menu_cor(&anc, com!(d; move |c| pinta(&d, c))))));
    l.push(it("Desfazer destaque", "menu", com!(d; move || {
        if let Some(c) = d.q(".cb") { troca(&d, &nos(&c)) }
        gravar()
    })));
    l.push(it("Excluir destaque", "lixo", com!(d; move || {
        let c = d.mae().and_then(|m| m.perto(".col"));
        tira(&d);
        tira_se_vazia(c);
        gravar()
    })).perigo());
    menu(anc, l);
}
fn menu_bloco(anc: &H, b: &H) {
    let f = if b.m(FOLHA) { Some(b.clone()) } else if b.m(".tog") { b.q(".th") } else if b.m("aside") { b.q(".cb").and_then(|c| c.pri()).filter(|f| f.m(FOLHA)) } else { None };
    let cel = b.m(".tw").then(|| ed(|e| e.cur.clone()).flatten().filter(|c| b.contains(Some(c)) && celula_tab(c)).or_else(|| b.q("td,th"))).flatten();
    let mut l = vec![];
    if let Some(f) = f {
        l.push(it("Transformar em…", "texto", com!(anc; move || {
            menu(&anc, comandos().into_iter().filter_map(|c| {
                let Faz_::Vira(t) = c.f else { return None };
                Some(it(c.t, c.ic, com!(f; move || {
                    transformar(&f, t, 1);
                    gravar()
                })).dica(c.d).chaves(c.k))
            }).collect());
        })))
    }
    if !b.m(".img,.fl,.bm,.dbe,.toc,.pl,hr,pre,.cols") {
        l.push(it("Cor", "cor", com!(anc, b; move || menu_cor(&anc, com!(b; move |c| pinta(&if b.m(".tw") { b.q("table").unwrap() } else { b.clone() }, c))))))
    }
    if b.tag_name() == "PRE" {
        l.push(it("Copiar código", "copy", com!(b; move || spawn(com!(b; async move {
            let _ = wasm_bindgen_futures::JsFuture::from(jan().navigator().clipboard().write_text(&b.t())).await;
            toast("Código copiado.")
        })))));
        let lg = b.dd("lang");
        let poe = Rc::new(com!(b; move |l: &str| {
            b.poe_d("lang", l);
            b.set_text_content(Some(&b.t()));
            pintar_codigo(&b);
            gravar()
        }));
        l.push(it(format!("Linguagem: {}", if lg.is_empty() { "nenhuma" } else { &lg }), "code", com!(anc; move || {
            menu_com(&anc, LINGUAS.iter().map(|&l| it(if l.is_empty() { "Nenhuma" } else { l }, "", com!(poe; move || poe(l)))).collect(), Mop { filtro: Some("Buscar linguagem"), criar: Some(Rc::new(com!(poe; move |l: String| poe(&l.to_lowercase())))), ..Default::default() });
        })))
    }
    let arq = b.d("f").map(|f| (f, b.dd("n")));
    if b.m(".img") {
        if let Some((f, n)) = arq.clone() { l.push(it("Ampliar", "find", move || abrir_arquivo(&f, &n))) }
        l.push(it("Largura", "wide", com!(anc, b; move || {
            let w0 = b.dd("w");
            menu(&anc, [("Original", ""), ("25%", "25%"), ("50%", "50%"), ("75%", "75%"), ("100%", "100%")].iter().map(|&(t, w)| it(t, "", com!(b; move || {
                if w.is_empty() { b.tira_d("w") } else { b.poe_d("w", w) }
                if let Some(m) = b.mae() { montar(&m) }
                gravar()
            })).on(w0 == w)).collect());
        })))
    }
    if let Some((f, n)) = arq.filter(|_| b.m(".img,.fl")) { l.push(it("Baixar", "imp", move || baixar_arquivo(&f, &n))) }
    if let Some(c) = cel {
        l.push(sep());
        for (t, ic, dep) in [("Linha acima", "up", false), ("Linha abaixo", "down", true)] {
            l.push(it(t, ic, com!(c; move || linha_tab(&c, dep))))
        }
        for (t, ic, dep) in [("Coluna à esquerda", "left", false), ("Coluna à direita", "right", true)] {
            l.push(it(t, ic, com!(c; move || col_tab(&c, dep))))
        }
        l.push(it("Excluir linha", "x", com!(b, c; move || {
            tira(&c.mae().unwrap());
            if b.q("tr").is_none() { tira(&b) }
            arrumar();
            gravar()
        })));
        l.push(it("Excluir coluna", "x", com!(b, c; move || {
            let i = indice(&c);
            for r in b.qa("tr") {
                if let Some(x) = r.els().get(i) { tira(x) }
            }
            if b.q("td,th").is_none() { tira(&b) }
            arrumar();
            gravar()
        })))
    }
    if let Some(d) = b.perto("aside") { l.push(it("Destaque…", "star", com!(anc; move || menu_destaque(&anc, &d)))) }
    if let Some(c) = b.perto(".col") { l.push(it("Coluna…", "wide", com!(anc; move || menu_coluna(&anc, &c)))) }
    l.push(sep());
    l.push(it("Mover para cima", "up", com!(b; move || mover_bloco(&b, true))).dica("Ctrl+Shift+↑"));
    l.push(it("Mover para baixo", "down", com!(b; move || mover_bloco(&b, false))).dica("Ctrl+Shift+↓"));
    l.push(it("Duplicar", "copy", com!(b; move || duplicar_bloco(&b))).dica("Ctrl+D"));
    l.push(it("Excluir", "lixo", com!(b; move || {
        if b.m(".dbe") {
            ed(|e| e.sel = Some(b.clone()));
            return apagar_ilha();
        }
        let l = b.mae().unwrap();
        let c = b.perto(".col");
        tira(&b);
        if e_lista(&l) && l.child_element_count() == 0 { tira(&l) }
        tira_se_vazia(c);
        arrumar();
        gravar()
    })).perigo());
    menu(anc, l);
}

/* ---- abrir uma página no editor ---- */
pub fn abrir(p: &Pagina) -> H {
    let e = el("div.ed.body").a("contenteditable", "true").a("spellcheck", "true").a("role", "textbox").a("aria-label", "Conteúdo da página").a("aria-multiline", "true").c(nos(&limpo(&p.html)));
    cancela(T_GRAVAR.replace(0));
    ED.set(Some(Ed { pg: p.id.clone(), el: e.clone(), pilha: vec![], volta: vec![], sel: None, cur: None }));
    montar(&e);
    arrumar();
    let h = serializar(&e);
    ed(|x| x.pilha.push((h, None)));
    // Campos e células dentro de um banco de dados cuidam das próprias teclas.
    let meu = com!(e; move |x: &Event| {
        let t = alvo(x);
        t.is_some_and(|t| igual(&t, &e) || t.tag_name() == "FIGCAPTION") && raiz().is_some_and(|r| igual(&r, &e))
    });
    ouvir(&e, "keydown", com!(meu; move |x: KeyboardEvent| if meu(&x) { teclado(&x) }));
    ouvir(&e, "beforeinput", com!(meu; move |x: InputEvent| if meu(&x) { antes_de_digitar(&x) }));
    ouvir(&e, "input", move |x: InputEvent| if meu(&x) { digitou(&x) });
    ouvir(&e, "paste", |x: ClipboardEvent| if alvo(&x).is_some_and(|t| t.perto(".dbe").is_none()) { colar(&x) });
    for ev in ["copy", "cut"] {
        ouvir(&e, ev, |x: ClipboardEvent| if alvo(&x).is_some_and(|t| t.perto(".dbe").is_none()) { copiar(&x) })
    }
    ouvir(&e, "mousedown", |x: MouseEvent| {
        let Some(t) = alvo(&x) else { return };
        if t.perto(".dbe").is_some() {
            return sel_ilha(None);
        }
        let cx = x.client_x() as f64;
        if let Some(li) = t.perto(".todo>li").filter(|li| igual(li, &t) && cx < li.ret().left() + 2.0) {
            x.prevent_default();
            return alterna_tarefa(&li);
        }
        if let Some(th) = t.perto(".th").filter(|h| cx < h.ret().left() + 22.0) {
            x.prevent_default();
            return alterna_aberto(&th.mae().unwrap());
        }
        let i = t.perto(".img,.fl,.bm,.toc,hr").filter(|_| t.perto("figcaption,button,a,video,audio").is_none());
        if i.is_some() { x.prevent_default() }
        sel_ilha(i)
    });
    ouvir(&e, "dblclick", |x: Event| {
        if let Some(i) = alvo(&x).filter(|t| t.tag_name() == "IMG").and_then(|t| t.perto(".img")) {
            if let Some(f) = i.d("f") { abrir_arquivo(&f, &i.dd("n")) }
        }
    });
    ouvir(&e, "click", |x: MouseEvent| {
        let Some(a) = alvo(&x).and_then(|t| t.perto("a[href]")).filter(|a| a.perto(".dbe,.bm").is_none()) else { return };
        let h = a.get_attribute("href").unwrap_or_default();
        if a.d("page").is_some() || a.perto(".pl").is_some() {
            x.prevent_default();
            ir(&h)
        } else if a.d("f").is_none() && (x.ctrl_key() || x.meta_key()) {
            x.prevent_default();
            if h.starts_with('#') { ir(&h) } else { let _ = jan().open_with_url_and_target_and_features(&h, "_blank", "noopener"); }
        }
    });
    ouvir(&e, "blur", |_: Event| gravar_ja());
    e
}
/// Põe o cursor no começo do texto. Com `nova`, abre uma linha antes dele.
pub fn entra(nova: bool) {
    let (Some(r), Some(f)) = (raiz(), folhas().first().cloned()) else { return };
    if nova && !vazio_f(&f) {
        let n = p_vazio();
        no_comeco(&r, &n);
        cursor(&n, 0)
    } else {
        cursor(&f, 0)
    }
}
/// Clique no espaço vazio abaixo do texto.
pub fn clique_abaixo(y: f64) {
    if let Some(r) = raiz().filter(|r| y > r.ret().bottom() - 20.0) {
        if let Some(u) = r.ult() { cursor(&u, 0) }
    }
}
/// Atualiza os links para páginas que mudaram de nome ou foram para a lixeira.
pub fn atualiza_links(m: &std::collections::HashSet<String>) {
    for e in raiz().map(|r| r.qa(".pl")).unwrap_or_default() {
        let i = e.dd("page");
        if !m.contains(&i) {
            continue;
        }
        if let Some(p) = pg(&i) {
            e.set_hidden(!viva(&p));
            if let Some(s) = e.q("span:last-child") { s.set_text_content(Some(p.nome())) }
        }
    }
}
pub fn solta_arquivos(e: &DragEvent, fs: Vec<File>) {
    guarda_arquivos(achar_bloco(e.client_x() as f64, e.client_y() as f64), fs)
}
pub fn liga() {
    BS.with(|b| corpo().append_child(b).unwrap());
    ouvir(&doc(), "selectionchange", |_: Event| mudou_selecao());
    ouvir(&doc(), "keydown", |e: KeyboardEvent| {
        let solto = doc().active_element().is_none_or(|a| igual(&a, &corpo()));
        if solto && ilha().is_some() && matches!(e.key().as_str(), "Backspace" | "Delete" | "Enter" | "ArrowDown" | "ArrowUp") { teclado(&e) }
        // Mudar uma coluna de largura não põe o cursor no texto, mas também se desfaz.
        if solto && aberto() && (e.ctrl_key() || e.meta_key()) && matches!(e.key().to_lowercase().as_str(), "z" | "y") { teclado(&e) }
    });
    let v = id("view");
    ouvir(&v, "mousemove", |e: MouseEvent| pos_alca(&e));
    ouvir(&v, "dragover", |e: DragEvent| sobre_bloco(&e));
    ouvir(&v, "scroll", |_: Event| esconde_barra())
}
