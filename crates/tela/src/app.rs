//! Barra lateral, telas, busca, lixeira, importação e exportação.
use crate::{banco::*, base::*, com, editor, u::*};
use futures_channel::oneshot;
use nucleo::{
    data::MESES,
    exporta::{self, Caderno, exportar, limpa_nome},
    modelo::*,
    texto::*,
};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};
use wasm_bindgen::JsCast;
use web_sys::*;

type Pg = Rc<Pagina>;
thread_local! {
    static ATUAL: RefCell<Option<String>> = const { RefCell::new(None) };
    static ABERTOS: RefCell<HashSet<String>> = RefCell::new(guarda::le::<Vec<String>>("abertos").unwrap_or_default().into_iter().collect());
    static LIMITE: RefCell<HashMap<String, usize>> = RefCell::default();
    static SEL: Cell<usize> = const { Cell::new(0) };
}
fn atual() -> Option<Pg> {
    ATUAL.with_borrow(Clone::clone).and_then(|i| pg(&i))
}
fn e_atual(i: &str) -> bool {
    ATUAL.with_borrow(|a| a.as_deref() == Some(i))
}
fn abre_na_arvore(i: &str, sim: bool) {
    ABERTOS.with_borrow_mut(|a| if sim { a.insert(i.into()) } else { a.remove(i) });
    ABERTOS.with_borrow(|a| guarda::poe("abertos", &a.iter().collect::<Vec<_>>()))
}

