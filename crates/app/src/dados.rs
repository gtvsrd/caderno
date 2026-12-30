//! As notas em disco. Arquivos comuns, dentro da pasta de dados:
//!   paginas/    um .json por página
//!   arquivos/   imagens e anexos
//!   historico/  versões anteriores de cada página
//!   originais/  cópia dos .zip importados, nunca alterados
use nucleo::{
    importa::{Progresso, importar},
    modelo::{Pagina, Relatorio},
    texto::{base, id_valido, novo_id},
    zipe::{Arquivo, Bytes, Fatia},
};
use rayon::prelude::*;
use serde_json::{Value, json, value::RawValue};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const INTERVALO: u64 = 600_000;
const VERSOES: usize = 40;
const PASTAS: [&str; 5] = ["paginas", "arquivos", "historico", "originais", "relatorios.json"];
const EXCLUINDO: &str = ".excluindo-";

/// Falha com o código HTTP que a explica.
#[derive(Debug)]
pub struct Erro(pub u16, pub Value);
impl Erro {
    pub fn novo(status: u16, msg: impl Into<String>) -> Self {
        Self(status, json!({ "erro": msg.into() }))
    }
    pub fn texto(&self) -> &str {
        self.1["erro"].as_str().unwrap_or("Erro inesperado")
    }
}
impl From<io::Error> for Erro {
    fn from(e: io::Error) -> Self {
        Erro::novo(500, format!("Falha ao acessar a pasta de dados: {e}"))
    }
}
impl From<serde_json::Error> for Erro {
    fn from(_: serde_json::Error) -> Self {
        Erro::novo(400, "Pedido inválido")
    }
}
pub type Res<T> = Result<T, Erro>;

pub fn agora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_millis() as u64
}
pub fn pasta_padrao() -> PathBuf {
    // No Windows, Documentos costuma ser copiado para o OneDrive. A pasta do usuário fica só no computador.
    #[cfg(windows)]
    return PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_else(|| ".".into())).join("Caderno");
    #[cfg(not(windows))]
    let casa = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| ".".into()));
    #[cfg(not(windows))]
    ["Documentos", "Documents"].iter().map(|n| casa.join(n)).find(|p| p.is_dir()).unwrap_or(casa).join("Caderno")
}
/// Nome de arquivo que o Caderno gera: identificador e, se houver, extensão.
pub fn arq_valido(s: &str) -> bool {
    let baixo = |s: &str| s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let (i, e) = s.split_once('.').unwrap_or((s, "x"));
    (6..=64).contains(&i.len()) && baixo(i) && (1..=10).contains(&e.len()) && baixo(e)
}
/// Renomeia. No Windows, o antivírus ou o indexador podem segurar um arquivo recém-criado por instantes.
fn renomear(de: &Path, para: &Path) -> io::Result<()> {
    let mut espera = 5;
    loop {
        match fs::rename(de, para) {
            Err(e) if cfg!(windows) && espera < 400 && (e.kind() == io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(32 | 33))) => {
                std::thread::sleep(Duration::from_millis(espera));
                espera *= 2;
            }
            r => return r,
        }
    }
}
/// Move um arquivo ou uma pasta. O Windows não move uma pasta com arquivos em uso, mas deixa mover cada arquivo.
fn mover(de: &Path, para: &Path) -> io::Result<()> {
    match fs::rename(de, para) {
        Err(_) if cfg!(windows) && de.is_dir() => {
            fs::create_dir_all(para)?;
            for e in fs::read_dir(de)? {
                let n = e?.file_name();
                mover(&de.join(&n), &para.join(&n))?
            }
            let _ = fs::remove_dir(de);
            Ok(())
        }
        Err(_) if cfg!(windows) => renomear(de, para),
        r => r,
    }
}
/// Grava em um temporário e troca, para nunca deixar um arquivo pela metade.
fn gravar(alvo: &Path, dados: &[u8], garante: bool) -> io::Result<()> {
    let pasta = alvo.parent().unwrap();
    let tmp = pasta.join(format!(".tmp-{}", novo_id()));
    let r = (|| {
        let mut f = match File::create(&tmp) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir_all(pasta)?;
                File::create(&tmp)?
            }
            f => f?,
        };
        f.write_all(dados)?;
        if garante { f.sync_all()? }
        renomear(&tmp, alvo)
    })();
    if r.is_err() { let _ = fs::remove_file(&tmp); }
    r
}
fn ler(p: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
fn nomes(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(p).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| !n.starts_with('.')).collect();
    v.sort();
    v
}
fn mapa(p: &Path) -> io::Result<Bytes> {
    let f = File::open(p)?;
    if f.metadata()?.len() < 1 << 16 {
        return Ok(Arc::new(fs::read(p)?));
    }
    // Seguro enquanto ninguém encurtar o arquivo durante a leitura; o Caderno nunca altera originais.
    Ok(Arc::new(unsafe { memmap2::Mmap::map(&f)? }))
}

