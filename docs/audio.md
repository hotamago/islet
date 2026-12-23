# Lớp âm thanh (`islet-audio`)

Thu âm, dò từ đánh thức, cắt câu và nhận dạng tiếng Việt chạy 100% cục bộ qua [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx)
(crate `sherpa-onnx` chính thức, liên kết tĩnh), thu phát bằng `cpal`. Âm thanh từ micro không bao giờ rời khỏi máy.
Phần đọc thành tiếng (TTS) hỗ trợ đa nguồn **Online + Offline** (tự động rơi về Offline khi mất mạng, lỗi hoặc hết quota)
hoặc **Chỉ Offline**.

```
micro (Pulse của PipeWire, đoạn 100 ms, 16 kHz mono; ưu tiên nguồn khử vọng "Islet echo-cancel")
  └─> cổng VAD Silero ──có tiếng nói──> KWS "hey neko" / mẫu giọng ──bắt được──> earcon Wake + chế độ Listen
                                                                                 └─> VAD cắt câu ─> ASR tiếng Việt ─> Utterance

câu cần đọc ─> [Online: Edge Neural | ElevenLabs | Google Translate]
                   └─(mất mạng / lỗi / hết quota / chế độ Offline)─> [Offline: VieNeu-TTS v3 Turbo (48 kHz) | Piper VITS (22,05 kHz)]
             ─> loa mặc định (từng câu, nối tiếp)
```

## Model

Tải bằng `scripts/fetch-models.sh` về `/data/ai/islet/models` (kiểm sha256, chạy lại không tải lại).

| Việc | Model mặc định | Vì sao |
|---|---|---|
| Từ đánh thức | `kws-gigaspeech-3.3M` (zipformer streaming, BPE tiếng Anh) | Bắt 10/10 mẫu TTS "hey / hi / okay neko" và 14/15 lần đọc giọng Việt thật (với các cách viết ở dưới); bản `kws-zh-en-3M` (âm vị) bỏ sót 6/8 mẫu của từ cũ "hey ex bot" |
| Cắt câu | `vad-silero` (`silero_vad.onnx`) | Chỉ tốn 0,17 % một nhân khi chạy liên tục |
| Nhận dạng | `asr-vi-int8-2025-04-20` (zipformer offline, 70 nghìn giờ tiếng Việt) | 27/45 câu lệnh đúng nguyên văn, bản `asr-vi-30M-int8` 24/45 |
| Đọc thành tiếng | `tts-vi-vais1000` (Piper `vi_VN-vais1000-medium`, int8, CC BY 4.0) | Rõ dấu nhất trong ba giọng Piper tiếng Việt; chính ASR ở trên nghe lại đúng nguyên văn phần lớn câu |

`--alt` tải thêm hai model để so sánh, `--dev` tải thêm các giọng TTS khác để sinh file kiểm thử.

Model tiếng Việt là offline: VAD cắt xong câu thì mới giải mã. Câu lệnh ngắn nên giải mã chỉ 15–25 ms.

## Cấu hình (`[audio]` trong `config.toml`)

Mọi trường có mặc định; chỉ ghi cái cần đổi.

