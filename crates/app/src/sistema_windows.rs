//! Pedidos diretos ao Windows.
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr::null};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_HANDLE, STD_OUTPUT_HANDLE},
    UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, MB_ICONWARNING, MB_OK, MessageBoxW, SW_SHOWNORMAL},
    },
};

fn larga(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
fn tem_saida(qual: STD_HANDLE) -> bool {
    // SAFETY: só consulta o próprio processo.
    let h = unsafe { GetStdHandle(qual) };
    !h.is_null() && h != INVALID_HANDLE_VALUE
}
/// Quando o Caderno é chamado num terminal, as mensagens aparecem nele. A saída desviada para um arquivo é respeitada.
pub fn liga_terminal() {
    if !tem_saida(STD_OUTPUT_HANDLE) && !tem_saida(STD_ERROR_HANDLE) {
        // SAFETY: sem terminal no processo que chamou, apenas falha.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}
/// Mostra a mensagem numa caixa, se não houver terminal para ela.
pub fn avisa(m: &str) {
    if !tem_saida(STD_ERROR_HANDLE) {
        let (t, m) = (larga("Caderno"), larga(m));
        // SAFETY: os dois textos terminam em zero e vivem até a caixa fechar.
        unsafe { MessageBoxW(std::ptr::null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONWARNING) };
    }
}
/// Deixa a janela que já está aberta vir para a frente.
pub fn cede_frente() {
    // SAFETY: não recebe ponteiros.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}
/// Abre um endereço ou arquivo no programa padrão.
#[cfg(feature = "janela")]
pub fn abrir(alvo: &OsStr) {
    let (v, a) = (larga("open"), larga(alvo));
    // SAFETY: os textos terminam em zero e vivem até o fim da chamada.
    unsafe { ShellExecuteW(std::ptr::null_mut(), v.as_ptr(), a.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}
