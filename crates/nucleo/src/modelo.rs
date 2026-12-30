//! O formato das páginas em disco. É o mesmo da versão anterior do Caderno.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Figura {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub f: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub u: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Opcao {
    pub v: String,
    #[serde(default)]
    pub c: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Coluna {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type", default)]
    pub tipo: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opts: Option<Vec<Opcao>>,
}
impl Coluna {
    pub fn opcoes(&self) -> &[Opcao] {
        self.opts.as_deref().unwrap_or(&[])
    }
    pub fn de_opcao(&self) -> bool {
        self.tipo == "select" || self.tipo == "multi"
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ordem {
    pub c: String,
    pub d: f64,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Filtro {
    pub c: String,
    pub op: String,
    #[serde(default)]
    pub v: Value,
}
impl Filtro {
    pub fn valor(&self) -> &str {
        self.v.as_str().unwrap_or("")
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Visao {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "type", default)]
    pub tipo: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<Ordem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<Filtro>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<String>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub w: Map<String, Value>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Banco {
    #[serde(default)]
    pub titulo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tpos: Option<usize>,
    #[serde(default)]
    pub cols: Vec<Coluna>,
    #[serde(default)]
    pub views: Vec<Visao>,
}
pub type Props = Map<String, Value>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pagina {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub ord: f64,
    #[serde(default)]
    pub html: String,
    #[serde(default)]
    pub cr: f64,
    #[serde(default)]
    pub up: f64,
    #[serde(default)]
    pub rev: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<Figura>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<Figura>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub props: Option<Props>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub db: Option<Banco>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fav: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trash: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub larga: bool,
    /// Campos que esta versão não conhece são mantidos como estão.
    #[serde(flatten)]
    pub resto: Map<String, Value>,
}
impl Pagina {
    pub fn nome(&self) -> &str {
        if self.title.is_empty() { "Sem título" } else { &self.title }
    }
    pub fn prop(&self, c: &str) -> &Value {
        self.props.as_ref().and_then(|p| p.get(c)).unwrap_or(&Value::Null)
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aviso {
    pub tipo: String,
    pub texto: String,
    #[serde(default)]
    pub pagina: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Anexo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub size: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Relatorio {
    #[serde(default)]
    pub nome: String,
    #[serde(default)]
    pub quando: f64,
    #[serde(default)]
    pub paginas: usize,
    #[serde(default)]
    pub bancos: usize,
    #[serde(default)]
    pub linhas: usize,
    #[serde(default)]
    pub arquivos: usize,
    #[serde(default)]
    pub avisos: Vec<Aviso>,
    #[serde(default)]
    pub soltos: Vec<Anexo>,
    #[serde(default)]
    pub raizes: Vec<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Tudo {
    pub paginas: Vec<Pagina>,
    #[serde(default)]
    pub ilegiveis: Vec<String>,
    pub pasta: String,
    #[serde(default)]
    pub relatorios: Vec<Relatorio>,
    /// Verdadeiro quando o Caderno roda na própria janela, e não em um navegador.
    #[serde(default)]
    pub janela: bool,
}