```toml
[audio]
models_dir = "/data/ai/islet/models"

[audio.input]
device = "USB Audio"        # một phần tên micro; bỏ trống là nguồn mặc định. Xem: listen --devices
buffer_ms = 100             # đoạn thu; ngắn hơn thì trễ ít hơn nhưng tốn CPU hơn
prefer_aec = true           # không ghi device: dùng nguồn "Islet echo-cancel" nếu có, không thì nguồn mặc định

[audio.wake]
keywords = ["HEY NEKO", "HEY NECK", "HIGH NEGO", "OK NECO", ...]   # mặc định: 5 lời gọi × 7 cách nghe "neko", xem dưới
threshold = 0.3             # thấp: dễ bắt hơn, dễ bắt nhầm hơn
vad_gate = true             # chỉ chạy KWS khi có tiếng nói

[audio.vad]
endpoint_silence_ms = 700   # im lặng bao lâu thì coi là nói xong
no_speech_timeout_ms = 5000
max_utterance_ms = 10000

[audio.asr]
mode = "offline"                     # offline (mặc định) | auto (Online + Offline) | online
online_provider = "groq"             # groq (Whisper miễn phí) | elevenlabs (Scribe)
groq_model = "whisper-large-v3-turbo" # whisper-large-v3-turbo | whisper-large-v3
# API key Groq chỉ lưu trong ~/.config/agent-secrets/groq.apikey (quyền 600), không ghi vào TOML.
elevenlabs_model = "scribe_v2"       # scribe_v2 | scribe_v1 (dùng chung elevenlabs.apikey)
language = "vi"                      # vi | "" (tự nhận mix Việt–Anh) | en
model = "asr-vi-int8-2025-04-20"     # thư mục Zipformer hoặc Whisper ONNX trong models_dir
hotwords_score = 1.5                 # ưu tiên cụm từ trong thư viện câu mẫu (chỉ Zipformer); 0 là tắt
unload_after_s = 300                 # bỏ model khỏi RAM sau 5 phút không dùng; 0 là giữ luôn

[audio.tts]
mode = "auto"                        # auto (Online + Offline) | online | offline (Chỉ Offline)
online_provider = "edge"             # edge (mặc định) | elevenlabs | google
edge_voice = "vi-VN-HoaiMyNeural"    # vi-VN-HoaiMyNeural (Nữ) | vi-VN-NamMinhNeural (Nam)
elevenlabs_model = "eleven_flash_v2_5"
elevenlabs_voice = "EXAVITQu4vr4xnSDxMaL"
# API key ElevenLabs chỉ lưu trong ~/.config/agent-secrets/elevenlabs.apikey (quyền 600), không ghi vào TOML.
online_lang = "vi"                   # ngôn ngữ Google Translate TTS
online_timeout_ms = 5000
offline_provider = "vieneu"          # vieneu (mặc định) | piper (nhẹ cho laptop)
vieneu_voice = "Trúc Ly"             # "Trúc Ly" (Nữ Bắc) | "Ngọc Huyền" (Nữ Bắc)
# tts_python = "/data/ai/islet/venv-tts/bin/python"
# tts_worker = "/home/<user>/.local/share/islet/tts_worker.py"
model = "tts-vi-vais1000"            # thư mục giọng Piper trong models_dir
speed = 1.0                          # tốc độ Piper (0.5..2.0)
volume = 1.0                         # nhân biên độ, 0..2
device = "Built-in"                  # một phần tên loa; bỏ trống là loa mặc định. Xem: islet doctor
unload_after_s = 300                 # bỏ giọng/worker khỏi RAM sau 5 phút không đọc; 0 là giữ luôn
```

**Từ đánh thức** ghi bằng chữ; Islet tự tách thành token của model KWS (SentencePiece cho model BPE, từ điển phát âm cho
model âm vị). Cách viết chỉ dùng chữ A–Z không dấu; chữ có dấu bị từ chối vì model không nghe ra. Mỗi cách viết cho ra
một chuỗi token khác nhau ("HEY NEKO" là `▁HE Y ▁NE K O`, "HEY NECK" là `▁HE Y ▁NE CK`), nên ghi vài cách viết thì bắt
được nhiều cách đọc hơn. Muốn thử cách đọc lạ thì ghi thẳng token:

```toml
[audio.wake]
keywords = [
  "HEY NEKO",
  { phrase = "hây nê cô", tokens = "▁HE Y ▁NE CK", threshold = 0.2 },
]
```

Token phải có trong `tokens.txt` của model, không có thì daemon báo lỗi ngay lúc khởi động.

**Bắt nhầm nhiều:** tăng `threshold` (0,35–0,4) hoặc bỏ bớt cách viết. **Hay bị lỡ:** giảm `threshold` (0,2), thêm cách
viết, hoặc đặt `vad_gate = false` nếu lỡ là do âm đầu bị nuốt.

