"""Testes do servidor. Uso: api.py BINÁRIO FIXTURES PASTA"""
import sys,os,json,http.client,subprocess,time,shutil,zipfile,io,threading
B,F,T=sys.argv[1:4]; shutil.rmtree(T,1); os.makedirs(T); P=18100; n=[0,0]
def ok(t,c,x=''):
    n[not c]+=1
    if not c: print('FALHOU',t,x)
def sobe():
    p=subprocess.Popen([B,'--servidor','--porta',str(P),'--dados',T+'/d'],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE)
    for _ in range(100):
        try: r('GET','/'); return p
        except OSError: time.sleep(.03)
def r(m,u,c=None,h=None,cab=True,raw=False):
    k=http.client.HTTPConnection('127.0.0.1',P,timeout=20)
    hd={'X-Caderno':'1'} if cab else {}; hd.update(h or {})
    if isinstance(c,(dict,list)): c=json.dumps(c).encode()
    k.request(m,u,c,hd); a=k.getresponse(); d=a.read(); a.d=d
    if not raw:
        try: a.j=json.loads(d)
        except Exception: a.j=None
    return a
p=sobe()
ok('tela',r('GET','/').status==200); ok('wasm',r('GET','/tela_bg.wasm').getheader('Content-Type')=='application/wasm')
ok('csp',"script-src 'self' 'wasm-unsafe-eval'" in r('GET','/').getheader('Content-Security-Policy'))
# segurança
ok('sem cabeçalho',r('GET','/api/tudo',cab=False).status==403)
ok('host falso',r('GET','/api/tudo',h={'Host':'mal.example'}).status==403)
ok('origem falsa',r('GET','/api/tudo',h={'Origin':'http://mal.example'}).status==403)
ok('origem certa',r('GET','/api/tudo',h={'Origin':f'http://127.0.0.1:{P}'}).status==200)
for u in ['/arquivo/../paginas','/arquivo/..%2f..%2fetc%2fpasswd','/../../etc/passwd','/api/pagina/..%2fx','/arquivo/%00abcdef.png']:
    ok('caminho '+u,r('GET',u).status in(403,404,405),r('GET',u).status)