/* ---- árvore ---- */
fn no_arvore(p: &Pg, d: usize, favorito: bool) -> H {
    let i = p.id.clone();
    let ks = if p.db.is_some() || favorito { vec![] } else { filhos(&i) };
    let o = ABERTOS.with_borrow(|a| a.contains(&i));
    let seta = el("button").a("aria-label", &format!("{} {}", if o { "Recolher" } else { "Expandir" }, p.nome())).a("aria-expanded", if o { "true" } else { "false" }).svg("chev").clique(com!(i; move |_| {
        abre_na_arvore(&i, !o);
        arvore()
    }));
    if ks.is_empty() { estilo(&seta, "visibility", "hidden") }
    let t = el(if e_atual(&i) { "div.tn.cur" } else { "div.tn" }).a("style", &format!("--d:{d}")).a("draggable", "true").a("data-p", &i)
        .c(seta).c(el("a").a("href", &format!("#{i}")).a("draggable", "false").c(icone(Some(p))).c(el("span").c(p.nome())))
        .c(btn("mais", &format!("Opções de {}", p.nome()), "ac", com!(i; move |e| menu_pagina(&deste(&e), &i))))
        .c(p.db.is_none().then(|| btn("plus", &format!("Nova subpágina em {}", p.nome()), "ac", com!(i; move |_| nova_pagina(Some(&i))))));
    let t = t.clone()
        .on("dragstart", com!(i; move |e: DragEvent| if let Some(d) = e.data_transfer() {
            let _ = d.set_data("text/x-pagina", &i);
            d.set_effect_allowed("move")
        }))
        .on("dragover", com!(t; move |e: DragEvent| if e.data_transfer().is_some_and(|d| d.types().includes(&"text/x-pagina".into(), 0)) {
            e.prevent_default();
            let q = t.ret();
            let k = (e.client_y() as f64 - q.top()) / q.height();
            t.poe_d("z", if k < 0.28 { "antes" } else if k > 0.72 { "depois" } else { "dentro" })
        }))
        .on("dragleave", com!(t; move |_: Event| t.tira_d("z")))
        .on("drop", com!(t, p; move |e: DragEvent| {
            e.prevent_default();
            let z = t.dd("z");
            t.tira_d("z");
            let Some(q) = e.data_transfer().and_then(|d| d.get_data("text/x-pagina").ok()).filter(|q| *q != p.id && pg(q).is_some()) else { return };
            if z == "dentro" {
                abre_na_arvore(&p.id, true);
                return mover(&q, Some(&p.id), None);
            }
            let m = p.parent.clone().filter(|m| pg(m).is_some());
            let ir: Vec<Pg> = filhos(m.as_deref().unwrap_or("")).into_iter().filter(|x| x.id != q).collect();
            let k = ir.iter().position(|x| x.id == p.id).unwrap_or(0) + (z == "depois") as usize;
            let (a, c) = (k.checked_sub(1).and_then(|k| ir.get(k)).map(|p| p.ord), ir.get(k).map(|p| p.ord));
            let ord = match (a, c) {
                (Some(a), Some(c)) => (a + c) / 2.0,
                (Some(a), None) => a + 1.0,
                (None, c) => c.unwrap_or(1.0) - 1.0,
            };
            mover(&q, m.as_deref(), Some(ord))
        }));
    el("li").c(t).c((o && !ks.is_empty()).then(|| lista_arvore(&ks, d + 1, &i)))
}
fn lista_arvore(ps: &[Pg], d: usize, k: &str) -> H {
    let m = LIMITE.with_borrow(|l| l.get(k).copied().unwrap_or(80));
    let u = el("ul").cs(ps.iter().take(m).map(|p| no_arvore(p, d, false)));
    if ps.len() <= m {
        return u;
    }
    let k = k.to_string();
    u.c(el("li").c(bt("more", format!("Mostrar mais {}", ps.len() - m), move |_| {
        LIMITE.with_borrow_mut(|l| l.insert(k.clone(), m + 300));
        arvore()
    })))
}
fn arvore() {
    let nav = id("tree");
    let y = nav.scroll_top();
    let mut fav: Vec<Pg> = todas().into_iter().filter(|p| p.fav.is_some() && viva(p)).collect();
    fav.sort_by(|a, b| a.fav.unwrap().total_cmp(&b.fav.unwrap()));
    let mut l = vec![];
    if !fav.is_empty() { l.extend([el("div.mh").c("Favoritos"), el("ul").cs(fav.iter().map(|p| no_arvore(p, 0, true)))]) }
    l.extend([el("div.mh").c("Páginas"), lista_arvore(&filhos(""), 0, "raiz")]);
    nav.so(l);
    nav.set_scroll_top(y)
}
fn nova_pagina(m: Option<&str>) {
    if m.is_some() { editor::gravar_ja() }
    let p = criar(nova(m));
    if let Some(m) = m {
        if pg(m).is_some_and(|m| m.db.is_none()) {
            editar_html(m, |d| {
                link_para(&p.id).poe(d);
                true
            })
        }
        abre_na_arvore(m, true)
    }
    ir(&p.id)
}
fn excluir(i: &str) {
    let Some(p) = pg(i) else { return };
    lixeira(i, true);
    toast_acao(&format!("“{}” foi para a lixeira.", p.nome()), "Desfazer", com!(p; move || {
        lixeira(&p.id, false);
        ir(&p.id)
    }));
    if atual().is_some_and(|a| !viva(&a)) {
        ir(&mae(&p).filter(|m| viva(m)).or_else(|| filhos("").first().cloned()).map(|p| p.id.clone()).unwrap_or_default());
        rota()
    }
}
fn menu_pagina(a: &H, i: &str) {
    let Some(p) = pg(i) else { return };
    let i = i.to_string();
    let mut l = vec![
        it(if p.fav.is_some() { "Remover dos favoritos" } else { "Favoritar" }, "star", com!(i; move || favoritar(&i))),
        it("Renomear", "edit", com!(p; move || spawn(com!(p; async move {
            if let Some(t) = perguntar("Renomear", Perg { valor: &p.title, ..Default::default() }).await {
                mudar(&p.id, |p| p.title = t.trim().into());
                if e_atual(&p.id) { mostrar(&p.id, true) }
            }
        })))),
        it("Duplicar", "copy", com!(i; move || {
            editor::gravar_ja();
            if let Some(n) = duplicar(&i) { ir(&n.id) }
        })),
        it("Mover para…", "right", com!(i; move || mover_para(&id("bar"), &i))),
    ];
    if p.parent.is_some() { l.push(it("Mover para o início", "up", com!(i; move || mover(&i, None, None)))) }
    l.push(sep());
    l.push(it("Largura total", "wide", com!(i; move || {
        mudar(&i, |p| p.larga = !p.larga);
        if e_atual(&i) { id("view").cl("larga", pg(&i).is_some_and(|p| p.larga)) }
    })).on(p.larga));
    l.push(it("Histórico de versões", "clock", com!(i; move || spawn(historico(i.clone())))));
    l.push(it("Exportar em Markdown", "exp", com!(i; move || spawn(com!(i; async move { exportar_md(pg(&i).into_iter().collect()).await })))));
    l.push(it("Imprimir ou salvar em PDF", "page", com!(i; move || {
        if !e_atual(&i) { mostrar(&i, false) }
        depois(300, || { let _ = jan().print(); });
    })));
    l.push(sep());
    l.push(it("Excluir", "lixo", move || excluir(&i)).perigo());
    menu(a, l);
}
fn favoritar(i: &str) {
    mudar(i, |p| p.fav = if p.fav.is_some() { None } else { Some(agora()) });
    pinta_fav()
}
fn pinta_fav() {
    let a = atual();
    let f = id("fav");
    let on = a.as_ref().is_some_and(|p| p.fav.is_some());
    f.cl("ativo", on);
    f.set_hidden(a.is_none());
    id("mais").set_hidden(a.is_none());
    f.set_title(if on { "Remover dos favoritos" } else { "Favoritar" })
}
fn migalhas() {
    let mut l = vec![];
    let mut p = atual();
    while let Some(x) = p.filter(|_| l.len() < 50) {
        l.push(el("a").a("href", &format!("#{}", x.id)).c(x.nome()));
        p = mae(&x)
    }
    let c = id("crumb");
    c.esvazia();
    for (i, a) in l.into_iter().rev().enumerate() {
        if i > 0 { el("i").c("/").poe(&c) }
        a.poe(&c)
    }
}