**Vì sao mặc định có nhiều cách viết.** Model KWS học tiếng Anh. Giọng Việt đọc "hey xbot" (từ cũ) ra 0/14 lần, đọc
"hey neko" với đúng cách viết chuẩn cũng chỉ 0–1/15, hạ ngưỡng hay tăng `boost` không giúp: model không đi qua chuỗi token
`▁NE K O`. Giải mã chính các lần đọc đó bằng model KWS như một bộ nhận dạng streaming thường thì thấy nó nghe "nê cô"
thành `▁NE CK`, `▁NE G O`, `▁N IC K`, `▁NE CO`, `▁NA K O`, và "hai" thành `▁HIGH`. Mặc định vì thế ghép 5 lời gọi (HEY,
HI, HIGH, OKAY, OK) với 7 cách nghe (NEKO, NECK, NEGO, NECO, NICK, NICKO, NAKO), ngưỡng 0,3:

| Bộ thử | Kết quả |
|---|---|
| 15 lần đọc "hey / ok / hi neko" giọng Việt thật | bắt 14 |
| 14 lần đọc "hey xbot" và 3 câu tiếng Việt của cùng người | không bắt nhầm |
| `tests/fixtures`: 10 mẫu có từ đánh thức, 53 mẫu không có | bắt 10/10, không bắt nhầm |
| 2 phút lời nói tổng hợp tiếng Việt và tiếng Anh (`make-fixtures.py --long`) | không bắt nhầm |

Đổi lại, câu tiếng Anh như "hey Nick" hay "okay, neck…" cũng đánh thức. Giọng khác hẳn mà hay bị lỡ thì mở cửa sổ cài
đặt, trang Từ đánh thức, bấm Nghe thử rồi nói vài lần: mỗi câu hiện chữ model nghe được, bấm Thêm để ghi nó thành cách
viết (mục "Nghe thử từ đánh thức" ở dưới).

## Từ đánh thức theo mẫu giọng

Model KWS học tiếng Anh. Giọng Việt nói nhanh "hey neko" có khi model nghe ra chữ khác hẳn (OH MOBILE, HOLD MACRO…),
nên với một số người không ngưỡng nào bắt được. Mẫu giọng nhận theo đúng cách người đó phát âm, không phụ thuộc ngôn
ngữ của model.

**Cách hoạt động.** Âm thanh được đổi thành đặc trưng MFCC: khung Hann 25 ms, bước 20 ms, 40 băng mel 80–7600 Hz, lấy
hệ số 2–19 rồi chuẩn hoá L2 từng khung. Mỗi mẫu ghi được cắt phần có tiếng (khối 10 ms có RMS từ 10 % khối to nhất,
lùi đầu 20 ms) rồi kéo giãn về 5 độ dài, từ nhanh hơn 25 % tới chậm hơn 18 %. Điểm tại mỗi khung là trung bình tích vô
hướng theo khung giữa mẫu và âm thanh đang nghe, lấy cao nhất trên mọi mẫu và mọi độ dài. Vượt ngưỡng thì lấy đỉnh
trong 60 ms sau đó, báo cuối từ đánh thức là cuối khung đỉnh lùi 40 ms, rồi khoá 0,9 s. Bộ dò chỉ chạy khi cổng VAD
mở, như KWS. Có mẫu giọng thì nó thay KWS hẳn, không chạy cả hai.

**Ghi mẫu.** Mặc định 4 lần (3–8), mỗi lần là một câu VAD cắt ra. Một lần bị từ chối khi: đỉnh dưới 0,03 (nhỏ quá),
phần có tiếng dưới 0,25 s (ngắn quá) hay trên 1,6 s (dài quá), hoặc điểm khớp với các mẫu trước dưới 0,55 (khác hẳn
các lần trước). Mức này để thấp vì điểm giữa hai lần gọi thật đổi theo đường micro: qua bộ khử vọng (có lọc ồn) thì từ
0,72 trở lên, micro thô chỉ 0,61–0,76. Câu khác lọt qua được bắt khi đủ mẫu: mỗi mẫu được so với các mẫu còn lại, mẫu
thấp nhất kém trung vị của các mẫu kia từ 0,07 trở lên thì bị bỏ và xin thêm một lần (trên giọng thật, bộ toàn lần gọi
cách nhau tối đa 0,055, bộ lẫn "chụp màn hình" hay một câu nói thường cách từ 0,089). Xong thì tính độ đều: so mỗi mẫu
với các mẫu còn lại, lấy điểm thấp nhất. Nói như lúc gọi thật, ở chỗ hay
ngồi, cùng micro. Đổi micro thì ghi lại.

