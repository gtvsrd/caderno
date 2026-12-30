//! Compila a tela (crates/tela) para WebAssembly e gera a ligação com o navegador.
use std::{env, path::PathBuf, process::Command};

fn main() {
    let raiz = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    // No Windows, canonicalize devolve um caminho "\\\\?\\", que o cargo e o compilador não aceitam bem.
    let raiz = if cfg!(windows) { std::path::absolute(raiz) } else { raiz.canonicalize() }.unwrap();
    let saida = PathBuf::from(env::var("OUT_DIR").unwrap());
    for p in ["crates/tela", "crates/nucleo", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={}", raiz.join(p).display());
    }
    let alvo = saida.join("alvo-tela");
    let mut c = Command::new(env::var("CARGO").unwrap());
    c.current_dir(&raiz).args(["build", "-p", "tela", "--profile", "tela", "--target", "wasm32-unknown-unknown", "--target-dir"]).arg(&alvo);
    if raiz.join("Cargo.lock").exists() { c.arg("--locked"); }
    if env::var("CARGO_NET_OFFLINE").is_ok_and(|v| v == "true") { c.arg("--offline"); }
    // As opções do programa principal não servem para WebAssembly.
    for v in ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET"] {
        c.env_remove(v);
    }
    let ok = c.status().is_ok_and(|s| s.success());
    assert!(ok, "Não consegui compilar a tela. Falta o alvo WebAssembly? Instale com: rustup target add wasm32-unknown-unknown (no Arch: pacman -S rust-wasm)");
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(alvo.join("wasm32-unknown-unknown/tela/tela.wasm"))
        .web(true).unwrap()
        .typescript(false)
        .generate(saida.join("tela")).expect("ligação com o navegador");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        println!("cargo:rerun-if-changed=recursos/icone.ico");
        let mut r = winresource::WindowsResource::new();
        r.set_icon("recursos/icone.ico").set("ProductName", "Caderno").set("FileDescription", "Caderno").set("LegalCopyright", "GPL-3.0").set_language(0x0416);
        r.compile().expect("ícone e dados do programa");
    }
}
