//! Markdown do Notion → HTML.
use crate::{dom::Dom, texto::emoji_inicial};
use comrak::{Options, markdown_to_html};

fn opcoes() -> Options<'static> {
    let mut o = Options::default();
    o.extension.strikethrough = true;
    o.extension.table = true;
    o.extension.autolink = true;
    o.extension.tasklist = true;
    o.extension.math_dollars = true;
    o.render.hardbreaks = true;
    o.render.r#unsafe = true;
    o
}
/// O Notion exporta destaques como `<aside>`, com Markdown dentro. Linhas em branco em volta fazem esse conteúdo ser lido.
fn separa_destaques(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 64);
    let mut cerca: Option<String> = None;
    for l in s.split('\n') {
        let t = l.trim_start();
        let recuo = &l[..l.len() - t.len()];
        if let Some(c) = &cerca {
            if t.starts_with(c.as_str()) && t.trim_end().chars().all(|x| c.starts_with(x)) { cerca = None }
            o.push_str(l);
        } else if t.starts_with("```") || t.starts_with("~~~") {
            let c = t.chars().next().unwrap();
            cerca = Some(t.chars().take_while(|&x| x == c).collect());
            o.push_str(l);
        } else if t.contains("<aside>") || t.contains("</aside>") {
            let u = t.replace("<aside>", &format!("\n\n{recuo}<aside>\n\n{recuo}")).replace("</aside>", &format!("\n\n{recuo}</aside>\n\n{recuo}"));
            o.push_str(recuo);
            o.push_str(&u);
        } else {
            o.push_str(l);
        }
        o.push('\n');
    }
    o
}
/// Devolve a árvore pronta; o conteúdo está em `corpo()`.
pub fn ler(s: &str) -> Dom {
    let s = s.replace('\r', "");
    let h = markdown_to_html(&if s.contains("<aside>") { separa_destaques(&s) } else { s }, &opcoes());
    let mut d = Dom::ler(&format!("<body>{h}"));
    let b = d.corpo();
    for n in d.todos(b, |d, n| d.attr(n, "data-math-style").is_some()) {
        d.poe_attr(n, "class", "tex");
        if d.attr(n, "data-math-style") == Some("display") {
            // Uma fórmula sozinha no parágrafo é um bloco.
            if let Some(p) = d.pai(n).filter(|&p| d.e(p, "p") && d.conteudo(p).trim() == d.conteudo(n).trim()) {
                let div = d.el("div", &[("class", "tex")], vec![]);
                let k = d.filhos(n).to_vec();
                d.poe(div, k);
                let (pai, i) = (d.pai(p).unwrap(), d.indice(p).unwrap());
                d.solta(p);
                d.poe_em(pai, i, vec![div]);
            }
        }
    }
    for a in d.todos(b, |d, n| d.e(n, "aside")) {
        let Some(p) = d.elementos(a).next() else { continue };
        let ini = if d.e(p, "p") { d.filhos(p).iter().copied().find(|&x| d.dado(x).is_none_or(|t| !t.trim().is_empty())) } else { None };
        let Some(ini) = ini else { continue };
        let ico = if d.e(ini, "img") {
            d.solta(ini);
            Some(ini)
        } else if let Some(t) = d.dado(ini).map(|t| t.trim_start().to_string()) {
            emoji_inicial(&t).map(|k| {
                *d.dado_mut(ini).unwrap() = t[k..].trim_start().into();
                d.texto(&t[..k])
            })
        } else {
            None
        };
        if let Some(i) = ico {
            let s = d.el("span", &[("class", "icon")], vec![i]);
            d.poe_em(a, 0, vec![s]);
            if d.conteudo(p).trim().is_empty() && d.busca(p, |d, n| d.e(n, "img")).is_none() { d.solta(p) }
        }
    }
    d
}

#[cfg(test)]
mod testes {
    fn h(s: &str) -> String {
        let d = super::ler(s);
        d.html_de_dentro(d.corpo()).replace('\n', "")
    }
    #[test]
    fn notion() {
        assert_eq!(h("<aside>\n💡 oi **b**\n\n- x\n</aside>"), "<aside><span class=\"icon\">💡</span><p>oi <strong>b</strong></p><ul><li>x</li></ul></aside>");
        assert_eq!(h("$$\na^2\n$$"), "<div class=\"tex\">a^2</div>");
        assert!(h("custa $5 e $6").contains("$5 e $6"));
        assert!(h("a\nb").contains("<br>"));
        assert!(h("```\n<aside>\n```").contains("&lt;aside&gt;"));
    }
}
