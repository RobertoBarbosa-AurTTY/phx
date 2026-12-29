#!/usr/bin/env bash
# Installs the voice mode of phx-web on this computer. Safe to run again.
# Needs Python 3.11+. Downloads ~550 MB of models (to ~/.cache/phoenix-a/voice).
# PHX_WHISPER=base is faster and hears a little worse (the default is small).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
venv="$here/.venv"

[ -x "$venv/bin/python" ] || python3 -m venv "$venv"
"$venv/bin/python" -m pip install --quiet --upgrade pip
"$venv/bin/python" -m pip install --quiet 'faster-whisper==1.2.*' 'piper-tts>=1.9,<2' 'edge-tts>=7'
"$venv/bin/python" "$here/phx_voice.py" --download
echo "done: open the chat of phx-web and press the microphone."