/* ---- página ---- */
fn troca_capa(i: &str) {
    let i = i.to_string();
    escolher_arquivo("image/*", false, move |f| com!(i; async move {
        let a = subir(&f[0]).await?;
        mudar(&i, |p| p.cover = Some(Figura { f: Some(a.id), ..Default::default() }));
        mostrar(&i, true);
        Ok(())
    }))
}
fn mostrar(i: &str, manter: bool) {
    editor::gravar_ja();
    let Some(p) = pg(i) else { return };
    let v = id("view");
    let y = v.scroll_top();
    fechar_pop();
    editor::fecha();
    ATUAL.set(Some(i.into()));
    v.cl("larga", p.larga);
    let i = p.id.clone();
    let mais = |t: &str, f: Rc<dyn Fn(MouseEvent)>| bt("more", t, move |e| f(e));
    let capa_: Rc<dyn Fn(MouseEvent)> = Rc::new(com!(i; move |_| troca_capa(&i)));
    let icone_: Rc<dyn Fn(MouseEvent)> = Rc::new(com!(i; move |e| escolher_icone(&deste(&e), true, com!(i; move |f| {
        mudar(&i, |p| p.icon = f);
        mostrar(&i, true)
    }))));
    let capa = p.cover.as_ref().map(|c| el("div.capa").c(el("img.cover").a("alt", "").a("src", &url_fig(c)).a("referrerpolicy", "no-referrer")).c(el("div").c(bt("btn", "Trocar capa", com!(capa_; move |e| capa_(e)))).c(bt("btn", "Remover", com!(i; move |_| {
        mudar(&i, |p| p.cover = None);
        mostrar(&i, true)
    })))));
    let mut a = el(if p.db.is_some() { "article.page.db" } else { "article.page" });
    if let Some(f) = &p.icon {
        let b = bt("pic", f.t.clone(), com!(icone_; move |e| icone_(e))).a("aria-label", "Trocar ícone");
        a = a.c(if f.t.is_some() { b } else { b.c(el("img").a("alt", "").a("src", &url_fig(f))) })
    }
    a = a.c(el("div.dicas").c(p.icon.is_none().then(|| mais("Adicionar ícone", icone_.clone()))).c(p.cover.is_none().then(|| mais("Adicionar capa", capa_.clone()))));
    let h = el("h1.t").a("contenteditable", "plaintext-only").a("spellcheck", "true").a("data-ph", "Sem título").a("role", "textbox").a("aria-label", "Título").c(&p.title);
    ouvir(&h, "input", com!(h, i; move |_: Event| {
        mudar(&i, |p| p.title = um_espaco(&h.t()));
        migalhas()
    }));
    ouvir(&h, "keydown", |e: KeyboardEvent| if e.key() == "Enter" || e.key() == "ArrowDown" {
        e.prevent_default();
        editor::entra(e.key() == "Enter")
    });
    a = a.c(&h);
    if e_linha(&p) { a = a.c(ver_props(&p)) }
    if p.db.is_some() { a = a.c(ver_banco(&i, false)) }
    a = a.c(editor::abrir(&p));
    ouvir(&a, "click", |e: MouseEvent| if alvo(&e).is_some_and(|t| igual(&t, &deste(&e))) { editor::clique_abaixo(e.client_y() as f64) });
    v.esvazia();
    for x in capa.into_iter().chain([a, editor::alca(), editor::guia()]) {
        x.poe(&v)
    }
    v.set_scroll_top(if manter { y } else { 0 });
    let mut q = mae(&p);
    for _ in 0..50 {
        let Some(m) = q else { break };
        if m.db.is_none() { ABERTOS.with_borrow_mut(|a| a.insert(m.id.clone())); }
        q = mae(&m)
    }
    arvore();
    if let Some(c) = id("tree").q(".cur").filter(|_| !manter) { ver(&c, ScrollLogicalPosition::Nearest) }
    migalhas();
    pinta_fav();
    doc().set_title(&format!("{} · Caderno", p.nome()));
    guarda::poe("ultima", &p.id);
    if p.title.is_empty() && !manter { let _ = h.focus(); }
    if !manter && estreita() { id("app").cl("closed", true) }
}
/// Redesenha a página se ela estiver aberta.
pub fn recarregar(i: &str) {
    if e_atual(i) { mostrar(i, true) }
}
fn rota() {
    let h = hash();
    let p = pg(&h).or_else(|| guarda::le::<String>("ultima").and_then(|i| pg(&i)).filter(|p| viva(p))).or_else(|| filhos("").first().cloned());
    let Some(p) = p else { return vazio() };
    if h != p.id { let _ = jan().history().unwrap().replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&format!("#{}", p.id))); }
    if !e_atual(&p.id) { mostrar(&p.id, false) }
}
fn vazio() {
    editor::fecha();
    ATUAL.set(None);
    doc().set_title("Caderno");
    migalhas();
    arvore();
    pinta_fav();
    let d = el("div").a("id", "drop").c(el("strong").c("Solte aqui o .zip exportado do Notion")).c(el("div.row")
        .c(bt("btn pri", "Escolher arquivo", |_| escolher_importacao(false)))
        .c(bt("btn", "Escolher pasta", |_| escolher_importacao(true)))
        .c(bt("btn", "Começar do zero", |_| nova_pagina(None))));
    id("view").so(el("div.ini").c(el("h1").c("Traga seu Notion para cá"))
        .c(el("p").c("No Notion, exporte em HTML com as subpáginas incluídas. O arquivo original não é alterado, e uma cópia dele fica guardada."))
        .c(d).c(el("p.pasta").c("Suas notas ficam em ").c(el("b").c(pasta()))))
}

