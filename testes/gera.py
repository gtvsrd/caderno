"""Exportações fictícias no formato do Notion (HTML e Markdown+CSV)."""
import zipfile,io,os,struct,zlib,random,sys,hashlib,subprocess
out=sys.argv[1]; os.makedirs(out,exist_ok=True); random.seed(7)
def h(s): return hashlib.md5(s.encode()).hexdigest()
def png(w,ht,rgb,ruido=False):
    r=random.Random(w*ht)
    raw=b''.join(b'\0'+(r.randbytes(w*3) if ruido else bytes(rgb)*w) for _ in range(ht))
    c=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    return b'\x89PNG\r\n\x1a\n'+c(b'IHDR',struct.pack('>IIBBBBB',w,ht,8,2,0,0,0))+c(b'IDAT',zlib.compress(raw,1))+c(b'IEND',b'')
def pag(t,corpo,ic='',props='',cls='page sans'):
    i=f'<div class="page-header-icon undefined"><span class="icon">{ic}</span></div>' if ic else ''
    return f'<html><head><meta charset="utf-8"/><title>{t}</title></head><body><article id="{h(t)}" class="{cls}"><header>{i}<h1 class="page-title">{t}</h1><p class="page-description"></p>{props}</header><div class="page-body">{corpo}</div></article></body></html>'
def zipa(nome,arqs):
    with zipfile.ZipFile(nome,'w',zipfile.ZIP_DEFLATED) as z:
        for k,v in arqs.items(): z.writestr(k,v,compress_type=zipfile.ZIP_STORED if k.endswith(('.png','.mp4','.zip')) else None)
def pequeno():
    a={}; R='Casa '+h('Casa'); V='Viagem ao Pará '+h('v'); D='Tarefas '+h('d')
    ls=[('Comprar pão','A fazer','2026-03-05','12','red'),('Pagar luz','Feito','2026-03-09','150,5','green'),('Ligar para Zé','Fazendo','2026-03-09','3','blue')]
    q=lambda s:s.replace(' ','%20')
    a[R+'.html']=pag('Casa',f'''<h1>Início</h1><p>Olá, <strong>mundo</strong> com <em>acentuação</em> e <code>código</code>.</p>
<ul class="to-do-list"><li><div class="checkbox checkbox-on"></div><span class="to-do-children-checked">Feito já</span></li></ul><ul class="to-do-list"><li><div class="checkbox"></div><span>Falta isto</span></li></ul>
<ul class="toggle"><li><details open=""><summary>Alternante</summary><p>Conteúdo escondido</p></details></li></ul>
<figure class="block-color-gray_background callout" style="white-space:pre-wrap;display:flex"><div style="font-size:1.5em"><span class="icon">💡</span></div><div style="width:100%"><p>Destaque importante</p></div></figure>
<figure class="image"><a href="{q(R)}/foto.png"><img style="width:240px" src="{q(R)}/foto.png"/></a><figcaption>Legenda da foto</figcaption></figure>
<figure id="f1"><div class="source"><a href="{q(R)}/clipe.mp4">{q(R)}/clipe.mp4</a></div></figure>
<pre class="code"><code class="language-Python">print("oi")</code></pre>
<figure class="link-to-page"><a href="{q(R)}/{q(V)}.html">Viagem ao Pará</a></figure>
<a href="{q(R)}/{q(D)}.html">Tarefas</a>''','🏠')
    a[f'{R}/{V}.html']=pag('Viagem ao Pará','<p>Açaí, tacacá e pupunha.</p><blockquote>Citação boa</blockquote><p>Site <a href="https://example.com/x">externo</a></p>','🛶')
    cab='<th>Nome</th><th>Status</th><th>Prazo</th><th>Valor</th>'
    tr=''.join(f'<tr id="{h(n)}"><td class="cell-title"><a href="{q(D)}/{q(n+" "+h(n))}.html">{n}</a></td><td class="cell-s"><span class="status-value select-value-color-{c}">{s}</span></td><td class="cell-p"><time>@{d}</time></td><td class="cell-v">{v}</td></tr>' for n,s,d,v,c in ls)
    a[f'{R}/{D}.html']=pag('Tarefas',f'<table class="collection-content"><thead><tr>{cab}</tr></thead><tbody>{tr}</tbody></table>','✅')
    a[f'{R}/{D}.csv']='\ufeffNome,Status,Prazo,Valor\n'+''.join(f'{n},{s},{d},"{v}"\n' for n,s,d,v,_ in ls)
    for n,s,d,v,c in ls:
        a[f'{R}/{D}/{n} {h(n)}.html']=pag(n,f'<p>Detalhe de {n}</p>','',f'<table class="properties"><tbody><tr class="property-row property-row-status"><th>Status</th><td><span class="status-value select-value-color-{c}">{s}</span></td></tr><tr class="property-row property-row-date"><th>Prazo</th><td><time>@{d}</time></td></tr><tr class="property-row property-row-number"><th>Valor</th><td>{v}</td></tr></tbody></table>')
    a[f'{R}/foto.png']=png(320,200,(220,60,40))
    a[f'{R}/clipe.mp4']=open(os.path.join(os.path.dirname(os.path.abspath(__file__)),'clipe.mp4'),'rb').read()
    zipa(out+'/pequeno.zip',a)
    m={R+'.md':f'# Casa\n\nTexto em **markdown** com ação.\n\n- [x]  pronto\n- [ ]  falta\n\n[Tarefas]({q(R)}/{q(D)}.csv)\n\n![foto]({q(R)}/foto.png)\n',f'{R}/{D}.csv':a[f'{R}/{D}.csv'],f'{R}/foto.png':a[f'{R}/foto.png']}
    for n,s,d,v,_ in ls: m[f'{R}/{D}/{n} {h(n)}.md']=f'# {n}\n\nStatus: {s}\nPrazo: {d}\nValor: {v}\n\nDetalhe de {n}\n'
    zipa(out+'/markdown.zip',m)
def grande():
    pal='o caderno guarda notas de estudo sobre história ciência música viagem receita projeto ideia tarefa rápida leitura coração manhã ação então também código'.split()
    fr=lambda n:' '.join(random.choice(pal) for _ in range(n)).capitalize()+'.'
    a={}
    for r in range(12):
        R=f'Área {r} {h(f"R{r}")}'; corpo=''
        for s in range(72):
            t=f'Página {r}-{s}'; n=f'{t} {h(t)}'; im=''
            if s%8==0:
                a[f'{R}/{n}/foto.png']=png(460,420,(0,0,0),True); im=f'<figure class="image"><a href="{n}/foto.png"><img src="{n}/foto.png"/></a></figure>'.replace(' ','%20').replace('figure%20class','figure class').replace('a%20href','a href').replace('img%20src','img src')
            a[f'{R}/{n}.html']=pag(t,''.join(f'<h2>{fr(4)}</h2><p>{fr(60)}</p><ul class="bulleted_list"><li>{fr(12)}</li><li>{fr(9)}</li></ul>' for _ in range(9))+im)
            corpo+=f'<figure class="link-to-page"><a href="{R}/{n}.html">{t}</a></figure>'.replace(f'{R}/{n}',f'{R}/{n}'.replace(' ','%20'))
        a[R+'.html']=pag(f'Área {r}',corpo,'📁')
    b=io.BytesIO(); zipa(b,a)
    zipa(out+'/grande.zip',{'Export-1-Part-1.zip':b.getvalue()})
pequeno(); grande()
open(out+'/ruim.zip','wb').write(b'isto nao e um zip')
