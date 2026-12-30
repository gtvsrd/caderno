//! Servidor local: entrega a tela e guarda as notas. Só atende este computador.
use crate::dados::{Dados, Entrada, Erro, Res, arq_valido};
use nucleo::texto::{abre_fora, decodifica, e_legivel, ext, id_valido, mime, novo_id};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{Cursor, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const CSP: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' https: data: blob:; \
    media-src 'self' https: blob:; connect-src 'self'; frame-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'self'";
const TELA: &[(&str, &[u8])] = &[
    ("index.html", include_bytes!("../recursos/index.html")),
    ("estilo.css", include_bytes!("../recursos/estilo.css")),
    ("editor.css", include_bytes!("../recursos/editor.css")),
    ("icone.svg", include_bytes!("../recursos/icone.svg")),
    ("formulas.woff2", include_bytes!("../recursos/formulas.woff2")),
    ("inicio.js", include_bytes!("../recursos/inicio.js")),
    ("tela.js", include_bytes!(concat!(env!("OUT_DIR"), "/tela/tela.js"))),
    ("tela_bg.wasm", include_bytes!(concat!(env!("OUT_DIR"), "/tela/tela_bg.wasm"))),
];

/// O que só a janela própria sabe fazer. No navegador, nada disto existe.
pub trait Janela: Send + Sync {
    /// Pergunta ao usuário qual arquivo ou pasta importar.
    fn escolher(&self, pasta: bool) -> Option<Vec<PathBuf>>;
    /// Pergunta onde salvar.
    fn salvar_como(&self, nome: &str) -> Option<PathBuf>;
    /// Abre um arquivo no programa padrão do sistema.
    fn abrir(&self, p: &Path);
    fn focar(&self);
    fn fechar(&self);
}
pub struct App {
    pub dados: Dados,
    pub porta: u16,
    pub janela: Option<Box<dyn Janela>>,
}
type Saida = Response<Box<dyn Read + Send>>;

fn h(k: &str, v: &str) -> Header {
    Header::from_bytes(k, v).expect("cabeçalho")
}
fn resposta(status: u16, tipo: &str, corpo: Box<dyn Read + Send>, n: usize, extra: &[(&str, &str)]) -> Saida {
    let mut c = vec![("Content-Type", tipo), ("X-Content-Type-Options", "nosniff"), ("Referrer-Policy", "no-referrer"), ("Cross-Origin-Resource-Policy", "same-origin")];
    for p in [("Cache-Control", "no-cache"), ("Content-Security-Policy", CSP)] {
        if !extra.iter().any(|e| e.0 == p.0) { c.push(p) }
    }
    c.extend(extra);
    Response::new(StatusCode(status), c.into_iter().map(|(k, v)| h(k, v)).collect(), corpo, Some(n), None).with_chunked_threshold(usize::MAX)
}
fn bytes(status: u16, tipo: &str, b: Vec<u8>) -> Saida {
    let n = b.len();
    resposta(status, tipo, Box::new(Cursor::new(b)), n, &[])
}
fn json_(v: &Value) -> Res<Saida> {
    Ok(bytes(200, "application/json; charset=utf-8", serde_json::to_vec(v)?))
}
fn cab<'a>(r: &'a Request, k: &'static str) -> Option<&'a str> {
    r.headers().iter().find(|h| h.field.equiv(k)).map(|h| h.value.as_str())
}
fn arquivo(r: &Request, p: &Path, tipo: &str, extra: &[(&str, &str)]) -> Res<Saida> {
    let mut f = File::open(p)?;
    let total = f.metadata()?.len();
    let faixa = cab(r, "Range").and_then(|v| v.strip_prefix("bytes=")?.split_once('-')).filter(|(a, b)| total > 0 && !(a.is_empty() && b.is_empty()) && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()));
    let mut e = vec![("Accept-Ranges", "bytes")];
    e.extend(extra);
    let Some((a, b)) = faixa else { return Ok(resposta(200, tipo, Box::new(f), total as usize, &e)) };
    let (ini, fim) = match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(a), Ok(b)) => (a, b.min(total - 1)),
        (Ok(a), _) => (a, total - 1),
        (_, Ok(b)) => (total.saturating_sub(b), total - 1),
        _ => return Err(Erro::novo(416, "Intervalo inválido")),
    };
    if ini > fim {
        return Err(Erro::novo(416, "Intervalo inválido"));
    }
    f.seek(SeekFrom::Start(ini))?;
    let n = fim - ini + 1;
    let cr = format!("bytes {ini}-{fim}/{total}");
    e.push(("Content-Range", &cr));
    Ok(resposta(206, tipo, Box::new(f.take(n)), n as usize, &e))
}
fn corpo(r: &mut Request) -> Res<Value> {
    let mut b = vec![];
    r.as_reader().read_to_end(&mut b)?;
    Ok(serde_json::from_slice(&b)?)
}
/// Arquivo temporário apagado assim que a resposta termina de ser enviada.
fn passageiro() -> PathBuf {
    std::env::temp_dir().join(format!("caderno-{}.zip", novo_id()))
}