**Lưu.** Các mẫu nằm ở `~/.local/share/islet/voice/sample-N.wav`, thư mục 0700, file 0600. Ghi lại thì thay hết mẫu cũ.
Giữ âm thanh chứ không chỉ đặc trưng, để đổi thuật toán không phải ghi lại. Cấu hình tay:

```toml
[audio.wake]
voice_samples = ["~/.local/share/islet/voice/sample-1.wav", ...]
voice_threshold = 0.80      # cao: khó bắt nhầm hơn nhưng dễ lỡ hơn
```

Mẫu ghi trong cửa sổ cài đặt thay giá trị trong `config.toml`.

**Nghe thử.** Khi dùng mẫu giọng, nghe thử không có chữ model nghe được mà có điểm khớp từng câu (`WakeTestScore`).

Số đo (2026-12-19, i5-14600K, micro USB, nguồn khử vọng của PipeWire):

| Đo | Kết quả |
|---|---|
| KWS mặc định, giọng thật một người nói nhanh | không bắt lần nào trong 18 lần gọi, ở mọi ngưỡng thử |
| Mẫu giọng cắt tay, 3 mẫu, ngưỡng 0,80, 16 lần gọi không dùng làm mẫu (ba bộ mẫu khác nhau) | khử vọng: 14, 15 và 16/16; micro thô: 16/16 cả ba |
| Như trên, 4 mẫu, 15 lần gọi không dùng làm mẫu | khử vọng 14/15, micro thô 15/15 |
| Ghi mẫu qua engine (VAD tự cắt, 4 mẫu từ các lần gọi đầu), cả bản ghi 19 lần gọi kể cả 4 lần làm mẫu | khử vọng 18/19 (lỡ lần đầu, lúc bộ khử vọng chưa ổn định), micro thô 19/19 |
| Báo nhầm, 7,3 giờ giọng đọc tiếng Việt và tiếng Anh của nhiều người (FLEURS), chạy liên tục không cổng VAD | 0–0,4 lần/giờ ở 0,80; 0 ở 0,82 |
| TTS: cùng giọng nói "hey neko" so với giọng khác nói đúng câu đó | điểm 0,92 so với 0,35 |
| CPU | khoảng 0,014 % một nhân (1,2 giờ âm thanh trong 0,6 s) |

## Nghe thử từ đánh thức

Cửa sổ cài đặt (trang Từ đánh thức, nhóm Nghe thử) giải mã micro bằng chính model KWS như một bộ nhận dạng thường, nên
thấy được model nghe câu mình nói ra chữ gì. Bấm "Bắt đầu nghe thử" rồi nói vài lần: mỗi câu hiện chữ model nghe được
kèm chuỗi token; câu nào bắt được từ đánh thức thì có nhãn "Bắt được: <cách viết>". Bấm "Thêm" để ghi câu đó thành một
cách viết mới. Lúc nghe thử, hòn đảo không bật; thử tự dừng sau 120 s, khi đóng cửa sổ hay rời trang.

Thử trên file wav thì dùng ví dụ `wake_probe`:

```sh
cargo run -p islet-audio --example wake_probe -- tests/fixtures/en_wake_hi_neko_ryan.wav \
    [--keyword "HEY NEKO"]... [--threshold 0.3]
```

Nó chạy engine ở chế độ nghe thử trên file, in mỗi câu nghe xong (`final`) và mỗi lần bắt được. Kết quả trên vài file
`en_wake_*` trong `tests/fixtures`:

