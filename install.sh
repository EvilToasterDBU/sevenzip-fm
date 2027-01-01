#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
bin="$HOME/.local/bin/sevenzip-fm"
id=sevenzip-fm.desktop
if [[ ${1:-} == --default ]]; then
    [[ -x "$bin" && -f "$apps/$id" ]] || { echo "Сначала запустите ./install.sh"; exit 1; }
    IFS=';' read -ra types <<< "$(sed -n 's/^MimeType=//p' "$apps/$id")"
    xdg-mime default "$id" "${types[@]}"
else
    command -v 7z >/dev/null
    cargo build --locked --release
    install -Dm755 target/release/sevenzip-fm "$bin"
    mkdir -p "$apps"
    desktop-file-install --dir="$apps" --set-key=Exec --set-value="\"$bin\" %f" "$id"
    desktop-file-validate "$apps/$id"
    update-desktop-database "$apps"
    menus="${XDG_DATA_HOME:-$HOME/.local/share}/kio/servicemenus"
    mkdir -p "$menus"
    formats=$(sed -n 's/^MimeType=//p' "$id")
    for template in dolphin/*.desktop; do
        file="$menus/${template##*/}"
        sed -e "s|@BIN@|$bin|g" -e "s|@ARCHIVES@|$formats|g" "$template" > "$file"
        chmod 755 "$file"
    done
    if bash dolphin/build.sh; then
        install -Dm755 target/kde/sevenzipnames.so "$HOME/.local/lib/sevenzip-fm/plugins/kf6/kfileitemaction/sevenzipnames.so"
        install -Dm755 dolphin/sevenzip-fm.sh "${XDG_CONFIG_HOME:-$HOME/.config}/plasma-workspace/env/sevenzip-fm.sh"
        if [[ -n ${DBUS_SESSION_BUS_ADDRESS:-} && ${XDG_CURRENT_DESKTOP:-} == *KDE* ]]; then
            source dolphin/sevenzip-fm.sh
            dbus-update-activation-environment --systemd QT_PLUGIN_PATH || echo "Перезайдите в Plasma для загрузки плагина."
        fi
    else
        echo "Не удалось собрать плагин имён KDE. Быстрые команды доступны со статическими подписями." >&2
    fi
fi
if command -v kbuildsycoca6 >/dev/null; then kbuildsycoca6; fi
