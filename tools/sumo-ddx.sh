#!/usr/bin/env bash
# sumo-ddx: start, open, stop or remove an installed copy of the sumo-ddx
# research UI. install.sh puts this script beside the server and the findings
# matrix; the macOS launcher apps and the Linux desktop entry call it.
#
# Usage: sumo-ddx [open|start|stop|status|uninstall]
#   open       start the server if it is not running, then open the page (default)
#   start      start the server in the background
#   stop       stop the server
#   status     say whether the server is running, and where
#   uninstall  stop the server and remove everything install.sh installed
#
# Env overrides:
#   SUMO_DDX_PORT  the port on 127.0.0.1 (default 8765)
#
# Research use only: not a medical device, and not for real patient data.
set -euo pipefail

HOME_DIR="$(cd "$(dirname "$(readlink -f "${BASH_SOURCE[0]}" 2>/dev/null || echo "${BASH_SOURCE[0]}")")" && pwd)"
PORT="${SUMO_DDX_PORT:-8765}"
URL="http://127.0.0.1:${PORT}/"
RUN_DIR="$HOME_DIR/run"
PID_FILE="$RUN_DIR/ddx-server.pid"
LOG_FILE="$RUN_DIR/ddx-server.log"

die() { printf 'sumo-ddx: %s\n' "$*" >&2; exit 1; }

answering() { curl -fs -o /dev/null --max-time 2 "$URL"; }

running_pid() {
  [ -f "$PID_FILE" ] || return 1
  local pid
  pid="$(cat "$PID_FILE")"
  kill -0 "$pid" 2>/dev/null && printf '%s\n' "$pid"
}

start() {
  if answering; then
    return 0
  fi
  [ -x "$HOME_DIR/bin/ddx-server" ] || die "no server at $HOME_DIR/bin/ddx-server: run install.sh again"
  mkdir -p "$RUN_DIR"
  nohup "$HOME_DIR/bin/ddx-server" \
    --matrix "$HOME_DIR/data/matrix.json" \
    --corpus "$HOME_DIR/corpus" \
    --bind "127.0.0.1:${PORT}" > "$LOG_FILE" 2>&1 &
  echo $! > "$PID_FILE"
  for _ in $(seq 1 120); do
    answering && return 0
    kill -0 "$(cat "$PID_FILE")" 2>/dev/null || die "the server stopped while starting; see $LOG_FILE"
    sleep 0.5
  done
  die "the server did not answer on $URL within a minute; see $LOG_FILE"
}

open_page() {
  start
  if command -v open >/dev/null 2>&1 && [ "$(uname -s)" = Darwin ]; then
    open "$URL"
  elif command -v xdg-open >/dev/null 2>&1; then
    xdg-open "$URL" >/dev/null 2>&1 &
  else
    printf 'sumo-ddx is running at %s\n' "$URL"
  fi
}

stop() {
  local pid
  if pid="$(running_pid)"; then
    kill "$pid"
    rm -f "$PID_FILE"
    printf 'sumo-ddx stopped\n'
  else
    rm -f "$PID_FILE"
    printf 'sumo-ddx is not running\n'
  fi
}

status() {
  if answering; then
    printf 'sumo-ddx is running at %s\n' "$URL"
  else
    printf 'sumo-ddx is not running\n'
  fi
}

uninstall() {
  stop >/dev/null
  if [ "$(uname -s)" = Darwin ]; then
    rm -rf "$HOME/Applications/sumo-ddx.app" "$HOME/Applications/Stop sumo-ddx.app"
  else
    rm -f "$HOME/.local/bin/sumo-ddx" "$HOME/.local/share/applications/sumo-ddx.desktop"
  fi
  case "$HOME_DIR" in
    */sumo-ddx) rm -rf "$HOME_DIR" ;;
    *) die "not removing $HOME_DIR: it is not a sumo-ddx directory" ;;
  esac
  printf 'sumo-ddx removed\n'
}

case "${1:-open}" in
  open) open_page ;;
  start) start; printf 'sumo-ddx is running at %s\n' "$URL" ;;
  stop) stop ;;
  status) status ;;
  uninstall) uninstall ;;
  -h|--help) sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//' ;;
  *) die "unknown command $1 (open, start, stop, status, uninstall)" ;;
esac