/* ---- busca ---- */
fn buscar() {
    let q = fold(valor(&id("q")).trim());
    let h = id("hits");
    SEL.set(0);
    h.esvazia();
    editor::gravar_ja();
    // (página, onde o texto foi encontrado, relevância)
    let mut r: Vec<(Pg, Option<usize>, u8)> = vec![];
    for p in todas().into_iter().filter(|p| viva(p)) {
        if q.is_empty() {
            r.push((p, None, 0));
            continue;
        }
        let t = texto_de(&p);
        let i = t.1.find(&q).map(|b| t.1[..b].chars().count());
        match fold(&p.title).find(&q) {
            Some(k) => r.push((p, i, (k > 0) as u8)),
            None if i.is_some() => r.push((p, i, 2)),
            None => {}
        }
    }
    r.sort_by(|a, b| a.2.cmp(&b.2).then(b.0.up.total_cmp(&a.0.up)));
    if q.is_empty() { r.truncate(12) }
    for (p, i, _) in r.iter().take(40) {
        let mut d = el("div").c(p.nome());
        if let Some(i) = i {
            let (t, n) = (texto_de(p), q.chars().count());
            let parte = |a: usize, k: usize| t.0.chars().skip(a).take(k).collect::<String>();
            let a = i.saturating_sub(40);
            d = d.c(el("small").c(if a > 0 { "…" } else { "" }).c(parte(a, i - a)).c(el("mark").c(parte(*i, n))).c(parte(i + n, 80)))
        } else if let Some(m) = &p.parent {
            d = d.c(el("small").c(nome_de(m)))
        }
        el("a").a("href", &format!("#{}", p.id)).clique(|_| fecha_janela(&id("pal"))).c(icone(Some(p))).c(d).poe(&h)
    }
    if r.is_empty() { el("p").c("Nenhuma página encontrada.").poe(&h) }
    if r.len() > 40 { el("p").c(format!("Mostrando 40 de {}. Digite mais para refinar.", r.len())).poe(&h) }
    if let Some(a) = h.q("a") { a.cl("on", true) }
}
fn abrir_busca() {
    let p = id("pal");
    let d = p.unchecked_ref::<HtmlDialogElement>();
    if d.open() {
        return;
    }
    fechar_pop();
    d.show_modal().unwrap();
    seleciona(&id("q"));
    buscar()
}

/* ---- lixeira e histórico ---- */
fn pinta_lixeira(b: &H) {
    let mut l: Vec<Pg> = todas().into_iter().filter(|p| p.trash.is_some()).collect();
    l.sort_by(|a, b| b.trash.unwrap().total_cmp(&a.trash.unwrap()));
    if l.is_empty() {
        return b.so(el("p.vz").c("A lixeira está vazia."));
    }
    b.so(l.iter().map(|p| {
        let n = todas().iter().filter(|q| q.id != p.id && dentro(&q.id, &p.id)).count();
        let subs = quantos(n, "subpágina", "subpáginas");
        let d = quando(p.trash.unwrap());
        let info = format!("{:02}/{:02}/{}{}", d.dia, d.mes, d.ano, if n > 0 { format!(" · {subs}") } else { String::new() });
        el("div").c(icone(Some(p))).c(el("span").c(p.nome()).c(el("small").c(info)))
            .c(bt("btn", "Restaurar", com!(b, p; move |_| {
                lixeira(&p.id, false);
                pinta_lixeira(&b);
                rota()
            })))
            .c(btn("lixo", "Apagar para sempre", "sq", com!(b, p; move |_| spawn(com!(b, p, subs; async move {
                let msg = if n > 0 { format!("“{}” e {subs} serão apagadas, com o histórico. Não dá para desfazer.", p.nome()) } else { format!("“{}” será apagada, com o histórico. Não dá para desfazer.", p.nome()) };
                if confirmar("Apagar para sempre?", &msg, "Apagar", true).await {
                    let era = atual().is_some_and(|a| dentro(&a.id, &p.id));
                    if let Err(e) = apagar_de_vez(&p.id).await { toast(&e.msg) }
                    if era { ATUAL.set(None) }
                    pinta_lixeira(&b);
                    arvore();
                    if era { rota() }
                }
            })))))
    }).collect::<Vec<_>>())
}
fn ver_lixeira() {
    let b = el("div.lx");
    pinta_lixeira(&b);
    janela("Lixeira", b, vec![bot("Fechar").pri()], true);
}
fn data_hora(ms: f64) -> String {
    let d = quando(ms);
    let m: String = MESES[d.mes as usize - 1].chars().take(3).collect();
    format!("{} de {m}., {:02}:{:02}", d.dia, d.hora, d.min)
}
async fn historico(i: String) {
    editor::gravar_ja();
    descarregar().await;
    let vs: Vec<u64> = match api("GET", &format!("historico/{i}"), Corpo::Nada).await {
        Ok(v) => v,
        Err(e) => return toast(&e.msg),
    };
    let ver_ = el("div.body.prev").c(el("p.vz").c(if vs.is_empty() { "Ainda não há versões anteriores. O Caderno guarda uma a cada 10 minutos de edição." } else { "Escolha uma versão." }));
    let esc: Rc<RefCell<Option<Pagina>>> = Rc::default();
    let l = el("div.hl");
    for t in vs {
        bt("", data_hora(t as f64), com!(l, ver_, esc, i; move |e| {
            l.qa(".on").iter().for_each(|x| x.cl("on", false));
            deste(&e).cl("on", true);
            spawn(com!(ver_, esc, i; async move {
                match api::<Pagina>("GET", &format!("historico/{i}/{t}"), Corpo::Nada).await {
                    Ok(p) => {
                        let d = el("div").c(nos(&limpo(&p.html)));
                        for x in d.qa(".dbe") {
                            troca(&x, &[el("p.count").c(format!("[Banco de dados: {}]", nome_de(&x.dd("db"))))])
                        }
                        editor::montar(&d);
                        ver_.so(vec![el("h1").c(p.nome()), d]);
                        esc.replace(Some(p));
                    }
                    Err(e) => toast(&e.msg),
                }
            }))
        })).poe(&l)
    }
    janela("Histórico de versões", el("div.hist").c(l).c(ver_), vec![
        bot("Fechar"),
        bot("Restaurar esta versão").pri().f(move || com!(i, esc; async move {
            let (Some(e), Some(p)) = (esc.borrow().clone(), pg(&i)) else {
                toast("Escolha uma versão primeiro.");
                return false;
            };
            let n = Pagina { title: e.title, html: e.html, icon: e.icon, cover: e.cover, props: e.props, db: e.db, up: agora(), ..(*p).clone() };
            let mut c = json!(n);
            c["_guardar"] = json!(true);
            match api::<Value>("PUT", &format!("pagina/{i}"), Corpo::Json(c.to_string())).await {
                Ok(r) => {
                    guarda_pg(n);
                    poe_rev(&i, r["rev"].as_u64().unwrap_or(0));
                    publica_pg(&i);
                    avisar(&i);
                    if e_atual(&i) {
                        editor::fecha();
                        mostrar(&i, true)
                    }
                    true
                }
                Err(e) => {
                    toast(&e.msg);
                    false
                }
            }
        })),
    ], true);
}