| File | Bắt | Nghe (final) |
|---|---|---|
| `en_wake_hey_neko_amy.wav` | `HEY_NICK` (`HEY NICK`) | `PAYNECO` (`PA Y NE CO`) |
| `en_wake_okay_neko_amy.wav` | `OKAY_NEGO` (`OKAY NEGO`) | `OKAY NIKO` (`OKAY N I K O`) |
| `en_wake_hey_neko_ryan.wav` | `HEY_NICKO` (`HEY NICKO`) | `PAIN ECO` (`PA IN E CO`) |
| `en_wake_okay_neko_ryan.wav` | `OKAY_NICKO` (`OKAY NICKO`) | `OKAY NIKO` (`OKAY N I K O`) |
| `en_wake_hi_neko_ryan.wav` | `HIGH_NECO` (`HIGH NECO`) | `HIGH NIKO` (`HIGH N I K O`) |

Bảng này cho thấy vì sao mặc định phải có nhiều cách viết: cùng một câu "hey neko" mà model nghe ra `HEY NICK`,
`PAYNECO`, `HIGH NIKO`… tuỳ giọng.

## Hành vi của engine

- `WaitWake`: chỉ VAD chạy; có tiếng nói thì bộ dò từ đánh thức (KWS hoặc mẫu giọng) nhận cả 1 s trước đó. Bắt được
  từ khoá thì phát `Wake`, tự sang `Listen` và cắt câu bắt đầu ngay sau từ khoá. VAD được mồi bằng 0,6 s cuối từ khoá
  để câu lệnh nói liền một hơi ("hey neko bật nhạc") vẫn được cắt ra; phần nói liền sau mồi ngắn hơn 0,4 s coi là đuôi
  từ khoá, bỏ.
- `Listen`: phát `Level` (25 lần/giây), `SpeechStart`, rồi `Utterance` khi nói xong và tự về `WaitWake`. Không nói gì
  trong `no_speech_timeout_ms` thì phát `NoSpeech`. Câu chỉ toàn tiếng ồn (ASR ra chữ rỗng) thì nghe tiếp.
- `Barge`: nhận dạng mọi câu nói, gửi `Utterance { mode: Barge }` để daemon xét có phải câu huỷ không; không tự đổi chế độ.
- Ghi mẫu giọng (`Engine::start_enroll`, chạy đè lên chế độ hiện tại như nghe thử, không phải một `Mode`): mỗi câu VAD
  cắt ra được xét, phát `AudioEvent::Enroll` với `EnrollEvent::Step` (nhận hay lý do từ chối), `Level`, và `Done` (các
  đoạn đã nhận cùng độ đều) rồi tự về chế độ cũ. Trong lúc ghi không dò từ đánh thức. `set_mode` đến giữa chừng được
  giữ lại, áp khi xong; `Paused` thì dừng ghi luôn.
- `Paused`: dừng luồng thu, biểu tượng micro của GNOME tắt.
- Rút micro ra thì phát `Error` và cứ 2 s thử mở lại.

**Nhận dạng mix Việt–Anh (ASR đa nguồn).** Mặc định `mode = "offline"` với `asr-vi-int8-2025-04-20` (57 MB, cực nhẹ,
nhanh cho tiếng Việt thuần). Khi hay nói xen tiếng Anh có thể chọn:

- **Offline Whisper ONNX** (chạy trực tiếp qua `sherpa-onnx` trong Rust, không cần Python): tải thêm bằng
  `scripts/fetch-models.sh --whisper-base` (~198 MB, nhẹ cho laptop), `--whisper-small` hoặc `--whisper-turbo`
  (~538 MB, chính xác nhất offline). `Transcriber` tự phân biệt thư mục Zipformer (có `joiner*.onnx`) với Whisper
  (có `*encoder*.onnx` + `*decoder*.onnx` + `*tokens.txt`).
