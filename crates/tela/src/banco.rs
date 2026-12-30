//! Bancos de dados na tela: células, colunas, filtros e visualizações.
use crate::{base::*, com, u::*};
use nucleo::{
    data::{MESES, Momento, de_dias, dias},
    modelo::*,
    texto::*,
    valor::{self, *},
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
};
use wasm_bindgen::JsCast;
use web_sys::*;

type Pg = Rc<Pagina>;
const TIPOS: [(&str, &str, &str); 9] = [
    ("text", "Texto", "texto"), ("num", "Número", "lista"), ("select", "Seleção", "ok"), ("multi", "Seleção múltipla", "lista"), ("date", "Data", "clock"),
    ("check", "Caixa de seleção", "ok"), ("url", "Link", "link"), ("rel", "Relação", "page"), ("file", "Arquivos", "file"),
];
const VIS: [(&str, &str, &str); 5] = [("table", "Tabela", "db"), ("board", "Quadro", "menu"), ("gal", "Galeria", "img"), ("list", "Lista", "lista"), ("cal", "Calendário", "clock")];
fn tipo(t: &str) -> (&'static str, &'static str, &'static str) {
    TIPOS.iter().copied().find(|x| x.0 == t).unwrap_or(TIPOS[0])
}
pub fn txt(c: &Coluna, v: &Value) -> String {
    val_txt(c, v, &nome_de)
}
fn etiq(c: &Coluna, v: &str) -> H {
    let cor = c.opcoes().iter().find(|o| o.v == v).map(|o| o.c.as_str()).filter(|c| !c.is_empty()).unwrap_or("gray");
    el("span.tag").a("style", &format!("background:var(--c-{cor})")).c(v)
}
fn para(e: MouseEvent) {
    e.stop_propagation()
}
fn externo(e: H) -> H {
    e.a("target", "_blank").a("rel", "noopener noreferrer")
}
/// Desenha um valor. `fixo` é para cartões, em que nada dentro é clicável.
fn celula(b: H, c: &Coluna, v: &Value, fixo: bool) -> H {
    if c.tipo == "check" {
        let s = *v == true;
        return b.c(el(if s { "span.checkbox.checkbox-on" } else { "span.checkbox" }).a("role", "img").a("aria-label", if s { "Sim" } else { "Não" }));
    }
    if vazia(c, v) {
        return b;
    }
    let ls = v.as_array().map_or(&[][..], |a| a);
    match c.tipo.as_str() {
        "select" => b.c(etiq(c, &texto_cru(v))),
        "multi" => b.cs(ls.iter().map(|x| etiq(c, &texto_cru(x)))),
        "rel" | "file" => b.cs(ls.iter().map(|x| {
            let n = nome_rel(x, &nome_de);
            let s = |k: &str| x[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
            let abre = |f: String, n: String| move |e: MouseEvent| {
                e.prevent_default();
                e.stop_propagation();
                abrir_arquivo(&f, &n)
            };
            match (s("f"), s("p"), s("u")) {
                (Some(f), _, _) if tipo_de(&f) == "image" => {
                    let i = el("img.thumb").a("src", &url_arq(&f)).a("alt", &n).a("loading", "lazy");
                    if fixo { i } else { i.clique(abre(f, n)) }
                }
                (_, Some(p), _) if !fixo && pg(&p).is_some() => el("a.relx").a("href", &format!("#{p}")).clique(para).c(icone(pg(&p).as_deref())).c(n),
                (Some(f), _, _) if !fixo => el("a.relx").a("href", "#").clique(abre(f, n.clone())).c(n),
                (_, None, Some(u)) if !fixo && url_segura(&u).is_some() => externo(el("a.relx").a("href", &u)).clique(para).c(n),
                _ => el("span.relx").c(n),
            }
        })),
        "date" => {
            let s = el("span").c(txt(c, v));
            b.c(if let Some(r) = v["raw"].as_str() { s.a("title", r) } else { s })
        }
        _ => {
            let t = texto_cru(v);
            if !fixo && e_http(&t) {
                let r = t.trim_start_matches("https://").trim_start_matches("http://");
                return b.c(externo(el("a").a("href", &t)).clique(para).c(r.strip_prefix("www.").unwrap_or(r)));
            }
            if c.tipo != "text" {
                return b.c(t);
            }
            let mut de = 0;
            for m in RE_LINK.captures_iter(&t) {
                let i = m.get(0).unwrap();
                t[de..i.start()].poe(&b);
                if fixo {
                    m[1].poe(&b)
                } else {
                    let a = el("a").a("href", &m[2]).clique(para).c(&m[1]);
                    if m[2].starts_with('#') { a } else { externo(a) }.poe(&b)
                }
                de = i.end()
            }
            b.c(&t[de..])
        }
    }
}
/// Guarda um valor. Vazio tira a propriedade.
fn por(p: &str, c: &str, v: Value) {
    mudar(p, |p| {
        let m = p.props.get_or_insert_default();
        if v.is_null() || v == "" || v.as_array().is_some_and(|a| a.is_empty()) {
            m.shift_remove(c);
        } else {
            m.insert(c.into(), v);
        }
    })
}
fn atual(p: &str, c: &str) -> Value {
    pg(p).map(|p| p.prop(c).clone()).unwrap_or_default()
}
fn coluna(db: &str, c: &str) -> Option<Coluna> {
    pg(db)?.db.as_ref()?.cols.iter().find(|x| x.id == c).cloned()
}
fn muda_banco(db: &str, f: impl FnOnce(&mut Banco)) {
    mudar(db, |p| {
        if let Some(d) = &mut p.db { f(d) }
    })
}
fn muda_coluna(db: &str, c: &str, f: impl FnOnce(&mut Coluna)) {
    muda_banco(db, |d| {
        if let Some(c) = d.cols.iter_mut().find(|x| x.id == c) { f(c) }
    })
}
/// Onde abrir um menu quando o elemento original já foi redesenhado.
fn firme(a: &H) -> H {
    if a.is_connected() { a.clone() } else { corpo() }
}

/* ---- edição de uma célula ---- */
fn editar(anc: &H, p: &str, c: &Coluna, db: &str) {
    let v = atual(p, &c.id);
    let (pi, ci) = (p.to_string(), c.id.clone());
    match c.tipo.as_str() {
        "check" => por(p, &c.id, if v == true { Value::Null } else { json!(true) }),
        "select" | "multi" => editar_opcoes(anc, p, &c.id, db),
        "date" => editar_data(anc, p, &c.id),
        "rel" => editar_lista(anc, p, &c.id, "Vincular página", move |a| {
            escolher_pagina(a, Busca { fora: Some(&pi), ..Default::default() }, com!(pi, ci; move |q| {
                let mut x = atual(&pi, &ci).as_array().cloned().unwrap_or_default();
                if !x.iter().any(|y| y["p"] == *q.id) {
                    x.push(json!({ "p": q.id }));
                    por(&pi, &ci, Value::Array(x))
                }
            }))
        }),
        "file" => editar_lista(anc, p, &c.id, "Enviar arquivo", move |_| {
            escolher_arquivo("", true, com!(pi, ci; move |fs: Vec<File>| com!(pi, ci; async move {
                let mut n = vec![];
                for f in &fs {
                    let a = subir(f).await?;
                    n.push(json!({ "f": a.id, "t": a.name }))
                }
                let mut x = atual(&pi, &ci).as_array().cloned().unwrap_or_default();
                x.extend(n);
                por(&pi, &ci, Value::Array(x));
                Ok(())
            })))
        }),
        _ => editar_texto(anc, &texto_cru(&v), move |x| por(&pi, &ci, json!(x.trim()))),
    }
}
fn editar_texto(anc: &H, v: &str, ok: impl Fn(String) + 'static) {
    let r = anc.ret();
    let t = el("textarea").a("rows", "1").a("aria-label", "Valor").a("id", "celula");
    poe_valor(&t, v);
    let cancela = Rc::new(Cell::new(false));
    let cresce = com!(t; move || {
        estilo(&t, "height", "auto");
        px(&t, "height", (t.scroll_height() as f64 + 2.0).min(320.0))
    });
    // O campo escuta o Esc antes do menu, para saber que a edição foi cancelada.
    ouvir_antes(&t, "keydown", com!(cancela; move |e: KeyboardEvent| if e.key() == "Escape" { cancela.set(true) }));
    let velho = v.to_string();
    let fim = com!(t, cancela; move || {
        let n = valor(&t);
        if !cancela.get() && n != velho { ok(n) }
    });
    ESC_CELULA.with(|c| c.replace(Some(cancela)));
    abrir_pop(Anc::Em { x: r.left(), cima: r.top(), baixo: r.top() - 4.0 }, t.clone(), Op { fim: Some(Box::new(fim)), cls: "cel", foco: true, largura: r.width().max(240.0) });
    cresce();
    ouvir(&t, "input", move |_: Event| cresce());
    seleciona(&t);
    ouvir(&t, "keydown", |e: KeyboardEvent| if e.key() == "Enter" && !e.shift_key() || e.key() == "Tab" {
        e.prevent_default();
        fechar_pop()
    })
}
thread_local! {
    static ESC_CELULA: RefCell<Option<Rc<Cell<bool>>>> = const { RefCell::new(None) };
}
/// O Esc fecha o menu na fase de captura da janela, antes de chegar ao campo.
pub fn liga_celulas() {
    ouvir_antes(&jan(), "keydown", |e: KeyboardEvent| {
        if e.key() == "Escape" { ESC_CELULA.with(|c| if let Some(c) = c.take() { c.set(true) }) }
    })
}
fn editar_opcoes(anc: &H, p: &str, ci: &str, db: &str) {
    let Some(c) = coluna(db, ci) else { return };
    let multi = c.tipo == "multi";
    let tem = com!(p = p.to_string(), ci = ci.to_string(); move || -> Vec<Value> {
        let v = atual(&p, &ci);
        if multi { v.as_array().cloned().unwrap_or_default() } else if v.is_null() { vec![] } else { vec![v] }
    });
    let alterna = {
        let (tem, anc, p, ci, db) = (tem.clone(), anc.clone(), p.to_string(), ci.to_string(), db.to_string());
        Rc::new(move |v: &str| {
            let mut x = tem();
            if multi {
                if x.iter().any(|y| y == v) { x.retain(|y| y != v) } else { x.push(json!(v)) }
                por(&p, &ci, Value::Array(x));
                editar_opcoes(&firme(&anc), &p, &ci, &db)
            } else {
                por(&p, &ci, if x.first().is_some_and(|y| y == v) { Value::Null } else { json!(v) })
            }
        })
    };
    let ja = tem();
    let itens = c.opcoes().iter().map(|o| {
        let (v, c2) = (o.v.clone(), c.clone());
        it(o.v.clone(), "", com!(alterna, v; move || alterna(&v))).no(move || etiq(&c2, &v)).on(ja.iter().any(|y| *y == *o.v))
    }).collect();
    let (dbi, cii) = (db.to_string(), ci.to_string());
    let criar = com!(dbi, cii; move |v: String| {
        muda_coluna(&dbi, &cii, |c| garantir(c, &v));
        if !tem().iter().any(|y| *y == *v) { alterna(&v) }
    });
    let m = menu_com(anc, itens, Mop { filtro: Some("Escolher ou criar"), criar: Some(Rc::new(criar)), vazio: "Digite para criar uma opção", ..Default::default() });
    if let Some(e) = m.el.borrow().as_ref() {
        e.cl("opts", true);
        bt("more", "Editar opções", move |_| editar_col_opts(&dbi, &cii)).poe(e)
    }
}
fn editar_col_opts(db: &str, ci: &str) {
    let Some(c) = coluna(db, ci) else { return };
    let b = el("div.copts");
    pinta_col_opts(&b, db, ci);
    janela(&format!("Opções de {}", c.name), b, vec![bot("Pronto").pri()], false);
}
/// Troca um valor de opção em todos os itens. Sem `para`, o valor é retirado.
fn troca_opcao(db: &str, c: &Coluna, de: &str, para: Option<&str>) {
    for p in filhos(db) {
        let v = p.prop(&c.id);
        if c.tipo == "multi" {
            let Some(a) = v.as_array().filter(|a| a.iter().any(|x| x == de)) else { continue };
            let mut n: Vec<Value> = vec![];
            for x in a {
                let y = if x == de { para.map(|p| json!(p)) } else { Some(x.clone()) };
                if let Some(y) = y.filter(|y| !n.contains(y)) { n.push(y) }
            }
            por(&p.id, &c.id, Value::Array(n))
        } else if v == de {
            por(&p.id, &c.id, para.map_or(Value::Null, |p| json!(p)))
        }
    }
}
fn pinta_col_opts(b: &H, db: &str, ci: &str) {
    let Some(c) = coluna(db, ci) else { return };
    let (db, ci) = (db.to_string(), ci.to_string());
    let linhas: Vec<H> = c.opcoes().iter().enumerate().map(|(i, o)| {
        let n = el("input").a("aria-label", "Nome da opção").a("id", &format!("opt{i}"));
        poe_valor(&n, &o.v);
        let velho = Rc::new(RefCell::new(o.v.clone()));
        ouvir(&n, "change", com!(n, db, ci, velho; move |_: Event| {
            let (novo, v) = (valor(&n).trim().to_string(), velho.borrow().clone());
            let Some(c) = coluna(&db, &ci) else { return };
            if novo.is_empty() || c.opcoes().iter().any(|x| x.v != v && x.v == novo) {
                return poe_valor(&n, &v);
            }
            troca_opcao(&db, &c, &v, Some(&novo));
            muda_coluna(&db, &ci, |c| if let Some(o) = c.opts.iter_mut().flatten().find(|o| o.v == v) { o.v = novo.clone() });
            velho.replace(novo);
        }));
        let s = el("select").a("aria-label", "Cor").a("id", &format!("cor{i}")).cs(CORES.iter().map(|(k, t)| el("option").a("value", k).c(*t)));
        poe_valor(&s, &o.c);
        estilo(&s, "background", &format!("var(--c-{})", o.c));
        ouvir(&s, "change", com!(s, db, ci, velho; move |_: Event| {
            let (cor, v) = (valor(&s), velho.borrow().clone());
            estilo(&s, "background", &format!("var(--c-{cor})"));
            muda_coluna(&db, &ci, |c| if let Some(o) = c.opts.iter_mut().flatten().find(|o| o.v == v) { o.c = cor })
        }));
        el("div").c(n).c(s).c(btn("lixo", "Excluir opção", "sq", com!(b, db, ci, velho; move |_| {
            let v = velho.borrow().clone();
            if let Some(c) = coluna(&db, &ci) { troca_opcao(&db, &c, &v, None) }
            muda_coluna(&db, &ci, |c| if let Some(o) = &mut c.opts { o.retain(|x| x.v != v) });
            pinta_col_opts(&b, &db, &ci)
        })))
    }).collect();
    let nova = bt("more", "+ Adicionar opção", com!(b, db, ci; move |_| {
        muda_coluna(&db, &ci, |c| {
            let (mut n, mut k) = ("Nova opção".to_string(), 2);
            while c.opcoes().iter().any(|o| o.v == n) {
                n = format!("Nova opção {k}");
                k += 1
            }
            garantir(c, &n)
        });
        pinta_col_opts(&b, &db, &ci);
        if let Some(i) = b.q("div:last-of-type input") { seleciona(&i) }
    }));
    b.so(linhas);
    nova.poe(b)
}
fn editar_data(anc: &H, p: &str, ci: &str) {
    let v = atual(p, ci);
    let s = |k: &str| v[k].as_str().map(str::to_string);
    let est = Rc::new(RefCell::new(DataEd { a: s("a"), b: s("b"), hora: s("a").is_some_and(|a| a.contains('T')), fim: s("b").is_some(), p: p.into(), c: ci.into() }));
    let b = el("div.dt");
    pinta_data(&b, &est);
    abrir_pop(anc, b, Op::default());
}
struct DataEd {
    a: Option<String>,
    b: Option<String>,
    hora: bool,
    fim: bool,
    p: String,
    c: String,
}
impl DataEd {
    fn grava(&self) {
        let Some(a) = &self.a else { return por(&self.p, &self.c, Value::Null) };
        let mut n = json!({ "a": a });
        if let Some(b) = self.b.as_ref().filter(|_| self.fim) {
            let antes = Momento::ler(b).zip(Momento::ler(a)).is_some_and(|(b, a)| b < a);
            n["b"] = json!(if antes { a } else { b })
        }
        por(&self.p, &self.c, n)
    }
}
fn pinta_data(b: &H, est: &Rc<RefCell<DataEd>>) {
    let e = est.borrow();
    let dia = |s: &str| s.split('T').next().unwrap_or("").to_string();
    let campo = |k: char, rot: &str| {
        let v = if k == 'a' { &e.a } else { &e.b };
        let i = el("input").a("type", if e.hora { "datetime-local" } else { "date" }).a("id", &format!("dt{k}"));
        poe_valor(&i, &v.as_ref().map_or(String::new(), |v| if !e.hora { dia(v) } else if v.contains('T') { v.clone() } else { format!("{v}T09:00") }));
        ouvir(&i, "change", com!(i, est; move |_: Event| {
            let v = Some(valor(&i)).filter(|v| !v.is_empty());
            let mut e = est.borrow_mut();
            if k == 'a' { e.a = v } else { e.b = v }
            e.grava()
        }));
        el("label").c(rot).c(i)
    };
    let marca = |id: &str, rot: &str, on: bool, f: fn(&mut DataEd, bool)| {
        let i = el("input").a("type", "checkbox").a("id", id).p("checked", on);
        ouvir(&i, "change", com!(i, est, b; move |_: Event| {
            {
                let mut e = est.borrow_mut();
                f(&mut e, prop(&i, "checked").is_truthy());
                e.grava()
            }
            pinta_data(&b, &est)
        }));
        el("label.lin").c(i).c(rot)
    };
    let l = vec![
        Some(campo('a', "Data")),
        e.fim.then(|| campo('b', "Até")),
        Some(marca("dtfim", "Data final", e.fim, |e, s| {
            e.fim = s;
            if s && e.b.is_none() { e.b = e.a.clone() }
        })),
        Some(marca("dthora", "Incluir horário", e.hora, |e, s| {
            e.hora = s;
            for v in [&mut e.a, &mut e.b].into_iter().flatten() {
                let d = v.split('T').next().unwrap_or("").to_string();
                *v = if s { format!("{d}T09:00") } else { d }
            }
        })),
        Some(bt("more", "Limpar", com!(est; move |_| {
            fechar_pop();
            let e = est.borrow();
            por(&e.p, &e.c, Value::Null)
        }))),
    ];
    b.so(l)
}
fn editar_lista(anc: &H, p: &str, ci: &str, rot: &str, add: impl Fn(H) + 'static) {
    let xs = atual(p, ci).as_array().cloned().unwrap_or_default();
    let mut l = vec![it(rot, "plus", com!(anc; move || add(firme(&anc))))];
    if !xs.is_empty() { l.extend([sep(), cabeca("Remover")]) }
    for (i, x) in xs.iter().enumerate() {
        let (xs, p, ci) = (xs.clone(), p.to_string(), ci.to_string());
        l.push(it(nome_rel(x, &nome_de), "x", move || por(&p, &ci, Value::Array(xs.iter().enumerate().filter(|(k, _)| *k != i).map(|x| x.1.clone()).collect()))))
    }
    menu(anc, l);
}

/* ---- colunas ---- */
fn nova_coluna(anc: impl Into<Anc>, db: &str) {
    let db = db.to_string();
    menu(anc, TIPOS.iter().map(|&(k, t, ic)| it(t, ic, com!(db; move || spawn(com!(db; async move {
        let Some(n) = perguntar("Nome da propriedade", Perg { valor: t, ok: "Criar", ..Default::default() }).await else { return };
        let n = n.trim();
        muda_banco(&db, |d| d.cols.push(Coluna { id: id_curto(), name: if n.is_empty() { t } else { n }.into(), tipo: k.into(), opts: (k == "select" || k == "multi").then(Vec::new) }))
    }))))).collect());
}
fn muda_visao(db: &str, v: &str, f: impl FnOnce(&mut Visao)) {
    muda_banco(db, |d| {
        if let Some(v) = d.views.iter_mut().find(|x| x.id == v) { f(v) }
    })
}
fn menu_coluna(anc: &H, db: &str, ci: &str, vis: Option<&str>) {
    let Some(p) = pg(db) else { return };
    let Some(d) = &p.db else { return };
    let Some(i) = d.cols.iter().position(|c| c.id == ci) else { return };
    let c = d.cols[i].clone();
    let (db, ci) = (db.to_string(), ci.to_string());
    let anda = |k: i32| com!(db, ci; move || muda_banco(&db, |d| if let Some(i) = d.cols.iter().position(|c| c.id == ci) {
        let c = d.cols.remove(i);
        d.cols.insert((i as i32 + k).clamp(0, d.cols.len() as i32) as usize, c)
    }));
    let (_, nt, it_) = tipo(&c.tipo);
    let mut l = vec![
        it("Renomear", "edit", com!(db, ci, c; move || spawn(com!(db, ci, c; async move {
            if let Some(n) = perguntar("Renomear propriedade", Perg { valor: &c.name, ..Default::default() }).await.filter(|n| !n.trim().is_empty()) { muda_coluna(&db, &ci, |c| c.name = n.trim().into()) }
        })))),
        it(format!("Tipo: {nt}"), it_, com!(db, ci, c, anc; move || {
            menu(&firme(&anc), TIPOS.iter().map(|&(k, t, ic)| it(t, ic, com!(db, ci; move || spawn(trocar_tipo(db.clone(), ci.clone(), k)))).on(k == c.tipo)).collect());
        })),
    ];
    if c.de_opcao() { l.push(it("Editar opções", "cor", com!(db, ci; move || editar_col_opts(&db, &ci)))) }
    l.push(sep());
    if let Some(v) = vis {
        let v = v.to_string();
        let ord = |d: f64| com!(db, ci, v; move || muda_visao(&db, &v, |v| v.sort = Some(Ordem { c: ci.clone(), d })));
        l.push(it("Ordem crescente", "up", ord(1.0)));
        l.push(it("Ordem decrescente", "down", ord(-1.0)));
        l.push(it("Ocultar nesta visualização", "eye", com!(db, ci; move || muda_visao(&db, &v, |v| v.hide.push(ci.clone())))))
    }
    if i > 0 { l.push(it("Mover para a esquerda", "left", anda(-1))) }
    if i + 1 < d.cols.len() { l.push(it("Mover para a direita", "right", anda(1))) }
    l.push(sep());
    l.push(it("Excluir propriedade", "lixo", move || spawn(com!(db, ci, c; async move {
        let n = filhos(&db).iter().filter(|p| !vazia(&c, p.prop(&ci))).count();
        let msg = if n > 0 { format!("{} valor nesta propriedade, e esses valores serão apagados.", quantos(n, "item tem", "itens têm")) } else { "Nenhum item tem valor nesta propriedade.".into() };
        if !confirmar(&format!("Excluir “{}”?", c.name), &msg, "Excluir", true).await {
            return;
        }
        for p in filhos(&db) {
            if p.props.as_ref().is_some_and(|m| m.contains_key(&ci)) { por(&p.id, &ci, Value::Null) }
        }
        muda_banco(&db, |d| d.cols.retain(|c| c.id != ci))
    }))).perigo());
    menu(anc, l);
}
async fn trocar_tipo(db: String, ci: String, para: &'static str) {
    let Some(c) = coluna(&db, &ci).filter(|c| c.tipo != para) else { return };
    let ls: Vec<Pg> = todas().into_iter().filter(|p| p.parent.as_ref() == Some(&db) && !vazia(&c, p.prop(&ci))).collect();
    let n: Vec<Option<Value>> = ls.iter().map(|p| converter(&c, para, p.prop(&ci), &nome_de)).collect();
    let perde = n.iter().filter(|x| x.is_none()).count();
    if perde > 0 {
        let msg = format!("{} nesse tipo e {}.", quantos(perde, "valor não cabe", "valores não cabem"), if perde == 1 { "será apagado" } else { "serão apagados" });
        if !confirmar(&format!("Mudar para {}?", tipo(para).1), &msg, "Mudar", true).await {
            return;
        }
    }
    let mut novo = Coluna { tipo: para.into(), ..c };
    if novo.de_opcao() {
        novo.opts.get_or_insert_default();
        for x in n.iter().flatten() {
            for v in x.as_array().map_or(std::slice::from_ref(x), |a| a) {
                garantir(&mut novo, &texto_cru(v))
            }
        }
    } else {
        novo.opts = None
    }
    for (p, v) in ls.iter().zip(n) {
        por(&p.id, &ci, v.unwrap_or_default())
    }
    muda_coluna(&db, &ci, |c| *c = novo)
}

/* ---- filtros ---- */
fn seletor(ops: &[(String, String)], v: &str, rot: &str, f: impl Fn(String) + 'static) -> H {
    let x = el("select").a("aria-label", rot).cs(ops.iter().map(|(k, t)| el("option").a("value", k).c(t)));
    poe_valor(&x, v);
    ouvir(&x, "change", com!(x; move |_: Event| f(valor(&x))));
    x
}
fn editar_filtros(anc: &H, db: &str, vis: &str) {
    let b = el("div.filt");
    pinta_filtros(&b, db, vis);
    abrir_pop(anc, b, Op { foco: false, ..Default::default() });
}
fn pinta_filtros(b: &H, db: &str, vis: &str) {
    let Some(p) = pg(db) else { return };
    let Some(d) = &p.db else { return };
    let Some(v) = d.views.iter().find(|v| v.id == vis) else { return };
    let mut cols = vec![Coluna { id: "t".into(), name: d.titulo.clone(), tipo: "text".into(), opts: None }];
    cols.extend(d.cols.iter().cloned());
    // Altera o filtro `i`; `refaz` redesenha os campos.
    let muda = |i: usize, refaz: bool| com!(b, db = db.to_string(), vis = vis.to_string(); move |f: &dyn Fn(&mut Filtro)| {
        muda_visao(&db, &vis, |v| if let Some(x) = v.filters.get_mut(i) { f(x) });
        if refaz { pinta_filtros(&b, &db, &vis) }
    });
    let par = |a: &str, b: &str| (a.to_string(), b.to_string());
    let linhas: Vec<H> = v.filters.iter().enumerate().map(|(i, f)| {
        let c = cols.iter().find(|c| c.id == f.c).unwrap_or(&cols[0]);
        let ops = ops_de(&c.tipo);
        let op = if ops.contains(&f.op.as_str()) { f.op.as_str() } else {
            let m = muda(i, false);
            let o = ops[0];
            m(&|f| f.op = o.into());
            o
        };
        let fv = texto_cru(&f.v);
        let (m1, m2, m3, m4) = (muda(i, true), muda(i, true), muda(i, true), muda(i, false));
        let valor_ = if op == "vazio" || op == "cheio" {
            None
        } else if c.tipo == "check" {
            Some(seletor(&[par("sim", "Marcado"), par("nao", "Desmarcado")], if fv.is_empty() { "sim" } else { &fv }, "Valor", move |v| m3(&|f| f.v = json!(v))))
        } else if c.de_opcao() {
            let o: Vec<_> = std::iter::once(par("", "Escolher")).chain(c.opcoes().iter().map(|o| par(&o.v, &o.v))).collect();
            Some(seletor(&o, &fv, "Valor", move |v| m3(&|f| f.v = json!(v))))
        } else {
            let e = el("input").a("type", if c.tipo == "date" { "date" } else { "text" }).a("aria-label", "Valor");
            poe_valor(&e, &fv);
            ouvir(&e, "input", com!(e; move |_: Event| {
                let v = valor(&e);
                m4(&|f| f.v = json!(v))
            }));
            Some(e)
        };
        el("div")
            .c(seletor(&cols.iter().map(|c| par(&c.id, &c.name)).collect::<Vec<_>>(), &c.id, "Propriedade", move |v| m1(&|f| {
                f.c = v.clone();
                f.v = json!("")
            })))
            .c(seletor(&ops.iter().map(|o| par(o, OPS.iter().find(|x| x.0 == *o).unwrap().1)).collect::<Vec<_>>(), op, "Condição", move |v| m2(&|f| f.op = v.clone())))
            .c(valor_)
            .c(btn("x", "Remover filtro", "sq", com!(b, db = db.to_string(), vis = vis.to_string(); move |_| {
                muda_visao(&db, &vis, |v| if i < v.filters.len() { v.filters.remove(i); });
                pinta_filtros(&b, &db, &vis)
            })))
    }).collect();
    let c = cols.iter().find(|c| c.tipo == "select").unwrap_or(&cols[0]).clone();
    let nova = bt("more", "+ Adicionar filtro", com!(b, db = db.to_string(), vis = vis.to_string(); move |_| {
        muda_visao(&db, &vis, |v| v.filters.push(Filtro { c: c.id.clone(), op: ops_de(&c.tipo)[0].into(), v: json!("") }));
        pinta_filtros(&b, &db, &vis)
    }));
    b.so(linhas);
    nova.poe(b)
}

/* ---- visualizações ---- */
struct Vb {
    id: String,
    raiz: H,
    tools: H,
    out: H,
    cab: Option<H>,
    busca: RefCell<String>,
    n: Cell<usize>,
    mes: Cell<Option<(i64, u32)>>,
    visto: Cell<bool>,
}
pub fn ver_banco(i: &str, titulo: bool) -> H {
    let (tools, out, cab) = (el("div.tools"), el("div"), titulo.then(|| el("h3")));
    let raiz = el("div.dbv").a("contenteditable", "false").c(cab.clone()).c(&tools).c(&out);
    let b = Rc::new(Vb { id: i.into(), raiz: raiz.clone(), tools, out, cab, busca: RefCell::default(), n: Cell::new(100), mes: Cell::new(None), visto: Cell::new(false) });
    ouvir_paginas(com!(b; move |m| b.ouve(m)));
    b.desenha();
    raiz
}
fn menu_linha(a: impl Into<Anc>, p: &str) {
    let p = p.to_string();
    let a: Anc = a.into();
    menu(a.clone(), vec![
        it("Abrir", "page", com!(p; move || ir(&p))),
        it("Duplicar", "copy", com!(p; move || { duplicar(&p); })),
        it("Mover para…", "right", com!(p; move || mover_para(a.clone(), &p))),
        sep(),
        it("Excluir", "lixo", move || {
            lixeira(&p, true);
            toast_acao("Item movido para a lixeira.", "Desfazer", com!(p; move || lixeira(&p, false)))
        }).perigo(),
    ]);
}
pub fn mover_para(a: impl Into<Anc>, p: &str) {
    let a = match a.into() {
        Anc::El(e) => Anc::El(firme(&e)),
        a => a,
    };
    let i = p.to_string();
    escolher_pagina(a, Busca { fora: Some(p), titulo: Some("Mover para"), ..Default::default() }, move |q| {
        mover(&i, Some(&q.id), None);
        toast(&format!("Movida para {}.", q.nome()))
    })
}
fn titulo_cel(td: &H, p: &str) {
    let i = p.to_string();
    editar_texto(td, &pg(p).map(|p| p.title.clone()).unwrap_or_default(), move |x| mudar(&i, |p| p.title = um_espaco(&x)))
}
fn arrasta(e: &DragEvent, p: &str) {
    if let Some(d) = e.data_transfer() {
        let _ = d.set_data("text/x-linha", p);
        d.set_effect_allowed("move")
    }
}
impl Vb {
    fn pagina(&self) -> Option<Pg> {
        pg(&self.id)
    }
    fn banco(&self) -> Banco {
        self.pagina().and_then(|p| p.db.clone()).unwrap_or_default()
    }
    fn vis(&self, d: &Banco) -> Visao {
        let k: Option<String> = guarda::le(&format!("v:{}", self.id));
        d.views.iter().find(|v| Some(&v.id) == k.as_ref()).or(d.views.first()).cloned().unwrap_or(Visao { tipo: "table".into(), ..Default::default() })
    }
    fn linhas(&self, d: &Banco, v: &Visao) -> Vec<Pg> {
        let mut r = filhos(&self.id);
        r.retain(|p| v.filters.iter().all(|f| passa(p, f, d, &nome_de)));
        let q = fold(&self.busca.borrow());
        if !q.is_empty() { r.retain(|p| fold(&p.title).contains(&q) || d.cols.iter().any(|c| fold(&txt(c, p.prop(&c.id))).contains(&q))) }
        if let Some(o) = &v.sort {
            let c = d.cols.iter().find(|c| c.id == o.c);
            if c.is_some() || o.c == "t" {
                let mut k: Vec<(Chave, Pg)> = r.into_iter().map(|p| (match c {
                    Some(c) => val_ord(c, p.prop(&c.id), &nome_de),
                    None if p.title.is_empty() => Chave::Nada,
                    None => Chave::Txt(p.title.clone()),
                }, p)).collect();
                k.sort_by(|a, b| valor::ordena(&a.0, &b.0, o.d));
                r = k.into_iter().map(|x| x.1).collect()
            }
        }
        r
    }
    fn nova(self: &Rc<Self>, mut props: Props, abre: bool) {
        let eu = self;
        let d = eu.banco();
        for f in &eu.vis(&d).filters {
            let Some(c) = d.cols.iter().find(|c| c.id == f.c && !props.contains_key(&c.id)) else { continue };
            let v = f.valor();
            if v.is_empty() {
                continue;
            }
            // O item novo já nasce passando pelos filtros em uso.
            match (c.tipo.as_str(), f.op.as_str()) {
                ("select", "e") => props.insert(c.id.clone(), json!(v)),
                ("multi", "tem") => props.insert(c.id.clone(), json!([v])),
                ("check", _) if v != "nao" => props.insert(c.id.clone(), json!(true)),
                _ => None,
            };
        }
        let p = criar(Pagina { props: Some(props), ..nova(Some(&eu.id)) });
        if abre {
            return ir(&p.id);
        }
        eu.n.set(eu.n.get().max(filhos(&eu.id).len()));
        eu.desenha();
        if let Some(c) = eu.out.q(&format!(r#"[data-l="{}"] .tt"#, p.id)) {
            ver(&c, ScrollLogicalPosition::Nearest);
            titulo_cel(&c, &p.id)
        }
    }
    fn barra(self: &Rc<Self>) {
        let eu = self;
        let (Some(p), d) = (eu.pagina(), eu.banco()) else { return };
        let v = eu.vis(&d);
        if let Some(c) = &eu.cab { c.so(el("a").a("href", &format!("#{}", eu.id)).c(icone(Some(&p))).c(" ").c(p.nome())) }
        let i = el("input").a("type", "search").a("placeholder", "Buscar").a("aria-label", "Buscar neste banco de dados");
        poe_valor(&i, &eu.busca.borrow());
        ouvir(&i, "input", com!(eu, i; move |_: Event| {
            eu.busca.replace(valor(&i));
            eu.n.set(100);
            eu.corpo()
        }));
        let db = eu.id.clone();
        eu.tools.so(d.views.iter().map(|x| {
            let on = x.id == v.id;
            let b = bt("tab", &x.name, com!(eu, x; move |e| {
                if on {
                    eu.menu_vis(&deste(&e), &x)
                } else {
                    guarda::poe(&format!("v:{}", eu.id), &x.id);
                    eu.n.set(100);
                    eu.desenha()
                }
            })).a("aria-pressed", if on { "true" } else { "false" });
            if on { b.a("title", "Clique para opções da visualização") } else { b }
        }).collect::<Vec<_>>());
        btn("plus", "Adicionar visualização", "sq", com!(eu; move |e| {
            menu(&deste(&e), VIS.iter().map(|&(k, t, ic)| it(t, ic, com!(eu; move || eu.nova_vis(k, t)))).collect());
        })).poe(&eu.tools);
        el("span.gap").poe(&eu.tools);
        btn("filtro", "Filtrar", if v.filters.is_empty() { "sq" } else { "sq ativo" }, com!(db, v; move |e| editar_filtros(&deste(&e), &db, &v.id))).poe(&eu.tools);
        btn("ordem", "Ordenar", if v.sort.is_none() { "sq" } else { "sq ativo" }, com!(db, d, v; move |e| {
            let mut l = vec![it("Ordem manual", "", com!(db, v; move || muda_visao(&db, &v.id, |v| v.sort = None))).on(v.sort.is_none())];
            for (i, n) in std::iter::once(("t", &d.titulo)).chain(d.cols.iter().map(|c| (c.id.as_str(), &c.name))) {
                let o = v.sort.as_ref().filter(|s| s.c == i).map(|s| s.d);
                let i = i.to_string();
                l.push(it(n.clone(), "", com!(db, v; move || muda_visao(&db, &v.id, |v| v.sort = Some(Ordem { c: i.clone(), d: o.map_or(1.0, |d| -d) }))))
                    .dica(o.map_or("", |d| if d > 0.0 { "crescente" } else { "decrescente" })).on(o.is_some()))
            }
            menu(&deste(&e), l);
        })).poe(&eu.tools);
        btn("eye", "Propriedades visíveis", "sq", com!(eu, db, d, v; move |e| {
            let a = deste(&e);
            let mut l: Vec<It> = d.cols.iter().map(|c| it(c.name.clone(), "", com!(db, v, c; move || muda_visao(&db, &v.id, |v| {
                if v.hide.contains(&c.id) { v.hide.retain(|x| *x != c.id) } else { v.hide.push(c.id.clone()) }
            }))).on(!v.hide.contains(&c.id))).collect();
            l.push(sep());
            l.push(it("Nova propriedade", "plus", com!(eu, db, a; move || nova_coluna(if a.is_connected() { &a } else { &eu.tools }, &db))));
            menu(&a, l);
        })).poe(&eu.tools);
        i.poe(&eu.tools);
        let abre = v.tipo != "table";
        bt("btn pri novo", "Novo", com!(eu; move |_| eu.nova(Props::new(), abre))).poe(&eu.tools)
    }
    fn nova_vis(self: &Rc<Self>, k: &str, t: &str) {
        let eu = self;
        let d = eu.banco();
        let mut x = Visao { id: id_curto(), name: t.into(), tipo: k.into(), ..Default::default() };
        if k == "board" {
            let Some(c) = d.cols.iter().find(|c| c.de_opcao() || c.tipo == "check") else { return toast("O quadro precisa de uma propriedade de seleção.") };
            x.group = Some(c.id.clone())
        }
        if k == "cal" {
            let Some(c) = d.cols.iter().find(|c| c.tipo == "date") else { return toast("O calendário precisa de uma propriedade de data.") };
            x.date = Some(c.id.clone())
        }
        guarda::poe(&format!("v:{}", eu.id), &x.id);
        muda_banco(&eu.id, |d| d.views.push(x))
    }
    fn menu_vis(self: &Rc<Self>, a: &H, x: &Visao) {
        let eu = self;
        let (d, db) = (eu.banco(), eu.id.clone());
        let mut l = vec![it("Renomear", "edit", com!(db, x; move || spawn(com!(db, x; async move {
            if let Some(t) = perguntar("Renomear visualização", Perg { valor: &x.name, ..Default::default() }).await.filter(|t| !t.trim().is_empty()) { muda_visao(&db, &x.id, |v| v.name = t.trim().into()) }
        }))))];
        if x.tipo == "board" {
            l.push(cabeca("Agrupar por"));
            l.extend(d.cols.iter().filter(|c| c.de_opcao() || c.tipo == "check").map(|c| it(c.name.clone(), "", com!(db, x, c; move || muda_visao(&db, &x.id, |v| v.group = Some(c.id.clone())))).on(x.group.as_ref() == Some(&c.id))))
        }
        if x.tipo == "cal" {
            l.push(cabeca("Data usada"));
            l.extend(d.cols.iter().filter(|c| c.tipo == "date").map(|c| it(c.name.clone(), "", com!(eu, db, x, c; move || {
                eu.mes.set(None);
                muda_visao(&db, &x.id, |v| v.date = Some(c.id.clone()))
            })).on(x.date.as_ref() == Some(&c.id))))
        }
        if d.views.len() > 1 {
            l.push(sep());
            l.push(it("Excluir visualização", "lixo", com!(db, x; move || muda_banco(&db, |d| d.views.retain(|v| v.id != x.id)))).perigo())
        }
        menu(a, l);
    }
    fn cartao(&self, p: &Pg, cs: &[Coluna], pula: Option<&str>, foto: bool) -> H {
        let mut b = el("div").c(el("b").c(p.icon.as_ref().map(|_| vec![icone(Some(p))])).c(p.icon.as_ref().map(|_| " ")).c(p.nome()));
        for c in cs {
            if Some(c.id.as_str()) != pula && !vazia(c, p.prop(&c.id)) && b.child_element_count() < 7 { b = b.c(celula(el("div"), c, p.prop(&c.id), true)) }
        }
        let i = p.id.clone();
        let im = foto.then(|| match capa_de(p) {
            Some(f) => el("img.im").a("src", &url_fig(&f)).a("alt", "").a("loading", "lazy"),
            None => el("div.im"),
        });
        el("a.card").a("href", &format!("#{i}")).a("draggable", "true").c(im).c(b)
            .on("dragstart", com!(i; move |e: DragEvent| {
                e.stop_propagation();
                arrasta(&e, &i)
            }))
            .on("contextmenu", move |e: MouseEvent| {
                e.prevent_default();
                menu_linha(&e, &i)
            })
    }
    /// Área que recebe um item arrastado.
    fn alvo(&self, e: H, f: impl Fn(Pg) + 'static) -> H {
        let tem = |x: &DragEvent| x.data_transfer().is_some_and(|d| d.types().includes(&"text/x-linha".into(), 0));
        let db = self.id.clone();
        e.clone()
            .on("dragover", com!(e; move |x: DragEvent| if tem(&x) {
                x.prevent_default();
                x.stop_propagation();
                e.cl("alvo", true)
            }))
            .on("dragleave", com!(e; move |_: DragEvent| e.cl("alvo", false)))
            .on("drop", move |x: DragEvent| {
                e.cl("alvo", false);
                let p = x.data_transfer().and_then(|d| d.get_data("text/x-linha").ok()).and_then(|i| pg(&i));
                if let Some(p) = p.filter(|p| p.parent.as_ref() == Some(&db)) {
                    x.prevent_default();
                    x.stop_propagation();
                    f(p)
                }
            })
    }
    fn corpo(self: &Rc<Self>) {
        let eu = self;
        let d = eu.banco();
        let v = eu.vis(&d);
        let r = eu.linhas(&d, &v);
        let cs: Vec<Coluna> = d.cols.iter().filter(|c| !v.hide.contains(&c.id)).cloned().collect();
        let mut mostra = r.len().min(eu.n.get());
        let foco = doc().active_element().map(|a| a.unchecked_into::<H>()).filter(|a| a.perto(".dbv").is_some_and(|b| igual(&b, &eu.raiz))).and_then(|a| a.d("c"));
        eu.out.esvazia();
        match v.tipo.as_str() {
            "board" => {
                let Some(c) = d.cols.iter().find(|c| Some(&c.id) == v.group.as_ref() && (c.de_opcao() || c.tipo == "check")) else {
                    return el("p.count").c("Escolha uma propriedade de seleção para agrupar este quadro.").poe(&eu.out);
                };
                mostra = r.len();
                eu.quadro(c, &r, &cs).poe(&eu.out)
            }
            "gal" => el("div.gal").cs(r[..mostra].iter().map(|p| eu.cartao(p, &cs, None, true))).poe(&eu.out),
            "list" => el("div.lst").cs(r[..mostra].iter().map(|p| {
                let i = p.id.clone();
                el("a").a("href", &format!("#{i}")).c(el("b").c(icone(Some(p))).c(" ").c(p.nome()))
                    .cs(cs.iter().take(4).filter(|c| !vazia(c, p.prop(&c.id))).map(|c| celula(el("span"), c, p.prop(&c.id), true)))
                    .on("contextmenu", move |e: MouseEvent| {
                        e.prevent_default();
                        menu_linha(&e, &i)
                    })
            })).poe(&eu.out),
            "cal" => {
                let Some(c) = d.cols.iter().find(|c| Some(&c.id) == v.date.as_ref() && c.tipo == "date") else {
                    return el("p.count").c("Escolha uma propriedade de data para este calendário.").poe(&eu.out);
                };
                mostra = r.len();
                eu.calendario(c, &r)
            }
            _ => eu.tabela(&d, &v, &cs, &r[..mostra]),
        }
        if mostra < r.len() {
            bt("more", format!("Carregar mais ({})", r.len() - mostra), com!(eu; move |_| {
                eu.n.set(eu.n.get() + 200);
                eu.corpo()
            })).poe(&eu.out)
        }
        let tt = filhos(&eu.id).len();
        el("div.count").c(format!("{}{}", quantos(r.len(), "item", "itens"), if r.len() < tt { format!(" de {tt}") } else { String::new() })).poe(&eu.out);
        if let Some(e) = foco.and_then(|f| eu.out.q(&format!(r#"[data-c="{f}"]"#))) { foca(&e) }
    }
    fn quadro(self: &Rc<Self>, c: &Coluna, r: &[Pg], cs: &[Coluna]) -> H {
        let eu = self;
        let check = c.tipo == "check";
        // Grupo: valor da opção; vazio para "sem valor" (ou desmarcado).
        let gs: Vec<Option<String>> = if check { vec![None, Some("1".into())] } else { std::iter::once(None).chain(c.opcoes().iter().map(|o| Some(o.v.clone()))).collect() };
        let mut l = vec![];
        for g in gs {
            let xs: Vec<Pg> = r.iter().filter(|p| {
                let x = p.prop(&c.id);
                match &g {
                    None if check => *x != true,
                    None => vazia(c, x),
                    Some(_) if check => *x == true,
                    Some(g) if c.tipo == "multi" => x.as_array().is_some_and(|a| a.iter().any(|y| *y == **g)),
                    Some(g) => *x == **g,
                }
            }).cloned().collect();
            if g.is_none() && !check && xs.is_empty() {
                continue;
            }
            let h = el("h4");
            let h = match &g {
                _ if check => h.c(if g.is_some() { "Marcado" } else { "Desmarcado" }),
                None => h.c(format!("Sem {}", c.name)),
                Some(g) => h.c(etiq(c, g)),
            };
            let ci = c.id.clone();
            let multi = c.tipo == "multi";
            let valor_ = move |g: &Option<String>| match g {
                None => Value::Null,
                Some(_) if check => json!(true),
                Some(g) if multi => json!([g]),
                Some(g) => json!(g),
            };
            let s = eu.alvo(el("section").c(h.c(el("span").c(xs.len().to_string()))), com!(ci, g; move |p| {
                let mut v = valor_(&g);
                if let (true, Some(g)) = (multi, &g) {
                    let mut a = p.prop(&ci).as_array().cloned().unwrap_or_default();
                    if !a.iter().any(|y| *y == **g) { a.push(json!(g)) }
                    v = Value::Array(a)
                }
                por(&p.id, &ci, v)
            }));
            let fim = bt("more", "+ Novo", com!(eu, ci, g; move |_| {
                let mut m = Props::new();
                let v = valor_(&g);
                if !v.is_null() { m.insert(ci.clone(), v); }
                eu.nova(m, true)
            }));
            (&fim).poe(&s);
            eu.mais_cartoes(&fim, Rc::new(xs), 0, Rc::new(cs.to_vec()), ci);
            l.push(s)
        }
        el("div.board").c(l)
    }
    fn mais_cartoes(self: &Rc<Self>, fim: &H, xs: Rc<Vec<Pg>>, k: usize, cs: Rc<Vec<Coluna>>, ci: String) {
        let eu = self;
        for p in xs.iter().skip(k).take(50) {
            antes(fim, &eu.cartao(p, &cs, Some(&ci), false))
        }
        let k = k + 50;
        if k < xs.len() {
            let m = bt("more", "Carregar mais", com!(eu, fim; move |e| {
                tira(&deste(&e));
                eu.mais_cartoes(&fim, xs.clone(), k, cs.clone(), ci.clone())
            }));
            antes(fim, &m)
        }
    }
    fn calendario(self: &Rc<Self>, c: &Coluna, r: &[Pg]) {
        let eu = self;
        let hoje_ = hoje();
        let data = |p: &Pg, k: &str| p.prop(&c.id)[k].as_str().and_then(Momento::ler);
        let ev: Vec<(Pg, i64, i64)> = r.iter().filter_map(|p| {
            let a = data(p, "a")?.minutos();
            Some((p.clone(), a, data(p, "b").map_or(a, |b| b.minutos())))
        }).collect();
        let (y, m) = eu.mes.get().unwrap_or_else(|| {
            let mut t: Vec<i64> = ev.iter().map(|e| e.1).collect();
            t.sort();
            let ini = dias(hoje_.ano, hoje_.mes, 1) * 1440;
            let d = t.iter().find(|x| **x >= ini).or(t.last()).map_or(hoje_.dias(), |x| x.div_euclid(1440));
            let (a, m, _) = de_dias(d);
            (a, m)
        });
        eu.mes.set(Some((y, m)));
        let anda = |k: i32| com!(eu; move |_: MouseEvent| {
            let t = y * 12 + m as i64 - 1 + k as i64;
            eu.mes.set(Some((t.div_euclid(12), t.rem_euclid(12) as u32 + 1)));
            eu.corpo()
        });
        el("div.calh").c(el("b").c(format!("{} de {y}", MESES[m as usize - 1])))
            .c(bt("more", "Hoje", com!(eu; move |_| {
                eu.mes.set(Some((hoje_.ano, hoje_.mes)));
                eu.corpo()
            })))
            .c(btn("back", "Mês anterior", "sq", anda(-1))).c(btn("chev", "Próximo mês", "sq", anda(1))).poe(&eu.out);
        let mut g = el("div.cal").cs(["dom", "seg", "ter", "qua", "qui", "sex", "sáb"].map(|w| el("div.wd").c(w)));
        let ini = dias(y, m, 1);
        let fora = (ini + 4).rem_euclid(7); // 1º de janeiro de 1970 foi uma quinta-feira
        let prox = if m == 12 { dias(y + 1, 1, 1) } else { dias(y, m + 1, 1) };
        let len = (fora + prox - ini + 6) / 7 * 7;
        for k in 0..len {
            let dia = ini - fora + k;
            let (da, dm, dd) = de_dias(dia);
            let iso = Momento::novo(da, dm, dd, 0, 0).iso(false);
            let xs: Vec<Pg> = ev.iter().filter(|e| e.1 < (dia + 1) * 1440 && e.2 >= dia * 1440).map(|e| e.0.clone()).collect();
            let ci = c.id.clone();
            let add = bt("add", "+", com!(eu, ci, iso; move |_| {
                let mut p = Props::new();
                p.insert(ci.clone(), json!({ "a": iso }));
                eu.nova(p, true)
            })).a("aria-label", &format!("Novo item em {dd:02}/{dm:02}/{da}"));
            let cel = el("div").c(el("span").c(dd.to_string())).c(add);
            cel.set_class_name(&format!("{}{}", if dm != m { "out " } else { "" }, if dia == hoje_.dias() { "now" } else { "" }));
            let cel = eu.alvo(cel, move |p| {
                // Mantém o horário e a duração do item.
                let o = p.prop(&ci);
                let hora = |k: &str| o[k].as_str().and_then(|s| s.find('T').map(|i| s[i..].to_string())).unwrap_or_default();
                let em = |k: &str| o[k].as_str().and_then(Momento::ler).map(|m| m.dias());
                let mut n = json!({ "a": format!("{iso}{}", hora("a")) });
                if let (Some(a), Some(b)) = (em("a"), em("b")) {
                    let (y, m, d) = de_dias(dia + b - a);
                    n["b"] = json!(format!("{}{}", Momento::novo(y, m, d, 0, 0).iso(false), hora("b")))
                }
                por(&p.id, &ci, n)
            });
            let link = |p: &Pg| {
                let i = p.id.clone();
                el("a").a("href", &format!("#{i}")).a("title", p.nome()).a("draggable", "true").c(p.nome()).on("dragstart", move |e: DragEvent| arrasta(&e, &i))
            };
            let cel = cel.cs(xs.iter().take(5).map(link));
            g = g.c(if xs.len() > 5 {
                let resto: Vec<Pg> = xs[5..].to_vec();
                let k = cel.clone();
                cel.c(bt("more", format!("+{}", resto.len()), move |e| {
                    tira(&deste(&e));
                    resto.iter().for_each(|p| link(p).poe(&k))
                }))
            } else {
                cel
            })
        }
        g.poe(&eu.out)
    }
    fn tabela(self: &Rc<Self>, d: &Banco, v: &Visao, cs: &[Coluna], r: &[Pg]) {
        let eu = self;
        let db = eu.id.clone();
        let larg = |c: &Coluna| v.w.get(&c.id).and_then(Value::as_f64);
        let classe = |c: &Coluna| match c.tipo.as_str() {
            "num" => "num",
            "text" => "txt",
            _ => "",
        };
        let t0 = d.titulo.clone();
        let mut hs = vec![el("th").c(bt("", el("span.aa").c("Aa"), com!(db, t0; move |_| spawn(com!(db, t0; async move {
            if let Some(x) = perguntar("Renomear propriedade", Perg { valor: &t0, ..Default::default() }).await.filter(|x| !x.trim().is_empty()) { muda_banco(&db, |d| d.titulo = x.trim().into()) }
        })))).c(&t0))];
        for c in cs {
            let seta = v.sort.as_ref().filter(|s| s.c == c.id).map_or("", |s| if s.d > 0.0 { " ↑" } else { " ↓" });
            let b = bt(if c.tipo == "num" { "num" } else { "" }, ico(tipo(&c.tipo).2), com!(db, c, v; move |e| menu_coluna(&deste(&e), &db, &c.id, Some(&v.id)))).c(format!("{}{seta}", c.name));
            let th = el("th").c(b);
            th.set_class_name(classe(c));
            if let Some(w) = larg(c) {
                px(&th, "width", w);
                px(&th, "min-width", w)
            }
            eu.puxador(&th, &c.id, &v.id).poe(&th);
            hs.push(th)
        }
        // No Notion, a coluna de título pode não ser a primeira.
        let tp = d.cols.iter().take(d.tpos.unwrap_or(0)).filter(|c| cs.iter().any(|x| x.id == c.id)).count();
        let arruma = |l: &mut Vec<H>| l[..=tp].rotate_left(1);
        arruma(&mut hs);
        hs.push(el("th.mk").c(btn("plus", "Nova propriedade", "sq", com!(db; move |e| nova_coluna(&deste(&e), &db)))));
        let tb = el("tbody").cs(r.iter().map(|p| {
            let i = p.id.clone();
            let mut l = vec![el("td.tt").a("tabindex", "0").a("data-c", &format!("{i}t")).clique(com!(i; move |e| titulo_cel(&deste(&e), &i)))
                .c(el("span.tl").c(p.icon.as_ref().map(|_| icone(Some(p)))).c(&p.title))
                .c(el("a.abre").a("href", &format!("#{i}")).clique(para).c("Abrir"))];
            for c in cs {
                let td = el("td").a("tabindex", "0").a("data-c", &format!("{i}{}", c.id)).clique(com!(i, c, db; move |e| editar(&deste(&e), &i, &coluna(&db, &c.id).unwrap_or_else(|| c.clone()), &db)));
                td.set_class_name(classe(c));
                if let Some(w) = larg(c) { px(&td, "max-width", w) }
                l.push(celula(td, c, p.prop(&c.id), false))
            }
            arruma(&mut l);
            l.push(el("td.mk").c(btn("mais", "Opções do item", "sq", com!(i; move |e| {
                e.stop_propagation();
                menu_linha(&deste(&e), &i)
            }))));
            el("tr").a("data-l", &i).c(l)
        }));
        ouvir(&tb, "keydown", com!(tb; move |e: KeyboardEvent| {
            let Some(td) = alvo(&e).filter(|t| t.tag_name() == "TD") else { return };
            let passo = match e.key().as_str() {
                "ArrowLeft" => (0, -1),
                "ArrowRight" => (0, 1),
                "ArrowUp" => (-1, 0),
                "ArrowDown" => (1, 0),
                "Enter" | " " => {
                    e.prevent_default();
                    return td.click();
                }
                "Delete" | "Backspace" => {
                    e.prevent_default();
                    let l = td.mae().map(|t| t.dd("l")).unwrap_or_default();
                    // A chave "t" é o título, que não se apaga assim.
                    if let Some(c) = td.dd("c").strip_prefix(&l).filter(|c| *c != "t") { por(&l, c, Value::Null) }
                    return;
                }
                _ => return,
            };
            e.prevent_default();
            let (ls, tr) = (tb.els(), td.mae().unwrap());
            let (y, x) = (ls.iter().position(|t| igual(t, &tr)).unwrap_or(0) as i32 + passo.0, tr.els().iter().position(|t| igual(t, &td)).unwrap_or(0) as i32 + passo.1);
            if let Some(c) = usize::try_from(y).ok().and_then(|y| ls.get(y)).map(|t| t.els()).and_then(|l| l.get(usize::try_from(x).ok()?).cloned()) { let _ = c.focus(); }
        }));
        el("div.scroll").c(el("table.grid").c(el("thead").c(el("tr").c(hs))).c(tb)).poe(&eu.out);
        bt("more", "+ Novo item", com!(eu; move |_| eu.nova(Props::new(), false))).poe(&eu.out)
    }
    /// Borda da coluna, para mudar a largura.
    fn puxador(&self, th: &H, c: &str, v: &str) -> H {
        let g = el("i.rz");
        let ini: Rc<Cell<Option<(f64, f64, f64)>>> = Rc::default();
        ouvir(&g, "pointerdown", com!(g, ini, th; move |e: PointerEvent| {
            e.prevent_default();
            let _ = g.set_pointer_capture(e.pointer_id());
            let w = th.offset_width() as f64;
            ini.set(Some((e.client_x() as f64, w, w)))
        }));
        ouvir(&g, "pointermove", com!(ini, th; move |e: PointerEvent| if let Some((x, w, _)) = ini.get() {
            let n = (w + e.client_x() as f64 - x).max(70.0);
            px(&th, "width", n);
            px(&th, "min-width", n);
            ini.set(Some((x, w, n)))
        }));
        let (db, c, v) = (self.id.clone(), c.to_string(), v.to_string());
        ouvir(&g, "pointerup", move |_: PointerEvent| if let Some((_, _, n)) = ini.take() {
            muda_visao(&db, &v, |v| { v.w.insert(c.clone(), json!(n)); })
        });
        g
    }
    fn desenha(self: &Rc<Self>) {
        let eu = self;
        match eu.pagina() {
            Some(p) if p.db.is_some() && viva(&p) => {
                eu.barra();
                eu.corpo()
            }
            p => {
                eu.tools.esvazia();
                eu.out.so(el("p.count").c(if p.is_some() { "Este banco de dados está na lixeira." } else { "Este banco de dados não existe mais." }))
            }
        }
    }
    fn ouve(self: &Rc<Self>, m: &HashSet<String>) -> bool {
        let eu = self;
        let on = eu.raiz.is_connected();
        if !on && eu.visto.get() {
            return false;
        }
        eu.visto.set(on);
        if m.contains(&eu.id) || m.iter().any(|k| eu.out.q(&format!(r##"a[href="#{k}"]"##)).is_some()) {
            let rola = || eu.out.q(".scroll,.board");
            let x = rola().map_or(0, |s| s.scroll_left());
            let q = eu.tools.q("input");
            let digitando = q.is_some_and(|q| doc().active_element().is_some_and(|a| igual(&a, &q)));
            if digitando { eu.corpo() } else { eu.desenha() }
            if let Some(s) = rola().filter(|_| x > 0) { s.set_scroll_left(x) }
        }
        true
    }
}

/* ---- propriedades no topo de um item ---- */
pub fn ver_props(p: &Pagina) -> H {
    let dl = el("dl.props.dbv");
    let (i, db) = (p.id.clone(), p.parent.clone().unwrap_or_default());
    let pinta = com!(dl, i, db; move || {
        dl.esvazia();
        let (Some(p), Some(m)) = (pg(&i), pg(&db)) else { return };
        for c in m.db.iter().flat_map(|d| &d.cols) {
            let dd = el("dd").a("tabindex", "0").a("role", "button").clique(com!(i, c, db; move |e| editar(&deste(&e), &i, &coluna(&db, &c.id).unwrap_or_else(|| c.clone()), &db)))
                .on("keydown", |e: KeyboardEvent| if e.key() == "Enter" && alvo(&e).is_some_and(|a| igual(&a, &deste(&e))) {
                    e.prevent_default();
                    deste(&e).click()
                });
            let dd = celula(dd, c, p.prop(&c.id), false);
            let dd = if dd.has_child_nodes() { dd } else { dd.c(el("span.vz").c("Vazio")) };
            el("dt").c(bt("", &c.name, com!(db, c; move |e| menu_coluna(&deste(&e), &db, &c.id, None)))).poe(&dl);
            dd.poe(&dl)
        }
        el("dt").c(bt("", "+ Propriedade", com!(db; move |e| nova_coluna(&deste(&e), &db)))).poe(&dl);
        el("dd").poe(&dl)
    });
    pinta();
    let (visto, d2) = (Cell::new(false), dl.clone());
    ouvir_paginas(move |m| {
        let on = d2.is_connected();
        if !on && visto.get() {
            return false;
        }
        visto.set(on);
        if m.contains(&i) || m.contains(&db) { pinta() }
        true
    });
    dl
}