/* ---- importar ---- */
fn escolher_importacao(pasta: bool) {
    if !NA_JANELA.get() {
        return id(if pasta { "dir" } else { "zip" }).click();
    }
    spawn(recebe(async move { api::<Value>("POST", &format!("escolher/{}?ord={}", if pasta { "pasta" } else { "zip" }, ord_fim("")), Corpo::Nada).await }))
}
fn importar(l: Vec<(String, File)>) {
    let ord = ord_fim("");
    spawn(recebe(async move {
        if let [(n, f)] = &l[..] {
            if n.to_lowercase().ends_with(".zip") {
                return api("POST", &format!("importar?nome={}&ord={ord}", codifica(base(n))), Corpo::Bruto(f.clone().unchecked_into())).await;
            }
        }
        // Vários arquivos num envio só: tamanho do índice, índice e conteúdos.
        let indice = serde_json::to_vec(&l.iter().map(|(n, f)| (n, f.size() as u64)).collect::<Vec<_>>()).unwrap();
        let mut b = (indice.len() as u32).to_le_bytes().to_vec();
        b.extend(indice);
        let ps = js_sys::Array::of1(&js_sys::Uint8Array::from(&b[..]));
        l.iter().for_each(|(_, f)| { ps.push(f); });
        let b = Blob::new_with_blob_sequence(&ps)?;
        api("POST", &format!("importar?ord={ord}"), Corpo::Bruto(b)).await
    }))
}
/// Mostra o andamento enquanto o servidor importa e depois apresenta o resultado.
async fn recebe(f: impl Future<Output = Res<Value>>) {
    editor::gravar_ja();
    let (fim, parou) = oneshot::channel::<()>();
    let fim = Rc::new(Cell::new(Some(fim)));
    let acabou = Rc::new(Cell::new(false));
    spawn(com!(acabou, fim; async move {
        loop {
            espera(120).await;
            if acabou.get() { break }
            if let Ok(p) = api::<Value>("GET", "progresso", Corpo::Nada).await {
                if let Some(t) = p["t"].as_str().filter(|t| !t.is_empty() && !acabou.get()) { busy(t, p["p"].as_f64().unwrap_or(0.0)) }
            }
        }
        if let Some(f) = fim.take() { let _ = f.send(()); }
    }));
    let r = f.await;
    acabou.set(true);
    let _ = parou.await;
    busy("", 0.0);
    let r = match r {
        Ok(v) if v["nada"] == true => return,
        Ok(v) if v["copia"].is_string() => restaurar(&v).await,
        Ok(mut v) => (|| {
            let ps: Vec<Pagina> = serde_json::from_value(v["paginas"].take()).ok()?;
            let r: Relatorio = serde_json::from_value(v["relatorio"].take()).ok()?;
            ps.into_iter().for_each(guarda_pg);
            novo_relatorio(r.clone());
            ATUAL.set(None);
            ir(r.raizes.first().map_or("", |s| s));
            rota();
            relatorio(Some(&r));
            Some(())
        })().ok_or_else(|| "Resposta inesperada do servidor. Feche e abra o Caderno para ver as páginas importadas.".to_string().into()),
        Err(e) => Err(e),
    };
    if let Err(e) = r { janela("Não consegui importar", el("p").c(&e.msg), vec![bot("Fechar").pri()], false); }
}
async fn restaurar(v: &Value) -> Res<()> {
    let n = |k: &str| v[k].as_u64().unwrap_or(0) as usize;
    let ja = n("ja");
    let msg = format!("A cópia tem {}.{}", quantos(n("total"), "página", "páginas"), match ja {
        0 => String::new(),
        1 => " 1 já existe aqui e voltará a ficar como na cópia. A versão atual dela vai para o histórico.".into(),
        n => format!(" {n} já existem aqui e voltarão a ficar como na cópia. A versão atual delas vai para o histórico."),
    });
    let sim = confirmar("Restaurar esta cópia?", &msg, "Restaurar", false).await;
    if sim { busy("Restaurando…", 0.5) }
    let r = async {
        if sim { salvar_tudo().await? }
        api::<Value>("POST", "restaurar", Corpo::Json(json!({ "copia": v["copia"], "confirma": sim }).to_string())).await?;
        if sim {
            carrega(api("GET", "tudo", Corpo::Nada).await?);
            editor::fecha();
            ATUAL.set(None);
            rota();
            toast("Cópia restaurada.")
        }
        Ok(())
    }.await;
    busy("", 0.0);
    r
}
fn relatorio(r: Option<&Relatorio>) {
    let Some(r) = r else {
        janela("Relatório de importação", el("p").c("Nenhuma importação foi feita ainda."), vec![bot("Fechar").pri()], false);
        return;
    };
    let mut j = el("div.relat").c(el("p.num").c(format!("{}, {} com {} e {}.", quantos(r.paginas, "página", "páginas"), quantos(r.bancos, "banco de dados", "bancos de dados"), quantos(r.linhas, "item", "itens"), quantos(r.arquivos, "arquivo", "arquivos"))));
    if r.avisos.is_empty() { j = j.c(el("p.bom").c("Todo o texto do arquivo foi encontrado depois da conversão.")) }
    for (k, t) in [("perda", "Conteúdo que pode ter se perdido"), ("falta", "Itens que o Notion não incluiu no arquivo"), ("externo", "Imagens que continuam na internet"), ("banco", "Itens fora da tabela exportada"), ("bloco", "Blocos convertidos em texto")] {
        let a: Vec<&Aviso> = r.avisos.iter().filter(|x| x.tipo == k).collect();
        if a.is_empty() {
            continue;
        }
        let d = el("details").c(el("summary").c(format!("{t} ({})", a.len()))).c(el("ul").cs(a.iter().take(300).map(|x| {
            let l = pg(&x.pagina).map(|p| el("a").a("href", &format!("#{}", p.id)).c(p.nome()).clique(|e| if let Some(d) = deste(&e).perto("dialog") { fecha_janela(&d) }));
            el("li").c(l).c(if x.pagina.is_empty() { "" } else { ": " }).c(&x.texto)
        })));
        j = j.c(if a.len() <= 8 || k == "perda" { d.a("open", "") } else { d })
    }
    if !r.soltos.is_empty() {
        j = j.c(el("details").c(el("summary").c(format!("Arquivos que nenhuma página usa ({})", r.soltos.len()))).c(el("ul").cs(r.soltos.iter().map(|f| {
            let f2 = f.clone();
            el("li").c(el("a").a("href", &url_arq(&f.id)).c(&f.name).clique(move |e| {
                e.prevent_default();
                abrir_arquivo(&f2.id, &f2.name)
            }))
        }))))
    }
    j = j.c(el("p.vz").c("O Notion não exporta filtros, visualizações, comentários nem o cálculo das fórmulas, só o resultado delas."));
    janela(&format!("Importação de {}", if r.nome.is_empty() { "Notion" } else { &r.nome }), j, vec![bot("Fechar").pri()], true);
}

