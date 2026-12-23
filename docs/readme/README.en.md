<div align="center">
  <img src="../../docs/assets/banner.svg" alt="Islet — Dynamic Island Voice Assistant for GNOME 50 Wayland" width="100%" />

  <p>
    <img src="https://img.shields.io/badge/GNOME-50%20%C2%B7%20Wayland-4a86cf?style=flat-square&logo=gnome&logoColor=white" alt="GNOME 50 Wayland" />
    <a href="https://github.com/hotamago/islet/releases/latest"><img src="https://img.shields.io/github/v/release/hotamago/islet?style=flat-square&color=8a5cff" alt="Release" /></a>
    <a href="https://github.com/hotamago/islet/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/hotamago/islet/ci.yml?branch=main&style=flat-square&label=CI" alt="CI" /></a>
    <img src="https://img.shields.io/badge/Rust-1.90%2B-dea584?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.90+" />
    <img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License" />
    <a href="https://github.com/hotamago/islet"><img src="https://img.shields.io/github/stars/hotamago/islet?style=social" alt="GitHub stars" /></a>
    <a href="https://ko-fi.com/hotamago"><img src="https://img.shields.io/badge/Ko--fi-hotamago-ff5e5b?style=flat-square&logo=ko-fi&logoColor=white" alt="Ko-fi" /></a>
  </p>

  <p><b>A Dynamic Island voice assistant for GNOME 50 Wayland — say “hey neko” and a neon Neko pill drops smoothly from your top bar.</b></p>

  <p>
    <a href="#highlights">Features</a> ·
    <a href="#quick-install">Install</a> ·
    <a href="#screenshots">Screenshots</a> ·
    <a href="#agents-and-speech">Agents &amp; Speech</a> ·
    <a href="#documentation">Docs</a> ·
    <a href="#support">Support</a>
  </p>

  <p><b>If Islet improves your Linux workflow, please <a href="https://github.com/hotamago/islet">give it a ⭐ star</a> — it genuinely helps others discover the project!</b></p>

  <p>
    <a href="../../README.md">Tiếng Việt</a> ·
    <b>English</b>
  </p>
</div>

---

Controlling a Linux desktop by voice usually forces a tradeoff: rigid offline macros, or streaming all your audio to the cloud and stealing window focus. **Islet** gives you both worlds: capture, **“hey neko”** wake word detection, voice activity detection, and default Vietnamese ASR all run locally on your machine. Fast desktop actions (screenshots, volume, windows, lock screen…) execute instantly in Layer 1.

Anything beyond Layer 1 routes straight to a **pinned Layer 2 AI agent session** of your choice (**Claude Code**, **omp**, **Antigravity**, or any ACP agent). Replies stream into a sleek non-focus-stealing pill card with quick actions, natural TTS, optional **YOLO** mode, and live **Vietnamese / English** localization.

<div align="center">
  <img src="../../docs/assets/demo.gif" width="760" alt="Islet running on GNOME 50 Wayland" />
  <br />
  <sub>Trigger with “hey neko” or <code>Super+Alt+Space</code> — streaming replies without stealing focus.</sub>
</div>

<br />

<div align="center">
  <h3>Enjoying Islet? Help keep it free and open source.</h3>
  <p>Islet is built and shared for free. A coffee (or a GitHub star) keeps new features coming.</p>
  <p>
    <a href="https://ko-fi.com/hotamago"><img src="https://img.shields.io/badge/Support_on_Ko--fi-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white" alt="Support on Ko-fi" height="40" /></a>
    &nbsp;
    <a href="https://github.com/hotamago/islet"><img src="https://img.shields.io/badge/Star_on_GitHub-181717?style=for-the-badge&logo=github&logoColor=white" alt="Star on GitHub" height="40" /></a>
  </p>
</div>

## Table of contents

