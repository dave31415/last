#!/bin/sh
# Installs Theo as a service on this server and starts it. Run with sudo, once.
set -e
cp /home/ubuntu/code/last/deploy/theo.service /etc/systemd/system/theo.service
systemctl daemon-reload
systemctl enable --now theo.service
systemctl --no-pager --lines=5 status theo.service
