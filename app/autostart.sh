#!/bin/sh
set -eu
A=$(dirname "$(readlink -f "$0")")
D=/home/root/npofix
H=/var/lib/webosbrew/init.d/61-npofix
umask 077
case "${1:-boot}" in
  enable)
    mkdir -p "$D" /var/lib/webosbrew/init.d
    ln -sfn "$A/autostart.sh" "$H"
    echo '{"enabled":true}' > "$D/config.json"
    ;;
  disable)
    rm -f "$H" "$D/config.json"
    # Allow the daemon to detach and restore the current page.
    flock -w 8 "$D/lock" true || exit 1
    exit 0 ;;
  status)
    if [ -f "$D/config.json" ] && [ -L "$H" ]; then echo enabled; else echo disabled; fi
    if pidof npofix >/dev/null; then echo running; else echo stopped; fi
    exec "$A/npofix" status ;;
  clear) exec "$A/npofix" clear ;;
  boot) [ -f "$D/config.json" ] || exit 0 ;;
  *) exit 1 ;;
esac
nohup "$A/npofix" daemon </dev/null >/dev/null 2>&1 &
