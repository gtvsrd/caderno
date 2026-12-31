# Caderno

Notas, tarefas e bancos de dados no seu computador, sem IA e sem conta. Importa o `.zip` exportado do Notion. Feito em Rust, para Windows e Linux.

## Instalar

### Windows

Para Windows 10 e 11 de 64 bits. Há duas formas:

- **Instalador** (`Caderno-1.0.0-instalador.exe`): cria o atalho no menu Iniciar. Não pede administrador.
- **Portátil** (`Caderno-1.0.0-portatil.exe`): um arquivo só, sem instalar.

O programa ainda não tem assinatura digital, então o Windows pode mostrar "O Windows protegeu o computador". Clique em **Mais informações** e em **Executar assim mesmo**.

A janela usa o Microsoft Edge WebView2, que já vem no Windows 11 e no Windows 10 atualizado. Desinstalar o Caderno não apaga as notas.

### Arch Linux

```sh
git clone -b rust https://github.com/gtvsrd/caderno
cd caderno/pacote/arch
makepkg -si
```

Quem já tem o pacote pronto usa `sudo pacman -U caderno-1.0.0-3-x86_64.pkg.tar.zst`.

### AppImage

Funciona em sistemas x86_64 com glibc 2.35 ou mais nova (Ubuntu 22.04 em diante). Precisa do FUSE: pacote `fuse3`, no Arch e no Ubuntu.

```sh
chmod +x Caderno-1.0.0-x86_64.AppImage
./Caderno-1.0.0-x86_64.AppImage
```

Limitação: o AppImage ignora o proxy do sistema. Se a sua rede só sai por proxy, as imagens hospedadas na internet não aparecem. O pacote do Arch não tem esse problema.

## Trazer as notas do Notion

1. No Notion, exporte em **HTML**, com as subpáginas incluídas. Markdown e CSV também funcionam, mas o HTML preserva mais.
2. No Caderno, clique em **Importar do Notion** e escolha o `.zip`, sem descompactar.
3. Leia o relatório no fim. Ele lista o que não pôde ser trazido.

Guarde o `.zip` original até conferir as suas páginas.

## Onde ficam as notas

No Windows, em `C:\Users\SEU_USUARIO\Caderno`: fora de Documentos, que o OneDrive pode copiar para a nuvem. No Linux, em `Documentos/Caderno` (ou `Documents/Caderno`). São arquivos comuns. Para usar outra pasta, abra com `caderno --dados PASTA`.

O Caderno não envia as suas notas a lugar nenhum. Ele só atende o próprio computador (`127.0.0.1`) e só usa a internet para mostrar imagens, vídeos e áudios que as suas páginas buscam de sites.

**Exportar** gera uma cópia completa, que pode ser restaurada, ou arquivos Markdown e CSV.

## Opções

| Opção | O que faz |
| --- | --- |
| `--dados PASTA` | muda a pasta das notas |
| `--porta N` | muda a porta local (padrão: 8765) |
| `--servidor` | não abre a janela; use pelo navegador |
| `--importar ARQUIVO` | importa um `.zip` ou uma pasta do Notion e termina |

## Compilar

Precisa do Rust com o alvo `wasm32-unknown-unknown` e, no Linux, do WebKitGTK 4.1 (no Arch: `rust rust-wasm webkit2gtk-4.1`).

```sh
cargo build --release      # gera target/release/caderno
cargo test -p nucleo
```

No Windows, instale o Rust e as ferramentas de C++ do Visual Studio e rode os mesmos comandos. O instalador é feito com o NSIS, a partir de [`pacote/instalador.nsi`](pacote/instalador.nsi).

A cada envio, o GitHub Actions compila e testa a versão do Windows. Os programas ficam em **Artifacts**, na página da execução.

Só o servidor, sem janela e sem WebKitGTK: `cargo build --release --no-default-features`.

Para montar o AppImage, use um Ubuntu 22.04 e siga o começo de [`pacote/appimage.sh`](pacote/appimage.sh).

| Pasta | Conteúdo |
| --- | --- |
| `crates/nucleo` | importação e exportação |
| `crates/app` | servidor local e janela |
| `crates/tela` | interface, em WebAssembly |
| `pacote` | instalador do Windows, pacote do Arch e AppImage |
| `testes` | testes do servidor, da interface e da janela |

## Licença

[GPL-3.0](LICENSE)
