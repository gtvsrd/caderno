//! Atalhos para lidar com a página do navegador.
use js_sys::{Function, Reflect};
use std::future::Future;
use wasm_bindgen::{JsCast, convert::FromWasmAbi, prelude::*};
use web_sys::*;

/// Qualquer elemento da tela. Elementos que não são HTML (como SVG) também passam por aqui: só usamos o que todos têm.
pub type H = HtmlElement;

thread_local! {
    static DOC: Document = window().unwrap().document().unwrap();
    /// Documento sem vida: o que está nele não carrega imagens nem executa nada.
    static INERTE: Document = DOC.with(|d| d.implementation().unwrap().create_html_document_with_title("").unwrap());
}
pub fn jan() -> Window {
    window().unwrap()
}
pub fn doc() -> Document {
    DOC.with(Clone::clone)
}
pub fn inerte() -> Document {
    INERTE.with(Clone::clone)
}
pub fn corpo() -> H {
    doc().body().unwrap()
}
pub fn id(i: &str) -> H {
    doc().get_element_by_id(i).unwrap_or_else(|| panic!("falta #{i}")).unchecked_into()
}
fn cria(d: &Document, s: &str) -> H {
    let mut p = s.split('.');
    let e = d.create_element(p.next().unwrap()).unwrap();
    let c = p.collect::<Vec<_>>().join(" ");
    if !c.is_empty() { e.set_class_name(&c) }
    if s.starts_with("button") { e.set_attribute("type", "button").unwrap() }
    e.unchecked_into()
}
/// Cria um elemento: `el("div.classe.outra")`.
pub fn el(s: &str) -> H {
    cria(&doc(), s)
}
pub fn el_inerte(s: &str) -> H {
    cria(&inerte(), s)
}
/// Chama `$f` com cópias das variáveis indicadas, para guardar numa função que vive mais tempo.
#[macro_export]
macro_rules! com {
    (@ $v:ident) => { let $v = $v.clone(); };
    (@ $v:ident $e:expr) => { let $v = $e; };
    ($($v:ident $(= $e:expr)?),+; $f:expr) => {{ $($crate::com!(@ $v $($e)?);)+ $f }};
}

pub trait Filho {
    fn poe(self, e: &Element);
}
impl Filho for &str {
    fn poe(self, e: &Element) {
        e.append_with_str_1(self).unwrap()
    }
}
impl Filho for String {
    fn poe(self, e: &Element) {
        self.as_str().poe(e)
    }
}
impl Filho for &String {
    fn poe(self, e: &Element) {
        self.as_str().poe(e)
    }
}
macro_rules! filho_no { ($($t:ty),+) => { $(
    impl Filho for $t { fn poe(self, e: &Element) { e.append_child(&self).unwrap(); } }
    impl Filho for &$t { fn poe(self, e: &Element) { e.append_child(self).unwrap(); } }
)+ } }
filho_no!(H, Element, Node, Text, DocumentFragment, HtmlInputElement, HtmlTextAreaElement, HtmlSelectElement);
impl<T: Filho> Filho for Option<T> {
    fn poe(self, e: &Element) {
        if let Some(x) = self { x.poe(e) }
    }
}
impl<T: Filho> Filho for Vec<T> {
    fn poe(self, e: &Element) {
        for x in self {
            x.poe(e)
        }
    }
}

