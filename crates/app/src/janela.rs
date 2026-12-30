//! Janela própria do Caderno, com o WebKit do sistema.
use crate::{
    dados::Dados,
    servidor::{App, Janela, atender},
};
use gtk::prelude::*;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    rc::Rc,
    sync::{
        Arc, Mutex,
        mpsc::{Sender, channel},
    },
    time::Duration,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::{
        run_return::EventLoopExtRunReturn,
        unix::{EventLoopBuilderExtUnix, WindowExtUnix},
    },
    window::WindowBuilder,
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder, WebViewBuilderExtUnix};

const NOME: &str = "io.github.gtvsrd.caderno";

enum Pedido {
    Escolher(bool, Sender<Option<Vec<PathBuf>>>),
    Salvar(String, Sender<Option<PathBuf>>),
    Focar,
    Fechar,
}
struct Ponte(Mutex<EventLoopProxy<Pedido>>);
impl Ponte {
    fn manda(&self, p: Pedido) {
        let _ = self.0.lock().unwrap().send_event(p);
    }
}
impl Janela for Ponte {
    fn escolher(&self, pasta: bool) -> Option<Vec<PathBuf>> {
        let (a, b) = channel();
        self.manda(Pedido::Escolher(pasta, a));
        b.recv().ok().flatten()
    }
    fn salvar_como(&self, nome: &str) -> Option<PathBuf> {
        let (a, b) = channel();
        self.manda(Pedido::Salvar(nome.into(), a));
        b.recv().ok().flatten()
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

/// Abre um endereço ou arquivo no programa padrão do sistema.
fn abrir_fora(alvo: &std::ffi::OsStr) {
    let mut c = Command::new("xdg-open");
    // Dentro do AppImage, estas variáveis apontam para as bibliotecas do Caderno e atrapalhariam os outros programas.
    if std::env::var_os("APPIMAGE").is_some() {
        for (k, _) in std::env::vars_os() {
            let Some(v) = k.to_str().and_then(|k| k.strip_prefix("CADERNO_ANTES_")) else { continue };
            match std::env::var_os(&k).filter(|x| !x.is_empty()) {
                Some(x) => c.env(v, x),
                None => c.env_remove(v),
            };
            c.env_remove(&k);
        }
    }
    if let Ok(mut f) = c.arg(alvo).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        std::thread::spawn(move || f.wait());
    }
}
fn externo(u: &str) {
    let l = u.to_ascii_lowercase();
    if ["http://", "https://", "mailto:", "tel:"].iter().any(|p| l.starts_with(p)) { abrir_fora(u.as_ref()) }
}

fn pasta_xdg(var: &str, casa: &str) -> PathBuf {
    let base = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute());
    base.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(casa)).join("caderno")
}

type Aberto = Rc<RefCell<Option<gtk::FileChooserNative>>>;
/// Mostra o seletor de arquivos do sistema e chama `f` com a escolha.
fn seletor(pai: &gtk::ApplicationWindow, guarda: &Aberto, titulo: &str, acao: gtk::FileChooserAction, ok: &str, prepara: impl FnOnce(&gtk::FileChooserNative), f: impl Fn(Option<Vec<PathBuf>>) + 'static) {
    let d = gtk::FileChooserNative::new(Some(titulo), Some(pai), acao, Some(ok), Some("Cancelar"));
    d.set_modal(true);
    prepara(&d);
    let g = guarda.clone();
    d.connect_response(move |d, r| {
        let l = d.filenames();
        f((r == gtk::ResponseType::Accept && !l.is_empty()).then_some(l));
        d.hide();
        let g = g.clone();
        gtk::glib::idle_add_local_once(move || drop(g.take()));
    });
    d.show();
    // Substituir o anterior derruba o canal dele, e quem esperava recebe "cancelado".
    guarda.replace(Some(d));
}

/// Pedido interno: o Caderno se chama com ele para saber se há um seletor de arquivos do ambiente.
pub const TEM_PORTAL: &str = "--tem-portal";
/// Há um portal com seletor de arquivos (KDE, GNOME…)? Sem ele, o GTK com `GTK_USE_PORTAL` não abriria nada, sem avisar.
pub fn tem_portal() -> bool {
    use gtk::gio::{BusType, Cancellable, DBusCallFlags, bus_get_sync};
    let nada = None::<&Cancellable>;
    let Ok(c) = bus_get_sync(BusType::Session, nada) else { return false };
    let q = ("org.freedesktop.portal.FileChooser", "version").to_variant();
    c.call_sync(Some("org.freedesktop.portal.Desktop"), "/org/freedesktop/portal/desktop", "org.freedesktop.DBus.Properties", "Get", Some(&q), None, DBusCallFlags::NONE, 2000, nada).is_ok()
}
fn pergunta_portal() -> bool {
    // Em outro processo: falar com o D-Bus cria linhas de execução, e depois delas não é seguro mudar variáveis de ambiente.
    let eu = std::env::current_exe().ok();
    eu.and_then(|e| Command::new(e).arg(TEM_PORTAL).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().ok()).is_some_and(|s| s.success())
}

