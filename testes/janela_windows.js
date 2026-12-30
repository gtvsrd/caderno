// Testa a janela do Windows com teclado e seletor de arquivos de verdade.
// Uso: node janela_windows.js caderno.exe FIXTURES PASTA
const {chromium}=require('playwright'),{spawn,spawnSync}=require('child_process'),fs=require('fs'),path=require('path'),http=require('http');
const [,,B,F,T]=process.argv.map((x,i)=>i>1?path.resolve(x):x),D=path.join(T,'notas ação');
fs.rmSync(T,{recursive:true,force:true});fs.mkdirSync(T,{recursive:true});
const n=[0,0],ok=(t,v,x)=>{n[+!v]++;console.log(v?'ok    ':'FALHOU',t,v?'':x??'')},dorme=ms=>new Promise(r=>setTimeout(r,ms));
const ps=c=>{const r=spawnSync('powershell',['-NoProfile','-NonInteractive','-Command','[Console]::OutputEncoding=[Text.Encoding]::UTF8;Add-Type -AssemblyName System.Windows.Forms,System.Drawing;'+c],{encoding:'utf8'});if(r.stderr)console.log(r.stderr.slice(0,400));return r.stdout.trim()};
const foto=q=>ps(`$b=[Windows.Forms.Screen]::PrimaryScreen.Bounds;$i=New-Object Drawing.Bitmap $b.Width,$b.Height;[Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size);$i.Save('${path.join(T,q+'.png')}')`);
const teclas=s=>ps(`[Windows.Forms.SendKeys]::SendWait('${s.replace(/'/g,"''")}')`);
const env={...process.env,WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-port=9333'};
const porta=()=>+fs.readFileSync(path.join(D,'.porta'),'utf8');
const tudo=()=>new Promise((r,j)=>{const q=http.request({port:porta(),path:'/api/tudo',headers:{'X-Caderno':'1'}},a=>{let s='';a.on('data',d=>s+=d);a.on('end',()=>r(JSON.parse(s)))});q.on('error',j);q.end()});
const disco=()=>fs.readdirSync(path.join(D,'paginas')).map(x=>JSON.parse(fs.readFileSync(path.join(D,'paginas',x),'utf8')));
const quantos=()=>+ps("@(Get-Process caderno -ErrorAction SilentlyContinue).Count");
const saiu=p=>p.exitCode!==null?Promise.resolve(p.exitCode):Promise.race([new Promise(r=>p.on('exit',r)),dorme(15000).then(()=>'não saiu')]);
async function abre(){
  const t=Date.now(),pr=spawn(B,['--dados',D],{env,stdio:'ignore'});let br;
  for(let i=0;i<150&&!br;i++){try{br=await chromium.connectOverCDP('http://127.0.0.1:9333',{timeout:2000})}catch{await dorme(100)}}
  if(!br)throw Error('a tela não abriu');
  let p;for(let i=0;i<100&&!p;i++){p=br.contexts()[0]?.pages().find(x=>x.url().startsWith('http://127.0.0.1'));if(!p)await dorme(100)}
  p.setDefaultTimeout(10000);await p.waitForSelector('#app:not([hidden])');console.log('abriu em',Date.now()-t,'ms');return{pr,br,p};
}
(async()=>{try{
  let {pr,br,p}=await abre();await dorme(700);foto('1-vazia');
  ok('título da janela',ps('(Get-Process caderno).MainWindowTitle')=='Caderno');
  // seletor de arquivos
  const seletor=async(botao,item,texto)=>{await p.click(botao);await p.locator('.mi button',{hasText:item}).first().click();await dorme(2500);foto('seletor-'+botao.slice(1));teclas(texto.replace(/[+^%~(){}[\]]/g,'{$&}'));await dorme(300);teclas('{ENTER}')};
  await seletor('#fimp','Arquivo .zip',path.join(F,'pequeno.zip'));await p.waitForSelector('dialog.jan',{timeout:20000});
  const r=await p.locator('dialog.jan').innerText();ok('importa pelo seletor',r.includes('2 páginas, 1 banco de dados com 3 itens e 2 arquivos'),r);foto('2-relatorio');
  await p.locator('dialog.jan .jb button',{hasText:'Fechar'}).click();
  ok('imagem',await p.waitForFunction(()=>[...document.querySelectorAll('.ed img')].some(i=>i.naturalWidth==320)).then(()=>1,()=>0));
  ok('vídeo toca',await p.evaluate(async()=>{const v=document.querySelector('.ed video');v.muted=true;await v.play();await new Promise(r=>setTimeout(r,700));const t=v.currentTime;v.pause();return t>0.2}).catch(e=>String(e))===true);foto('3-casa');
  // cancelar não faz nada
  await p.click('#fimp');await p.locator('.mi button',{hasText:'Arquivo .zip'}).click();await dorme(2000);teclas('{ESC}');await dorme(700);ok('cancelar o seletor',await p.locator('dialog.jan').count()==0&&(await tudo()).paginas.length==6,(await tudo()).paginas.length);
  // exportar com "Salvar como"
  const alvo=path.join(T,'saída.zip');await seletor('#fexp','Cópia completa',alvo);for(let i=0;i<50&&!fs.existsSync(alvo);i++)await dorme(100);await dorme(500);ok('exporta pelo seletor',fs.existsSync(alvo)&&fs.statSync(alvo).size>1000);
  await p.keyboard.press('Escape');await dorme(300);foto('4-exportou');
  // teclado de verdade
  await p.click('#fnova');await p.waitForFunction(()=>document.activeElement?.matches('h1.t'));teclas('Do teclado');teclas('{ENTER}');teclas('Coração e ação');teclas('{ENTER}');teclas('- item');await dorme(300);teclas('^k');
  ok('Ctrl+K abre a busca',await p.waitForSelector('#q',{timeout:3000}).then(()=>1,()=>0));teclas('viagem');ok('busca acha',await p.waitForSelector('#hits a').then(()=>1,()=>0));foto('5-busca');teclas('{ESC}');await dorme(1500);
  const pg=(await tudo()).paginas.find(x=>x.title=='Do teclado');ok('teclado com acentos',pg?.html.includes('Coração e ação')&&/<li>item/.test(pg.html),pg?.html);
  // segunda abertura
  const s2=spawn(B,['--dados',D],{env,stdio:'ignore'});ok('segunda abertura sai sem erro',await saiu(s2)===0);ok('continua uma só',quantos()==1,quantos());
  // fechar no meio da digitação
  await p.locator('.tn a',{hasText:'Do teclado'}).first().click();await p.locator('.ed li').last().click();teclas('{END}');teclas(' ultimo');ps('(Get-Process caderno).CloseMainWindow()');
  ok('fecha com código 0',await saiu(pr)===0);ok('não perde o que foi digitado',disco().some(x=>x.html.includes('item ultimo')),disco().find(x=>x.title=='Do teclado')?.html);
  await dorme(1500);ok('nenhum processo ficou',quantos()==0&&ps("@(Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | ? CommandLine -match 'caderno.exe').Count")=='0');
  // reabrir: tamanho lembrado, excluir tudo com o vídeo aberto
  ({pr,br,p}=await abre());ok('reabre com tudo',(await tudo()).paginas.length==7);await p.locator('.tn a',{hasText:'Casa'}).first().click();await p.waitForSelector('.ed video');await dorme(800);
  await p.click('#fdel');await p.locator('dialog.jan input').fill('excluir');await p.locator('dialog .jb .perigo').click();ok('exclui tudo com vídeo aberto',await p.waitForSelector('#drop').then(()=>1,()=>0)&&(await tudo()).paginas.length==0);foto('6-excluido');
  ps('(Get-Process caderno).CloseMainWindow()');ok('fecha de novo',await saiu(pr)===0);
  ok('versão no terminal',ps(`& '${B}' --versao | Out-String`).startsWith('Caderno 1'));
}catch(e){n[1]++;console.log('PAROU',e.message);foto('erro')}
spawnSync('taskkill',['/f','/im','caderno.exe']);console.log(`JANELA: ${n[0]} passaram, ${n[1]} falharam`);process.exit(n[1]?1:0)})();