- [Highlights](#highlights)
- [Quick install](#quick-install)
- [Agents and speech](#agents-and-speech)
- [Screenshots](#screenshots)
- [Getting started](#getting-started)
- [How it works](#how-it-works)
- [CLI and configuration](#cli-and-configuration)
- [Privacy](#privacy)
- [Troubleshooting](#troubleshooting)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [Star history](#star-history)
- [Support](#support)
- [License](#license)

## Highlights

- 🐱 **Neon Neko avatar & voice-reactive border:** custom Cairo-drawn Neko cat (switchable to an **Orb**) surrounded by a smooth RGB glow that pulses with your voice.
- ⚡ **Instant local commands (Layer 1):** fast intent matching for screenshots, window management, volume, media, and lock screen with zero cloud latency.
- 🤖 **Multi-agent Layer 2 & YOLO mode:** connect a pinned session of **Claude Code**, **omp**, **Antigravity (`agy`)**, or custom ACP agents; toggle **YOLO** to auto-approve tool calls.
- 🎙️ **Flexible ASR for Vi–En mixed speech:** **Offline only** by default (Zipformer VI); add Whisper ONNX or enable **Online + Offline** with free **Groq Whisper** / **ElevenLabs Scribe**.
- 🔊 **Multi-provider TTS with automatic offline fallback:** defaults to **Microsoft Edge Neural** (`Hoài My` / `Nam Minh`), supports **ElevenLabs** & **Google Translate**, falling back to **VieNeu-TTS v3 Turbo** or lightweight **Piper**.
- 🎛️ **5-tab GTK4/libadwaita Settings window:** **General**, **Assistant**, **Speech**, **Wake Word**, **About** — live toggles for **TTS** and **wake word** without restarting the daemon.
- 🌐 **Live i18n & update checker:** switch **Tiếng Việt / English / System default** immediately across island, menu, notifications, and settings; get notified of new GitHub Releases (toggleable).
- 🔒 **Privacy & full control:** **Offline only** switches for both ASR and TTS, top-bar mic pause toggle, voice/keyboard cancel (`Esc` / “huỷ”), and barge-in anytime.

## Quick install

### One-line installer (recommended)

Automatically installs system dependencies, downloads the latest release, fetches local models, sets up **Edge Neural** & **VieNeu-TTS v3 Turbo**, enables the GNOME Shell extension, and starts the daemon (uses `/data/ai/islet` when `/data` exists, otherwise `~/.local/share/islet`):

```sh
curl -fsSL https://raw.githubusercontent.com/hotamago/islet/main/scripts/install-all.sh | bash
```

### Pre-built packages ([GitHub Releases](https://github.com/hotamago/islet/releases/latest))

Every push to the `release` branch automatically publishes `.deb`, `.AppImage`, `.tar.gz`, and the GNOME Shell extension `.zip`:

```sh
# Debian / Ubuntu (.deb)
sudo apt install ./islet_*_amd64.deb
islet-setup                              # run as your regular user to fetch models & enable extension

# AppImage (any Linux distro with GNOME 50 Wayland)
chmod +x Islet-*-x86_64.AppImage
./Islet-*-x86_64.AppImage
```

> **Note:** if no Layer 2 CLI agent (`claude`, `omp`, `agy`) is installed yet, Layer 1 local commands still work normally. Unmatched queries show a clear prompt reminding you to install a supported CLI agent.

<details>
<summary><b>System requirements &amp; build from source</b></summary>

**Requirements:**
- **GNOME Shell 50 on Wayland** (only supported configuration).
- Microphone and speakers (PipeWire).
- **Rust 1.90+** to build from source.
- **Python 3.12** (`uv` or `venv`) for **Edge Neural** and **VieNeu-TTS v3 Turbo** (optional if using Piper only).
- `libespeak-ng1` for Piper (Ubuntu 25.10+ / espeak-ng 1.53+).
- Optional: `claude`, `omp`, or `agy` for Layer 2.

**Build & install steps:**

```sh
git clone https://github.com/hotamago/islet.git
cd islet

# 1. Fetch local models (KWS, VAD, Zipformer VI ASR, Piper)
scripts/fetch-models.sh
# Optional offline Vi–En models:
# scripts/fetch-models.sh --whisper-base   # or --whisper-turbo

# 2. Install Edge Neural & VieNeu-TTS v3 Turbo Python environment
scripts/setup-tts.sh

# 3. Build release, install binary, data, PipeWire AEC, systemd --user unit & extension
scripts/install.sh            # optional: --no-start or --no-aec

# 4. Enable the extension and verify (first time may require log out / log in)
gnome-extensions enable islet@hotamago.github.io
islet doctor
```

</details>

<details>
<summary><b>Uninstall</b></summary>

```sh
scripts/uninstall.sh            # stops services, disables the extension; removes binary, units, echo-cancel, extension & data
scripts/uninstall.sh --purge    # also removes ~/.config/islet and all of ~/.local/share/islet
```

With the .deb package: run `islet-setup --uninstall [--purge]` before removing the package — it calls the
`scripts/uninstall.sh` installed in `/usr/share/islet` to clean the user's files. Config, pinned sessions, voice
samples, models (under `/data/ai/islet/models`, never deleted) and the TTS environment are kept for reinstalling.

</details>

## Agents and speech

### Supported Layer 2 agents

Switch agents, models, effort, pinned sessions, and **YOLO** mode live in **Settings → Assistant** with no restart required.

| Agent | Protocol | Notes |
| --- | --- | --- |
| **Claude Code** (`claude`) | `stream-json` | Persistent session with interactive tool permission prompts on the island |
| **omp** | ACP | Live retry status (`retry 2/10…`) and concise permission summaries |
| **Antigravity** (`agy`) | ACP | Seamless switching alongside Claude and omp |
| **Custom ACP agents** | ACP | Configure additional agents under `[agent.acp.<id>]` in `config.toml` |

### Speech recognition (ASR)

| Mode | Provider | Notes |
| --- | --- | --- |
| **Offline** *(default)* | **Zipformer VI** | Lightweight, fast, 100% local Vietnamese recognition |
| **Offline** *(optional)* | **Whisper ONNX** | `base` / `small` / `turbo` — better for mixed Vi–En speech |
| **Online + Offline** | **Groq Whisper** | Free tier (`~/.config/agent-secrets/groq.apikey`), falls back offline |
| **Online + Offline** | **ElevenLabs Scribe** | `scribe_v2` / `scribe_v1`, shares the ElevenLabs API key |

### Text-to-speech (TTS)

| Mode | Provider | Default voices / notes |
| --- | --- | --- |
| **Online** *(default)* | **Microsoft Edge Neural** | `Hoài My` (Female) / `Nam Minh` (Male), natural and free |
| **Online** | **ElevenLabs** | Custom API key, model & Voice ID (premade voices on free tier) |
| **Online** | **Google Translate** | Quick zero-key fallback |
| **Offline** *(default)* | **VieNeu-TTS v3 Turbo** | `Trúc Ly` / `Ngọc Huyền` (48 kHz, runs locally) |
| **Offline** *(lightweight)* | **Piper** | `vi_VN-vais1000-medium`, laptop-friendly |

> Every online mode **automatically falls back to offline** on network, connection, or quota errors. Switch to **Offline only** or disable TTS entirely under **Settings → Speech**.

## Screenshots

### Desktop island

<table align="center">
  <tr>
    <td align="center" width="50%"><img src="../../docs/assets/shot-listening.png" width="410" alt="Listening state" /><br /><sub><b>Listening</b> — Neko avatar and voice-reactive glow</sub></td>
    <td align="center" width="50%"><img src="../../docs/assets/shot-done.png" width="410" alt="Layer 1 result" /><br /><sub><b>Instant Layer 1</b> — screenshot completed</sub></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="../../docs/assets/shot-answer.png" width="410" alt="Layer 2 reply" /><br /><sub><b>Layer 2 reply</b> — attached card, live timer &amp; quick actions</sub></td>
    <td align="center" width="50%"><img src="../../docs/assets/shot-confirm.png" width="410" alt="Confirmation dialog" /><br /><sub><b>Confirmation</b> — destructive actions always ask first</sub></td>
  </tr>
  <tr>
    <td align="center" colspan="2"><img src="../../docs/assets/shot-light.png" width="440" alt="Light theme" /><br /><sub><b>Light theme</b> — card matches system theme, pill stays dark</sub></td>
  </tr>
</table>

### Settings window (5 tabs)

<table align="center">
  <tr>
    <td align="center" width="50%"><img src="../../docs/assets/prefs-general.png" width="410" alt="General tab" /><br /><sub><b>General</b> — language, auto-update, theme, Neko / Orb</sub></td>
    <td align="center" width="50%"><img src="../../docs/assets/prefs-agent.png" width="410" alt="Assistant tab" /><br /><sub><b>Assistant</b> — Layer 2 agent, YOLO mode, model, effort &amp; session</sub></td>
  </tr>
  <tr>
    <td align="center" width="50%"><img src="../../docs/assets/prefs-speech.png" width="410" alt="Speech tab" /><br /><sub><b>Speech</b> — ASR &amp; TTS, live TTS enable/disable toggle</sub></td>
    <td align="center" width="50%"><img src="../../docs/assets/prefs-wake.png" width="410" alt="Wake Word tab" /><br /><sub><b>Wake Word</b> — toggle Hey Neko, voice samples &amp; live test</sub></td>
  </tr>
  <tr>
    <td align="center" colspan="2"><img src="../../docs/assets/prefs-about.png" width="440" alt="About tab" /><br /><sub><b>About</b> — Neko icon, version, update checker &amp; Ko-fi</sub></td>
  </tr>
</table>

## Getting started

1. **Invoke Islet:** say **“hey neko”** (or “hi neko”, “ok neko”), press `Super+Alt+Space`, or click the top-bar indicator.
2. **Enroll your voice (recommended):** open **Settings → Wake Word → Record voice** so Islet matches your voice and ignores videos or nearby speakers.
3. **Run fast Layer 1 commands** or type directly using the keyboard button on the pill:

| Command (vi) | Action |
| --- | --- |
| “chụp màn hình” | Save screenshot to `~/Pictures/Screenshots` |
| “tắt tiếng” | Mute audio output |
| “chuyển cửa sổ” | Switch window (`Alt+Tab`) |
| “khoá màn hình” | Lock screen immediately |

4. **Quick controls on reply cards:** **copy** (`Ctrl+C` on hover), **pin**, **collapse**, **follow-up mic**, **mute** (keeps the card open), `Return` to confirm, and `Esc` / “huỷ” / “hey neko” to barge in anytime.

> Unmatched commands pause for **1.2 seconds** (click to edit or cancel) before forwarding to your Layer 2 agent. Voice turns are spoken aloud; typed turns stay silent.

## How it works

```mermaid
flowchart TD
    call["Trigger: hey neko or hotkey"] --> listen["Listen & segment speech (VAD)"]
    listen --> asr["Recognize speech (ASR)"]
    asr --> match["Match intent library (Layer 1)"]
    match -->|"match"| layer1["Run action, display & speak brief reply"]
    match -->|"no match"| grace["1.2s grace period to edit or cancel"]
    grace --> layer2["Forward to Layer 2 agent"]
    layer2 --> answer["Stream reply to card & speak first paragraphs"]
    layer1 --> hide["Collapse island"]
    answer --> hide
    cancel["Cancel: say cancel, Esc, close"] -.-> listen
    cancel -.-> grace
    cancel -.-> layer2
    cancel -.-> answer
    cancel -.-> hide
```

<details>
<summary><b>Daemon &amp; GNOME Shell extension architecture</b></summary>

```mermaid
flowchart LR
    subgraph daemon["Rust Daemon (systemd --user)"]
        core["islet: state machine, D-Bus, actions"]
        audio["islet-audio: KWS, VAD, ASR, earcons, multi-TTS"]
        nlu["islet-nlu: intent matching"]
        claude["islet-claude: Claude Code session"]
        acp["islet-acp: omp, agy (ACP)"]
        core --- audio
        core --- nlu
        core --- claude
        core --- acp
    end
    mic["Mic (PipeWire)"] --> core
    core <-->|"D-Bus"| ext["GNOME Shell Extension: island, indicator, hotkeys"]
    core --> speaker["Speakers (Edge / ElevenLabs / Google → VieNeu / Piper)"]
    core --> cli["claude CLI (stream-json)"]
    core --> acpcli["omp acp, agy acp (ACP)"]
```

</details>

## CLI and configuration

<details>
<summary><b><code>islet</code> CLI commands</b></summary>

All commands accept `--config <file>` to use a custom configuration file.

| Command | Purpose |
| --- | --- |
| `islet run` | Run the daemon (`--no-audio`, `--wav <file>`, `--no-claude`, `--no-speech`) |
| `islet activate` | Start listening immediately |
| `islet cancel` | Cancel the active turn |
| `islet state` | Print current daemon state |
| `islet say <text>` | Submit text as if spoken (bypasses mic) |
| `islet respond <request_id> <choice>` | Answer a pending confirmation (`allow` or `deny`) |
| `islet nlu <text>` | Test Layer 1 matching without the daemon |
| `islet speak [--out <file.wav>] <text>` | Preview speech with the active TTS configuration |
| `islet session show [--agent <id>]` | Show the pinned session for an agent (default `claude`) |
| `islet session pin <id> [--cwd <dir>] [--agent <id>]` | Pin an existing session |
| `islet session new [--agent <id>]` | Unpin; next Layer 2 turn starts a fresh session |
| `islet log unmatched [--limit <n>]` | List frequent unmatched utterances to expand intents |
| `islet doctor` | Check config, data, models, TTS, and D-Bus health |

</details>

<details>
<summary><b>Configuration paths &amp; custom Layer 1 intents</b></summary>

| Path | Purpose |
| --- | --- |
| `~/.config/islet/config.toml` | User config (template: `data/config.example.toml`) |
| `~/.config/agent-secrets/elevenlabs.apikey` | ElevenLabs API key for TTS and Scribe STT (`700` / `600`) |
| `~/.config/agent-secrets/groq.apikey` | Free Groq Whisper API key (`700` / `600`) |
| `~/.local/share/islet/islet.db` | SQLite database for pinned sessions, settings & logs |
| `/data/ai/islet/models` | KWS, VAD, ASR, and Piper models (or `~/.local/share/islet/models`) |
| `/data/ai/islet/venv-tts` | Python venv for Edge Neural & VieNeu-TTS v3 Turbo |
| `~/.local/share/islet/pipewire/islet-echo-cancel.conf` | PipeWire echo-cancel config, run by `islet-echo-cancel.service` |
| `~/.config/islet/intents/*.yaml` | Custom Layer 1 sentences loaded after built-ins |
| `~/.config/islet/actions.yaml` | Custom actions (matching intent names override built-ins) |

See [`docs/intents.md`](../../docs/intents.md) to add custom intents without touching Rust code.

</details>

## Privacy

- Audio capture, wake word detection, VAD, and default ASR always run **locally on your machine**.
- Voice enrollment samples stay on disk at `~/.local/share/islet/voice/` and can be deleted anytime in **Settings → Wake Word**.
- Unmatched prompts are sent to your selected Layer 2 agent. In **Online + Offline** mode, only the active audio segment (ASR) or reply text (TTS) is sent to your chosen provider; choose **Offline only** (or turn TTS off) to stay 100% local.
- API keys live exclusively under `~/.config/agent-secrets/` (`0700`/`0600`), never in TOML or SQLite.
- Automatic update checks make a single anonymous GET to the GitHub Releases API and can be disabled under **General → Check for updates automatically**.

## Troubleshooting

| Task | Command |
| --- | --- |
| Check config, models, TTS & connections | `islet doctor` |
| Stream daemon logs | `journalctl --user -u islet -f` |
| Restart daemon | `systemctl --user restart islet` |
| Inspect unmatched commands | `islet log unmatched` |
| Check GNOME Shell extension logs | `journalctl --user -b /usr/bin/gnome-shell \| grep -i islet` |
| Test speech output | `islet speak "xin chào"` |

## Documentation

| Document | Topic |
| --- | --- |
| [`docs/design.md`](../../docs/design.md) | Architecture, state machine, D-Bus & YAML contracts |
| [`docs/audio.md`](../../docs/audio.md) | KWS, voice matching, VAD, ASR, earcons & multi-TTS |
| [`docs/intents.md`](../../docs/intents.md) | Intent syntax, built-in commands & customization |
| [`docs/claude.md`](../../docs/claude.md) | Claude Code bridge & pinned sessions |
| [`docs/extension.md`](../../docs/extension.md) | GNOME Shell extension, Neko avatar, 5 settings tabs & headless tests |
| [`docs/development.md`](../../docs/development.md) | Building from source, testing & release process |
| [`CONTRIBUTING.md`](../../CONTRIBUTING.md) · [`SECURITY.md`](../../SECURITY.md) · [`CHANGELOG.md`](../../CHANGELOG.md) | Contributing, security policy & changelog |

## Contributing

Bug reports, Vietnamese/English intent additions, translations, and feature PRs are welcome! See [`CONTRIBUTING.md`](../../CONTRIBUTING.md) and [`docs/development.md`](../../docs/development.md).

## Star history

<div align="center">
  <a href="https://star-history.com/#hotamago/islet&Date">
    <img src="https://api.star-history.com/svg?repos=hotamago/islet&type=Date" width="680" alt="Star History Chart" />
  </a>
</div>

## Support

If Islet makes your desktop faster or more fun, consider [buying me a coffee on Ko-fi](https://ko-fi.com/hotamago) or giving the repo a ⭐ star on GitHub!

## License

Released under the [MIT License](../../LICENSE). Audio fixtures under `tests/fixtures` were generated using Piper voices `en_US-amy-low` (Mycroft Mimic 3) and `vi_VN-vais1000-medium` (VAIS-1000, CC BY 4.0). The fallback Piper voice `vi_VN-vais1000-medium` is downloaded during setup and not bundled in this repository.

<div align="center">
  <sub>Made with ❤️ for the GNOME &amp; Linux community.</sub>
</div>
