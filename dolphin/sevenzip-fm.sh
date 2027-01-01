# Make the SevenZip FM KIO plugin discoverable in Plasma.
case ":${QT_PLUGIN_PATH:-}:" in
    *":$HOME/.local/lib/sevenzip-fm/plugins:"*) ;;
    *) export QT_PLUGIN_PATH="${QT_PLUGIN_PATH:+$QT_PLUGIN_PATH:}$HOME/.local/lib/sevenzip-fm/plugins" ;;
esac
