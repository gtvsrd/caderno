//! Janela própria do Caderno, com o WebView2 do Windows.
use crate::{
    dados::Dados,
    servidor::{App, Janela, atender},
    sistema_windows::{abrir as abrir_fora, avisa},
};
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use serde_json::{Value, json};
use std::{
    num::NonZeroIsize,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, Mutex, mpsc::channel},
    time::Duration,
};
use tao::{
    dpi::{LogicalSize, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::{
        run_return::EventLoopExtRunReturn,
        windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
    },
    window::{Icon, WindowBuilder},
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

enum Pedido {
    Focar,
    Fechar,
}
/// A janela a que os seletores de arquivos pertencem. O Windows aceita que outra linha de execução a use para isso.
struct Dona(NonZeroIsize);
impl HasWindowHandle for Dona {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        // SAFETY: a janela só é destruída quando o programa termina.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(self.0))) })
    }
}
impl HasDisplayHandle for Dona {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::windows())
    }
}
struct Ponte {
    laco: Mutex<EventLoopProxy<Pedido>>,
    dona: Dona,
    /// Um seletor por vez.
    aberto: Mutex<()>,
}
impl Ponte {
    fn manda(&self, p: Pedido) {
        let _ = self.laco.lock().unwrap().send_event(p);
    }
}
impl Janela for Ponte {
    fn escolher(&self, pasta: bool) -> Option<Vec<PathBuf>> {
        let _a = self.aberto.try_lock().ok()?;
        let d = rfd::FileDialog::new().set_parent(&self.dona);
        if pasta {
            return d.set_title("Escolher a pasta exportada do Notion").pick_folder().map(|p| vec![p]);
        }
        d.set_title("Escolher o arquivo exportado").add_filter("Exportação do Notion ou cópia do Caderno", &["zip", "html", "md", "csv"]).add_filter("Todos os arquivos", &["*"]).pick_files()
    }
    fn salvar_como(&self, nome: &str) -> Option<PathBuf> {
        let _a = self.aberto.try_lock().ok()?;
        let nome: String = nome.chars().map(|c| if c < ' ' || "<>:\"/\\|?*".contains(c) { '-' } else { c }).collect();
        let mut d = rfd::FileDialog::new().set_parent(&self.dona).set_title("Salvar").set_file_name(&nome);
        // Com o tipo, o Windows completa a extensão se ela for apagada do nome.
        if let Some((_, e)) = nome.rsplit_once('.').filter(|x| !x.1.is_empty() && x.1.bytes().all(|b| b.is_ascii_alphanumeric())) { d = d.add_filter(format!("Arquivo .{e}"), &[e]) }
        d.save_file()
    }
    fn focar(&self) {
        self.manda(Pedido::Focar)
    }
    fn fechar(&self) {
        self.manda(Pedido::Fechar)
    }
    fn abrir(&self, p: &Path) {
        abrir_fora(p.as_os_str())
    }
}
fn externo(u: &str) {
    let l = u.to_ascii_lowercase();
    if ["http://", "https://", "mailto:", "tel:"].iter().any(|p| l.starts_with(p)) { abrir_fora(u.as_ref()) }
}

