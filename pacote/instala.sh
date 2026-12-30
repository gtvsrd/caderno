#!/bin/sh
# Copia o Caderno já compilado para DESTINO/usr. Uso: instala.sh BINÁRIO DESTINO
set -eu
AQUI=$(cd "$(dirname "$0")" && pwd); ID=io.github.gtvsrd.caderno; D=$2/usr
install -Dm755 "$1" "$D/bin/caderno"
install -Dm644 "$AQUI/$ID.desktop" -t "$D/share/applications"
install -Dm644 "$AQUI/$ID.metainfo.xml" -t "$D/share/metainfo"
install -Dm644 "$AQUI/../crates/app/recursos/icone.svg" "$D/share/icons/hicolor/scalable/apps/$ID.svg"
install -Dm644 "$AQUI/../crates/app/recursos/icone.png" "$D/share/icons/hicolor/256x256/apps/$ID.png"
install -Dm644 "$AQUI/../LICENSE" "$D/share/licenses/caderno/LICENSE"
install -Dm644 "$AQUI/../crates/app/recursos/formulas-LICENCA.txt" "$D/share/licenses/caderno/STIX-Two-Math.txt"