- **Online `mode = "auto"`** (`online_asr.rs`, thuần Rust gửi WAV 16-bit multipart; `Barge` luôn chạy offline để nhanh
  và tiết kiệm quota; lỗi/hết quota tự rơi về offline với cooldown 30 s):
  - **Groq Whisper** (`whisper-large-v3-turbo`, `whisper-large-v3`): gói miễn phí không cần thẻ tại
    `console.groq.com`. API key chỉ lưu tại `~/.config/agent-secrets/groq.apikey` (`0700`/`0600`).
  - **ElevenLabs Scribe** (`scribe_v2`, `scribe_v1`): dùng chung `~/.config/agent-secrets/elevenlabs.apikey` (API key
    cần bật quyền `speech_to_text`).

## Đọc thành tiếng

`Speaker` chạy hai luồng: một luồng tổng hợp từng câu rồi đẩy vào bộ đệm của loa, một luồng theo dõi bộ đệm để báo mức
âm (`Level`) và báo đọc xong (`Finished`) khi bộ đệm đã cạn thêm 350 ms. Khoảng chờ đó lớn hơn bộ đệm loa (60 ms) cộng
phần 200 ms VAD lấy lùi lúc bắt đầu nghe, nên câu trả lời đầu tiên sau câu hỏi không lẫn đuôi giọng đọc. `stop()` bỏ câu
đang chờ và xoá bộ đệm ngay, không báo `Finished`. `Speaker::reconfigure` đổi cấu hình TTS nóng khi người dùng sửa trong
trang **Giọng đọc** mà không cần khởi động lại daemon.

**Âm báo ngắn (earcon).** `Speaker` tổng hợp trực tiếp bằng sóng sin thuần Rust (`Earcon::{Wake, Confirm, Error}`) phát
nhanh khi đánh thức, hỏi xác nhận hoặc báo lỗi mà không cần gọi TTS hay giữ file âm thanh ngoài.

**Môi trường Edge Neural & VieNeu-TTS (`scripts/setup-tts.sh`).** Cài Python 3.12 venv dùng chung tại `/data/ai/islet/venv-tts`
với `edge-tts`, `vieneu` và ghim `tokenizers<1` (vì `tokenizers 1.0.0` bỏ `Tokenizer.encode` làm lỗi `vieneu`), đồng thời
tải sẵn model **VieNeu-TTS v3 Turbo** bản `int8` và hai giọng `Trúc Ly`, `Ngọc Huyền` vào `HF_HOME=/data/cache/huggingface`.
Worker Python bền vững `data/tts_worker.py` giao tiếp theo dòng JSON-lines:

- `--engine edge`: Microsoft Edge Neural (`vi-VN-HoaiMyNeural` mặc định, `vi-VN-NamMinhNeural`). Tự thử lại khi gặp lỗi
  ngắt kết nối mã `1006`.
- `--engine vieneu`: VieNeu-TTS v3 Turbo `int8` cục bộ, xuất WAV 48 kHz mono (chất lượng tự nhiên hơn Piper nhiều). Cả hai
  worker và model Piper đều tự giải phóng khỏi RAM sau `unload_after_s` giây không đọc.

**ElevenLabs & Google Translate.** Được gọi trực tiếp bằng Rust (`ureq` + `symphonia` giải mã MP3) trong `online_tts.rs`:

- **ElevenLabs:** API key **chỉ** lưu ở `~/.config/agent-secrets/elevenlabs.apikey` (thư mục `700`, file `600`), không bao
  giờ ghi vào `config.toml` hay SQLite. Có thể đổi `elevenlabs_model` (mặc định `eleven_flash_v2_5`) và `elevenlabs_voice`.
  Gặp HTTP `401`/`402`/`429` (sai key / hết quota) hoặc lỗi mạng thì tự rơi về Offline ngay với thời gian chờ thử lại
  (cooldown).
- **Google Translate:** endpoint TTS miễn phí không cần key, dùng khi người dùng chọn `online_provider = "google"`.

