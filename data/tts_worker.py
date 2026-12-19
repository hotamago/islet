#!/usr/bin/env python3
"""Worker tổng hợp giọng nói cho Islet (chạy trong venv tạo bởi scripts/setup-tts.sh).

Giao tiếp JSON-lines qua stdin/stdout:
  -> {"text": "...", "voice": "...", "out": "/path/to/file.mp3_or_wav"}
  <- {"ok": true, "rate": 24000, "format": "mp3"}
  <- {"ok": false, "error": "..."}
"""

from __future__ import annotations

import argparse
import asyncio
import json
import os
import sys
import time


def reply(obj: dict) -> None:
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def run_edge() -> None:
    import edge_tts

    async def synth_once(text: str, voice: str, out: str) -> None:
        comm = edge_tts.Communicate(text, voice)
        await comm.save(out)

    async def loop() -> None:
        for line in sys.stdin:
            line = line.strip()
            if not line:
                continue
            try:
                req = json.loads(line)
                text = str(req.get("text", "")).strip()
                voice = str(req.get("voice") or "vi-VN-HoaiMyNeural")
                out = str(req["out"])
                if not text:
                    reply({"ok": False, "error": "câu đọc rỗng"})
                    continue
                last_err: Exception | None = None
                for attempt in range(2):
                    try:
                        await synth_once(text, voice, out)
                        if os.path.exists(out) and os.path.getsize(out) > 0:
                            last_err = None
                            break
                        last_err = RuntimeError("edge-tts trả về file rỗng")
                    except Exception as exc:  # noqa: BLE001
                        last_err = exc
                        if attempt == 0:
                            await asyncio.sleep(0.35)
                if last_err is not None:
                    reply({"ok": False, "error": str(last_err)})
                else:
                    reply({"ok": True, "rate": 24000, "format": "mp3"})
            except Exception as exc:  # noqa: BLE001
                reply({"ok": False, "error": str(exc)})

    asyncio.run(loop())


def run_vieneu() -> None:
    os.environ.setdefault("HF_HOME", "/data/cache/huggingface")
    # Giữ stdout sạch cho giao thức JSON-lines: chuyển log của thư viện sang stderr.
    real_stdout = sys.stdout
    sys.stdout = sys.stderr
    try:
        from vieneu import Vieneu

        t0 = time.perf_counter()
        tts = Vieneu(precision="int8")
        print(f"tts_worker: đã nạp VieNeu v3 Turbo int8 sau {time.perf_counter() - t0:.2f}s", file=sys.stderr)
    except Exception as exc:  # noqa: BLE001
        sys.stdout = real_stdout
        reply({"ok": False, "error": f"không nạp được VieNeu: {exc}"})
        return
    finally:
        sys.stdout = real_stdout

    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
            text = str(req.get("text", "")).strip()
            voice = str(req.get("voice") or "Trúc Ly")
            out = str(req["out"])
            if not text:
                reply({"ok": False, "error": "câu đọc rỗng"})
                continue
            sys.stdout = sys.stderr
            try:
                audio = tts.infer(text, voice=voice)
                tts.save(audio, out)
            finally:
                sys.stdout = real_stdout
            if not os.path.exists(out) or os.path.getsize(out) == 0:
                reply({"ok": False, "error": "VieNeu trả về file rỗng"})
            else:
                reply({"ok": True, "rate": 48000, "format": "wav"})
        except Exception as exc:  # noqa: BLE001
            sys.stdout = real_stdout
            reply({"ok": False, "error": str(exc)})


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--engine", choices=("edge", "vieneu"), required=True)
    args = parser.parse_args()
    if args.engine == "edge":
        run_edge()
    else:
        run_vieneu()


if __name__ == "__main__":
    main()
