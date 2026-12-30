//! Compara a exportação em Markdown e o texto da busca com gabaritos: confere pasta_de_dados
use nucleo::{exporta::*, modelo::Pagina, valor::texto_de};
use std::{collections::BTreeMap, rc::Rc};
struct C(BTreeMap<String, Rc<Pagina>>);
impl Caderno for C {
    fn pagina(&self, id: &str) -> Option<Rc<Pagina>> {
        self.0.get(id).cloned()
    }
    fn filhos(&self, id: &str) -> Vec<Rc<Pagina>> {
        let mut v: Vec<_> = self.0.values().filter(|p| p.trash.is_none() && match &p.parent { Some(m) if self.0.contains_key(m) => m == id, _ => id.is_empty() }).cloned().collect();
        v.sort_by(|a, b| a.ord.total_cmp(&b.ord).then_with(|| nucleo::texto::compara(a.nome(), b.nome())));
        v
    }
}
fn main() {
    let d = std::env::args().nth(1).unwrap();
    let c = C(std::fs::read_dir(format!("{d}/paginas")).unwrap().map(|f| { let p: Pagina = serde_json::from_slice(&std::fs::read(f.unwrap().path()).unwrap()).unwrap(); (p.id.clone(), Rc::new(p)) }).collect());
    let ler = |n: &str| -> serde_json::Value { serde_json::from_slice(&std::fs::read(format!("{d}/arquivos/{n}")).unwrap()).unwrap() };
    let t = std::time::Instant::now();
    let s = exportar(&c, &c.filhos(""));
    println!("exportado em {:.0?}: {} textos, {} anexos", t.elapsed(), s.textos.len(), s.anexos.len());
    let g = ler("gabaritomd.json");
    for (k, l) in [("textos", &s.textos), ("anexos", &s.anexos)] {
        let o = g[k].as_object().unwrap();
        let mut dif = 0;
        for (n, v) in l {
            if o.get(n).and_then(|x| x.as_str()) != Some(v) {
                dif += 1;
                if dif <= 6 {
                    let e = o.get(n).and_then(|x| x.as_str()).unwrap_or("(não existe)");
                    let i = v.bytes().zip(e.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(40);
                    println!("{k} {n}\n   novo  {:?}\n   velho {:?}", String::from_utf8_lossy(&v.as_bytes()[i.min(v.len())..(i + 160).min(v.len())]), String::from_utf8_lossy(&e.as_bytes()[i.min(e.len())..(i + 160).min(e.len())]));
                }
            }
        }
        println!("{k}: {} no gabarito, {} aqui, {dif} diferentes", o.len(), l.len());
    }
    let g = ler("gabaritotexto.json");
    let nome = |i: &str| c.pagina(i).map_or("Sem título".into(), |p| p.nome().to_string());
    let mut dif = 0;
    for p in c.0.values() {
        let m = p.parent.as_ref().and_then(|m| c.pagina(m));
        let t = texto_de(p, m.as_ref().and_then(|m| m.db.as_ref()), &nome);
        if t.trim() != g[&p.id].as_str().unwrap_or("?").trim() {
            dif += 1;
            if dif < 5 { println!("texto {}\n  {:.300}\n  {:.300}", p.id, t, g[&p.id].as_str().unwrap_or("?")) }
        }
    }
    println!("texto da busca: {} páginas, {dif} diferentes", c.0.len());
}
