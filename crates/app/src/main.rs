//! Caderno: suas notas, no seu computador.
// No Windows, um programa de janela não abre um terminal junto.
#![cfg_attr(all(windows, feature = "janela"), windows_subsystem = "windows")]
mod dados;
#[cfg(feature = "janela")]
#[cfg_attr(windows, path = "janela_windows.rs")]
mod janela;
mod servidor;
#[cfg(windows)]
mod sistema_windows;

use dados::{Dados, Entrada, pasta_padrao};
use servidor::{App, atender};
use std::{
    ffi::OsString,
    fs::File,
    io::{Read, Write},
    net::TcpStream,
    path::PathBuf,
    process::ExitCode,
    sync::Arc,
    time::Duration,
};

const AJUDA: &str = "Caderno: suas notas, no seu computador.

Uso: caderno [opções]

  --dados PASTA       onde as notas ficam (padrão: Documentos/Caderno)
  --porta N           porta local (padrão: 8765; se estiver ocupada, usa outra)
  --servidor          não abre a janela; use pelo navegador, no endereço mostrado
  --importar ARQUIVO  importa um .zip ou uma pasta do Notion e termina
  --versao            mostra a versão
  --ajuda             mostra esta ajuda";

/// Onde fica a porta de quem está com a pasta aberta. No Windows, um arquivo travado não pode ser lido por outro programa.
const PORTA: &str = if cfg!(windows) { ".porta" } else { ".trava" };

/// Pede algo a um Caderno que já está aberto.
fn pedir(porta: u16, cam: &str) -> bool {
    let Ok(mut c) = TcpStream::connect(("127.0.0.1", porta)) else { return false };
    let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = write!(c, "POST /api/{cam} HTTP/1.1\r\nHost: 127.0.0.1:{porta}\r\nX-Caderno: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    let mut s = String::new();
    let _ = c.take(4096).read_to_string(&mut s);
    s.starts_with("HTTP/1.1 200")
}
/// Dentro do AppImage, a pasta atual é a do próprio pacote. A de quem chamou vem em `CADERNO_PASTA`.
fn caminho(p: OsString) -> PathBuf {
    std::env::var_os("CADERNO_PASTA").map(PathBuf::from).unwrap_or_default().join(p)
}
fn main() -> ExitCode {
    #[cfg(windows)]
    sistema_windows::liga_terminal();
    let falha = |m: String| {
        eprintln!("{m}");
        #[cfg(windows)]
        sistema_windows::avisa(&m);
        ExitCode::FAILURE
    };
    let (mut pasta, mut porta, mut so_servidor, mut importar) = (pasta_padrao(), 8765u16, cfg!(not(feature = "janela")), None);
    #[cfg(all(unix, feature = "janela"))]
    if std::env::args_os().nth(1).is_some_and(|a| a == janela::TEM_PORTAL) {
        return if janela::tem_portal() { ExitCode::SUCCESS } else { ExitCode::FAILURE };
    }
    let mut a = std::env::args_os().skip(1);
    while let Some(x) = a.next() {
        match x.to_str().unwrap_or("") {
            "--dados" => match a.next() {
                Some(p) => pasta = caminho(p),
                None => return falha("Falta a pasta depois de --dados.".into()),
            },
            "--porta" => match a.next().and_then(|p| p.to_str()?.parse().ok()) {
                Some(p) => porta = p,
                None => return falha("Falta um número de porta válido depois de --porta.".into()),
            },
            "--importar" => match a.next() {
                Some(p) => importar = Some(caminho(p)),
                None => return falha("Falta o arquivo depois de --importar.".into()),
            },
            "--servidor" | "--sem-navegador" => so_servidor = true,
            "--versao" | "--version" | "-V" => {
                println!("Caderno {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--ajuda" | "--help" | "-h" => {
                println!("{AJUDA}");
                return ExitCode::SUCCESS;
            }
            o => return falha(format!("Opção desconhecida: {o}\n\n{AJUDA}")),
        }
    }
    let dados = match Dados::abrir(pasta.clone()) {
        Ok(d) => d,
        Err(e) => return falha(format!("Não consegui abrir a pasta {}: {e}", pasta.display())),
    };
    // Um Caderno por pasta de dados. O segundo só traz o primeiro para a frente.
    let trava = File::options().read(true).write(true).create(true).truncate(false).open(dados.pasta.join(".trava"));
    let trava = match trava {
        Ok(t) => t,
        Err(e) => return falha(format!("Não consegui escrever em {}: {e}", dados.pasta.display())),
    };
    if let Err(std::fs::TryLockError::WouldBlock) = trava.try_lock() {
        let s = std::fs::read_to_string(dados.pasta.join(PORTA)).unwrap_or_default();
        let p = s.trim().parse().unwrap_or(porta);
        #[cfg(windows)]
        sistema_windows::cede_frente();
        if importar.is_none() && pedir(p, "focar") {
            return ExitCode::SUCCESS;
        }
        return falha(format!("O Caderno já está aberto com esta pasta, em http://localhost:{p}"));
    }
    if let Some(p) = importar {
        let t = std::time::Instant::now();
        return match dados.importar(Entrada::Local(vec![p]), dados.fim()) {
            Ok(v) if v["relatorio"].is_object() => {
                let r = &v["relatorio"];
                println!("{} páginas, {} bancos de dados, {} itens e {} arquivos em {:.2?}. {} avisos.", r["paginas"], r["bancos"], r["linhas"], r["arquivos"], t.elapsed(), r["avisos"].as_array().map_or(0, Vec::len));
                ExitCode::SUCCESS
            }
            Ok(_) => falha("Este arquivo é uma cópia do Caderno. Restaure pela janela, em Importar.".into()),
            Err(e) => falha(e.texto().into()),
        };
    }
    let srv = match tiny_http::Server::http(("127.0.0.1", porta)).or_else(|e| if so_servidor { Err(e) } else { tiny_http::Server::http(("127.0.0.1", 0)) }) {
        Ok(s) => Arc::new(s),
        Err(_) => return falha(format!("A porta {porta} já está em uso. Use --porta com outro número.")),
    };
    let porta = srv.server_addr().to_ip().map_or(porta, |a| a.port());
    let _ = std::fs::write(dados.pasta.join(PORTA), porta.to_string());
    #[cfg(feature = "janela")]
    if !so_servidor {
        return janela::abrir(dados, porta, srv);
    }
    println!("Caderno aberto em http://localhost:{porta}\nSuas notas ficam em {}\nPara fechar, pressione Ctrl+C.", dados.pasta.display());
    atender(Arc::new(App { dados, porta, janela: None }), srv);
    loop {
        std::thread::park()
    }
}
