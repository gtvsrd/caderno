//! Leitura de .zip na memória, sem copiar o que não precisa.
use crate::texto::{base, ext, nfc};
use std::{borrow::Cow, sync::Arc};

/// Conteúdo de origem: um vetor na memória ou um arquivo mapeado do disco.
pub type Bytes = Arc<dyn AsRef<[u8]> + Send + Sync>;
/// Um pedaço de outra origem, sem copiar.
pub struct Fatia(pub Bytes, pub usize, pub usize);
impl AsRef<[u8]> for Fatia {
    fn as_ref(&self) -> &[u8] {
        &tudo(&self.0)[self.1..self.1 + self.2]
    }
}
fn tudo(b: &Bytes) -> &[u8] {
    (**b).as_ref()
}
#[derive(Clone)]
pub enum Dado {
    /// Bytes prontos: (origem, começo, tamanho).
    Cru(Bytes, usize, usize),
    /// Comprimido com deflate: (origem, começo, tamanho, tamanho final).
    Deflate(Bytes, usize, usize, usize),
}
#[derive(Clone)]
pub struct Arquivo {
    pub path: String,
    pub tam: usize,
    pub dado: Dado,
}
impl Arquivo {
    pub fn novo(path: &str, dados: Vec<u8>) -> Self {
        Self::de(path, Arc::new(dados))
    }
    pub fn de(path: &str, dados: Bytes) -> Self {
        let n = tudo(&dados).len();
        Self { path: nfc(path).into(), tam: n, dado: Dado::Cru(dados, 0, n) }
    }
    pub fn bytes(&self) -> Result<Cow<'_, [u8]>, String> {
        match &self.dado {
            Dado::Cru(o, i, n) => Ok(Cow::Borrowed(&tudo(o)[*i..*i + *n])),
            Dado::Deflate(o, i, n, t) => {
                let mut s = vec![0; *t];
                let k = libdeflater::Decompressor::new().deflate_decompress(&tudo(o)[*i..*i + *n], &mut s).map_err(|_| format!("O arquivo “{}” está danificado dentro do .zip", base(&self.path)))?;
                s.truncate(k);
                Ok(Cow::Owned(s))
            }
        }
    }
    pub fn texto(&self) -> Result<String, String> {
        let b = self.bytes()?;
        let s = match std::str::from_utf8(&b) {
            Ok(s) => s.to_string(),
            Err(_) => String::from_utf8_lossy(&b).into_owned(),
        };
        Ok(s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s))
    }
}
const INVALIDO: &str = "Este arquivo não é um .zip válido ou está incompleto. Tente baixar a exportação de novo.";
/// Tamanho máximo que um .zip pode ocupar depois de aberto em relação ao que declara: protege contra arquivos maliciosos.
const TETO: usize = 1 << 33;

pub fn abrir(origem: Bytes) -> Result<Vec<Arquivo>, String> {
    let o = tudo(&origem);
    let n = |p: usize, k: usize| -> Result<u64, String> {
        let b = o.get(p..p + k).ok_or(INVALIDO)?;
        Ok(b.iter().rev().fold(0, |a, &x| a << 8 | x as u64))
    };
    let ini = o.len().saturating_sub(65557);
    let e = (ini..o.len().saturating_sub(21)).rev().find(|&i| o[i..].starts_with(b"PK\x05\x06")).ok_or(INVALIDO)?;
    let (mut cs, mut co) = (n(e + 12, 4)?, n(e + 16, 4)?);
    if (cs == 0xffff_ffff || co == 0xffff_ffff || n(e + 10, 2)? == 0xffff) && e >= 20 && n(e - 20, 4)? == 0x0706_4b50 {
        let at = n(e - 12, 8)? as usize;
        cs = n(at + 40, 8)?;
        co = n(at + 48, 8)?;
    }
    let (mut p, fim) = (co as usize, (co.saturating_add(cs) as usize).min(o.len()));
    let (mut v, mut soma) = (vec![], 0usize);
    while p + 46 <= fim && n(p, 4)? == 0x0201_4b50 {
        let (marcas, metodo) = (n(p + 8, 2)?, n(p + 10, 2)?);
        let (nn, nx, nc) = (n(p + 28, 2)? as usize, n(p + 30, 2)? as usize, n(p + 32, 2)? as usize);
        let (mut zs, mut us, mut off) = (n(p + 20, 4)?, n(p + 24, 4)?, n(p + 42, 4)?);
        let cru = o.get(p + 46..p + 46 + nn).ok_or(INVALIDO)?;
        let nome = std::str::from_utf8(cru).map(str::to_string).unwrap_or_else(|_| cru.iter().map(|&b| b as char).collect());
        let (mut q, qf) = (p + 46 + nn, p + 46 + nn + nx);
        while q + 4 <= qf {
            let (id, len) = (n(q, 2)?, n(q + 2, 2)? as usize);
            if id == 1 {
                let mut r = q + 4;
                for x in [&mut us, &mut zs, &mut off] {
                    if *x == 0xffff_ffff {
                        *x = n(r, 8)?;
                        r += 8;
                    }
                }
            }
            q += 4 + len;
        }
        p += 46 + nn + nx + nc;
        if nome.ends_with(['/', '\\']) {
            continue;
        }
        if marcas & 1 == 1 {
            return Err("Este .zip está protegido por senha. Descompacte-o e escolha a pasta.".into());
        }
        let l = off as usize;
        let s = l + 30 + n(l.checked_add(26).ok_or(INVALIDO)?, 2)? as usize + n(l + 28, 2)? as usize;
        let (zs, us) = (zs as usize, us as usize);
        if s.checked_add(zs).is_none_or(|f| f > o.len()) {
            return Err(INVALIDO.into());
        }
        soma = soma.saturating_add(us);
        if soma > TETO || us / 1100 > zs + 64 {
            return Err(format!("O arquivo “{}” declara um tamanho que não é possível. O .zip pode estar corrompido.", base(&nome)));
        }
        let dado = match metodo {
            0 => Dado::Cru(origem.clone(), s, zs),
            8 => Dado::Deflate(origem.clone(), s, zs, us),
            _ => return Err(format!("Compressão não suportada em {nome}")),
        };
        v.push(Arquivo { path: nfc(&nome.replace('\\', "/")).into(), tam: us, dado });
    }
    Ok(v)
}
/// Abre os .zip escolhidos e as partes que o Notion põe dentro deles.
pub fn expandir(fontes: Vec<Arquivo>, topo: bool) -> Result<Vec<Arquivo>, String> {
    let mut v = vec![];
    for f in fontes {
        if topo && ext(&f.path) == "zip" {
            let dados: Bytes = match &f.dado {
                Dado::Cru(o, i, n) => Arc::new(Fatia(o.clone(), *i, *n)),
                _ => Arc::new(f.bytes()?.into_owned()),
            };
            let l = abrir(dados)?;
            let docs = l.iter().any(|f| matches!(ext(&f.path).as_str(), "md" | "html" | "csv"));
            for g in l {
                let b = base(&g.path);
                let parte = !docs || b.contains("ExportBlock") || b.rsplit_once("Part-").is_some_and(|(_, r)| r.trim_end_matches(".zip").bytes().all(|b| b.is_ascii_digit()));
                v.extend(expandir(vec![g], parte)?);
            }
        } else {
            v.push(f);
        }
    }
    v.retain(|f| !f.path.split('/').any(|p| p.starts_with("__MACOSX") || p.starts_with(".DS_Store") || p.starts_with("._")));
    Ok(v)
}