/* ---- exportar ---- */
struct Todas;
impl Caderno for Todas {
    fn pagina(&self, id: &str) -> Option<Pg> {
        pg(id)
    }
    fn filhos(&self, id: &str) -> Vec<Pg> {
        filhos(id)
    }
}
async fn exportar_md(raizes: Vec<Pg>) {
    editor::gravar_ja();
    busy("Preparando a exportação…", 0.2);
    let ids: Vec<Pg> = raizes.iter().filter_map(|p| pg(&p.id)).collect();
    let exporta::Saida { textos, anexos } = exportar(&Todas, &ids);
    let nome = format!("{} (Markdown e CSV).zip", if let [p] = &ids[..] { limpa_nome(&p.title) } else { "Caderno".into() });
    let m = |l: Vec<(String, String)>| Value::Object(l.into_iter().map(|(k, v)| (k, json!(v))).collect());
    let r = api_zip("zip", json!({ "textos": m(textos), "anexos": m(anexos), "nome": nome }), &nome).await;
    busy("", 0.0);
    diz_exportado(r)
}
fn diz_exportado(r: Res<bool>) {
    match r {
        Ok(true) if NA_JANELA.get() => toast("Arquivo salvo."),
        Ok(_) => {}
        Err(e) => toast(&e.msg),
    }
}
async fn copia_completa() {
    busy("Preparando a cópia…", 0.5);
    let nome = format!("caderno-{}.zip", hoje().iso(false));
    let r = async {
        salvar_tudo().await?;
        api_zip("copia", json!({ "nome": nome }), &nome).await
    }.await;
    busy("", 0.0);
    diz_exportado(r)
}

