//! A tela do Caderno, compilada para WebAssembly.
#![cfg(target_arch = "wasm32")]
mod app;
mod banco;
mod base;
mod editor;
mod u;

#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn inicio() {
    console_error_panic_hook::set_once();
    app::iniciar()
}
