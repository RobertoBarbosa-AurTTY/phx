"""Speech for the voice mode of phx: Whisper hears on this computer, a neural voice speaks.

A worker that stays up so the models load once. One JSON per line:
  in:  {"id": 1, "op": "warm"} | {"id": 2, "op": "stt", "audio": <base64 WAV, 16 kHz mono 16-bit>} | {"id": 3, "op": "tts", "text": "..."}
  out: {"id": 1} | {"id": 2, "text": "..."} | {"id": 3, "audio": <base64 WAV>} | {"id": n, "error": "..."}

  phx_voice.py --download   fetches the models (phx setup voice)
"""
import base64
import io
import json
import os
import sys
import wave
from functools import cache
from pathlib import Path

CACHE = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "phoenix-a" / "voice"
WHISPER = os.environ.get("PHX_WHISPER", "small")
# Antonio is a neural Brazilian man, at his own pace and tone.
# Dii (Piper) is only the fallback when the network voice cannot answer.
SPEAK = os.environ.get("PHX_SPEAK", "pt-BR-AntonioNeural")
VOICE = os.environ.get("PHX_VOICE", "pt_BR-dii-medium")


@cache
def whisper():
    from faster_whisper import WhisperModel

    return WhisperModel(WHISPER, device="cpu", compute_type="int8", download_root=str(CACHE), local_files_only=True)


@cache
def piper():
    from piper_tts import PiperVoice

    return PiperVoice.load(CACHE / f"{VOICE}.onnx")


def stt(audio):
    import numpy as np

    with wave.open(io.BytesIO(base64.b64decode(audio))) as w:
        if (w.getframerate(), w.getnchannels(), w.getsampwidth()) != (16000, 1, 2):
            raise ValueError("expected a 16 kHz mono 16-bit WAV")
        samples = np.frombuffer(w.readframes(w.getnframes()), np.int16).astype(np.float32) / 32768
    # The VAD drops silence, where Whisper would make words up.
    segments, _ = whisper().transcribe(samples, language="pt", beam_size=1, vad_filter=True, condition_on_previous_text=False)
    return " ".join(s.text.strip() for s in segments)


def piper_tts(text):
    from piper_tts import SynthesisConfig

    softer = SynthesisConfig(length_scale=1.06, noise_scale=0.5, noise_w_scale=0.62, sentence_silence=0.32)
    out = io.BytesIO()
    with wave.open(out, "wb") as w:
        piper().synthesize_wav(text, w, syn_config=softer)
    return base64.b64encode(out.getvalue()).decode()


def tts(text):
    import asyncio

    import edge_tts

    async def speak():
        audio = bytearray()
        async for chunk in edge_tts.Communicate(text, SPEAK).stream():
            if chunk["type"] == "audio":
                audio += chunk["data"]
        if not audio:
            raise RuntimeError("a voz neural não devolveu áudio")
        return base64.b64encode(audio).decode()

    try:
        return asyncio.run(speak())
    except Exception as error:
        print(f"voice: neural: {error}", file=sys.stderr)
        return piper_tts(text)


def answer(request):
    op = request["op"]
    if op == "warm":
        whisper()
        return {}
    if op == "stt":
        return {"text": stt(request["audio"])}
    if op == "tts":
        return {"audio": tts(request["text"])}
    raise ValueError(f"unknown op: {op}")


def main():
    if "--download" in sys.argv:
        from faster_whisper import WhisperModel

        CACHE.mkdir(parents=True, exist_ok=True)
        WhisperModel(WHISPER, device="cpu", compute_type="int8", download_root=str(CACHE))
        if VOICE == "pt_BR-dii-medium":
            from urllib.request import urlretrieve

            base = "https://huggingface.co/OpenVoiceOS/pipertts_pt-BR_dii/resolve/main"
            urlretrieve(f"{base}/dii_pt-BR.onnx", CACHE / f"{VOICE}.onnx")
            urlretrieve(f"{base}/dii_pt-BR.onnx.json", CACHE / f"{VOICE}.onnx.json")
        else:
            from piper_tts.download_voices import download_voice

            download_voice(VOICE, CACHE)
        return
    out, sys.stdout = sys.stdout, sys.stderr  # only answers go to stdout
    for line in sys.stdin:
        request = json.loads(line)
        try:
            reply = answer(request)
        except Exception as error:
            reply = {"error": str(error)}
        print(json.dumps({"id": request["id"], **reply}), file=out, flush=True)


if __name__ == "__main__":
    main()