**Cơ chế dự phòng (`mode = "auto"`).** Khi bật **Online + Offline** (mặc định), Islet gọi nhà cung cấp online trước; nếu
mất mạng, timeout, `401`/`402`/`429` hay lỗi kết nối thì rơi sang Offline (`vieneu` nếu môi trường sẵn sàng, không thì
`piper`). Chọn `mode = "offline"` (**Chỉ Offline**) để không bao giờ gửi chữ ra ngoài.

**Âm vị Piper.** sherpa-onnx từ 2.0 không còn kèm espeak-ng, nên giọng Piper cần âm vị đưa từ ngoài vào. `islet-audio` nạp
`libespeak-ng.so.1` lúc chạy (gói `libespeak-ng1`, thường đã có cùng speech-dispatcher), lấy âm vị IPA theo từng câu
giống Piper, kể cả đọc số ("20%" là "hai mươi phần trăm"). Thiếu thư viện thì Piper tắt, phần còn lại vẫn chạy.

**Khử vọng.** Loa và micro cùng mở thì tiếng đọc lọt vào micro. Trong lúc đọc daemon chỉ dò từ đánh thức, nhưng để "hey
neko" vẫn bắt được khi loa đang phát, nên cài module khử vọng WebRTC của PipeWire:
`packaging/pipewire/islet-echo-cancel.conf` là cấu hình độc lập cho một tiến trình `pipewire -c` riêng, do
`islet-echo-cancel.service` (systemd --user) quản. Dịch vụ đó `PartOf=islet.service pipewire.service` nên sống chết
theo Islet: tắt daemon hay gỡ Islet là module tắt theo. `scripts/install.sh` chép cấu hình vào
`~/.local/share/islet/pipewire/` và bật dịch vụ (`--no-aec` để bỏ). Bản cài cũ để file trong
`~/.config/pipewire/pipewire.conf.d/` thì `scripts/install.sh` và `scripts/uninstall.sh` dọn, `islet doctor` cảnh báo.
Nó tạo nguồn "Islet echo-cancel" lấy tham chiếu từ monitor của loa mặc định, nên không phải đổi loa của app nào. Nguồn
mặc định của máy không đổi; chỉ Islet dùng nguồn này. Tắt tự chỉnh âm lượng và lọc ồn để tiếng nói giữ như model nhận
dạng đã quen. Gỡ: `scripts/uninstall.sh` hoặc `islet-setup --uninstall` với gói .deb.

```sh
islet speak "Xin chào, tôi là Islet."              # đọc ra loa
islet speak --out /tmp/a.wav "Xin chào."           # ghi file, không phát
cargo run -p islet-audio --release --example speak -- --asr "Tắt máy nhé?"   # tổng hợp rồi cho ASR nghe lại
```

## Công cụ

```sh
cargo run -p islet-audio --release --example listen                 # nói thử, in sự kiện
cargo run -p islet-audio --release --example listen -- --devices    # liệt kê micro
cargo run -p islet-audio --release --example listen -- --seconds 60 # đo CPU, RAM
cargo run -p islet-audio --release --example eval                   # chấm KWS, ASR trên tests/fixtures
cargo run -p islet-audio --release --example listen -- --voice a.wav,b.wav   # dò bằng mẫu giọng thay KWS
cargo run -p islet-audio --release --example voice_eval -- spot a.wav,b.wav x.wav thu_muc/   # dò liên tục, đếm lần bắt
scripts/make-fixtures.py                                            # sinh lại tests/fixtures bằng TTS
```

`listen` có thêm `--voice a.wav,b.wav,…` (dò bằng mẫu giọng thay KWS), `--voice-threshold X` (ngưỡng mẫu giọng) và
`--fast` (chạy file nhanh nhất có thể thay vì theo nhịp thật). `voice_eval` có hai lệnh: `scores` in điểm từng khung
để đối chiếu với bản Python khi đổi thuật toán, `spot` dò liên tục trên file hay thư mục wav như engine (không cổng
VAD) và in số lần bắt mỗi giờ; `--peaks` in thêm điểm cao nhất của từng file.

