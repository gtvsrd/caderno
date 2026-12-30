//! Núcleo do Caderno: tudo o que não depende de janela nem de tela.
pub mod converte;
pub mod data;
pub mod dom;
#[cfg(feature = "importa")]
pub mod importa;
pub mod limpeza;
pub mod md;
pub mod modelo;
pub mod realce;
pub mod texto;
#[cfg(feature = "importa")]
pub mod zipe;
