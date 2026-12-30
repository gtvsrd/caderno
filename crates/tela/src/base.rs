//! Páginas na memória, comunicação com o servidor, salvamento, menus e janelas.
use crate::{app, com, editor, u::*};
use futures_channel::oneshot;
use futures_util::future::{LocalBoxFuture, join_all};
use nucleo::{limpeza::limpa, modelo::*, texto::*, valor};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    future::Future,
    rc::Rc,
};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::*;

/* ---- comunicação ---- */
pub enum Corpo {
    Nada,
    Json(String),
    Bruto(Blob),
}
#[derive(Debug, Clone, Default)]
pub struct Falha {
    pub status: u16,
    pub msg: String,
    pub dados: Value,
}
impl From<JsValue> for Falha {
    fn from(e: JsValue) -> Self {
        Falha { msg: erro_js(&e), ..Default::default() }
    }
}
impl From<String> for Falha {
    fn from(msg: String) -> Self {
        Falha { msg, ..Default::default() }
    }
}
pub type Res<T> = Result<T, Falha>;

async fn pedir(m: &str, p: &str, c: Corpo) -> Res<Response> {
    let o = RequestInit::new();
    o.set_method(m);
    let h = Headers::new()?;
    h.set("X-Caderno", "1")?;
    match c {
        Corpo::Nada => {}
        Corpo::Json(s) => {
            h.set("Content-Type", "application/json")?;
            o.set_body(&s.into())
        }
        Corpo::Bruto(b) => o.set_body(&b),
    }
    o.set_headers(&h);
    let r = JsFuture::from(jan().fetch_with_str_and_init(&format!("/api/{p}"), &o)).await;
    // O navegador só diz algo como "Load failed", em inglês.
    let r: Response = r.map_err(|_| Falha::from("O Caderno não respondeu. Verifique se ele continua aberto e tente de novo.".to_string()))?.unchecked_into();
    if r.ok() {
        return Ok(r);
    }
    let t = JsFuture::from(r.text()?).await.ok().and_then(|t| t.as_string()).unwrap_or_default();
    let dados: Value = serde_json::from_str(&t).unwrap_or_default();
    Err(Falha { status: r.status(), msg: dados["erro"].as_str().unwrap_or("Falha ao falar com o servidor").into(), dados })
}
pub async fn api<T: serde::de::DeserializeOwned>(m: &str, p: &str, c: Corpo) -> Res<T> {
    let r = pedir(m, p, c).await?;
    let t = JsFuture::from(r.text()?).await?.as_string().unwrap_or_default();
    serde_json::from_str(&t).map_err(|_| Falha::from("Resposta inesperada do servidor".to_string()))
}
/// Pede um .zip ao servidor. Devolve falso se o usuário desistiu de escolher onde salvar.
pub async fn api_zip(p: &str, corpo: Value, nome: &str) -> Res<bool> {
    let r = pedir("POST", p, Corpo::Json(corpo.to_string())).await?;
    if NA_JANELA.get() {
        let t = JsFuture::from(r.text()?).await?.as_string().unwrap_or_default();
        return Ok(serde_json::from_str::<Value>(&t).is_ok_and(|v| v["salvo"].is_string()));
    }
    let b: Blob = JsFuture::from(r.blob()?).await?.unchecked_into();
    let u = Url::create_object_url_with_blob(&b)?;
    el("a").a("href", &u).a("download", nome).click();
    depois(60_000, move || {
        let _ = Url::revoke_object_url(&u);
    });
    Ok(true)
}
pub fn url_arq(f: &str) -> String {
    format!("/arquivo/{f}")
}
pub fn url_fig(f: &Figura) -> String {
    f.f.as_ref().map(|f| url_arq(f)).or_else(|| f.u.clone()).unwrap_or_default()
}
pub async fn subir(f: &File) -> Res<Anexo> {
    let e = ext_limpa(&f.name());
    let e = if !e.is_empty() { e } else {
        match f.type_().as_str() {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            "image/gif" => "gif",
            "image/webp" => "webp",
            _ => "",
        }.into()
    };
    let i = novo_id() + &if e.is_empty() { String::new() } else { format!(".{e}") };
    api::<Value>("PUT", &format!("arquivo/{i}"), Corpo::Bruto(f.clone().unchecked_into())).await?;
    let n = f.name();
    Ok(Anexo { id: i, name: if n.is_empty() { format!("imagem.{}", if e.is_empty() { "png" } else { &e }) } else { n }, size: f.size() as u64 })
}