/// Função do Rust que o navegador pode chamar. A memória dela é liberada quando ninguém mais a usa.
pub fn cb<E: FromWasmAbi + 'static>(f: impl Fn(E) + 'static) -> Function {
    Closure::<dyn Fn(E)>::new(f).into_js_value().unchecked_into()
}
pub fn ouvir<E: FromWasmAbi + 'static>(t: &EventTarget, ev: &str, f: impl Fn(E) + 'static) {
    t.add_event_listener_with_callback(ev, &cb(f)).unwrap()
}
/// Ouve antes de todos os outros.
pub fn ouvir_antes<E: FromWasmAbi + 'static>(t: &EventTarget, ev: &str, f: impl Fn(E) + 'static) {
    t.add_event_listener_with_callback_and_bool(ev, &cb(f), true).unwrap()
}
pub fn spawn(f: impl Future<Output = ()> + 'static) {
    wasm_bindgen_futures::spawn_local(f)
}
pub fn depois(ms: i32, f: impl FnOnce() + 'static) -> i32 {
    jan().set_timeout_with_callback_and_timeout_and_arguments_0(Closure::once_into_js(f).unchecked_ref(), ms).unwrap()
}
pub fn cancela(t: i32) {
    jan().clear_timeout_with_handle(t)
}
pub fn no_quadro(f: impl FnOnce() + 'static) {
    jan().request_animation_frame(Closure::once_into_js(f).unchecked_ref()).unwrap();
}
pub async fn espera(ms: i32) {
    let (a, b) = futures_channel::oneshot::channel::<()>();
    depois(ms, move || {
        let _ = a.send(());
    });
    let _ = b.await;
}
pub fn prop(o: &JsValue, k: &str) -> JsValue {
    Reflect::get(o, &k.into()).unwrap_or(JsValue::UNDEFINED)
}