**Đánh giá bằng giọng thật:** ghi mỗi câu một file rồi chấm bằng `eval`.

```sh
mkdir -p ~/islet-voice && cd ~/islet-voice
pw-record --rate 16000 --channels 1 vi_chup_man_hinh_1.wav     # Ctrl+C khi nói xong
printf '# file\tkind\tvoice\ttext\nvi_chup_man_hinh_1.wav\tvi\tme\tchụp màn hình\n' > manifest.tsv
cargo run -p islet-audio --release --example eval -- ~/islet-voice
```

Cột `kind`: `wake` (phải bắt từ khoá), `neg` (không được bắt), `vi` (chấm ASR theo cột `text`).

## Số đo (2026-12-19, i5-14600K, micro USB)

| Mục | Kết quả |
|---|---|
| CPU lúc chờ | 2,1 % một nhân (20 ms/đoạn: 4,4 %; không có cổng VAD: 6,6 %) |
| RAM lúc chờ | 62 MB; khi ASR đang nạp thêm khoảng 140 MB |
| Nạp ASR | khoảng 0,5 s |
| Giải mã một câu lệnh | 15–25 ms (RTF khoảng 0,015) |
| Từ đánh thức đến lúc báo | khoảng 0,6 s sau khi nói xong từ khoá |
| Nói xong đến lúc có chữ | `endpoint_silence_ms` (0,7 s) cộng thời gian giải mã |
| Nạp giọng đọc | khoảng 0,8 s (nạp sẵn khi lượt giọng nói bắt đầu) |
| Tổng hợp giọng | 3,5 s tiếng trong khoảng 0,3 s (RTF khoảng 0,09), tính cả ba câu |
| RAM khi giọng đang nạp | `islet speak` một mình đỉnh 117 MB |

Phần lớn CPU lúc chờ là của host Pulse trong `cpal` (luồng hỏi độ trễ định kỳ). Host PipeWire gốc của `cpal` cần
`libpipewire-0.3-dev` và clang lúc build, chưa dùng.

## Giới hạn đã biết

- **Giọng đọc đọc sai vài câu ngắn.** Qua ASR nghe lại, 4/5 câu đúng nguyên văn; "Tắt máy nhé?" bị nghe thành "các máy
  dán". Tai người nghe rõ hơn ASR, nhưng câu hỏi ngắn nên viết đủ ý.

- **Kiểm thử dùng giọng TTS.** Fixture tiếng Việt chỉ dùng giọng `vais1000` vì hai giọng Piper còn lại bỏ mất dấu thanh
  với espeak-ng đi kèm sherpa-onnx 1.13.8. Câu dài đúng hết; câu lệnh ngắn hay sai dấu ("tác âm thanh") và lớp khớp câu
  mẫu phải chịu được kiểu sai này. Độ chính xác với giọng thật chưa đo.
- **"hủy" một tiếng** rất khó nhận dạng khi đứng một mình (TTS: ra "bởi", "bưởi"). Nên để câu huỷ có hai tiếng trở lên
  trong thư viện câu mẫu ("hủy bỏ", "thôi dừng lại", "dừng lại") và cho phép nói lại từ đánh thức để huỷ.
- **Từ đánh thức dùng model tiếng Anh.** Cách viết mặc định mới đo trên giọng một người; giọng khác có thể cần thêm cách
  viết (mục cấu hình ở trên).
- Không bị bắt nhầm trên khoảng 2 phút lời nói tổng hợp tiếng Việt và tiếng Anh. Tỉ lệ bắt nhầm mỗi giờ với âm thanh
  thật (phim, nhạc, hội thoại) chưa đo.
- **Mẫu giọng không phải xác thực người nói.** Ồn to ngang giọng nói (SNR 0 dB) thì chỉ bắt khoảng 1/6 lần. Người
  giọng gần giống, hay bản ghi giọng mình, vẫn làm nó bật. Vài giây đầu sau khi bộ khử vọng khởi động có thể lỡ một
  lần gọi.