ok('método',r('POST','/').status==405); ok('focar sem janela',r('POST','/api/focar').status==404); ok('api inexistente',r('GET','/api/nada').status==404)
# páginas
pg={'id':'aaaaaaaaaa','title':'Olá','html':'<p>um</p>','ord':1,'rev':0,'desconhecido':{'x':1}}
a=r('PUT','/api/pagina/aaaaaaaaaa',pg); ok('salva',a.j=={'rev':1},a.d)
ok('conflito',(x:=r('PUT','/api/pagina/aaaaaaaaaa',pg)).status==409 and x.j['pagina']['rev']==1)
pg.update(rev=1,html='<p>dois</p>'); ok('salva 2',r('PUT','/api/pagina/aaaaaaaaaa',pg).j=={'rev':2})
hs=r('GET','/api/historico/aaaaaaaaaa').j; ok('histórico',len(hs)==1)
ok('versão',r('GET',f'/api/historico/aaaaaaaaaa/{hs[0]}').j['html']=='<p>um</p>')
pg.update(rev=2,html='<p>três</p>'); r('PUT','/api/pagina/aaaaaaaaaa',pg); ok('intervalo do histórico',len(r('GET','/api/historico/aaaaaaaaaa').j)==1)
pg.update(rev=3,html='<p>q</p>',_guardar=True); r('PUT','/api/pagina/aaaaaaaaaa',pg); pg.pop('_guardar'); ok('guardar forçado',len(r('GET','/api/historico/aaaaaaaaaa').j)==2)
t=[x for x in r('GET','/api/tudo').j['paginas'] if x['id']=='aaaaaaaaaa'][0]; ok('campo desconhecido fica',t['desconhecido']=={'x':1}); ok('_guardar não fica','_guardar' not in t)
ok('id trocado',r('PUT','/api/pagina/bbbbbbbbbb',pg).status==400); ok('tipo errado',r('PUT','/api/pagina/aaaaaaaaaa',{**pg,'title':5}).status==400); ok('json ruim',r('PUT','/api/pagina/aaaaaaaaaa',b'{').status==400)
# concorrência: só uma vence por revisão
rs=[]; c0={**pg,'rev':4}; ts=[threading.Thread(target=lambda i=i:rs.append(r('PUT','/api/pagina/aaaaaaaaaa',{**c0,'title':str(i)}).status)) for i in range(10)]
[x.start() for x in ts];[x.join() for x in ts]; ok('concorrência',sorted(rs)==[200]+[409]*9,rs)
# arquivos
d=os.urandom(5000); ok('envia',r('PUT','/api/arquivo/anexo12345.png',d).status==200); a=r('GET','/arquivo/anexo12345.png'); ok('lê',a.d==d and a.getheader('Content-Type')=='image/png')
a=r('GET','/arquivo/anexo12345.png',h={'Range':'bytes=10-19'}); ok('faixa',a.status==206 and a.d==d[10:20]); ok('faixa final',r('GET','/arquivo/anexo12345.png',h={'Range':'bytes=-5'}).d==d[-5:]); ok('faixa ruim',r('GET','/arquivo/anexo12345.png',h={'Range':'bytes=9999-'}).status==416)
r('PUT','/api/arquivo/perigo1234.html',b'<script>1</script>'); a=r('GET','/arquivo/perigo1234.html'); ok('html é texto',a.getheader('Content-Type').startswith('text/plain') and 'sandbox' in a.getheader('Content-Security-Policy'))
r('PUT','/api/arquivo/desenho123.svg',b'<svg/>'); ok('svg isolado','sandbox' in r('GET','/arquivo/desenho123.svg').getheader('Content-Security-Policy'))
# importação
z=open(F+'/pequeno.zip','rb').read(); a=r('POST','/api/importar?nome=pequeno.zip&ord=5',z); R=a.j['relatorio']; ok('importa',(R['paginas'],R['bancos'],R['linhas'],R['arquivos'])==(2,1,3,2),R); ok('sem avisos',R['avisos']==[],R['avisos'])
o=[x for x in os.listdir(T+'/d/originais')]; ok('original guardado',len(o)==1 and open(T+'/d/originais/'+o[0],'rb').read()==z)
ps={x['title']:x for x in a.j['paginas']}; ok('títulos',{'Casa','Viagem ao Pará','Tarefas','Pagar luz'}<=set(ps)); ok('acento','Açaí, tacacá' in ps['Viagem ao Pará']['html'])
db=ps['Tarefas']['db']; ok('tipos',{c['name']:c['type'] for c in db['cols']}=={'Status':'select','Prazo':'date','Valor':'num'},db['cols'])
ant=len(os.listdir(T+'/d/paginas')); a=r('POST','/api/importar?nome=x.zip',b'lixo'); ok('zip ruim',a.status==422 and 'zip' in a.j['erro']); a=r('POST','/api/importar?nome=x.zip',z[:len(z)//2]); ok('zip cortado',a.status==422,a.status)
ok('nada pela metade',len(os.listdir(T+'/d/paginas'))==ant and not [x for x in os.listdir(T+'/d/originais') if x.startswith('.tmp')])
b=io.BytesIO(); zz=zipfile.ZipFile(b,'w'); zz.writestr('../../fora.html','x'); zz.writestr('a.txt','x'); zz.close(); ok('zip malicioso',r('POST','/api/importar?nome=x.zip',b.getvalue()).status in(200,422) and not os.path.exists(T+'/fora.html'))
i=json.dumps([['P/a.md',9],['P/b.md',4]]).encode(); a=r('POST','/api/importar?ord=1',len(i).to_bytes(4,'little')+i+b'# A\n\noi\n'+b' '+b'# B\n'); ok('pasta',a.status==200 and a.j['relatorio']['paginas']==2,a.d[:200])
ok('pacote ruim',r('POST','/api/importar',b'\xff\xff\xff\xffx').status==400)
# cópia e restauração
c=r('POST','/api/copia',{'nome':'c.zip'},raw=True); ok('cópia',c.status==200 and zipfile.ZipFile(io.BytesIO(c.d)).testzip() is None)
antes={x['id']:(x['title'],x['html']) for x in r('GET','/api/tudo').j['paginas']}
ok('excluir sem confirmar',r('DELETE','/api/tudo',{'confirma':'sim'}).status==400)
open(T+'/d/meu.txt','w').write('fica'); a=r('DELETE','/api/tudo',{'confirma':'EXCLUIR'}); ok('excluir',a.j=={'ok':True,'completo':True}); ok('vazio',r('GET','/api/tudo').j['paginas']==[]); ok('arquivo alheio fica',os.path.exists(T+'/d/meu.txt')); ok('originais somem',not os.path.exists(T+'/d/originais'))
a=r('POST','/api/importar?nome=c.zip',c.d); ok('reconhece cópia',a.j.get('total')==len(antes),a.d[:200]); ok('restaura',r('POST','/api/restaurar',{'copia':a.j['copia'],'confirma':True}).status==200)
ok('tudo voltou',{x['id']:(x['title'],x['html']) for x in r('GET','/api/tudo').j['paginas']}==antes); ok('anexo voltou',r('GET','/arquivo/anexo12345.png').d==d); ok('chave usada',r('POST','/api/restaurar',{'copia':a.j['copia'],'confirma':True}).status==404)
a=r('POST','/api/zip',{'nome':'e.zip','textos':{'a.md':'é'},'anexos':{'f.png':'anexo12345.png','g':'../x'}}); q=zipfile.ZipFile(io.BytesIO(a.d)); ok('zip',sorted(q.namelist())==['a.md','f.png'] and q.read('f.png')==d)
# excluir tudo com um arquivo ainda sendo lido (no Windows, a pasta dele não pode ser movida inteira)
gr=os.urandom(1<<20)*40; r('PUT','/api/arquivo/grande12345.mp4',gr); k=http.client.HTTPConnection('127.0.0.1',P,timeout=20); k.request('GET','/arquivo/grande12345.mp4'); g=k.getresponse(); g.read(10)
c=r('POST','/api/copia',{'nome':'c.zip'}).d; a=r('DELETE','/api/tudo',{'confirma':'EXCLUIR'}); ok('excluir com arquivo em uso',a.status==200 and r('GET','/api/tudo').j['paginas']==[] and os.listdir(T+'/d/arquivos')==[],a.d); g.close(); k.close()
a=r('POST','/api/importar?nome=c.zip',c); r('POST','/api/restaurar',{'copia':a.j['copia'],'confirma':True}); ok('voltou de novo',{x['id'] for x in r('GET','/api/tudo').j['paginas']}==set(antes) and not [x for x in os.listdir(T+'/d/originais') if x.startswith('.tmp')])
a=r('POST','/api/importar?nome=c.zip',c); r('POST','/api/restaurar',{'copia':a.j['copia'],'confirma':False}); ok('cópia recusada some',not [x for x in os.listdir(T+'/d/originais') if x.startswith('.tmp')])
ok('apaga',r('DELETE','/api/pagina/aaaaaaaaaa').status==200 and 'aaaaaaaaaa' not in str(os.listdir(T+'/d/paginas')))
ok('segundo na mesma pasta',subprocess.run([B,'--servidor','--porta',str(P+1),'--dados',T+'/d'],capture_output=True).returncode==1)
open(T+'/d/paginas/quebrada123.json','w').write('{'); ok('página ilegível avisa',r('GET','/api/tudo').j['ilegiveis']==['quebrada123.json'])
p.kill(); p.wait(); p=sobe(); ok('depois de matar',len(r('GET','/api/tudo').j['paginas'])==len(antes)-1); p.terminate()
ok('opção ruim',subprocess.run([B,'--xyz'],capture_output=True).returncode==1); ok('versão','Caderno 1' in subprocess.run([B,'--versao'],capture_output=True,text=True).stdout)
so=T+'/só leitura.zip'; shutil.copy(F+'/pequeno.zip',so); os.chmod(so,0o444); q=subprocess.run([B,'--dados',T+'/e','--importar',so],capture_output=True); ok('original só de leitura',q.returncode==0 and '0 avisos' in q.stdout.decode(),q)
print(f'API: {n[0]} passaram, {n[1]} falharam')
sys.exit(n[1]>0)
