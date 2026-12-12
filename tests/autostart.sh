#!/bin/sh
# Use a private tree for the hook and config. No TV access required.
set -eu
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
sed "s|/home/root/npofix|$tmp/settings|g; s|/var/lib/webosbrew/init.d|$tmp/init|g" app/autostart.sh > "$tmp/control"
cat > "$tmp/npofix" <<'EOF'
#!/bin/sh
case "$1" in
  running) echo stopped ;;
  status) echo '{"inspector":false}' ;;
  daemon) echo started > "$(dirname "$0")/started" ;;
  wait-stop) exit 0 ;;
  *) exit 1 ;;
esac
EOF
chmod +x "$tmp/control" "$tmp/npofix"
"$tmp/control" enable
test -L "$tmp/init/61-npofix"
test -f "$tmp/settings/config.json"
"$tmp/control" status | grep -q '^enabled$'
"$tmp/control" status | grep -q '"inspector":false'
sleep 1
test -f "$tmp/started"
"$tmp/control" disable
test ! -L "$tmp/init/61-npofix"
test ! -e "$tmp/settings/config.json"
"$tmp/control" status | grep -q '^disabled$'
