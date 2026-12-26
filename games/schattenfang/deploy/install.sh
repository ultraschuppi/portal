#!/bin/sh
# Installs or updates Schattenfang behind the portal: sudo sh install.sh
# Lies next to the binaries (deploy/package.sh packs both). PORT=8801 chooses another port.
set -e
cd "$(dirname "$0")"
[ "$(id -u)" = 0 ] || { echo "Please run with sudo."; exit 1; }
UNIT=/etc/systemd/system/schattenfang.service
GAMES=/etc/portal/games.toml

# The binary for this machine is the one that starts.
BIN=
for b in schattenfang-aarch64 schattenfang-armv7 schattenfang; do
  if [ -f "$b" ] && chmod +x "$b" && "./$b" --help >/dev/null 2>&1; then BIN=$b; break; fi
done
[ -n "$BIN" ] || { echo "None of the binaries here runs on this machine ($(uname -m))."; exit 1; }

# The port of the installation that is there, or 8795 if it is free.
OLD=$(sed -n 's/^ExecStart=.*127\.0\.0\.1:\([0-9]*\).*/\1/p' "$UNIT" 2>/dev/null || true)
PORT=${PORT:-${OLD:-8795}}
if [ "$PORT" != "$OLD" ] && ss -ltnH "sport = :$PORT" 2>/dev/null | grep -q .; then
  echo "Port $PORT is taken. Choose another: sudo PORT=8801 sh install.sh"; exit 1
fi

id schattenfang >/dev/null 2>&1 || useradd --system --home /nonexistent --shell /usr/sbin/nologin schattenfang
install -d /opt/schattenfang
install -m 755 "$BIN" /opt/schattenfang/schattenfang.new
mv /opt/schattenfang/schattenfang.new /opt/schattenfang/schattenfang
cat > "$UNIT" <<EOF
[Unit]
Description=Schattenfang (shadow tag, a game behind the portal)
After=network.target

[Service]
User=schattenfang
StateDirectory=schattenfang
ExecStart=/opt/schattenfang/schattenfang 127.0.0.1:$PORT /var/lib/schattenfang
Restart=always
RestartSec=2
MemoryMax=96M
LimitNOFILE=2048
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
PrivateTmp=true
PrivateDevices=true

[Install]
WantedBy=multi-user.target
EOF
systemctl daemon-reload
systemctl enable schattenfang >/dev/null 2>&1
systemctl restart schattenfang
sleep 1
systemctl is-active schattenfang || { journalctl -u schattenfang -n 20 --no-pager; exit 1; }

# The portal's list. The portal reads it again by itself, nobody is thrown out of a game.
if [ ! -f "$GAMES" ] || [ ! -x /opt/portal/portal ]; then
  echo "No portal here: add the game to its games.toml yourself (see README.md)."
  exit 0
fi
if grep -Eq '^[[:space:]]*path[[:space:]]*=[[:space:]]*"schattenfang"' "$GAMES"; then
  echo "The portal already lists the game; $GAMES stays as it is."
  [ -z "$OLD" ] || [ "$PORT" = "$OLD" ] || echo "The port changed: set backend = \"127.0.0.1:$PORT\" there."
else
  NEW=$(mktemp)
  cat "$GAMES" - > "$NEW" <<EOF

[[game]]
name = "Schattenfang"
en = "Shadow tag on a giant sundial. Mind the evening."
de = "Schattenfangen auf einer riesigen Sonnenuhr. Hüte dich vor dem Abend."
path = "schattenfang"
backend = "127.0.0.1:$PORT"
color = "#d4124a"
service = "schattenfang"
EOF
  # Only a list the portal can read takes the old one's place.
  /opt/portal/portal sudoers "$NEW" >/dev/null || { echo "The new list is broken; $GAMES stays as it is."; rm -f "$NEW"; exit 1; }
  cp -p "$GAMES" "$GAMES.before-schattenfang"
  cat "$NEW" > "$GAMES"
  rm -f "$NEW"
  echo "Added to $GAMES (old one: $GAMES.before-schattenfang)."
fi
# As in the portal's install.sh: the switch page may turn the listed services on and off.
SUDOERS=$(mktemp)
/opt/portal/portal sudoers "$GAMES" > "$SUDOERS"
visudo -cf "$SUDOERS" >/dev/null
install -m 440 -o root -g root "$SUDOERS" /etc/sudoers.d/portal
rm -f "$SUDOERS"
echo "Done: it is at /schattenfang/ behind the portal."