pub fn abrir(dados: Dados, porta: u16, srv: Arc<tiny_http::Server>) -> ExitCode {
    let mut padroes = vec![];
    // Seletor de arquivos do próprio ambiente (KDE, GNOME…).
    if std::env::var_os("GTK_USE_PORTAL").is_none() && pergunta_portal() { padroes.push(("GTK_USE_PORTAL", "1")) }
    // Com o driver da NVIDIA, a janela do WebKit pode ficar em branco sem isto.
    if Path::new("/proc/driver/nvidia").exists() { padroes.push(("WEBKIT_DISABLE_DMABUF_RENDERER", "1")) }
    for (k, v) in padroes {
        // SAFETY: nenhuma outra linha de execução foi criada ainda.
        if std::env::var_os(k).is_none() { unsafe { std::env::set_var(k, v) } }
    }
    if let Err(e) = gtk::init() {
        eprintln!("Não consegui abrir a janela: {e}\nPara usar pelo navegador, execute: caderno --servidor");
        return ExitCode::FAILURE;
    }
    gtk::glib::set_prgname(Some(NOME));
    gtk::glib::set_application_name("Caderno");
    let mut laco = EventLoopBuilder::<Pedido>::with_user_event().with_app_id(NOME).build();
    let ponte = Ponte(Mutex::new(laco.create_proxy()));
    atender(Arc::new(App { dados, porta, janela: Some(Box::new(ponte)) }), srv);

    let medidas = pasta_xdg("XDG_CONFIG_HOME", ".config").join("janela.json");
    let m: Value = std::fs::read(&medidas).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let lado = |k: &str, padrao: f64| m[k].as_f64().unwrap_or(padrao).clamp(360.0, 10000.0);
    let janela = WindowBuilder::new().with_title("Caderno").with_inner_size(LogicalSize::new(lado("w", 1200.0), lado("h", 800.0))).with_min_inner_size(LogicalSize::new(360.0, 360.0)).with_maximized(m["max"] == true).build(&laco);
    let janela = match janela {
        Ok(j) => j,
        Err(e) => {
            eprintln!("Não consegui abrir a janela: {e}\nPara usar pelo navegador, execute: caderno --servidor");
            return ExitCode::FAILURE;
        }
    };
    let carrega = gtk::gdk_pixbuf::PixbufLoader::new();
    if carrega.write(include_bytes!("../recursos/icone.png")).is_ok() && carrega.close().is_ok() { janela.gtk_window().set_icon(carrega.pixbuf().as_ref()) }

    let casa = format!("http://127.0.0.1:{porta}/");
    let meu = casa.clone();
    let mut ctx = WebContext::new(Some(pasta_xdg("XDG_DATA_HOME", ".local/share")));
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
        .build_gtk(janela.default_vbox().expect("caixa da janela"));
    let web = match web {
        Ok(w) => w,
        Err(e) => {
            eprintln!("Não consegui abrir a tela: {e}\nPara usar pelo navegador, execute: caderno --servidor");
            return ExitCode::FAILURE;
        }
    };
    let _ = web.focus();
    let aberto = Aberto::default();
    let volta = laco.create_proxy();
    let mut tamanho = janela.inner_size().to_logical::<f64>(janela.scale_factor());
    laco.run_return(|ev, _, fluxo| {
        *fluxo = ControlFlow::Wait;
        match ev {
            Event::WindowEvent { event: WindowEvent::Resized(t), .. } if !janela.is_maximized() => tamanho = t.to_logical(janela.scale_factor()),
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
            Event::UserEvent(Pedido::Escolher(pasta, a)) => {
                let (t, acao) = if pasta { ("Escolher a pasta exportada do Notion", gtk::FileChooserAction::SelectFolder) } else { ("Escolher o arquivo exportado", gtk::FileChooserAction::Open) };
                let prepara = |d: &gtk::FileChooserNative| {
                    if pasta {
                        return;
                    }
                    d.set_select_multiple(true);
                    for (n, ps) in [("Exportação do Notion ou cópia do Caderno", &["*.zip", "*.ZIP", "*.html", "*.md", "*.csv"][..]), ("Todos os arquivos", &["*"])] {
                        let f = gtk::FileFilter::new();
                        f.set_name(Some(n));
                        ps.iter().for_each(|p| f.add_pattern(p));
                        d.add_filter(f)
                    }
                };
                seletor(janela.gtk_window(), &aberto, t, acao, "Importar", prepara, move |l| {
                    let _ = a.send(l);
                })
            }
            Event::UserEvent(Pedido::Salvar(nome, a)) => {
                let prepara = |d: &gtk::FileChooserNative| {
                    d.set_do_overwrite_confirmation(true);
                    if let Some(p) = gtk::glib::user_special_dir(gtk::glib::UserDirectory::Downloads) { d.set_current_folder(p); }
                    d.set_current_name(&nome.replace(['/', '\0'], "-"))
                };
                seletor(janela.gtk_window(), &aberto, "Salvar", gtk::FileChooserAction::Save, "Salvar", prepara, move |l| {
                    let _ = a.send(l.and_then(|l| l.into_iter().next()));
                })
            }
            Event::UserEvent(Pedido::Focar) => {
                janela.set_minimized(false);
                janela.gtk_window().present();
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
