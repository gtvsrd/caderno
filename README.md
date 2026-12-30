# Caderno

Notas, tarefas e bancos de dados no seu computador, sem IA e sem conta. Importa o `.zip` exportado do Notion. Feito em Rust, para Linux.

## Instalar

### Arch Linux

```sh
git clone -b rust https://github.com/gtvsrd/caderno
cd caderno/pacote/arch
makepkg -si
```

Quem já tem o pacote pronto usa `sudo pacman -U caderno-1.0.0-1-x86_64.pkg.tar.zst`.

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

Em `Documentos/Caderno` (ou `Documents/Caderno`), em arquivos comuns. Para usar outra pasta, abra com `caderno --dados PASTA`.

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

Precisa do Rust com o alvo `wasm32-unknown-unknown` e do WebKitGTK 4.1 (no Arch: `rust rust-wasm webkit2gtk-4.1`).

```sh
cargo build --release      # gera target/release/caderno
cargo test -p nucleo
```

Só o servidor, sem janela e sem WebKitGTK: `cargo build --release --no-default-features`.

Para montar o AppImage, use um Ubuntu 22.04 e siga o começo de [`pacote/appimage.sh`](pacote/appimage.sh).

| Pasta | Conteúdo |
| --- | --- |
| `crates/nucleo` | importação e exportação |
| `crates/app` | servidor local e janela |
| `crates/tela` | interface, em WebAssembly |
| `pacote` | pacote do Arch e AppImage |

## Licença

[GPL-3.0](LICENSE)
