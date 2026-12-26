#!/bin/sh
# Removes what install.sh installed. Your extensions and data are kept unless you pass --purge.
set -eu
prefix="${HOME}/.local"; purge=0
while [ $# -gt 0 ]; do
  case "$1" in
    --prefix) prefix="$2"; shift 2;;
    --purge) purge=1; shift;;
    *) echo "unknown option: $1" >&2; exit 2;;
  esac
done
systemctl --user disable --now flux.service 2>/dev/null || true
rm -f "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/flux.service"
"$prefix/bin/flux" quit 2>/dev/null || true
rm -f "$prefix/bin/flux" "$prefix/share/applications/dev.flux.Launcher.desktop" "$prefix/share/icons/hicolor/scalable/apps/dev.flux.Launcher.svg"
# Only the files install.sh copied: with the default prefix, share/flux is also the data folder (database,
# clipboard history, the extensions' own data), which is removed only with --purge.
ext="$prefix/share/flux/extensions"
if [ -f "$ext/.installed-by-install-sh" ]; then
  while IFS= read -r f; do
    rm -f "$ext/$f"
    dir=$(dirname "$f")
    while [ "$dir" != "." ] && rmdir "$ext/$dir" 2>/dev/null; do dir=$(dirname "$dir"); done
  done < "$ext/.installed-by-install-sh"
  rm -f "$ext/.installed-by-install-sh"
fi
rmdir "$ext" "$prefix/share/flux" 2>/dev/null || true
if [ "$purge" = 1 ]; then
  rm -rf "${XDG_DATA_HOME:-$HOME/.local/share}/flux" "${XDG_CONFIG_HOME:-$HOME/.config}/flux" "${XDG_STATE_HOME:-$HOME/.local/state}/flux"
  # The extensions' secrets (password preferences, storage.secure) are in the keyring, tagged application=flux
  if command -v secret-tool >/dev/null 2>&1 && secret-tool clear application flux 2>/dev/null; then
    echo "Deleted Flux's secrets from the keyring."
  else
    echo "Flux's secrets may still be in the keyring: delete them with 'secret-tool clear application flux' (libsecret)."
  fi
fi
echo "Flux removed."
