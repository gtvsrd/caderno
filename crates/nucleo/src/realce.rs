//! Cores para blocos de código: comentários, textos, números e palavras da linguagem.
use crate::texto::esc;

const C: &str = "auto break case catch char class const continue default delete do double else enum export extends extern false final finally float for goto if implements import in inline instanceof int interface long namespace new null nullptr operator override package private protected public return short signed sizeof static struct super switch template this throw throws true try typedef typename union unsigned using var virtual void volatile while bool boolean string decimal foreach async await get set out ref readonly sealed base object is as yield let of function typeof undefined debugger type declare keyof abstract";
const RUST: &str = "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while i8 i16 i32 i64 u8 u16 u32 u64 usize isize f32 f64 bool str char String Vec Option Result";
const GO: &str = "break case chan const continue default defer else fallthrough for func go goto if import interface map package range return select struct switch type var true false nil string int int64 float64 bool byte error rune";
const PY: &str = "and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return True try while with yield self print";
const SH: &str = "if then else elif fi for while until do done case esac function in return exit export local readonly set unset echo cd source alias true false";
const SQL: &str = "select from where insert into values update set delete create table alter drop index view join left right inner outer full on as and or not null is in like between group by order having limit offset union all distinct primary key foreign references default case when then else end count sum avg min max with asc desc int integer varchar text date begin commit";
const RB: &str = "alias and begin break case class def defined do else elsif end ensure false for if in module next nil not or redo rescue retry return self super then true undef unless until when while yield puts require attr_accessor";
const ML: &str = "function end if elseif else for while switch case otherwise return break continue global persistent try catch true false zeros ones size length plot figure hold";

struct Regra {
    linha: &'static [&'static str],
    bloco: Option<(&'static str, &'static str)>,
    aspas: &'static str,
    palavras: &'static str,
    sem_caixa: bool,
}
fn regra(l: &str) -> Option<Regra> {
    let r = |linha, bloco, aspas, palavras, sem_caixa| Some(Regra { linha, bloco, aspas, palavras, sem_caixa });
    let c = Some(("/*", "*/"));
    match l {
        "javascript" | "js" | "jsx" | "typescript" | "ts" | "tsx" | "java" | "c" | "cpp" | "c++" | "csharp" | "c#" | "cs" | "kotlin" | "swift" | "dart" | "scala" | "objectivec" => r(&["//"], c, "\"'`", C, false),
        "php" => r(&["//", "#"], c, "\"'", C, false),
        "rust" | "rs" => r(&["//"], c, "\"", RUST, false),
        "go" | "golang" => r(&["//"], c, "\"'`", GO, false),
        "python" | "py" => r(&["#"], Some(("\"\"\"", "\"\"\"")), "\"'", PY, false),
        "bash" | "sh" | "shell" | "zsh" | "powershell" | "docker" | "dockerfile" | "makefile" => r(&["#"], None, "\"'", SH, false),
        "sql" | "mysql" | "postgresql" => r(&["--"], c, "'\"", SQL, true),
        "ruby" | "rb" => r(&["#"], None, "\"'", RB, false),
        "yaml" | "yml" | "toml" | "ini" | "r" | "perl" => r(&["#"], None, "\"'", "true false null yes no function if else for while return NULL TRUE FALSE", false),
        "json" => r(&[], None, "\"", "true false null", false),
        "css" | "scss" | "less" => r(&[], c, "\"'", "important inherit none auto block flex grid absolute relative fixed media import", false),
        "html" | "xml" | "markup" => r(&[], Some(("<!--", "-->")), "\"'", "", false),
        "matlab" | "octave" => r(&["%"], None, "\"", ML, false),
        "latex" | "tex" => r(&["%"], None, "", "", false),
        _ => None,
    }
}
/// HTML com as cores, ou `None` se a linguagem não for conhecida.
pub fn realca(s: &str, ling: &str) -> Option<String> {
    let r = regra(ling)?;
    let pal: Vec<&str> = r.palavras.split(' ').collect();
    let mut o = String::with_capacity(s.len() * 2);
    let mut poe = |cls: &str, t: &str| {
        o.push_str(&format!("<span class=\"hljs-{cls}\">"));
        o.push_str(&esc(t));
        o.push_str("</span>");
        std::mem::take(&mut o)
    };
    let mut saida = String::new();
    let (mut i, mut antes) = (0, ' ');
    while i < s.len() {
        let t = &s[i..];
        let c = t.chars().next().unwrap();
        let (cls, n) = if let Some((a, b)) = r.bloco.filter(|b| t.starts_with(b.0)) {
            ("comment", t[a.len()..].find(b).map_or(t.len(), |k| a.len() + k + b.len()))
        } else if r.linha.iter().any(|m| t.starts_with(m)) && !(c == '#' && !antes.is_whitespace()) {
            ("comment", t.find('\n').unwrap_or(t.len()))
        } else if r.aspas.contains(c) {
            let (mut n, mut pula) = (t.len(), false);
            for (k, x) in t.char_indices().skip(1) {
                if pula { pula = false } else if x == '\\' { pula = true } else if x == c { n = k + 1; break } else if x == '\n' && c != '`' { n = k; break }
            }
            ("string", n)
        } else if c.is_ascii_digit() && !antes.is_alphanumeric() && antes != '_' {
            ("number", t.find(|x: char| !(x.is_ascii_alphanumeric() || x == '.' || x == '_')).unwrap_or(t.len()))
        } else if c.is_alphabetic() || c == '_' {
            let n = t.find(|x: char| !(x.is_alphanumeric() || x == '_')).unwrap_or(t.len());
            let w = &t[..n];
            let chave = if r.sem_caixa { pal.contains(&w.to_lowercase().as_str()) } else { pal.contains(&w) };
            (if chave { "keyword" } else if t[n..].starts_with('(') { "title" } else { "" }, n)
        } else {
            ("", c.len_utf8())
        };
        let w = &t[..n];
        saida.push_str(&if cls.is_empty() { esc(w) } else { poe(cls, w) });
        antes = w.chars().last().unwrap_or(' ');
        i += n;
    }
    Some(saida)
}

#[cfg(test)]
mod testes {
    #[test]
    fn preserva_o_texto() {
        for (s, l) in [("let x = \"a\\\"é\"; // fim\n/* sem fim", "rust"), ("select 'ção' -- x", "sql"), ("<a href=\"x\">é</a>", "html"), ("a = 'aberta\n1.5e3", "python")] {
            let h = super::realca(s, l).unwrap();
            let d = crate::dom::Dom::ler(&format!("<body><pre>{h}</pre>"));
            assert_eq!(d.conteudo(d.corpo()), s);
        }
        assert!(super::realca("x", "klingon").is_none());
    }
}