/// Montagem de elementos em cadeia.
pub trait Faz: Sized {
    fn a(self, k: &str, v: &str) -> Self;
    fn p(self, k: &str, v: impl Into<JsValue>) -> Self;
    fn c(self, f: impl Filho) -> Self;
    fn cs<T: Filho>(self, f: impl IntoIterator<Item = T>) -> Self;
    fn clique(self, f: impl Fn(MouseEvent) + 'static) -> Self;
    fn on<E: FromWasmAbi + 'static>(self, ev: &str, f: impl Fn(E) + 'static) -> Self;
    fn svg(self, n: &str) -> Self;
}
impl Faz for H {
    fn a(self, k: &str, v: &str) -> Self {
        self.set_attribute(k, v).unwrap();
        self
    }
    fn p(self, k: &str, v: impl Into<JsValue>) -> Self {
        Reflect::set(&self, &k.into(), &v.into()).unwrap();
        self
    }
    fn c(self, f: impl Filho) -> Self {
        f.poe(&self);
        self
    }
    fn cs<T: Filho>(self, f: impl IntoIterator<Item = T>) -> Self {
        for x in f {
            x.poe(&self)
        }
        self
    }
    fn clique(self, f: impl Fn(MouseEvent) + 'static) -> Self {
        self.set_onclick(Some(&cb(f)));
        self
    }
    fn on<E: FromWasmAbi + 'static>(self, ev: &str, f: impl Fn(E) + 'static) -> Self {
        ouvir(&self, ev, f);
        self
    }
    fn svg(self, n: &str) -> Self {
        self.set_inner_html(&svg(n));
        self
    }
}
/// Consultas curtas.
pub trait Olha {
    fn m(&self, s: &str) -> bool;
    fn perto(&self, s: &str) -> Option<H>;
    fn q(&self, s: &str) -> Option<H>;
    fn qa(&self, s: &str) -> Vec<H>;
    fn d(&self, k: &str) -> Option<String>;
    fn dd(&self, k: &str) -> String;
    fn poe_d(&self, k: &str, v: &str);
    fn tira_d(&self, k: &str);
    fn t(&self) -> String;
    fn els(&self) -> Vec<H>;
    fn mae(&self) -> Option<H>;
    fn ant(&self) -> Option<H>;
    fn prox(&self) -> Option<H>;
    fn pri(&self) -> Option<H>;
    fn ult(&self) -> Option<H>;
    fn esvazia(&self);
    fn so(&self, f: impl Filho);
    fn cl(&self, c: &str, sim: bool);
    fn tem(&self, c: &str) -> bool;
    fn ret(&self) -> DomRect;
}
fn h(e: Option<Element>) -> Option<H> {
    e.map(|e| e.unchecked_into())
}
impl Olha for H {
    fn m(&self, s: &str) -> bool {
        self.matches(s).unwrap_or(false)
    }
    fn perto(&self, s: &str) -> Option<H> {
        h(self.closest(s).ok().flatten())
    }
    fn q(&self, s: &str) -> Option<H> {
        h(self.query_selector(s).ok().flatten())
    }
    fn qa(&self, s: &str) -> Vec<H> {
        lista(self.query_selector_all(s))
    }
    fn d(&self, k: &str) -> Option<String> {
        self.get_attribute(&format!("data-{k}"))
    }
    fn dd(&self, k: &str) -> String {
        self.d(k).unwrap_or_default()
    }
    fn poe_d(&self, k: &str, v: &str) {
        self.set_attribute(&format!("data-{k}"), v).unwrap()
    }
    fn tira_d(&self, k: &str) {
        self.remove_attribute(&format!("data-{k}")).unwrap()
    }
    fn t(&self) -> String {
        self.text_content().unwrap_or_default()
    }
    fn els(&self) -> Vec<H> {
        let c = self.children();
        (0..c.length()).filter_map(|i| h(c.item(i))).collect()
    }
    fn mae(&self) -> Option<H> {
        self.parent_element().map(|e| e.unchecked_into())
    }
    fn ant(&self) -> Option<H> {
        h(self.previous_element_sibling())
    }
    fn prox(&self) -> Option<H> {
        h(self.next_element_sibling())
    }
    fn pri(&self) -> Option<H> {
        h(self.first_element_child())
    }
    fn ult(&self) -> Option<H> {
        h(self.last_element_child())
    }
    fn esvazia(&self) {
        self.replace_children_with_node_0()
    }
    fn so(&self, f: impl Filho) {
        self.esvazia();
        f.poe(self)
    }
    fn cl(&self, c: &str, sim: bool) {
        self.class_list().toggle_with_force(c, sim).unwrap();
    }
    fn tem(&self, c: &str) -> bool {
        self.class_list().contains(c)
    }
    fn ret(&self) -> DomRect {
        self.get_bounding_client_rect()
    }
}
pub fn lista(l: Result<NodeList, JsValue>) -> Vec<H> {
    let Ok(l) = l else { return vec![] };
    (0..l.length()).filter_map(|i| l.item(i)).map(|n| n.unchecked_into()).collect()
}
pub fn todos(s: &str) -> Vec<H> {
    lista(doc().query_selector_all(s))
}
/// Os nós de dentro, numa lista que não muda enquanto os movemos.
pub fn nos(n: &Node) -> Vec<Node> {
    let l = n.child_nodes();
    (0..l.length()).filter_map(|i| l.item(i)).collect()
}
pub fn e_texto(n: &Node) -> bool {
    n.node_type() == Node::TEXT_NODE
}
pub fn elem(n: &Node) -> Option<H> {
    (n.node_type() == Node::ELEMENT_NODE).then(|| n.clone().unchecked_into())
}
/// O elemento em que um nó está: ele próprio ou o pai de um texto.
pub fn dono(n: &Node) -> Option<H> {
    if e_texto(n) { n.parent_element().map(|e| e.unchecked_into()) } else { elem(n) }
}
pub fn antes(r: &Node, n: &Node) {
    if let Some(p) = r.parent_node() { p.insert_before(n, Some(r)).unwrap(); }
}
pub fn depois_de(r: &Node, n: &Node) {
    if let Some(p) = r.parent_node() { p.insert_before(n, r.next_sibling().as_ref()).unwrap(); }
}
pub fn no_comeco(p: &Node, n: &Node) {
    p.insert_before(n, p.first_child().as_ref()).unwrap();
}
pub fn tira(n: &Node) {
    if let Some(p) = n.parent_node() { p.remove_child(n).unwrap(); }
}
/// Põe outros nós no lugar de um.
pub fn troca<T: AsRef<Node>>(r: &Node, ns: &[T]) {
    for n in ns {
        antes(r, n.as_ref())
    }
    if !ns.iter().any(|n| n.as_ref().is_same_node(Some(r))) { tira(r) }
}
pub fn igual(a: &Node, b: &Node) -> bool {
    a.is_same_node(Some(b))
}
pub fn alvo(e: &Event) -> Option<H> {
    e.target().and_then(|t| t.dyn_into::<Node>().ok()).and_then(|n| dono(&n))
}
/// O elemento em que o evento foi registrado.
pub fn deste(e: &Event) -> H {
    e.current_target().unwrap().unchecked_into()
}
pub fn valor(e: &H) -> String {
    prop(e, "value").as_string().unwrap_or_default()
}
pub fn poe_valor(e: &H, v: &str) {
    Reflect::set(e, &"value".into(), &v.into()).unwrap();
}
pub fn px(e: &H, k: &str, v: f64) {
    estilo(e, k, &format!("{v}px"))
}
pub fn estilo(e: &H, k: &str, v: &str) {
    e.style().set_property(k, v).unwrap()
}
pub fn ver(e: &H, bloco: ScrollLogicalPosition) {
    let o = ScrollIntoViewOptions::new();
    o.set_block(bloco);
    e.scroll_into_view_with_scroll_into_view_options(&o)
}
pub fn foca(e: &H) {
    let o = FocusOptions::new();
    o.set_prevent_scroll(true);
    let _ = e.focus_with_options(&o);
}
pub fn altura_janela() -> f64 {
    jan().inner_height().unwrap().as_f64().unwrap()
}
pub fn largura_janela() -> f64 {
    jan().inner_width().unwrap().as_f64().unwrap()
}
pub fn estreita() -> bool {
    jan().match_media("(max-width:760px)").ok().flatten().is_some_and(|m| m.matches())
}
pub fn agora() -> f64 {
    js_sys::Date::now()
}
pub fn hoje() -> nucleo::data::Momento {
    let d = js_sys::Date::new_0();
    nucleo::data::Momento { ano: d.get_full_year() as i64, mes: d.get_month() + 1, dia: d.get_date(), hora: d.get_hours(), min: d.get_minutes() }
}
/// Data e hora de um instante, no fuso do computador.
pub fn quando(ms: f64) -> nucleo::data::Momento {
    let d = js_sys::Date::new(&ms.into());
    nucleo::data::Momento { ano: d.get_full_year() as i64, mes: d.get_month() + 1, dia: d.get_date(), hora: d.get_hours(), min: d.get_minutes() }
}
pub fn hash() -> String {
    jan().location().hash().unwrap_or_default().trim_start_matches('#').into()
}
pub fn ir(h: &str) {
    let _ = jan().location().set_hash(h.trim_start_matches('#'));
}
pub fn erro_js(e: &JsValue) -> String {
    prop(e, "message").as_string().unwrap_or_else(|| "erro inesperado".into())
}
/// Preferências desta tela.
pub mod guarda {
    fn s() -> Option<web_sys::Storage> {
        super::jan().local_storage().ok().flatten()
    }
    pub fn le<T: serde::de::DeserializeOwned>(k: &str) -> Option<T> {
        serde_json::from_str(&s()?.get_item(&format!("cd:{k}")).ok()??).ok()
    }
    pub fn poe<T: serde::Serialize>(k: &str, v: &T) {
        if let (Some(s), Ok(v)) = (s(), serde_json::to_string(v)) { let _ = s.set_item(&format!("cd:{k}"), &v); }
    }
}