/* ---- excluir tudo ---- */
fn excluir_tudo() {
    editor::gravar_ja();
    let n = todas().len();
    let campo = el("input").a("autocomplete", "off").a("spellcheck", "false").a("aria-label", "Digite EXCLUIR para confirmar").a("placeholder", "EXCLUIR");
    let certo = com!(campo; move || valor(&campo).trim().to_uppercase() == "EXCLUIR");
    let qual = if n == 1 { "1 página será apagada".into() } else { format!("{} páginas serão apagadas", milhar(n)) };
    let corpo_ = el("div.exc")
        .c(el("p").c(el("b").c(format!("{qual} para sempre."))).c(" Também serão apagados os anexos, o histórico, a lixeira, os relatórios e as cópias dos .zip importados que ficam em:"))
        .c(el("p").c(el("code").c(pasta())))
        .c(el("p").c("Não dá para desfazer. O arquivo que você baixou do Notion, guardado em outra pasta, não é alterado."))
        .c(el("p").c(bt("btn", ico("exp"), |_| spawn(copia_completa())).c("Baixar uma cópia completa antes")))
        .c(el("label").c("Para confirmar, digite EXCLUIR").c(&campo));
    let d = janela("Excluir todo o caderno?", corpo_, vec![bot("Cancelar"), bot("Excluir tudo").perigo().f(com!(certo; move || com!(certo; async move {
        if !certo() {
            return false;
        }
        busy("Excluindo…", 0.5);
        ENCERRADO.set(true);
        while enviando() {
            espera(40).await
        }
        let r = api::<Value>("DELETE", "tudo", Corpo::Json(json!({ "confirma": "EXCLUIR" }).to_string())).await;
        busy("", 0.0);
        ENCERRADO.set(false);
        match r {
            Ok(v) => {
                publica_exclusao();
                esquece_tudo();
                editor::fecha();
                ATUAL.set(None);
                ABERTOS.with_borrow_mut(|a| a.clear());
                guarda::poe("abertos", &Vec::<String>::new());
                let _ = jan().history().unwrap().replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some("/"));
                estado();
                rota();
                toast(if v["completo"] == true { "O caderno foi excluído." } else { "O caderno foi excluído, mas alguns arquivos ainda estão sendo removidos. Eles saem na próxima abertura." });
                true
            }
            Err(e) => {
                spawn(descarregar());
                toast(&format!("Nada foi excluído. {}", e.msg));
                false
            }
        }
    })))], false);
    let ok = d.q(".jb .perigo").unwrap().p("disabled", true);
    ouvir(&campo, "input", com!(ok, certo; move |_: Event| { ok.clone().p("disabled", !certo()); }));
    ouvir(&campo, "keydown", move |e: KeyboardEvent| if e.key() == "Enter" {
        e.prevent_default();
        if certo() { ok.click() }
    });
    let _ = campo.focus();
}