pub fn abrir(dados: Dados, porta: u16, srv: Arc<tiny_http::Server>) -> ExitCode {
    let falha = |m: String| {
        eprintln!("{m}");
        avisa(&m);
        ExitCode::FAILURE
    };
    let minha = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| std::env::temp_dir().into())).join("Caderno");
    let medidas = minha.join("janela.json");
    let mut laco = EventLoopBuilder::<Pedido>::with_user_event().build();
    let m: Value = std::fs::read(&medidas).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let lado = |k: &str, padrao: f64| m[k].as_f64().unwrap_or(padrao).clamp(360.0, 10000.0);
    // Numa tela pequena, a janela não pode nascer maior do que ela. Sobra espaço para a barra de tarefas.
    let tela = laco.primary_monitor().map_or(LogicalSize::new(10000.0, 10000.0), |t| t.size().to_logical::<f64>(t.scale_factor()));
    let (w, h) = (lado("w", 1200.0).min(tela.width - 40.0), lado("h", 800.0).min(tela.height - 100.0));
    let janela = WindowBuilder::new()
        .with_title("Caderno")
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_taskbar_icon(Icon::from_resource(1, Some(PhysicalSize::new(256, 256))).ok())
        .with_inner_size(LogicalSize::new(w, h))
        .with_min_inner_size(LogicalSize::new(360.0, 360.0))
        .with_maximized(m["max"] == true)
        .build(&laco);
    let janela = match janela {
        Ok(j) => j,
        Err(e) => return falha(format!("Não consegui abrir a janela: {e}")),
    };
    let dona = Dona(NonZeroIsize::new(janela.hwnd()).expect("janela"));
    let ponte = Ponte { laco: Mutex::new(laco.create_proxy()), dona: Dona(dona.0), aberto: Mutex::new(()) };
    atender(Arc::new(App { dados, porta, janela: Some(Box::new(ponte)) }), srv);

    let casa = format!("http://127.0.0.1:{porta}/");
    let meu = casa.clone();
    let mut ctx = WebContext::new(Some(minha));
    let web = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(&casa)
        .with_clipboard(true)
        .with_hotkeys_zoom(true)
        .with_devtools(cfg!(debug_assertions))
        .with_navigation_handler(move |u| {
            let fica = u.starts_with(&meu) || u.starts_with("about:") || u.starts_with("blob:");
            if !fica { externo(&u) }
            fica
        })
        .with_new_window_req_handler(|u, _| {
            externo(&u);
            NewWindowResponse::Deny
        })
        .build(&dona);
    let web = match web {
        Ok(w) => w,
        Err(e) => return falha(format!("Não consegui abrir a tela: {e}\n\nO Caderno usa o Microsoft Edge WebView2, que já vem no Windows 11 e no Windows 10 atualizado. Se faltar, instale o \"Evergreen\" em:\nhttps://developer.microsoft.com/microsoft-edge/webview2\n\nPara usar pelo navegador, execute: caderno --servidor")),
    };
    let _ = web.focus();
    let volta = laco.create_proxy();
    let mut tamanho = janela.inner_size().to_logical::<f64>(janela.scale_factor());
    laco.run_return(|ev, _, fluxo| {
        *fluxo = ControlFlow::Wait;
        match ev {
            Event::WindowEvent { event: WindowEvent::Resized(t), .. } if !janela.is_maximized() && !janela.is_minimized() && t.width > 0 => tamanho = t.to_logical(janela.scale_factor()),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                // A tela salva o que falta e só então pede para fechar. Se ela não responder, fecha mesmo assim.
                let (a, b) = channel::<bool>();
                let r = web.evaluate_script_with_callback("typeof cadernoFechar == 'function' ? (cadernoFechar(), true) : false", move |r| {
                    let _ = a.send(r == "true");
                });
                let volta = volta.clone();
                std::thread::spawn(move || {
                    if r.is_err() || b.recv_timeout(Duration::from_secs(4)) != Ok(true) { let _ = volta.send_event(Pedido::Fechar); }
                });
            }
            Event::UserEvent(Pedido::Focar) => {
                janela.set_minimized(false);
                janela.set_focus();
                let _ = web.focus();
            }
            Event::UserEvent(Pedido::Fechar) => *fluxo = ControlFlow::Exit,
            _ => {}
        }
    });
    if let Some(p) = medidas.parent() {
        let _ = std::fs::create_dir_all(p);
        let _ = std::fs::write(&medidas, json!({ "w": tamanho.width, "h": tamanho.height, "max": janela.is_maximized() }).to_string());
    }
    ExitCode::SUCCESS
}