/* ---- páginas ---- */
type Pg = Rc<Pagina>;
type Ouvinte = Rc<dyn Fn(&HashSet<String>) -> bool>;
#[derive(Default)]
struct Estado {
    pg: BTreeMap<String, Pg>,
    filhos: Option<HashMap<String, Vec<Pg>>>,
    textos: HashMap<String, Rc<(String, String)>>,
    sujas: Vec<String>,
    enviando: HashSet<String>,
    mudadas: HashSet<String>,
    ouvintes: Vec<Ouvinte>,
    pasta: String,
    relatorios: Vec<Relatorio>,
}
thread_local! {
    static S: RefCell<Estado> = RefCell::default();
    static T_SALVAR: Cell<i32> = const { Cell::new(0) };
    static FALHOU: Cell<i32> = const { Cell::new(0) };
    static QUADRO: Cell<bool> = const { Cell::new(false) };
    static CANAL: Option<BroadcastChannel> = BroadcastChannel::new("caderno").ok();
    /// O caderno foi excluído: nada mais desta tela deve ser salvo.
    pub static ENCERRADO: Cell<bool> = const { Cell::new(false) };
    pub static NA_JANELA: Cell<bool> = const { Cell::new(false) };
}
fn s<T>(f: impl FnOnce(&mut Estado) -> T) -> T {
    S.with_borrow_mut(f)
}
pub fn pg(i: &str) -> Option<Pg> {
    s(|s| s.pg.get(i).cloned())
}
pub fn todas() -> Vec<Pg> {
    s(|s| s.pg.values().cloned().collect())
}
pub fn pasta() -> String {
    s(|s| s.pasta.clone())
}
pub fn relatorios() -> Vec<Relatorio> {
    s(|s| s.relatorios.clone())
}
pub fn novo_relatorio(r: Relatorio) {
    s(|s| s.relatorios.insert(0, r))
}
pub fn carrega(t: Tudo) {
    NA_JANELA.set(t.janela);
    s(|s| {
        s.pg = t.paginas.into_iter().map(|p| (p.id.clone(), Rc::new(p))).collect();
        s.pasta = t.pasta;
        s.relatorios = t.relatorios;
        s.filhos = None;
        s.textos.clear();
    })
}
/// Põe uma página na memória, sem salvar.
pub fn guarda_pg(p: Pagina) {
    s(|s| {
        s.filhos = None;
        s.textos.remove(&p.id);
        s.pg.insert(p.id.clone(), Rc::new(p));
    })
}
pub fn nome_de(i: &str) -> String {
    pg(i).map_or("Sem título".into(), |p| p.nome().into())
}
pub fn filhos(i: &str) -> Vec<Pg> {
    s(|s| {
        if s.filhos.is_none() {
            let mut m: HashMap<String, Vec<Pg>> = HashMap::new();
            for p in s.pg.values().filter(|p| p.trash.is_none()) {
                let k = p.parent.as_ref().filter(|k| s.pg.contains_key(*k)).cloned().unwrap_or_default();
                m.entry(k).or_default().push(p.clone());
            }
            for l in m.values_mut() {
                l.sort_by(|a, b| a.ord.total_cmp(&b.ord).then_with(|| compara(a.nome(), b.nome())))
            }
            s.filhos = Some(m);
        }
        s.filhos.as_ref().unwrap().get(i).cloned().unwrap_or_default()
    })
}
/// A página e tudo acima dela estão fora da lixeira?
pub fn viva(p: &Pagina) -> bool {
    s(|s| {
        let mut p = p;
        for _ in 0..99 {
            if p.trash.is_some() {
                return false;
            }
            match p.parent.as_ref().and_then(|m| s.pg.get(m)) {
                Some(m) => p = m,
                None => return true,
            }
        }
        true
    })
}
pub fn mae(p: &Pagina) -> Option<Pg> {
    p.parent.as_ref().and_then(|m| pg(m))
}
pub fn e_linha(p: &Pagina) -> bool {
    mae(p).is_some_and(|m| m.db.is_some())
}
pub fn dentro(i: &str, de: &str) -> bool {
    let mut p = pg(i);
    for _ in 0..99 {
        match p {
            Some(x) if x.id == de => return true,
            Some(x) => p = mae(&x),
            None => return false,
        }
    }
    false
}
/// Texto da página para a busca: como é, e sem acentos nem maiúsculas.
pub fn texto_de(p: &Pagina) -> Rc<(String, String)> {
    if let Some(t) = s(|s| s.textos.get(&p.id).cloned()) {
        return t;
    }
    let m = mae(p);
    let t = valor::texto_de(p, m.as_ref().and_then(|m| m.db.as_ref()), &nome_de);
    let f = fold(&t);
    let t = Rc::new((t, f));
    s(|s| s.textos.insert(p.id.clone(), t.clone()));
    t
}
pub fn ouvir_paginas(f: impl Fn(&HashSet<String>) -> bool + 'static) {
    s(|s| s.ouvintes.push(Rc::new(f)))
}
/// Altera uma página e agenda o salvamento.
pub fn mudar(i: &str, f: impl FnOnce(&mut Pagina)) {
    let Some(p) = pg(i) else { return };
    let mut p = (*p).clone();
    f(&mut p);
    p.up = agora();
    guarda_pg(p);
    salvar(i)
}
fn salvar(i: &str) {
    s(|s| {
        if !s.sujas.iter().any(|x| x == i) { s.sujas.push(i.into()) }
    });
    agenda(450);
    estado();
    avisar(i)
}
fn agenda(ms: i32) {
    cancela(T_SALVAR.get());
    T_SALVAR.set(depois(ms, || spawn(descarregar())))
}
pub fn avisar(i: &str) {
    s(|s| {
        s.mudadas.insert(i.into());
        if let Some(m) = s.pg.get(i).and_then(|p| p.parent.clone()) { s.mudadas.insert(m); }
    });
    if !QUADRO.replace(true) {
        no_quadro(|| {
            QUADRO.set(false);
            let (m, l) = s(|s| (std::mem::take(&mut s.mudadas), s.ouvintes.clone()));
            for f in l {
                if !f(&m) { s(|s| s.ouvintes.retain(|x| !Rc::ptr_eq(x, &f))) }
            }
        })
    }
}
fn publica(v: Value) {
    CANAL.with(|c| {
        if let Some(c) = c { let _ = c.post_message(&v.to_string().into()); }
    })
}
pub fn publica_pg(i: &str) {
    if let Some(p) = pg(i) { publica(json!(*p)) }
}
pub fn publica_exclusao() {
    publica(json!({ "tudoExcluido": true }))
}
pub fn pendentes() -> bool {
    s(|s| !s.sujas.is_empty() || !s.enviando.is_empty())
}
pub fn enviando() -> bool {
    s(|s| !s.enviando.is_empty())
}
pub fn falhou() -> bool {
    FALHOU.get() > 0
}
pub fn esquece_tudo() {
    cancela(T_SALVAR.get());
    FALHOU.set(0);
    s(|s| {
        let o = std::mem::take(&mut s.ouvintes);
        let pasta = std::mem::take(&mut s.pasta);
        *s = Estado { ouvintes: o, pasta, ..Default::default() }
    })
}
/// Agrupa por página, tenta de novo em caso de falha e nunca descarta o que está pendente.
pub async fn descarregar() {
    if ENCERRADO.get() {
        return;
    }
    cancela(T_SALVAR.get());
    let l: Vec<String> = s(|s| {
        let l: Vec<String> = s.sujas.iter().filter(|i| !s.enviando.contains(*i)).take(8).cloned().collect();
        s.sujas.retain(|i| !l.contains(i));
        s.enviando.extend(l.iter().cloned());
        l
    });
    join_all(l.iter().map(|i| envia(i))).await;
    estado();
    if s(|s| !s.sujas.is_empty()) && !ENCERRADO.get() {
        let f = FALHOU.get();
        agenda(if f > 0 { (1500 * f).min(15000) } else { 150 })
    }
}
async fn envia(i: &str) {
    if let Some(p) = pg(i) {
        match api::<Value>("PUT", &format!("pagina/{i}"), Corpo::Json(serde_json::to_string(&*p).unwrap())).await {
            Ok(r) => {
                poe_rev(i, r["rev"].as_u64().unwrap_or(0));
                FALHOU.set(0);
                publica_pg(i)
            }
            Err(e) if e.status == 409 => {
                editor::gravar_ja();
                let Some(minha) = pg(i) else { return };
                s(|s| s.sujas.retain(|x| x != i));
                if let Ok(d) = serde_json::from_value::<Pagina>(e.dados["pagina"].clone()) {
                    let c = Pagina { id: novo_id(), rev: 0, title: format!("{} (cópia em conflito)", minha.nome()), ord: minha.ord + 0.001, ..(*minha).clone() };
                    let k = c.id.clone();
                    guarda_pg(c);
                    guarda_pg(d);
                    s(|s| s.sujas.push(k));
                    avisar(i);
                    toast("Esta página mudou em outra janela. Sua versão foi guardada como cópia.");
                    app::recarregar(i)
                }
            }
            Err(_) => {
                s(|s| {
                    if !s.sujas.iter().any(|x| x == i) { s.sujas.push(i.into()) }
                });
                FALHOU.set(FALHOU.get() + 1)
            }
        }
    }
    s(|s| s.enviando.remove(i));
}
pub fn poe_rev(i: &str, rev: u64) {
    if let Some(p) = pg(i) { s(|s| s.pg.insert(i.into(), Rc::new(Pagina { rev, ..(*p).clone() }))); }
    s(|s| s.filhos = None)
}
pub fn estado() {
    let e = id("st");
    let f = falhou();
    e.set_text_content(Some(if f { "Não salvo" } else if pendentes() { "Salvando…" } else { "Salvo" }));
    e.set_class_name(if f { "ruim" } else { "" });
    e.set_title(if f { "O servidor do Caderno não respondeu. Não feche esta tela: vou tentar de novo." } else { "" })
}
/// Espera tudo o que está pendente chegar ao disco.
pub async fn salvar_tudo() -> Res<()> {
    editor::gravar_ja();
    while pendentes() {
        descarregar().await;
        if falhou() {
            return Err("Há mudanças que ainda não foram salvas. Verifique se o Caderno continua aberto.".to_string().into());
        }
        espera(40).await
    }
    Ok(())
}
pub fn liga_salvamento() {
    ouvir(&jan(), "beforeunload", |e: Event| {
        if ENCERRADO.get() {
            return;
        }
        editor::gravar_ja();
        if pendentes() {
            spawn(descarregar());
            e.prevent_default()
        }
    });
    CANAL.with(|c| {
        let Some(c) = c else { return };
        ouvir(c, "message", |e: MessageEvent| {
            let v: Value = e.data().as_string().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            if v["tudoExcluido"] == true {
                esquece_tudo();
                ENCERRADO.set(true);
                ir("");
                let _ = jan().location().reload();
            } else if let Some(a) = v["apagada"].as_str() {
                esquece(a);
                avisar(a)
            } else if let Ok(p) = serde_json::from_value::<Pagina>(v) {
                editor::gravar_ja();
                if s(|s| s.sujas.contains(&p.id) || s.enviando.contains(&p.id)) {
                    return;
                }
                let i = p.id.clone();
                guarda_pg(p);
                avisar(&i);
                app::recarregar(&i)
            }
        })
    })
}
fn esquece(i: &str) {
    s(|s| {
        s.pg.remove(i);
        s.textos.remove(i);
        s.sujas.retain(|x| x != i);
        s.filhos = None
    })
}
pub fn ord_fim(i: &str) -> f64 {
    filhos(i).last().map_or(0.0, |p| p.ord) + 1.0
}
/// Página nova, que vai para o fim da lista.
pub fn nova(mae: Option<&str>) -> Pagina {
    Pagina { parent: mae.map(Into::into), ord: f64::NAN, ..Default::default() }
}
pub fn criar(p: Pagina) -> Pg {
    let i = novo_id();
    let ord = if p.ord.is_nan() { ord_fim(p.parent.as_deref().unwrap_or("")) } else { p.ord };
    guarda_pg(Pagina { id: i.clone(), ord, rev: 0, cr: agora(), up: agora(), ..p });
    salvar(&i);
    pg(&i).unwrap()
}
pub fn criar_banco(p: Pagina) -> Pg {
    let st = id_curto();
    let op = |v: &str, c: &str| Opcao { v: v.into(), c: c.into() };
    let vis = |n: &str, t: &str| Visao { id: id_curto(), name: n.into(), tipo: t.into(), ..Default::default() };
    let db = Banco {
        titulo: "Nome".into(),
        tpos: None,
        cols: vec![
            Coluna { id: st.clone(), name: "Status".into(), tipo: "select".into(), opts: Some(vec![op("A fazer", "gray"), op("Em andamento", "blue"), op("Concluído", "green")]) },
            Coluna { id: id_curto(), name: "Data".into(), tipo: "date".into(), opts: None },
        ],
        views: vec![vis("Tabela", "table"), Visao { group: Some(st), ..vis("Quadro", "board") }],
    };
    criar(Pagina { db: Some(db), ..p })
}
/// HTML de dentro de um elemento, sem perder a linha vazia no começo de um bloco de código.
pub fn interno(d: &H) -> String {
    for p in d.qa("pre") {
        if p.t().starts_with('\n') { no_comeco(&p, &d.owner_document().unwrap().create_text_node("\n")) }
    }
    d.inner_html()
}
pub fn limpo(h: &str) -> H {
    let d = el_inerte("div");
    d.set_inner_html(&limpa(h));
    d
}
/// Altera o texto de uma página que pode não estar aberta. `f` devolve falso se não mudou nada.
pub fn editar_html(i: &str, f: impl FnOnce(&H) -> bool) {
    let Some(p) = pg(i) else { return };
    let d = limpo(&p.html);
    if !f(&d) {
        return;
    }
    let h = interno(&d);
    mudar(i, |p| p.html = h);
    app::recarregar(i)
}
pub fn link_para(i: &str) -> H {
    el_inerte("div.pl").a("data-page", i)
}
pub fn mover(i: &str, novo: Option<&str>, ord: Option<f64>) {
    let Some(p) = pg(i) else { return };
    if novo.is_some_and(|n| dentro(n, i)) {
        return toast("Não dá para mover uma página para dentro dela mesma.");
    }
    editor::gravar_ja();
    let p = pg(i).unwrap_or(p);
    let velho = p.parent.clone();
    let mut props = p.props.clone();
    let mut html = None;
    if velho.as_deref() != novo {
        let (a, b) = (velho.as_ref().and_then(|v| pg(v)), novo.and_then(pg));
        let sel = format!(r#".pl[data-page="{i}"],.dbe[data-db="{i}"]"#);
        if let Some(a) = a.as_ref().filter(|a| a.db.is_none()) {
            editar_html(&a.id, |d| {
                let l = d.qa(&sel);
                l.iter().for_each(|x| tira(x));
                !l.is_empty()
            })
        }
        if let Some(b) = b.as_ref().filter(|b| b.db.is_none()) {
            editar_html(&b.id, |d| {
                if d.q(&sel).is_some() {
                    return false;
                }
                link_para(i).poe(d);
                true
            })
        }
        if b.is_some_and(|b| b.db.is_some()) {
            props.get_or_insert_default();
        } else {
            // Fora do banco, as propriedades viram uma tabela no começo da página.
            if let (Some(db), Some(_)) = (a.as_ref().and_then(|a| a.db.as_ref()), &props) {
                let l: Vec<H> = db.cols.iter().map(|c| (c, valor::val_txt(c, p.prop(&c.id), &nome_de))).filter(|x| !x.1.is_empty()).map(|(c, t)| el_inerte("tr").c(el_inerte("th").c(&c.name)).c(el_inerte("td").c(t))).collect();
                if !l.is_empty() { html = Some(el_inerte("div.tw").c(el_inerte("table").c(el_inerte("tbody").c(l))).outer_html() + &p.html) }
            }
            props = None
        }
    }
    let ord = ord.unwrap_or_else(|| ord_fim(novo.unwrap_or("")));
    mudar(i, |p| {
        p.props = props;
        if let Some(h) = html { p.html = h }
        p.parent = novo.map(Into::into);
        p.ord = ord
    });
    // Se ela está aberta, o texto e as propriedades na tela podem ter mudado.
    if velho.as_deref() != novo { app::recarregar(i) }
}
pub fn duplicar(i: &str) -> Option<Pg> {
    fn vai(i: &str, mae: Option<String>, raiz: bool) -> Option<Pg> {
        let p = pg(i)?;
        let fs = filhos(i);
        let mut c = (*p).clone();
        if raiz {
            c.title = format!("{} (cópia)", p.nome());
            c.ord += 0.0005
        }
        (c.parent, c.fav) = (mae, None);
        let n = criar(c);
        let m: Vec<(String, String)> = fs.iter().filter_map(|f| Some((f.id.clone(), vai(&f.id, Some(n.id.clone()), false)?.id.clone()))).collect();
        if m.iter().any(|(a, _)| n.html.contains(a.as_str())) { mudar(&n.id, |p| m.iter().for_each(|(a, b)| p.html = p.html.replace(a, b))) }
        pg(&n.id)
    }
    vai(i, pg(i)?.parent.clone(), true)
}
pub fn lixeira(i: &str, sim: bool) {
    let Some(p) = pg(i) else { return };
    let orfa = p.parent.as_ref().is_some_and(|m| pg(m).is_none());
    mudar(i, |p| {
        p.trash = sim.then(agora);
        if !sim && orfa { p.parent = None }
    });
    if let Some(m) = p.parent.as_ref().filter(|_| !orfa) { app::recarregar(m) }
}
pub async fn apagar_de_vez(i: &str) -> Res<()> {
    let mut l = vec![i.to_string()];
    let mut k = 0;
    while k < l.len() {
        let f: Vec<String> = todas().iter().filter(|p| p.parent.as_ref() == Some(&l[k]) && !l.contains(&p.id)).map(|p| p.id.clone()).collect();
        l.extend(f);
        k += 1
    }
    for i in l.iter().rev() {
        api::<Value>("DELETE", &format!("pagina/{i}"), Corpo::Nada).await?;
        esquece(i);
        publica(json!({ "apagada": i }))
    }
    Ok(())
}
pub fn icone(p: Option<&Pagina>) -> H {
    let e = el("span.ic");
    match p.and_then(|p| p.icon.as_ref()) {
        Some(Figura { t: Some(t), .. }) => e.c(t),
        Some(f) if f.f.is_some() || f.u.is_some() => e.c(el("img").a("alt", "").a("referrerpolicy", "no-referrer").a("src", &url_fig(f))),
        _ => e.svg(if p.is_some_and(|p| p.db.is_some()) { "db" } else { "page" }),
    }
}

/* ---- menus ---- */
/// Onde um menu se apoia: um elemento ou um ponto da tela.
#[derive(Clone)]
pub enum Anc {
    El(H),
    Em { x: f64, cima: f64, baixo: f64 },
}
impl From<&H> for Anc {
    fn from(e: &H) -> Self {
        Anc::El(e.clone())
    }
}
impl From<H> for Anc {
    fn from(e: H) -> Self {
        Anc::El(e)
    }
}
impl From<&DomRect> for Anc {
    fn from(r: &DomRect) -> Self {
        Anc::Em { x: r.left(), cima: r.top(), baixo: r.bottom() }
    }
}
impl From<&MouseEvent> for Anc {
    fn from(e: &MouseEvent) -> Self {
        Anc::Em { x: e.client_x() as f64, cima: e.client_y() as f64, baixo: e.client_y() as f64 }
    }
}
struct Pop {
    el: H,
    fim: Option<Box<dyn FnOnce()>>,
}
thread_local! {
    static POP: RefCell<Option<Pop>> = const { RefCell::new(None) };
    static T_TOAST: Cell<i32> = const { Cell::new(0) };
}
pub struct Op {
    pub fim: Option<Box<dyn FnOnce()>>,
    pub cls: &'static str,
    pub foco: bool,
    pub largura: f64,
}
impl Default for Op {
    fn default() -> Self {
        Op { fim: None, cls: "", foco: true, largura: 0.0 }
    }
}
pub fn fechar_pop() {
    if let Some(p) = POP.take() {
        tira(&p.el);
        if let Some(f) = p.fim { f() }
    }
}
pub fn pop_aberto() -> Option<H> {
    POP.with_borrow(|p| p.as_ref().map(|p| p.el.clone()))
}
pub fn abrir_pop(anc: impl Into<Anc>, no: impl Filho, o: Op) -> H {
    fechar_pop();
    let e = el("div.pop").a("tabindex", "-1").c(no);
    if !o.cls.is_empty() { e.cl(o.cls, true) }
    if o.largura > 0.0 { px(&e, "width", o.largura) }
    corpo().append_child(&e).unwrap();
    POP.set(Some(Pop { el: e.clone(), fim: o.fim }));
    let (x, cima, baixo) = match anc.into() {
        Anc::El(a) => {
            let r = a.ret();
            (r.left(), r.top(), r.bottom())
        }
        Anc::Em { x, cima, baixo } => (x, cima, baixo),
    };
    let (w, h, lj, aj) = (e.offset_width() as f64, e.offset_height() as f64, largura_janela(), altura_janela());
    px(&e, "left", x.min(lj - w - 8.0).max(8.0));
    if baixo + 4.0 + h <= aj - 8.0 {
        px(&e, "top", baixo + 4.0)
    } else if cima - h - 4.0 > 8.0 {
        px(&e, "bottom", aj - cima + 4.0)
    } else {
        px(&e, "top", (aj - h - 8.0).max(8.0))
    }
    if o.foco { foca(&e.q("[autofocus],input,textarea,button").unwrap_or_else(|| e.clone())) }
    e
}
pub fn liga_menus() {
    ouvir_antes(&jan(), "pointerdown", |e: Event| {
        if let Some(p) = pop_aberto() {
            if !alvo(&e).is_some_and(|a| p.contains(Some(&a))) { fechar_pop() }
        }
    });
    ouvir_antes(&jan(), "keydown", |e: KeyboardEvent| {
        if e.key() == "Escape" && pop_aberto().is_some() {
            e.stop_propagation();
            e.prevent_default();
            fechar_pop()
        }
    })
}
#[derive(Clone, Default)]
pub struct It {
    pub t: String,
    ic: &'static str,
    no: Option<Rc<dyn Fn() -> H>>,
    d: String,
    k: String,
    on: bool,
    perigo: bool,
    f: Option<Rc<dyn Fn()>>,
    especial: u8,
}
pub fn it(t: impl Into<String>, ic: &'static str, f: impl Fn() + 'static) -> It {
    It { t: t.into(), ic, f: Some(Rc::new(f)), ..Default::default() }
}
pub fn sep() -> It {
    It { especial: 1, ..Default::default() }
}
pub fn cabeca(t: &str) -> It {
    It { t: t.into(), especial: 2, ..Default::default() }
}
impl It {
    pub fn dica(mut self, d: impl Into<String>) -> Self {
        self.d = d.into();
        self
    }
    pub fn chaves(mut self, k: &str) -> Self {
        self.k = k.into();
        self
    }
    pub fn no(mut self, f: impl Fn() -> H + 'static) -> Self {
        self.no = Some(Rc::new(f));
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    pub fn perigo(mut self) -> Self {
        self.perigo = true;
        self
    }
    /// Página como item, com o ícone dela.
    pub fn pagina(p: &Pg, f: impl Fn() + 'static) -> Self {
        let q = p.clone();
        it(p.nome(), "", f).no(move || icone(Some(&q)))
    }
}
pub struct Mop {
    pub filtro: Option<&'static str>,
    pub foco: bool,
    pub fim: Option<Box<dyn FnOnce()>>,
    pub vazio: &'static str,
    pub criar: Option<Rc<dyn Fn(String)>>,
}
impl Default for Mop {
    fn default() -> Self {
        Mop { filtro: None, foco: true, fim: None, vazio: "Nada encontrado", criar: None }
    }
}
pub struct Menu {
    pub el: RefCell<Option<H>>,
    lista: H,
    inp: Option<H>,
    itens: Vec<It>,
    vis: RefCell<Vec<(H, It)>>,
    sel: Cell<usize>,
    vazio: &'static str,
    criar: Option<Rc<dyn Fn(String)>>,
}
impl Menu {
    fn usa(&self, i: &It) {
        fechar_pop();
        if let Some(f) = &i.f { f() }
    }
    fn pinta(self: &Rc<Self>, q: &str) {
        let eu = self;
        let f = fold(q.trim());
        eu.lista.esvazia();
        let mut xs: Vec<It> = eu.itens.iter().filter(|i| f.is_empty() || i.especial == 0 && fold(&format!("{} {}", i.t, i.k)).contains(&f)).take(200).cloned().collect();
        if let (false, Some(c)) = (f.is_empty() || eu.itens.iter().any(|i| i.especial == 0 && fold(&i.t) == f), &eu.criar) {
            let (c, q) = (c.clone(), q.trim().to_string());
            xs.push(it(format!("Criar “{q}”"), "plus", move || c(q.clone())))
        }
        let mut vis = vec![];
        for i in xs {
            match i.especial {
                1 => el("hr").poe(&eu.lista),
                2 => el("div.mh").c(&i.t).poe(&eu.lista),
                _ => {
                    let n = vis.len();
                    let ic = i.no.as_ref().map(|f| f()).or_else(|| (!i.ic.is_empty()).then(|| ico(i.ic)));
                    let b = el("button").a("role", "menuitem").c(ic)
                        .c(el("span.mt").c(&i.t).c((!i.d.is_empty()).then(|| el("small").c(&i.d))))
                        .c(i.on.then(|| ico("ok")))
                        .clique(com!(eu, i; move |_| eu.usa(&i)))
                        .on("mousemove", com!(eu; move |_: Event| eu.marca(n as i32)));
                    if i.perigo { b.set_class_name("perigo") }
                    eu.lista.append_child(&b).unwrap();
                    vis.push((b, i))
                }
            }
        }
        if vis.is_empty() { el("p.mh").c(eu.vazio).poe(&eu.lista) }
        eu.vis.replace(vis);
        eu.sel.set(0);
        eu.marca(0)
    }
    fn marca(&self, k: i32) {
        let v = self.vis.borrow();
        if let Some(x) = v.get(self.sel.get()) { x.0.cl("on", false) }
        let k = k.clamp(0, (v.len() as i32 - 1).max(0)) as usize;
        self.sel.set(k);
        if let Some(x) = v.get(k) {
            x.0.cl("on", true);
            ver(&x.0, ScrollLogicalPosition::Nearest)
        }
    }
    /// Trata uma tecla. Devolve verdadeiro se era do menu.
    pub fn tecla(&self, e: &KeyboardEvent) -> bool {
        match e.key().as_str() {
            k @ ("ArrowDown" | "ArrowUp") => {
                e.prevent_default();
                self.marca(self.sel.get() as i32 + if k == "ArrowDown" { 1 } else { -1 });
                true
            }
            k if k == "Enter" || k == "Tab" && self.inp.is_none() => {
                e.prevent_default();
                let i = self.vis.borrow().get(self.sel.get()).map(|x| x.1.clone());
                if let Some(i) = i { self.usa(&i) }
                true
            }
            _ => false,
        }
    }
    pub fn filtrar(self: &Rc<Self>, q: &str) -> usize {
        let eu = self;
        eu.pinta(q);
        eu.vis.borrow().len()
    }
}
pub fn menu(anc: impl Into<Anc>, itens: Vec<It>) -> Rc<Menu> {
    menu_com(anc, itens, Mop::default())
}
pub fn menu_com(anc: impl Into<Anc>, itens: Vec<It>, o: Mop) -> Rc<Menu> {
    let inp = o.filtro.map(|f| el("input").a("placeholder", f).a("aria-label", f).a("id", "mfiltro").a("autocomplete", "off"));
    let m = Rc::new(Menu { el: RefCell::default(), lista: el("div.mi").a("role", "menu"), inp, itens, vis: RefCell::default(), sel: Cell::new(0), vazio: o.vazio, criar: o.criar });
    m.pinta("");
    let fim = com!(m; move || {
        m.vis.take();
        m.el.take();
        if let Some(f) = o.fim { f() }
    });
    let e = abrir_pop(anc, el("div").c(m.inp.clone()).c(&m.lista), Op { fim: Some(Box::new(fim)), foco: o.foco, ..Default::default() });
    if let Some(i) = &m.inp { ouvir(i, "input", com!(m, i; move |_: Event| m.pinta(&valor(&i)))) }
    ouvir(&e, "keydown", com!(m; move |e: KeyboardEvent| { m.tecla(&e); }));
    m.el.replace(Some(e));
    m
}

/* ---- janelas ---- */
pub struct Bt {
    t: String,
    pri: bool,
    perigo: bool,
    f: Option<Rc<dyn Fn() -> LocalBoxFuture<'static, bool>>>,
}
pub fn bot(t: &str) -> Bt {
    Bt { t: t.into(), pri: false, perigo: false, f: None }
}
impl Bt {
    pub fn pri(mut self) -> Self {
        self.pri = true;
        self
    }
    pub fn perigo(mut self) -> Self {
        self.perigo = true;
        self
    }
    /// A função devolve falso para manter a janela aberta.
    pub fn f<F: Future<Output = bool> + 'static>(mut self, f: impl Fn() -> F + 'static) -> Self {
        self.f = Some(Rc::new(move || Box::pin(f())));
        self
    }
}
pub fn janela(titulo: &str, conteudo: impl Filho, botoes: Vec<Bt>, larga: bool) -> H {
    let d = el(if larga { "dialog.jan.larga" } else { "dialog.jan" }).a("aria-label", titulo);
    let bs = el("div.jb").cs(botoes.into_iter().map(|b| {
        let f = b.f.clone();
        let dd = d.clone();
        bt(&format!("btn{}{}", if b.pri { " pri" } else { "" }, if b.perigo { " perigo" } else { "" }), &b.t, move |_| {
            spawn(com!(f, dd; async move {
                let fecha = match f { Some(f) => f().await, None => true };
                if fecha { fecha_janela(&dd) }
            }))
        })
    }));
    let d = d.c(el("h2").c(titulo)).c(el("div.jc").c(conteudo)).c(bs);
    corpo().append_child(&d).unwrap();
    ouvir(&d, "close", com!(d; move |_: Event| tira(&d)));
    ouvir(&d, "click", com!(d; move |e: Event| if alvo(&e).is_some_and(|a| igual(&a, &d)) { fecha_janela(&d) }));
    fechar_pop();
    d.unchecked_ref::<HtmlDialogElement>().show_modal().unwrap();
    d
}
pub fn fecha_janela(d: &H) {
    let d = d.unchecked_ref::<HtmlDialogElement>();
    if d.open() { d.close() }
}
async fn ao_fechar(d: &H) {
    let (a, b) = oneshot::channel::<()>();
    let a = RefCell::new(Some(a));
    ouvir(d, "close", move |_: Event| {
        if let Some(a) = a.take() { let _ = a.send(()); }
    });
    let _ = b.await;
}
pub async fn confirmar(t: &str, msg: &str, ok: &str, perigo: bool) -> bool {
    let v = Rc::new(Cell::new(false));
    let b = bot(ok).f(com!(v; move || { v.set(true); async { true } }));
    let d = janela(t, el("p").c(msg), vec![bot("Cancelar"), if perigo { b.perigo() } else { b.pri() }], false);
    ao_fechar(&d).await;
    v.get()
}
#[derive(Default)]
pub struct Perg<'a> {
    pub valor: &'a str,
    pub dica: &'a str,
    pub ok: &'a str,
    pub longo: bool,
}
pub async fn perguntar(t: &str, o: Perg<'_>) -> Option<String> {
    let v: Rc<RefCell<Option<String>>> = Rc::default();
    let i = el(if o.longo { "textarea" } else { "input" }).a("placeholder", o.dica).a("aria-label", t).a("id", "jinput");
    if o.longo { i.set_attribute("rows", "5").unwrap() }
    poe_valor(&i, o.valor);
    let b = bot(if o.ok.is_empty() { "Salvar" } else { o.ok }).pri().f(com!(v, i; move || { v.replace(Some(valor(&i))); async { true } }));
    let d = janela(t, i.clone(), vec![bot("Cancelar"), b], false);
    let longo = o.longo;
    ouvir(&i, "keydown", com!(v, i, d; move |e: KeyboardEvent| if e.key() == "Enter" && (!longo || e.ctrl_key()) {
        e.prevent_default();
        v.replace(Some(valor(&i)));
        fecha_janela(&d)
    }));
    seleciona(&i);
    ao_fechar(&d).await;
    v.take()
}
/// Seleciona todo o texto de um campo.
pub fn seleciona(i: &H) {
    match i.dyn_ref::<HtmlInputElement>() {
        Some(i) => i.select(),
        None => i.unchecked_ref::<HtmlTextAreaElement>().select(),
    }
}
pub fn toast(m: &str) {
    mostra_toast(m, None, 6000)
}
pub fn toast_acao(m: &str, acao: &str, f: impl Fn() + 'static) {
    mostra_toast(m, Some(bt("", acao, move |_| {
        todos(".toast").iter().for_each(|t| tira(t));
        f()
    })), 9000)
}
fn mostra_toast(m: &str, acao: Option<H>, ms: i32) {
    todos(".toast").iter().for_each(|t| tira(t));
    let t = el("div.toast").a("role", "status").c(m).c(acao);
    corpo().append_child(&t).unwrap();
    cancela(T_TOAST.get());
    T_TOAST.set(depois(ms, move || tira(&t)))
}
pub fn busy(t: &str, p: f64) {
    id("busy").set_hidden(t.is_empty());
    id("busyt").set_text_content(Some(t));
    estilo(&id("busyb"), "width", &format!("{}%", p * 100.0))
}
const EMOJIS: &str = "😀 😅 😍 🤔 😴 🥳 👍 👏 🙏 💪 ❤️ 🔥 ⭐ ✨ 💡 ⚠️ ❗ ❓ ✅ ❌ 📌 📍 📎 📝 📄 📁 📚 📖 📅 ⏰ 📈 📊 💰 💳 🧾 🛒 🎯 🏆 🚀 ✈️ 🚗 🏠 🏢 🌍 🌱 🌸 ☀️ 🌙 🌧️ 🐶 🐱 ☕ 🍎 🍕 🍰 🎂 🎉 🎁 🎵 🎬 🎮 ⚽ 🏃 🧘 💊 🩺 💻 📱 🔧 🔨 🔑 🔒 🔗 ⚙️ 🧪 🎨 👶 👨‍👩‍👧 🎓 💼 🗂️ 🗑️";
fn ultimo_emoji(s: &str) -> Option<String> {
    let (mut i, mut u) = (0, None);
    while i < s.len() {
        match emoji_inicial(&s[i..]) {
            Some(n) => {
                u = Some(s[i..i + n].to_string());
                i += n
            }
            None => i += s[i..].chars().next().unwrap().len_utf8(),
        }
    }
    u
}
pub fn escolher_icone(anc: impl Into<Anc>, imagem: bool, f: impl Fn(Option<Figura>) + 'static) {
    let f = Rc::new(f);
    let emoji = |t: String| Some(Figura { t: Some(t), ..Default::default() });
    let i = el("input").a("placeholder", "Digite ou cole um emoji").a("aria-label", "Emoji").a("id", "emoji");
    ouvir(&i, "input", com!(f, i; move |_: Event| if let Some(e) = ultimo_emoji(&valor(&i)) {
        fechar_pop();
        f(emoji(e))
    }));
    let l = el("div").cs(EMOJIS.split(' ').map(|e| bt("", e, com!(f; move |_| {
        fechar_pop();
        f(emoji(e.into()))
    }))));
    let env = imagem.then(|| bt("btn", "Enviar imagem", com!(f; move |_| {
        fechar_pop();
        escolher_arquivo("image/*", false, com!(f; move |fs: Vec<File>| com!(f; async move {
            let a = subir(&fs[0]).await?;
            f(Some(Figura { f: Some(a.id), ..Default::default() }));
            Ok(())
        })))
    })));
    let rem = bt("btn", "Remover", move |_| {
        fechar_pop();
        f(None)
    });
    abrir_pop(anc, el("div.emo").c(i).c(l).c(el("div.row").c(env).c(rem)), Op::default());
}
pub fn arquivos(l: Option<FileList>) -> Vec<File> {
    l.map(|l| (0..l.length()).filter_map(|i| l.item(i)).collect()).unwrap_or_default()
}
pub fn escolher_arquivo<F: Future<Output = Res<()>> + 'static>(aceita: &str, varios: bool, f: impl Fn(Vec<File>) -> F + 'static) {
    let i: HtmlInputElement = id("file").unchecked_into();
    i.set_accept(aceita);
    i.set_multiple(varios);
    let j = i.clone();
    i.set_onchange(Some(&cb(move |_: Event| {
        let l = arquivos(j.files());
        j.set_value("");
        if !l.is_empty() {
            let f = f(l);
            spawn(async move {
                if let Err(e) = f.await { toast(&format!("Não consegui guardar o arquivo: {}", e.msg)) }
            })
        }
    })));
    i.click()
}
#[derive(Default)]
pub struct Busca<'a> {
    pub fora: Option<&'a str>,
    pub titulo: Option<&'static str>,
    pub so_bancos: bool,
}
pub fn escolher_pagina(anc: impl Into<Anc>, o: Busca, f: impl Fn(Pg) + 'static) {
    let f = Rc::new(f);
    let mut l: Vec<Pg> = todas().into_iter().filter(|p| viva(p) && !o.fora.is_some_and(|x| dentro(&p.id, x)) && (!o.so_bancos || p.db.is_some())).collect();
    l.sort_by(|a, b| b.up.total_cmp(&a.up));
    let itens = l.iter().map(|p| It::pagina(p, com!(f, p; move || f(pg(&p.id).unwrap_or_else(|| p.clone())))).dica(p.parent.as_ref().map(|m| nome_de(m)).unwrap_or_default())).collect();
    menu_com(anc, itens, Mop { filtro: Some(o.titulo.unwrap_or("Buscar página")), ..Default::default() });
}
pub fn baixar_arquivo(f: &str, n: &str) {
    let n = if n.is_empty() { f } else { n }.to_string();
    if !NA_JANELA.get() {
        return el("a").a("href", &url_arq(f)).a("download", &n).click();
    }
    let p = format!("salvar/{f}");
    spawn(async move {
        match api::<Value>("POST", &p, Corpo::Json(json!({ "nome": n }).to_string())).await {
            Ok(v) if v["salvo"].is_string() => toast("Arquivo salvo."),
            Ok(_) => {}
            Err(e) => toast(&e.msg),
        }
    })
}
pub fn abrir_arquivo(f: &str, n: &str) {
    let (u, e) = (url_arq(f), ext(f));
    let c = match tipo_de(f) {
        "image" => el("img").a("src", &u).a("alt", n),
        // O WebKit da janela própria não mostra PDF.
        _ if e == "pdf" && !NA_JANELA.get() => el("iframe").a("src", &u).a("title", n),
        k @ ("video" | "audio") => el(k).a("src", &u).a("controls", ""),
        _ if nucleo::texto::e_legivel(&e) => {
            let p = el("pre").c("Carregando…");
            spawn(com!(p; async move {
                let t = async {
                    let r: Response = JsFuture::from(jan().fetch_with_str(&u)).await?.unchecked_into();
                    JsFuture::from(r.text()?).await
                }.await;
                p.set_text_content(Some(&t.ok().and_then(|t| t.as_string()).unwrap_or_else(|| "Não consegui ler o arquivo.".into())))
            }));
            p
        }
        _ => el("p").c("Sem prévia para este tipo de arquivo."),
    };
    let (f, n2) = (f.to_string(), n.to_string());
    let mut bs = vec![];
    if NA_JANELA.get() && abre_fora(&f) {
        bs.push(bot("Abrir em outro programa").f(com!(f; move || com!(f; async move {
            if let Err(e) = api::<Value>("POST", &format!("abrir/{f}"), Corpo::Nada).await { toast(&e.msg) }
            false
        }))))
    }
    bs.extend([bot("Baixar").f(move || { baixar_arquivo(&f, &n2); async { false } }), bot("Fechar").pri()]);
    janela(if n.is_empty() { "Arquivo" } else { n }, el("div.ver").c(c), bs, true);
}
