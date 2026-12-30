//! Mede e mostra uma importação: cargo run --release --example importa -- arquivo.zip [saida.json]
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = Instant::now();
    let b = std::fs::read(&a[1]).unwrap();
    let l = t.elapsed();
    let r = nucleo::importa::importar(vec![nucleo::zipe::Arquivo::novo("x.zip", b)], 0.0, &|_| false, &|_, _| {}).unwrap();
    let c = t.elapsed();
    println!("{} leitura {l:.1?} total {c:.1?} | {} {} {} {} avisos {} soltos {}", a[1].rsplit('/').next().unwrap(), r.relatorio.paginas, r.relatorio.bancos, r.relatorio.linhas, r.relatorio.arquivos, r.relatorio.avisos.len(), r.relatorio.soltos.len());
    if let Some(s) = a.get(2) {
        std::fs::write(s, serde_json::to_vec(&serde_json::json!({ "paginas": r.paginas, "relatorio": r.relatorio, "anexos": r.anexos.iter().map(|x| &x.0).collect::<Vec<_>>() })).unwrap()).unwrap();
    }
}
