#!/bin/bash
# Monta o AppImage. Rode num Ubuntu 22.04 (ou contêiner), para funcionar em sistemas mais novos.
# Precisa de: build-essential patchelf squashfs-tools curl libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-common
#             gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav glib-networking adwaita-icon-theme libgtk-3-bin ocl-icd-libopencl1 libgles2
# Uso: pacote/appimage.sh BINÁRIO [SAÍDA]
set -euo pipefail
AQUI=$(cd "$(dirname "$0")" && pwd); BIN=$(realpath "$1"); ID=io.github.gtvsrd.caderno
V=$(sed -n 's/^version = "\(.*\)"/\1/p' "$AQUI/../Cargo.toml" | head -1); SAI=$(realpath -m "${2:-Caderno-$V-x86_64.AppImage}")
SOMA=617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT; A=$T/AppDir; L=lib/x86_64-linux-gnu; S=/usr/$L; D=$A/usr/$L; mkdir -p "$D"
sh "$AQUI/instala.sh" "$BIN" "$A"

# WebKit, com os programas auxiliares dele
mkdir -p "$D/webkit2gtk-4.1/injected-bundle"
cp $S/webkit2gtk-4.1/WebKit{Web,Network,GPU}Process "$D/webkit2gtk-4.1/"
cp $S/webkit2gtk-4.1/injected-bundle/*.so "$D/webkit2gtk-4.1/injected-bundle/"
# Módulos que são carregados só na hora do uso
mkdir -p "$D"/{gio/modules,gdk-pixbuf-2.0/2.10.0/loaders,gtk-3.0/3.0.0/immodules,gstreamer-1.0}
# Sem o módulo de proxy: a libsoup 3.0 do Ubuntu 22.04 derruba o processo de rede do WebKit ao passar por um.
cp $S/gio/modules/libgiognutls.so "$D/gio/modules/"
cp $S/gdk-pixbuf-2.0/2.10.0/loaders/*.so "$D/gdk-pixbuf-2.0/2.10.0/loaders/"
cp $S/gtk-3.0/3.0.0/immodules/im-{wayland,waylandgtk,xim,cedilla}.so "$D/gtk-3.0/3.0.0/immodules/"
for p in coreelements playback typefindfunctions app audioconvert audioresample audiorate audiofx volume autodetect pulseaudio alsa isomp4 matroska ogg vorbis opus theora vpx libav \
         wavparse flac mpg123 audioparsers videoconvert videoconvertscale videoscale videorate opengl id3demux icydemux gio pbtypes rawparse videofilter interleave audiomixer deinterlace; do
  if [ -e $S/gstreamer-1.0/libgst$p.so ]; then cp $S/gstreamer-1.0/libgst$p.so "$D/gstreamer-1.0/"; fi
done
cp $S/gstreamer1.0/gstreamer-1.0/gst-plugin-scanner "$D/gstreamer-1.0/"

# Bibliotecas que têm de vir do sistema de quem usa: C, vídeo, fontes e servidor gráfico
FORA='^(ld-linux.*|libc|libm|libdl|libpthread|librt|libresolv|libutil|libnsl|libanl|libBrokenLocale|libstdc\+\+|libgcc_s|libGL|libEGL|libGLdispatch|libGLX|libOpenGL|libGLESv2|libdrm|libgbm|libglapi|libva.*|libvdpau|libOpenCL|libX11|libX11-xcb|libxcb|libxcb-dri[23]|libasound|libjack|libpipewire.*|libfontconfig|libfreetype|libharfbuzz|libwayland-client|libexpat|libz|libuuid|libcom_err|libgpg-error|libp11-kit|libICE|libSM|libusb-1\.0|libfribidi)\.so'
find "$A" -type f \( -name '*.so*' -o -perm -u+x \) -print0 | xargs -0 ldd 2>/dev/null | awk '$2=="=>" && $3 ~ /^\//{print $3}' | sort -u | while read -r f; do
  b=$(basename "$f"); [[ $b =~ $FORA ]] || [ -e "$D/$b" ] || cp -L "$f" "$D/$b"
done
find "$A" -type f \( -name '*.so*' -o -path '*webkit2gtk*' -o -name caderno -o -name gst-plugin-scanner \) -exec strip --strip-unneeded {} + 2>/dev/null || true
# Reservas: a do sistema combina melhor com a placa de vídeo e de som, mas nem todo sistema tem todas. O AppRun só usa a que faltar.
for b in libGLESv2.so.2 libwayland-client.so.0 libasound.so.2 libva.so.2 libva-drm.so.2 libva-x11.so.2 libvdpau.so.1 libOpenCL.so.1; do
  install -D "$(readlink -f "$S/$b")" "$A/usr/lib/reserva/$b/$b"
done

# O WebKit procura os auxiliares num caminho fixo. "././" tem o mesmo tamanho de "/usr", e o AppRun roda dentro de usr/.
grep -rlaF "$S/webkit2gtk-4.1" "$D" | xargs sed -i "s|$S/webkit2gtk-4.1|././/$L/webkit2gtk-4.1|g" 
if grep -qaF "$S/webkit2gtk-4.1" "$D"/libwebkit2gtk-4.1.so.0; then echo "caminho do WebKit não foi trocado" >&2; exit 1; fi
$S/gdk-pixbuf-2.0/gdk-pixbuf-query-loaders | sed "s|$S|././/$L|" > "$D/gdk-pixbuf-2.0/2.10.0/loaders.cache"
$S/libgtk-3-0/gtk-query-immodules-3.0 $S/gtk-3.0/3.0.0/immodules/im-{wayland,waylandgtk,xim,cedilla}.so | sed "s|$S|././/$L|" > "$D/gtk-3.0/3.0.0/immodules.cache"
mkdir -p "$A/usr/share/glib-2.0/schemas" "$A/usr/share/icons"
cp /usr/share/glib-2.0/schemas/{org.gtk.Settings.*,org.gnome.desktop.interface*,org.gnome.desktop.enums*}.xml "$A/usr/share/glib-2.0/schemas/"
glib-compile-schemas "$A/usr/share/glib-2.0/schemas"
cp -r /usr/share/icons/Adwaita "$A/usr/share/icons/"; rm -rf "$A"/usr/share/icons/Adwaita/{cursors,512x512,256x256,96x96,64x64}
mkdir -p "$A/usr/share/doc"; for f in $(dpkg-query -W -f '${Package}\n' 'libwebkit2gtk*' 'libjavascriptcoregtk*' 'libgtk-3-0*' 'libavcodec5*' 'gstreamer1.0-*' 2>/dev/null); do
  if [ -e "/usr/share/doc/$f/copyright" ]; then install -Dm644 "/usr/share/doc/$f/copyright" "$A/usr/share/doc/$f/copyright"; fi; done

cat > "$A/AppRun" <<'FIM'
#!/bin/sh
A="${APPDIR:-$(dirname "$(readlink -f "$0")")}"; L="$A/usr/lib/x86_64-linux-gnu"
# Guarda os valores de antes para os programas que o Caderno abrir.
for v in LD_LIBRARY_PATH GDK_PIXBUF_MODULE_FILE GIO_MODULE_DIR GSETTINGS_SCHEMA_DIR GTK_PATH GTK_EXE_PREFIX GTK_IM_MODULE_FILE GST_PLUGIN_SYSTEM_PATH_1_0 GST_PLUGIN_PATH_1_0 GST_PLUGIN_SCANNER GST_REGISTRY_1_0 XDG_DATA_DIRS GTK_USE_PORTAL; do
  eval "export CADERNO_ANTES_$v=\"\${$v-}\""
done
export CADERNO_PASTA="$PWD"
TEM=$(/sbin/ldconfig -p 2>/dev/null); R=
for d in "$A"/usr/lib/reserva/*; do
  case "$TEM" in *"${d##*/} (libc6,x86-64"*) ;; *) R="$R:$d" ;; esac
done
export LD_LIBRARY_PATH="$L$R${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" GDK_PIXBUF_MODULE_FILE="$L/gdk-pixbuf-2.0/2.10.0/loaders.cache" GIO_MODULE_DIR="$L/gio/modules"
export GSETTINGS_SCHEMA_DIR="$A/usr/share/glib-2.0/schemas" GTK_PATH="$L/gtk-3.0" GTK_EXE_PREFIX="$A/usr" GTK_IM_MODULE_FILE="$L/gtk-3.0/3.0.0/immodules.cache"
export GST_PLUGIN_SYSTEM_PATH_1_0="$L/gstreamer-1.0" GST_PLUGIN_PATH_1_0="" GST_PLUGIN_SCANNER="$L/gstreamer-1.0/gst-plugin-scanner" GST_REGISTRY_1_0="${XDG_CACHE_HOME:-$HOME/.cache}/caderno/gstreamer.bin"
export XDG_DATA_DIRS="${XDG_DATA_DIRS:-/usr/local/share:/usr/share}:$A/usr/share"
cd "$A/usr" && exec ./bin/caderno "$@"
FIM
chmod +x "$A/AppRun"
cp "$A/usr/share/applications/$ID.desktop" "$A/usr/share/icons/hicolor/256x256/apps/$ID.png" "$A/"; ln -s "$ID.png" "$A/.DirIcon"

# Iniciador oficial do AppImage, conferido pela soma
R=${INICIADOR:-$T/iniciador}
[ -e "$R" ] || curl -fsSL -o "$R" https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
echo "$SOMA  $R" | sha256sum -c --quiet
mksquashfs "$A" "$T/fs" -root-owned -noappend -comp zstd -Xcompression-level 19 -b 1M -no-progress -quiet
cat "$R" "$T/fs" > "$SAI"; chmod +x "$SAI"; ls -lh "$SAI"