impl App {
    fn tratar(&self, r: &mut Request) -> Res<Saida> {
        let host = cab(r, "Host").unwrap_or("").to_string();
        if host != format!("127.0.0.1:{}", self.porta) && host != format!("localhost:{}", self.porta) {
            return Err(Erro::novo(403, "Endereço não permitido"));
        }
        let url = r.url().to_string();
        let (cam, busca) = url.split_once('?').unwrap_or((&url, ""));
        let cam = decodifica(cam);
        if let Some(p) = cam.strip_prefix("/api/") {
            // Outros sites não conseguem enviar este cabeçalho sem autorização.
            if cab(r, "X-Caderno") != Some("1") || cab(r, "Origin").is_some_and(|o| o != format!("http://{host}")) {
                return Err(Erro::novo(403, "Pedido não permitido"));
            }
            let p: Vec<&str> = p.split('/').collect();
            let q = |k: &str| busca.split('&').find_map(|x| x.split_once('=').filter(|x| x.0 == k)).map(|x| decodifica(x.1).to_string());
            return self.api(r, &p, &q);
        }
        if *r.method() != Method::Get {
            return Err(Erro::novo(405, "Método não permitido"));
        }
        if let Some(n) = cam.strip_prefix("/arquivo/") {
            let p = self.dados.arquivo(n);
            if !arq_valido(n) || !p.is_file() {
                return Err(Erro::novo(404, "Arquivo não encontrado"));
            }
            let mut t = mime(&ext(n));
            // Páginas e códigos são entregues como texto puro, para nunca serem executados.
            if t.is_empty() { t = if e_legivel(&ext(n)) { "text/plain; charset=utf-8" } else { "application/octet-stream" } }
            let csp = if t == "application/pdf" { "frame-ancestors 'self'" } else { "sandbox; default-src 'none'; style-src 'unsafe-inline'" };
            return arquivo(r, &p, t, &[("Cache-Control", "private, max-age=31536000, immutable"), ("Content-Security-Policy", csp)]);
        }
        let n = cam.trim_start_matches('/');
        let n = if n.is_empty() { "index.html" } else { n };
        let Some((_, b)) = TELA.iter().find(|t| t.0 == n) else { return Err(Erro::novo(404, "Não encontrado")) };
        let t = match ext(n).as_str() {
            "html" => "text/html; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "js" => "text/javascript; charset=utf-8",
            "wasm" => "application/wasm",
            "woff2" => "font/woff2",
            _ => "image/svg+xml",
        };
        Ok(resposta(200, t, Box::new(*b), b.len(), &[]))
    }
    fn janela(&self) -> Res<&dyn Janela> {
        self.janela.as_deref().ok_or_else(|| Erro::novo(404, "Não encontrado"))
    }
    /// Entrega um .zip recém-criado: pelo navegador, como download; na janela própria, no lugar que o usuário escolher.
    fn entregar(&self, r: &Request, nome: &str, faz: impl FnOnce(&Path) -> Res<()>) -> Res<Saida> {
        if let Some(j) = &self.janela {
            let Some(p) = j.salvar_como(nome) else { return json_(&json!({ "salvo": null })) };
            faz(&p)?;
            return json_(&json!({ "salvo": p }));
        }
        let p = passageiro();
        let s = faz(&p).and_then(|_| arquivo(r, &p, "application/zip", &[]));
        let _ = std::fs::remove_file(&p); // quem já abriu continua lendo até o fim
        s
    }
    fn api(&self, r: &mut Request, p: &[&str], q: &dyn Fn(&str) -> Option<String>) -> Res<Saida> {
        let (d, m) = (&self.dados, r.method().clone());
        let ok = || json_(&json!({ "ok": true }));
        let tamanho = r.body_length().unwrap_or(0) as u64;
        let ord = || q("ord").and_then(|o| o.parse().ok()).unwrap_or(0.0);
        match (p, m) {
            (["tudo"], Method::Get) => Ok(bytes(200, "application/json; charset=utf-8", d.tudo(self.janela.is_some())?)),
            (["tudo"], Method::Delete) => {
                if corpo(r)?["confirma"] != "EXCLUIR" {
                    return Err(Erro::novo(400, "Exclusão não confirmada"));
                }
                json_(&json!({ "ok": true, "completo": d.excluir_tudo()? }))
            }
            (["pagina", id], Method::Put) if id_valido(id) => {
                let pg = corpo(r)?;
                if pg["id"] != *id {
                    return Err(Erro::novo(400, "Página inválida"));
                }
                json_(&json!({ "rev": d.salvar(pg, false)? }))
            }
            (["pagina", id], Method::Delete) if id_valido(id) => {
                d.apagar(id)?;
                ok()
            }
            (["arquivo", n], Method::Put) if arq_valido(n) => {
                d.por_arquivo(n, r.as_reader(), tamanho)?;
                ok()
            }
            (["historico", id], Method::Get) if id_valido(id) => json_(&json!(d.historico(id))),
            (["historico", id, t], Method::Get) if id_valido(id) && t.parse::<u64>().is_ok() => Ok(bytes(200, "application/json; charset=utf-8", d.versao(id, t.parse().unwrap())?)),
            (["progresso"], Method::Get) => {
                let p = d.progresso.lock().unwrap().clone();
                json_(&json!({ "t": p.0, "p": p.1 }))
            }
            (["importar"], Method::Post) => {
                let t = d.receber("originais", r.as_reader(), tamanho)?;
                json_(&d.importar(match q("nome") { Some(n) => Entrada::Enviado(t, n), None => Entrada::Pacote(t) }, ord())?)
            }
            (["escolher", tipo @ ("zip" | "pasta")], Method::Post) => match self.janela()?.escolher(*tipo == "pasta") {
                Some(l) => json_(&d.importar(Entrada::Local(l), ord())?),
                None => json_(&json!({ "nada": true })),
            },
            (["restaurar"], Method::Post) => {
                let c = corpo(r)?;
                json_(&d.restaurar(c["copia"].as_str().unwrap_or(""), c["confirma"] == true)?)
            }
            (["copia"], Method::Post) => {
                let n = corpo(r)?["nome"].as_str().unwrap_or("caderno.zip").to_string();
                self.entregar(r, &n, |p| d.copia(p))
            }
            (["zip"], Method::Post) => {
                let c = corpo(r)?;
                let par = |k: &str| c[k].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect::<Vec<_>>();
                let anexos = par("anexos").into_iter().filter(|x| arq_valido(&x.1)).map(|(k, v)| (k, d.arquivo(&v))).filter(|x| x.1.is_file()).collect();
                self.entregar(r, c["nome"].as_str().unwrap_or("Caderno.zip"), |p| d.zipar(p, anexos, &par("textos")))
            }
            (["salvar", n], Method::Post) if arq_valido(n) => {
                let nome = corpo(r)?["nome"].as_str().unwrap_or(n).to_string();
                let p = self.janela()?.salvar_como(&nome);
                if let Some(p) = &p { std::fs::copy(d.arquivo(n), p)?; }
                json_(&json!({ "salvo": p }))
            }
            (["abrir", n], Method::Post) if arq_valido(n) && abre_fora(n) => {
                let p = d.arquivo(n);
                if !p.is_file() {
                    return Err(Erro::novo(404, "Arquivo não encontrado"));
                }
                self.janela()?.abrir(&p);
                ok()
            }
            (["focar"], Method::Post) => {
                self.janela()?.focar();
                ok()
            }
            (["fechar"], Method::Post) => {
                self.janela()?.fechar();
                ok()
            }
            _ => Err(Erro::novo(404, "Não encontrado")),
        }
    }
}
pub fn atender(app: Arc<App>, srv: Arc<Server>) {
    for _ in 0..12 {
        let (app, srv) = (app.clone(), srv.clone());
        std::thread::spawn(move || {
            while let Ok(mut r) = srv.recv() {
                let feito = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| app.tratar(&mut r)));
                let s = match feito {
                    Ok(Ok(s)) => s,
                    Ok(Err(e)) => {
                        if e.0 >= 500 { eprintln!("Erro: {}", e.texto()) }
                        bytes(e.0, "application/json; charset=utf-8", e.1.to_string().into_bytes())
                    }
                    Err(_) => bytes(500, "application/json; charset=utf-8", json!({ "erro": "Falha inesperada" }).to_string().into_bytes()),
                };
                let _ = r.respond(s);
            }
        });
    }
}
