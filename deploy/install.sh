#!/bin/sh
# Installs or updates the portal as a systemd service: sudo sh install.sh ./portal [games.toml]
# The config is only written when there is none yet; later, edit /etc/portal/games.toml.
set -e
BIN="${1:?usage: install.sh <binary> [games.toml]}"
id portal >/dev/null 2>&1 || useradd --system --home /nonexistent --shell /usr/sbin/nologin portal
install -d /opt/portal /etc/portal
if [ ! -e /etc/portal/games.toml ]; then
  install -m 644 "${2:?no /etc/portal/games.toml yet: pass one as second argument}" /etc/portal/games.toml
fi
install -m 755 "$BIN" /opt/portal/portal.new
mv /opt/portal/portal.new /opt/portal/portal
cat > /etc/systemd/system/portal.service <<'UNIT'
[Unit]
Description=Games portal (front page and proxy for the games)
After=network-online.target
Wants=network-online.target

[Service]
User=portal
ExecStart=/opt/portal/portal /etc/portal/games.toml
Restart=always
RestartSec=2
MemoryLimit=64M
LimitNOFILE=4096
NoNewPrivileges=true
ProtectSystem=full
ProtectHome=true
PrivateTmp=true
PrivateDevices=true

[Install]
WantedBy=multi-user.target
UNIT
systemctl daemon-reload
systemctl enable portal >/dev/null 2>&1
systemctl restart portal
sleep 1
systemctl is-active portal
