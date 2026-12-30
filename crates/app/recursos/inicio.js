import iniciar from './tela.js';
iniciar({ module_or_path: 'tela_bg.wasm' }).catch(e => {
  const f = document.getElementById('fatal');
  f.hidden = false;
  f.textContent = 'Não consegui abrir o Caderno. ' + e;
});