pub struct Dados {
    pub pasta: PathBuf,
    trava: Mutex<()>,
    pub progresso: Mutex<(String, f64)>,
    espera: Mutex<HashMap<String, Copia>>,
}
/// Uma cópia do Caderno aberta, à espera da confirmação para restaurar.
struct Copia {
    paginas: Vec<Value>,
    arquivos: Vec<Arquivo>,
    tmp: Option<PathBuf>,
}
/// De onde vem uma importação.
pub enum Entrada {
    /// Um .zip que já está em `originais/`, com nome temporário.
    Enviado(PathBuf, String),
    /// Vários arquivos num só envio: tamanho do índice, índice em JSON e os conteúdos.
    Pacote(PathBuf),
    /// Arquivos ou pasta escolhidos na janela do sistema.
    Local(Vec<PathBuf>),
}

impl Dados {
    pub fn abrir(pasta: PathBuf) -> io::Result<Self> {
        for s in ["paginas", "arquivos"] {
            fs::create_dir_all(pasta.join(s))?;
        }
        // canonicalize, no Windows, devolve um caminho "\\\\?\\", que outros programas não abrem.
        let pasta = if cfg!(windows) { std::path::absolute(pasta) } else { pasta.canonicalize() }?;
        let d = Self { pasta, trava: Mutex::new(()), progresso: Mutex::default(), espera: Mutex::default() };
        d.limpa_restos();
        Ok(d)
    }
    /// Termina uma exclusão total ou um envio que tenha sido interrompido.
    fn limpa_restos(&self) {
        for e in fs::read_dir(&self.pasta).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(EXCLUINDO) && e.file_type().is_ok_and(|t| t.is_dir()) { let _ = fs::remove_dir_all(e.path()); }
        }
        for s in ["paginas", "arquivos", "originais"] {
            for e in fs::read_dir(self.pasta.join(s)).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().starts_with(".tmp-") { let _ = fs::remove_file(e.path()); }
            }
        }
    }
    fn pagina(&self, id: &str) -> PathBuf {
        self.pasta.join("paginas").join(format!("{id}.json"))
    }
    pub fn arquivo(&self, nome: &str) -> PathBuf {
        self.pasta.join("arquivos").join(nome)
    }
    pub fn tudo(&self, janela: bool) -> Res<Vec<u8>> {
        let l = nomes(&self.pasta.join("paginas"));
        let v: Vec<Result<Box<RawValue>, String>> = l.into_par_iter().filter(|n| n.ends_with(".json")).map(|n| {
            let t = fs::read_to_string(self.pasta.join("paginas").join(&n)).map_err(|_| n.clone())?;
            serde_json::from_str::<Pagina>(&t).map_err(|_| n.clone())?;
            RawValue::from_string(t).map_err(|_| n)
        }).collect();
        let (mut pgs, mut ruins) = (vec![], vec![]);
        for x in v {
            match x {
                Ok(p) => pgs.push(p),
                Err(n) => ruins.push(n),
            }
        }
        #[derive(serde::Serialize)]
        struct Tudo {
            paginas: Vec<Box<RawValue>>,
            ilegiveis: Vec<String>,
            pasta: String,
            relatorios: Value,
            janela: bool,
        }
        Ok(serde_json::to_vec(&Tudo { paginas: pgs, ilegiveis: ruins, pasta: self.pasta.display().to_string(), relatorios: self.relatorios()?, janela })?)
    }
    fn relatorios(&self) -> Res<Value> {
        Ok(ler(&self.pasta.join("relatorios.json"))?.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!([])))
    }
    fn anota(&self, r: &Relatorio) -> Res<()> {
        let _t = self.trava.lock().unwrap();
        let mut v = vec![serde_json::to_value(r)?];
        v.extend(self.relatorios()?.as_array().cloned().unwrap_or_default());
        v.truncate(20);
        Ok(gravar(&self.pasta.join("relatorios.json"), &serde_json::to_vec(&v)?, true)?)
    }
    /// Posição logo depois da última página do início.
    pub fn fim(&self) -> f64 {
        let v: Vec<Pagina> = nomes(&self.pasta.join("paginas")).iter().filter_map(|n| serde_json::from_slice(&fs::read(self.pasta.join("paginas").join(n)).ok()?).ok()).collect();
        v.iter().filter(|p| p.trash.is_none() && p.parent.is_none()).map(|p| p.ord).fold(0.0, f64::max) + 1.0
    }
    pub fn salvar(&self, mut pg: Value, forcar: bool) -> Res<u64> {
        let Some(id) = pg["id"].as_str().filter(|i| id_valido(i)).map(str::to_string) else { return Err(Erro::novo(400, "Página inválida")) };
        // Um campo de tipo errado deixaria a página ilegível na próxima abertura.
        if serde_json::from_value::<Pagina>(pg.clone()).is_err() {
            return Err(Erro::novo(400, "Página inválida"));
        }
        let o = pg.as_object_mut().unwrap();
        // Restaurações sempre deixam a versão atual no histórico.
        let guardar = o.remove("_guardar").is_some_and(|v| v == true) || forcar;
        let alvo = self.pagina(&id);
        let _t = self.trava.lock().unwrap();
        let bruto = ler(&alvo)?;
        let antes: Option<Value> = bruto.as_ref().and_then(|b| serde_json::from_slice(b).ok());
        let rev = |v: &Value| v["rev"].as_u64().unwrap_or(0);
        if let Some(a) = &antes {
            if !forcar && rev(a) != o.get("rev").and_then(Value::as_u64).unwrap_or(0) {
                return Err(Erro(409, json!({ "erro": "Esta página foi alterada em outra janela", "pagina": a })));
            }
        }
        if let Some(b) = &bruto {
            let hist = self.pasta.join("historico").join(&id);
            let vs = nomes(&hist);
            let ultima = vs.last().and_then(|n| n.strip_suffix(".json")?.parse::<u64>().ok());
            let mudou = antes.as_ref().is_none_or(|a| ["title", "html", "props", "db", "icon", "cover"].iter().any(|k| a.get(k) != o.get(*k)));
            if mudou && (guardar || antes.is_none() || ultima.is_none_or(|u| agora().saturating_sub(u) > INTERVALO)) {
                gravar(&hist.join(format!("{}.json", agora())), b, true)?;
                for v in &vs[..(vs.len() + 1).saturating_sub(VERSOES)] {
                    let _ = fs::remove_file(hist.join(v));
                }
            }
        }
        let nova = antes.as_ref().map_or(0, rev) + 1;
        o.insert("rev".into(), json!(nova));
        gravar(&alvo, &serde_json::to_vec(&pg)?, true)?;
        Ok(nova)
    }
    pub fn apagar(&self, id: &str) -> Res<()> {
        let _t = self.trava.lock().unwrap();
        for r in [fs::remove_file(self.pagina(id)), fs::remove_dir_all(self.pasta.join("historico").join(id))] {
            if let Err(e) = r.as_ref() {
                if e.kind() != io::ErrorKind::NotFound {
                    r?
                }
            }
        }
        Ok(())
    }
    /// Apaga só o que o Caderno criou. Outros arquivos que estejam na pasta de dados ficam onde estão.
    pub fn excluir_tudo(&self) -> Res<bool> {
        let d = &self.pasta;
        let lixo = d.join(format!("{EXCLUINDO}{}", novo_id()));
        {
            let _t = self.trava.lock().unwrap();
            let mut alvos = vec![];
            for n in PASTAS {
                match fs::symlink_metadata(d.join(n)) {
                    Ok(m) if m.is_symlink() => {
                        return Err(Erro::novo(409, format!("“{n}” é um atalho para outro lugar. Nada foi excluído: apague essa pasta pelo gerenciador de arquivos.")));
                    }
                    Ok(_) => alvos.push(n),
                    Err(_) => {}
                }
            }
            // Tira tudo do lugar de uma vez e só então apaga: uma falha no meio não deixa um caderno pela metade.
            fs::create_dir(&lixo)?;
            for (i, n) in alvos.iter().enumerate() {
                if let Err(e) = mover(&d.join(n), &lixo.join(n)) {
                    // Inclui o que falhou: no Windows, ele pode ter sido movido em parte.
                    for n in &alvos[..=i] {
                        if lixo.join(n).exists() { mover(&lixo.join(n), &d.join(n))? }
                    }
                    fs::remove_dir(&lixo)?;
                    return Err(e.into());
                }
            }
            for s in ["paginas", "arquivos"] {
                fs::create_dir_all(d.join(s))?;
            }
        }
        let _ = fs::remove_dir_all(&lixo);
        Ok(!lixo.exists())
    }
    pub fn historico(&self, id: &str) -> Vec<u64> {
        let mut v: Vec<u64> = nomes(&self.pasta.join("historico").join(id)).iter().filter_map(|n| n.strip_suffix(".json")?.parse().ok()).collect();
        v.sort_by(|a, b| b.cmp(a));
        v
    }
    pub fn versao(&self, id: &str, t: u64) -> Res<Vec<u8>> {
        ler(&self.pasta.join("historico").join(id).join(format!("{t}.json")))?.ok_or_else(|| Erro::novo(404, "Não encontrado"))
    }
    /// Guarda um envio em `pasta`, com nome temporário.
    pub fn receber(&self, pasta: &str, r: &mut dyn Read, tamanho: u64) -> Res<PathBuf> {
        let p = self.pasta.join(pasta);
        fs::create_dir_all(&p)?;
        let tmp = p.join(format!(".tmp-{}", novo_id()));
        let feito = (|| {
            let mut f = File::create(&tmp)?;
            let mut b = vec![0; 1 << 18];
            let mut n = 0;
            while n < tamanho {
                let k = r.take(tamanho - n).read(&mut b)?;
                if k == 0 {
                    return Err(Erro::novo(400, "Envio interrompido"));
                }
                f.write_all(&b[..k])?;
                n += k as u64;
            }
            Ok(())
        })();
        if let Err(e) = feito {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(tmp)
    }
    pub fn por_arquivo(&self, nome: &str, r: &mut dyn Read, tamanho: u64) -> Res<()> {
        let t = self.receber("arquivos", r, tamanho)?;
        File::options().write(true).open(&t)?.sync_all()?;
        Ok(renomear(&t, &self.arquivo(nome))?)
    }
    fn nome_original(nome: &str) -> String {
        let s: String = nome.chars().map(|c| if c.is_alphanumeric() || "_.() -".contains(c) { c } else { '_' }).collect();
        let n = s.chars().count();
        let s: String = s.chars().skip(n.saturating_sub(100)).collect();
        let s = s.trim_start_matches('.');
        format!("{}-{}", agora() / 1000, if s.is_empty() { "backup.zip" } else { s })
    }
    fn diz(&self, t: &str, p: f64) {
        *self.progresso.lock().unwrap() = (t.into(), p)
    }

    /* ---- importação ---- */
    pub fn importar(&self, e: Entrada, ord: f64) -> Res<Value> {
        self.diz("Abrindo o arquivo…", 0.0);
        let tmp = match &e {
            Entrada::Enviado(t, _) | Entrada::Pacote(t) => Some(t.clone()),
            Entrada::Local(_) => None,
        };
        let r = self.importa(e, ord);
        self.diz("", 0.0);
        if let (Err(_), Some(t)) = (&r, tmp) { let _ = fs::remove_file(t); }
        r
    }
    fn importa(&self, e: Entrada, ord: f64) -> Res<Value> {
        let zip = |n: &str| n.to_lowercase().ends_with(".zip");
        // (arquivos, nome para o relatório, originais a copiar)
        let mut copias: Vec<(PathBuf, String)> = vec![];
        let mut soltos: Vec<(Bytes, String)> = vec![];
        let mut tmp = None;
        let (fontes, nome) = match e {
            Entrada::Enviado(t, nome) => {
                let v = vec![Arquivo::de(&nome, mapa(&t)?)];
                tmp = Some((t, zip(&nome)));
                (v, nome)
            }
            Entrada::Pacote(t) => {
                let o = mapa(&t)?;
                let b: &[u8] = (*o).as_ref();
                let ruim = || Erro::novo(400, "Envio inválido");
                let n = b.first_chunk::<4>().map(|x| u32::from_le_bytes(*x) as usize).ok_or_else(ruim)?;
                let l: Vec<(String, usize)> = serde_json::from_slice(b.get(4..4 + n).ok_or_else(ruim)?)?;
                let (mut i, mut v) = (4 + n, vec![]);
                for (p, k) in &l {
                    if i.checked_add(*k).is_none_or(|f| f > b.len()) {
                        return Err(ruim());
                    }
                    let f: Bytes = Arc::new(Fatia(o.clone(), i, *k));
                    if zip(p) { soltos.push((f.clone(), base(p).into())) }
                    v.push(Arquivo::de(p, f));
                    i += k;
                }
                tmp = Some((t, false));
                let n = l.first().map(|x| if l.len() == 1 { base(&x.0) } else { x.0.split('/').next().unwrap_or("") }).unwrap_or("Pasta").to_string();
                (v, n)
            }
            Entrada::Local(ps) => {
                let nome_de = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "Pasta".into());
                let abre = |p: &Path, e: io::Error| Erro::novo(422, format!("Não consegui ler “{}”: {}", p.display(), if e.kind() == io::ErrorKind::NotFound { "o arquivo não existe.".into() } else { e.to_string() }));
                let mut l = vec![];
                for p in &ps {
                    let n = nome_de(p);
                    if p.is_dir() {
                        junta_pasta(p, &n, &mut l, 0).map_err(|e| abre(p, e))?
                    } else {
                        if zip(&n) { copias.push((p.clone(), n.clone())) }
                        l.push((p.clone(), n))
                    }
                }
                let v = l.par_iter().map(|(p, n)| Ok(Arquivo::de(n, mapa(p).map_err(|e| abre(p, e))?))).collect::<Res<Vec<_>>>()?;
                (v, ps.first().map(|p| nome_de(p)).unwrap_or_default())
            }
        };
        if let [f] = &fontes[..] {
            if zip(&f.path) {
                let l = nucleo::zipe::abrir(match &f.dado {
                    nucleo::zipe::Dado::Cru(o, ..) => o.clone(),
                    _ => unreachable!(),
                }).map_err(|e| Erro::novo(422, e))?;
                if l.iter().any(|f| f.path == "caderno.json") {
                    return self.abre_copia(l, tmp.map(|t| t.0));
                }
            }
        }
        let tick = |t: &str, p: f64| self.diz(t, p);
        let r = importar(fontes, agora() as f64, &|id| self.pagina(id).exists(), &tick as Progresso).map_err(|e| Erro::novo(422, e))?;
        let (mut pgs, mut rel, anexos) = (r.paginas, r.relatorio, r.anexos);
        let ids: Vec<String> = anexos.iter().map(|a| a.0.id.clone()).collect();
        for p in &mut pgs {
            p.rev = 1;
            if p.parent.is_none() { p.ord += ord }
        }
        self.diz("Guardando os arquivos…", 0.3);
        let guarda = || -> Res<()> {
            // Os maiores primeiro, para nenhum ficar sozinho no fim.
            let (anexos, soltos) = (anexos, soltos);
            let mut novos: Vec<PathBuf> = pgs.iter().map(|p| self.pagina(&p.id)).chain(ids.iter().map(|i| self.arquivo(i))).collect();
            let mut an: Vec<_> = anexos.iter().collect();
            an.sort_by_key(|a| std::cmp::Reverse(a.1.tam));
            an.par_iter().try_for_each(|(a, f)| -> Res<()> {
                let b = f.bytes().map_err(|e| Erro::novo(422, e))?;
                Ok(fs::write(self.arquivo(&a.id), &b)?)
            })?;
            self.diz("Guardando as páginas…", 0.8);
            pgs.par_iter().try_for_each(|p| -> Res<()> { Ok(gravar(&self.pagina(&p.id), &serde_json::to_vec(p)?, false)?) })?;
            let orig = self.pasta.join("originais");
            if !copias.is_empty() || !soltos.is_empty() || tmp.as_ref().is_some_and(|t| t.1) { fs::create_dir_all(&orig)? }
            for (p, n) in &copias {
                let o = orig.join(Self::nome_original(n));
                fs::copy(p, &o)?;
                novos.push(o)
            }
            for (b, n) in &soltos {
                let o = orig.join(Self::nome_original(n));
                fs::write(&o, (**b).as_ref())?;
                novos.push(o)
            }
            // O Windows não apaga um arquivo que ainda esteja mapeado na memória.
            drop((anexos, soltos));
            match &tmp {
                Some((t, true)) => {
                    let o = orig.join(Self::nome_original(&nome));
                    renomear(t, &o)?;
                    novos.push(o)
                }
                Some((t, false)) => fs::remove_file(t)?,
                None => {}
            }
            #[cfg(unix)]
            self.sincroniza(&novos)?;
            // Arquivo por arquivo, isto leva mais tempo do que a importação toda. Pode terminar depois: até lá, só uma queda
            // de energia estragaria as páginas novas, e o .zip escolhido continua onde estava para importar de novo.
            #[cfg(windows)]
            std::thread::spawn(move || {
                for p in novos {
                    // Uma página já apagada ou trocada não precisa mais disto.
                    if let Ok(f) = File::options().write(true).open(p) { let _ = f.sync_all(); }
                }
            });
            Ok(())
        };
        if let Err(e) = guarda() {
            // Nada de importação pela metade.
            for p in &pgs {
                let _ = fs::remove_file(self.pagina(&p.id));
            }
            for i in &ids {
                let _ = fs::remove_file(self.arquivo(i));
            }
            return Err(e);
        }
        rel.nome = nome;
        self.anota(&rel)?;
        Ok(json!({ "relatorio": rel, "paginas": pgs }))
    }
    /// Garante no disco tudo o que foi escrito até aqui, com uma chamada só.
    #[cfg(unix)]
    fn sincroniza(&self, _: &[PathBuf]) -> io::Result<()> {
        rustix::fs::syncfs(File::open(&self.pasta)?).map_err(Into::into)
    }
    /// Garante no disco os arquivos novos. O Windows só faz isso com o disco todo para administradores.
    #[cfg(windows)]
    fn sincroniza(&self, novos: &[PathBuf]) -> io::Result<()> {
        novos.par_iter().try_for_each(|p| match File::options().write(true).open(p) {
            Ok(f) => f.sync_all(),
            // A cópia de um original só de leitura continua só de leitura.
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Ok(()),
            Err(e) => Err(e),
        })
    }
    fn abre_copia(&self, l: Vec<Arquivo>, tmp: Option<PathBuf>) -> Res<Value> {
        let (mut paginas, mut arquivos) = (vec![], vec![]);
        for f in l {
            if let Some(n) = f.path.strip_prefix("paginas/").and_then(|n| n.strip_suffix(".json")) {
                if !id_valido(n) {
                    continue;
                }
                let v: Value = serde_json::from_slice(&f.bytes().map_err(|e| Erro::novo(422, e))?).map_err(|_| Erro::novo(422, format!("A página {n} está danificada nesta cópia.")))?;
                if v["id"].as_str() == Some(n) && serde_json::from_value::<Pagina>(v.clone()).is_ok() { paginas.push(v) }
            } else if f.path.strip_prefix("arquivos/").is_some_and(arq_valido) {
                arquivos.push(f)
            }
        }
        let ja = paginas.iter().filter(|p| self.pagina(p["id"].as_str().unwrap()).exists()).count();
        let k = novo_id();
        let r = json!({ "copia": k, "total": paginas.len(), "ja": ja });
        self.espera.lock().unwrap().insert(k, Copia { paginas, arquivos, tmp });
        Ok(r)
    }
    pub fn restaurar(&self, chave: &str, confirma: bool) -> Res<Value> {
        let Some(c) = self.espera.lock().unwrap().remove(chave) else { return Err(Erro::novo(404, "Escolha a cópia de novo.")) };
        let feito = if confirma {
            self.diz("Guardando os arquivos…", 0.2);
            let novos: Vec<PathBuf> = c.arquivos.iter().map(|f| self.arquivo(base(&f.path))).collect();
            let r = c.arquivos.par_iter().try_for_each(|f| -> Res<()> {
                Ok(gravar(&self.arquivo(base(&f.path)), &f.bytes().map_err(|e| Erro::novo(422, e))?, false)?)
            }).and_then(|_| {
                self.diz("Guardando as páginas…", 0.7);
                for p in c.paginas {
                    self.salvar(p, true)?;
                }
                Ok(self.sincroniza(&novos)?)
            });
            self.diz("", 0.0);
            r
        } else {
            Ok(())
        };
        drop(c.arquivos);
        if let Some(t) = c.tmp { let _ = fs::remove_file(t); }
        feito.map(|_| json!({ "ok": true }))
    }

    /* ---- exportação ---- */
    pub fn zipar(&self, alvo: &Path, arquivos: Vec<(String, PathBuf)>, textos: &[(String, String)]) -> Res<()> {
        let e = |e: zip::result::ZipError| Erro::novo(500, format!("Não foi possível gerar o arquivo: {e}"));
        let mut z = zip::ZipWriter::new(io::BufWriter::new(File::create(alvo)?));
        let o = zip::write::SimpleFileOptions::default().large_file(true);
        let denso = o.compression_method(zip::CompressionMethod::Deflated);
        for (n, t) in textos {
            z.start_file(n, denso).map_err(e)?;
            z.write_all(t.as_bytes())?;
        }
        for (n, p) in arquivos {
            // Fotos, vídeos e PDFs já vêm comprimidos.
            let pronto = matches!(nucleo::texto::ext(&n).as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "heic" | "mp4" | "mov" | "webm" | "mp3" | "m4a" | "zip" | "pdf");
            z.start_file(n, if pronto { o.compression_method(zip::CompressionMethod::Stored) } else { denso }).map_err(e)?;
            io::copy(&mut File::open(p)?, &mut z)?;
        }
        z.finish().map_err(e)?.flush()?;
        Ok(())
    }
    pub fn copia(&self, alvo: &Path) -> Res<()> {
        let _t = self.trava.lock().unwrap();
        let mut v = vec![];
        for s in ["paginas", "arquivos"] {
            v.extend(nomes(&self.pasta.join(s)).into_iter().map(|n| (format!("{s}/{n}"), self.pasta.join(s).join(n))));
        }
        self.zipar(alvo, v, &[("caderno.json".into(), "{\"versao\":1}".into())])
    }
}
fn junta_pasta(p: &Path, nome: &str, o: &mut Vec<(PathBuf, String)>, fundo: usize) -> io::Result<()> {
    if fundo > 60 {
        return Ok(());
    }
    for e in fs::read_dir(p)? {
        let e = e?;
        let (c, t) = (format!("{nome}/{}", e.file_name().to_string_lossy()), e.file_type()?);
        // Atalhos são ignorados: poderiam levar para fora da pasta escolhida.
        if t.is_dir() {
            junta_pasta(&e.path(), &c, o, fundo + 1)?
        } else if t.is_file() {
            o.push((e.path(), c))
        }
    }
    Ok(())
}
