//! Valores das células dos bancos de dados: texto, conversão entre tipos, ordem e filtros.
use crate::{
    data::{Momento, legivel, ler_data, ler_num},
    dom::decodifica_ent,
    modelo::*,
    texto::*,
};
use regex::Regex;
use serde_json::{Value, json};
use std::{cmp::Ordering, sync::LazyLock};

/// Descobre o nome atual de uma página pelo identificador.
pub type Nome<'a> = &'a dyn Fn(&str) -> String;

pub fn texto_cru(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}
pub fn nome_rel(x: &Value, nome: Nome) -> String {
    match x["p"].as_str() {
        Some(p) if !p.is_empty() => nome(p),
        _ => [&x["t"], &x["u"]].iter().filter_map(|v| v.as_str()).find(|s| !s.is_empty()).unwrap_or("").into(),
    }
}
fn lista(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], |a| a)
}
pub fn val_txt(c: &Coluna, v: &Value, nome: Nome) -> String {
    if v.is_null() || *v == "" {
        return String::new();
    }
    match c.tipo.as_str() {
        "check" => if *v == true { "Sim" } else { "Não" }.into(),
        "multi" => lista(v).iter().map(texto_cru).collect::<Vec<_>>().join(", "),
        "date" => match v["a"].as_str() {
            Some(a) => match v["b"].as_str() {
                Some(b) => format!("{} → {}", legivel(a), legivel(b)),
                None => legivel(a),
            },
            None => texto_cru(&v["raw"]),
        },
        "rel" | "file" => lista(v).iter().map(|x| nome_rel(x, nome)).collect::<Vec<_>>().join(", "),
        _ => sem_link(&texto_cru(v)).into_owned(),
    }
}
pub fn vazia(c: &Coluna, v: &Value) -> bool {
    if c.tipo == "check" { *v != true } else { v.is_null() || *v == "" || v.as_array().is_some_and(|a| a.is_empty()) }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Chave {
    Nada,
    Num(f64),
    Txt(String),
}
pub fn val_ord(c: &Coluna, v: &Value, nome: Nome) -> Chave {
    if vazia(c, v) {
        return Chave::Nada;
    }
    let n = |x: Option<f64>| x.map_or(Chave::Nada, Chave::Num);
    match c.tipo.as_str() {
        "date" => n(v["a"].as_str().and_then(Momento::ler).map(|m| m.minutos() as f64)),
        "num" => n(ler_num(&texto_cru(v))),
        "select" => Chave::Num(c.opcoes().iter().position(|o| *v == *o.v).map_or(-1.0, |i| i as f64)),
        "check" => Chave::Num(1.0),
        _ => Chave::Txt(val_txt(c, v, nome)),
    }
}
/// Compara duas chaves no sentido pedido. Itens sem valor ficam sempre no fim.
pub fn ordena(a: &Chave, b: &Chave, sentido: f64) -> Ordering {
    let o = match (a, b) {
        (Chave::Nada, Chave::Nada) => return Ordering::Equal,
        (Chave::Nada, _) => return Ordering::Greater,
        (_, Chave::Nada) => return Ordering::Less,
        (Chave::Num(x), Chave::Num(y)) => x.total_cmp(y),
        (Chave::Txt(x), Chave::Txt(y)) => compara(x, y),
        (Chave::Num(_), _) => Ordering::Less,
        _ => Ordering::Greater,
    };
    if sentido < 0.0 { o.reverse() } else { o }
}
/// Garante que a opção exista na coluna.
pub fn garantir(c: &mut Coluna, v: &str) {
    let o = c.opts.get_or_insert_default();
    if !v.is_empty() && !o.iter().any(|x| x.v == v) { o.push(Opcao { v: v.into(), c: cor_auto(v).into() }) }
}
static RE_SIM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(yes|sim|true|1|x)$").unwrap());
/// O mesmo valor em outro tipo de coluna, ou `None` se ele não couber.
pub fn converter(c: &Coluna, tipo: &str, v: &Value, nome: Nome) -> Option<Value> {
    let t = val_txt(c, v, nome);
    if t.is_empty() || c.tipo == "check" && *v != true {
        return None;
    }
    let ligada = c.tipo == "rel" || c.tipo == "file";
    match tipo {
        "check" => RE_SIM.is_match(&t).then_some(json!(true)),
        "num" => ler_num(&t).map(|_| json!(t)),
        "select" => Some(if c.tipo == "multi" { v[0].clone() } else { json!(t) }),
        "multi" => Some(if c.tipo == "select" { json!([v]) } else { json!(t.split(',').map(str::trim_start).filter(|x| !x.is_empty()).collect::<Vec<_>>()) }),
        "date" => ler_data(&t).map(|p| match p.b {
            Some(b) => json!({ "a": p.a, "b": b }),
            None => json!({ "a": p.a }),
        }),
        "rel" | "file" => Some(if ligada { v.clone() } else { json!([{ "t": t }]) }),
        "url" => Some(if ligada {
            v[0]["u"].as_str().map_or(json!(t), |u| json!(u))
        } else if c.tipo == "text" {
            RE_LINK.captures(&texto_cru(v)).map_or(json!(t), |m| json!(&m[2]))
        } else {
            json!(t)
        }),
        "text" if c.tipo == "text" => Some(v.clone()),
        _ => Some(json!(t)),
    }
}

pub const OPS: [(&str, &str); 10] = [
    ("tem", "contém"), ("ntem", "não contém"), ("e", "é"), ("ne", "não é"), ("vazio", "está vazio"), ("cheio", "não está vazio"),
    ("maior", "maior que"), ("menor", "menor que"), ("antes", "antes de"), ("depois", "depois de"),
];
pub fn ops_de(tipo: &str) -> &'static [&'static str] {
    match tipo {
        "num" => &["e", "maior", "menor", "vazio", "cheio"],
        "date" => &["e", "antes", "depois", "vazio", "cheio"],
        "check" => &["e"],
        "multi" => &["tem", "ntem", "vazio", "cheio"],
        "select" => &["e", "ne", "vazio", "cheio"],
        _ => &["tem", "ntem", "e", "vazio", "cheio"],
    }
}
/// O item passa pelo filtro? A coluna "t" é o título.
pub fn passa(p: &Pagina, f: &Filtro, db: &Banco, nome: Nome) -> bool {
    let titulo = Coluna { tipo: "text".into(), ..Default::default() };
    let t = json!(p.title);
    let (c, v) = match db.cols.iter().find(|x| x.id == f.c) {
        Some(c) => (c, p.prop(&c.id)),
        None if f.c == "t" => (&titulo, &t),
        None => return true,
    };
    match f.op.as_str() {
        "vazio" => return vazia(c, v),
        "cheio" => return !vazia(c, v),
        _ => {}
    }
    let fv = texto_cru(&f.v);
    if c.tipo == "check" {
        return (*v == true) == (fv != "nao");
    }
    if fv.is_empty() {
        return true;
    }
    match c.tipo.as_str() {
        "date" => {
            let dia = |x: &str| x.split('T').next().unwrap_or("").to_string();
            let Some(a) = v["a"].as_str().map(dia) else { return false };
            match f.op.as_str() {
                "e" => a <= fv && v["b"].as_str().map_or(a.clone(), dia) >= fv,
                "antes" => a < fv,
                _ => a > fv,
            }
        }
        "num" => match (ler_num(&texto_cru(v)), ler_num(&fv)) {
            (Some(a), Some(b)) => match f.op.as_str() {
                "e" => a == b,
                "maior" => a > b,
                _ => a < b,
            },
            _ => false,
        },
        "multi" => lista(v).iter().any(|x| *x == *fv) == (f.op == "tem"),
        _ => {
            let (t, q) = (fold(&val_txt(c, v, nome)), fold(&fv));
            match f.op.as_str() {
                "tem" => t.contains(&q),
                "ntem" => !t.contains(&q),
                "e" => t == q,
                "ne" => t != q,
                _ => true,
            }
        }
    }
}
static RE_DADOS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"data-(?:t|d|n)="([^"]*)"[^>]*>"#).unwrap());
static RE_TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
/// Texto de uma página para a busca, com o conteúdo das propriedades.
pub fn texto_de(p: &Pagina, db: Option<&Banco>, nome: Nome) -> String {
    let h = RE_DADOS.replace_all(&p.html, ">$1 ");
    let mut t = decodifica_ent(&RE_TAGS.replace_all(&h, " "));
    for c in db.map_or(&[][..], |d| &d.cols) {
        t.push(' ');
        t.push_str(&val_txt(c, p.prop(&c.id), nome));
    }
    nfc(&um_espaco(&t)).into_owned()
}
static RE_FIG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<figure[^>]*class="img[^>]*data-(f|u)="([^"]+)""#).unwrap());
/// Imagem que representa um item na galeria: capa, anexo ou primeira imagem do texto.
pub fn capa_de(p: &Pagina) -> Option<Figura> {
    if p.cover.is_some() {
        return p.cover.clone();
    }
    let anexo = p.props.iter().flat_map(|m| m.values()).flat_map(lista).filter_map(|x| x["f"].as_str()).find(|f| tipo_de(f) == "image");
    if let Some(f) = anexo {
        return Some(Figura { f: Some(f.into()), ..Default::default() });
    }
    let m = RE_FIG.captures(&p.html)?;
    let v = decodifica_ent(&m[2]);
    Some(if &m[1] == "f" { Figura { f: Some(v), ..Default::default() } } else { Figura { u: Some(v), ..Default::default() } })
}

#[cfg(test)]
mod testes {
    use super::*;
    fn col(t: &str) -> Coluna {
        Coluna { id: "c".into(), name: "C".into(), tipo: t.into(), opts: None }
    }
    fn conv(de: &str, para: &str, v: Value) -> Option<Value> {
        converter(&col(de), para, &v, &|_| "Página".into())
    }
    #[test]
    fn tipos() {
        assert_eq!(conv("text", "check", json!("sim")), Some(json!(true)));
        assert_eq!(conv("text", "check", json!("talvez")), None);
        assert_eq!(conv("text", "num", json!("R$ 3,50")), Some(json!("R$ 3,50")));
        assert_eq!(conv("text", "multi", json!("a, b,c")), Some(json!(["a", "b", "c"])));
        assert_eq!(conv("text", "date", json!("4 de março de 2024")), Some(json!({ "a": "2024-03-04" })));
        assert_eq!(conv("text", "url", json!("veja [x](https://a.b)")), Some(json!("https://a.b")));
        assert_eq!(conv("rel", "text", json!([{ "p": "abc" }])), Some(json!("Página")));
        assert_eq!(conv("date", "text", json!({ "a": "2024-03-04" })), Some(json!("4 de mar. de 2024")));
        assert_eq!(conv("check", "text", json!(true)), Some(json!("Sim")));
    }
    #[test]
    fn filtros() {
        let db = Banco { cols: vec![Coluna { id: "n".into(), ..col("num") }, Coluna { id: "d".into(), ..col("date") }, Coluna { id: "m".into(), ..col("multi") }, Coluna { id: "k".into(), ..col("check") }], ..Default::default() };
        let p = Pagina { title: "Água".into(), props: json!({ "n": "10", "d": { "a": "2024-03-04T10:00", "b": "2024-03-06" }, "m": ["x", "y"] }).as_object().cloned(), ..Default::default() };
        let t = |c: &str, op: &str, v: &str| passa(&p, &Filtro { c: c.into(), op: op.into(), v: json!(v) }, &db, &|_| String::new());
        assert!(t("t", "tem", "agua") && !t("t", "e", "agu") && t("t", "ntem", "fogo"));
        assert!(t("n", "maior", "9") && !t("n", "menor", "9") && t("n", "e", "10,0"));
        assert!(t("d", "e", "2024-03-05") && t("d", "antes", "2024-03-05") && !t("d", "depois", "2024-03-04"));
        assert!(t("m", "tem", "x") && t("m", "ntem", "z") && !t("m", "vazio", ""));
        assert!(t("k", "e", "nao") && !t("k", "e", "sim"));
        assert!(t("sumiu", "e", "1") && t("n", "e", ""));
    }
}