/* ---- eventos ---- */
fn liga() {
    for (i, ic, t, k) in [("find", "find", "Buscar", "Ctrl K"), ("fnova", "plus", "Nova página", ""), ("fimp", "imp", "Importar do Notion", ""), ("flix", "lixo", "Lixeira", ""), ("fexp", "exp", "Exportar", ""), ("frel", "rel", "Relatório de importação", ""), ("fdel", "lixo", "Excluir caderno", "")] {
        id(i).svg(ic).c(t).c((!k.is_empty()).then(|| el("kbd").c(k)));
    }
    for (i, k) in [("hide", "x"), ("show", "menu"), ("fav", "star"), ("mais", "mais")] {
        id(i).svg(k);
    }
    for i in ["hide", "show"] {
        id(i).clique(|_| {
            let f = id("app").class_list().toggle("closed").unwrap_or(false);
            guarda::poe("fechada", &f)
        });
    }
    id("app").cl("closed", guarda::le("fechada").unwrap_or(false) || estreita());
    id("find").clique(|_| abrir_busca());
    id("fnova").clique(|_| nova_pagina(None));
    id("flix").clique(|_| ver_lixeira());
    id("fdel").clique(|_| excluir_tudo());
    id("fav").clique(|_| if let Some(a) = atual() { favoritar(&a.id) });
    id("mais").clique(|e| if let Some(a) = atual() { menu_pagina(&deste(&e), &a.id) });
    id("fimp").clique(|e| {
        menu(&deste(&e), vec![it("Arquivo .zip", "imp", || escolher_importacao(false)).dica("Do Notion ou uma cópia do Caderno"), it("Pasta descompactada", "folder", || escolher_importacao(true))]);
    });
    id("fexp").clique(|e| {
        menu(&deste(&e), vec![it("Cópia completa", "exp", || spawn(copia_completa())).dica("Tudo, para restaurar no Caderno"), it("Markdown e CSV", "page", || spawn(exportar_md(filhos("")))).dica("Para abrir em outros apps")]);
    });
    id("frel").clique(|e| {
        let l = relatorios();
        if l.len() < 2 {
            return relatorio(l.first());
        }
        menu(&deste(&e), l.into_iter().map(|r| {
            let q = quando(r.quando);
            it(if r.nome.is_empty() { "Notion".into() } else { r.nome.clone() }, "", com!(r; move || relatorio(Some(&r)))).dica(format!("{:02}/{:02}/{}, {:02}:{:02}", q.dia, q.mes, q.ano, q.hora, q.min))
        }).collect());
    });
    for i in ["zip", "dir"] {
        ouvir(&id(i), "change", |e: Event| {
            let c: HtmlInputElement = deste(&e).unchecked_into();
            let l: Vec<(String, File)> = arquivos(c.files()).into_iter().map(|f| {
                let r = prop(&f, "webkitRelativePath").as_string().filter(|r| !r.is_empty());
                (r.unwrap_or_else(|| f.name()), f)
            }).collect();
            c.set_value("");
            if !l.is_empty() { importar(l) }
        })
    }
    ouvir(&id("q"), "input", |_: Event| buscar());
    ouvir(&id("q"), "keydown", |e: KeyboardEvent| {
        let a = id("hits").qa("a");
        match e.key().as_str() {
            k @ ("ArrowUp" | "ArrowDown") => {
                e.prevent_default();
                if let Some(x) = a.get(SEL.get()) { x.cl("on", false) }
                let n = (SEL.get() as i32 + if k == "ArrowDown" { 1 } else { -1 }).clamp(0, (a.len() as i32 - 1).max(0)) as usize;
                SEL.set(n);
                if let Some(x) = a.get(n) {
                    x.cl("on", true);
                    ver(x, ScrollLogicalPosition::Nearest)
                }
            }
            "Enter" => {
                e.prevent_default();
                if let Some(x) = a.get(SEL.get()) { x.click() }
            }
            _ => {}
        }
    });
    id("pal").clique(|e| if alvo(&e).is_some_and(|a| igual(&a, &id("pal"))) { fecha_janela(&id("pal")) });
    ouvir(&jan(), "keydown", |e: KeyboardEvent| if (e.ctrl_key() || e.meta_key()) && !e.shift_key() {
        match e.key().to_lowercase().as_str() {
            "k" | "p" if !e.default_prevented() => {
                e.prevent_default();
                abrir_busca()
            }
            "s" => {
                e.prevent_default();
                editor::gravar_ja();
                spawn(descarregar())
            }
            _ => {}
        }
    });
    ouvir(&jan(), "hashchange", |_: Event| rota());
    ouvir(&jan(), "dragover", |e: DragEvent| if e.data_transfer().is_some_and(|d| d.types().includes(&"Files".into(), 0)) {
        e.prevent_default();
        corpo().cl("over", true)
    });
    ouvir(&jan(), "dragleave", |e: DragEvent| if e.related_target().is_none() { corpo().cl("over", false) });
    ouvir(&jan(), "drop", |e: DragEvent| {
        corpo().cl("over", false);
        if editor::soltar_bloco(&e) {
            return;
        }
        let fs = arquivos(e.data_transfer().and_then(|d| d.files()));
        if fs.is_empty() {
            return;
        }
        e.prevent_default();
        let tem = |f: &File, l: &[&str]| l.contains(&ext(&f.name()).as_str());
        if editor::aberto() && !fs.iter().any(|f| tem(f, &["zip"])) {
            return editor::solta_arquivos(&e, fs);
        }
        let z: Vec<(String, File)> = fs.into_iter().filter(|f| tem(f, &["zip", "md", "csv", "html"])).map(|f| (f.name(), f)).collect();
        if z.is_empty() {
            return toast("Para importar, solte o .zip exportado do Notion.");
        }
        spawn(async move {
            if !editor::aberto() || confirmar("Importar este arquivo?", &format!("“{}” será importado como novas páginas.", z[0].0), "Importar", false).await { importar(z) }
        })
    });
    ouvir_paginas(|m| {
        arvore();
        migalhas();
        if let Some(a) = atual().filter(|a| m.contains(&a.id)) {
            if let Some(h) = todos("h1.t").first() {
                let digitando = doc().active_element().is_some_and(|x| igual(&x, h));
                if !digitando && h.t() != a.title { h.set_text_content(Some(&a.title)) }
            }
        }
        editor::atualiza_links(m);
        true
    });
    // A janela própria chama isto antes de fechar, para nada ficar sem salvar.
    let f = cb(|_: wasm_bindgen::JsValue| spawn(async {
        let r = salvar_tudo().await;
        if r.is_ok() || confirmar("Fechar sem salvar?", "Há mudanças que ainda não foram salvas.", "Fechar assim mesmo", true).await {
            ENCERRADO.set(true);
            let _ = api::<Value>("POST", "fechar", Corpo::Nada).await;
        }
    }));
    let _ = js_sys::Reflect::set(&jan(), &"cadernoFechar".into(), &f);
}
pub fn iniciar() {
    liga_menus();
    liga_celulas();
    liga_salvamento();
    editor::liga();
    liga();
    spawn(async {
        match api::<Tudo>("GET", "tudo", Corpo::Nada).await {
            Ok(t) => {
                let ruins = t.ilegiveis.clone();
                carrega(t);
                id("app").set_hidden(false);
                estado();
                rota();
                if !ruins.is_empty() { toast(&format!("{} em {}/paginas: {}", quantos(ruins.len(), "página não pôde ser lida", "páginas não puderam ser lidas"), pasta(), ruins.iter().take(3).cloned().collect::<Vec<_>>().join(", "))) }
            }
            Err(e) => {
                let f = id("fatal");
                f.set_hidden(false);
                f.set_text_content(Some(&format!("Não consegui abrir suas notas. {}", e.msg)))
            }
        }
    })
}