fn desenho(n: &str) -> &'static str {
    match n {
        "page" => r#"<path d="M5 2.5h7l3.5 3.5v11.5H5zM12 2.5V6h3.5M7.5 10h5.5M7.5 13h5.5"/>"#,
        "db" => r#"<path d="M3 4h14v12H3zM3 8h14M8 8v8"/>"#,
        "folder" => r#"<path d="M2.5 5h5l1.5 2h8.500v9h-15z"/>"#,
        "chev" => r#"<path d="M8 5l5 5-5 5"/>"#,
        "back" => r#"<path d="M12 5l-5 5 5 5"/>"#,
        "find" => r#"<circle cx="9" cy="9" r="5"/><path d="M13 13l4 4"/>"#,
        "menu" => r#"<path d="M3 5h14M3 10h14M3 15h14"/>"#,
        "x" => r#"<path d="M5 5l10 10M15 5L5 15"/>"#,
        "wide" => r#"<path d="M7 6l-4 4 4 4M13 6l4 4-4 4M3 10h14"/>"#,
        "file" => r#"<path d="M14 9l-5 5a2.500 2.500 0 0 1-3.500-3.500l6-6a3.500 3.500 0 0 1 5 5l-6.500 6.500"/>"#,
        "mais" => r#"<circle cx="4.500" cy="10" r=".8"/><circle cx="10" cy="10" r=".8"/><circle cx="15.500" cy="10" r=".8"/>"#,
        "plus" => r#"<path d="M10 4v12M4 10h12"/>"#,
        "lixo" => r#"<path d="M4 6h12M8 6V4h4v2M6 6l.7 10h6.600L14 6"/>"#,
        "star" => r#"<path d="M10 3l2.200 4.600 5 .7-3.600 3.500.9 5-4.500-2.400L5.500 16.800l.9-5L2.800 8.300l5-.7z"/>"#,
        "imp" => r#"<path d="M10 3v9M6.500 9l3.500 3.500L13.500 9M4 16h12"/>"#,
        "exp" => r#"<path d="M10 12.500v-9M6.500 6.500L10 3l3.500 3.500M4 16h12"/>"#,
        "rel" => r#"<path d="M5 3h10v14H5zM8 7h4M8 10h4M8 13h2"/>"#,
        "grip" => r#"<path d="M7.500 5v.01M12.500 5v.01M7.500 10v.01M12.500 10v.01M7.500 15v.01M12.500 15v.01" stroke-width="2.400"/>"#,
        "edit" => r#"<path d="M4 16l1-4 8-8 3 3-8 8z"/>"#,
        "copy" => r#"<path d="M7 7h9v9H7zM4 13V4h9"/>"#,
        "up" => r#"<path d="M10 16V4M5 9l5-5 5 5"/>"#,
        "down" => r#"<path d="M10 4v12M5 11l5 5 5-5"/>"#,
        "left" => r#"<path d="M16 10H4M9 5l-5 5 5 5"/>"#,
        "right" => r#"<path d="M4 10h12M11 5l5 5-5 5"/>"#,
        "eye" => r#"<path d="M3 3l14 14M4 10s2-4.500 6-4.500S16 10 16 10s-2 4.500-6 4.500S4 10 4 10z"/>"#,
        "clock" => r#"<circle cx="10" cy="10" r="7"/><path d="M10 6v4l3 2"/>"#,
        "cor" => r#"<path d="M5 15L10 4l5 11M7 11h6"/>"#,
        "filtro" => r#"<path d="M3 5h14M6 10h8M8.500 15h3"/>"#,
        "ordem" => r#"<path d="M6 4v12M3 13l3 3 3-3M14 16V4M11 7l3-3 3 3"/>"#,
        "ok" => r#"<path d="M4 10l4 4 8-8"/>"#,
        "lista" => r#"<path d="M7 5h9M7 10h9M7 15h9M3.500 5v.01M3.500 10v.01M3.500 15v.01"/>"#,
        "texto" => r#"<path d="M4 5h12M10 5v11"/>"#,
        "img" => r#"<path d="M3 4h14v12H3zM3 13l4-4 4 4 2-2 4 4"/><circle cx="13" cy="7.500" r="1"/>"#,
        "code" => r#"<path d="M7 6l-4 4 4 4M13 6l4 4-4 4"/>"#,
        "link" => r#"<path d="M8 12l4-4M9 6l1.500-1.500a3 3 0 0 1 4.500 4.500L13.500 10.500M11 14l-1.500 1.500a3 3 0 0 1-4.500-4.500L6.500 9.500"/>"#,
        _ => "",
    }
}
pub fn svg(n: &str) -> String {
    format!(r#"<svg class="i" viewBox="0 0 20 20" aria-hidden="true">{}</svg>"#, desenho(n))
}
pub fn ico(n: &str) -> H {
    el("span.ic").svg(n)
}
/// Botão só com ícone.
pub fn btn(ic: &str, rotulo: &str, cls: &str, f: impl Fn(MouseEvent) + 'static) -> H {
    let b = el("button").a("aria-label", rotulo).a("title", rotulo).svg(ic).clique(f);
    b.set_class_name(cls);
    b
}
/// Botão com texto.
pub fn bt(cls: &str, t: impl Filho, f: impl Fn(MouseEvent) + 'static) -> H {
    let b = el("button").c(t).clique(f);
    b.set_class_name(cls);
    b
}
