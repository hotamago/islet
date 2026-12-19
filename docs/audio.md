# Lớp âm thanh (`islet-audio`)

Mọi thứ chạy cục bộ qua [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (crate `sherpa-onnx` chính thức, liên kết
tĩnh), thu âm và phát bằng `cpal`. Không gửi âm thanh đi đâu.

```
micro (Pulse của PipeWire, đoạn 100 ms, 16 kHz mono; ưu tiên nguồn khử vọng "Islet echo-cancel")
  └─> cổng VAD Silero ──có tiếng nói──> KWS "hey neko" ──bắt được──> chế độ Listen
                                                                     └─> VAD cắt câu ─> ASR tiếng Việt ─> Utterance

câu cần đọc ─> libespeak-ng (âm vị IPA) ─> VITS vais1000 (22,05 kHz) ─> loa mặc định   (từng câu, nối tiếp)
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
hotwords_score = 1.5        # ưu tiên các cụm từ trong thư viện câu mẫu; 0 là tắt
unload_after_s = 300        # bỏ model khỏi RAM sau 5 phút không dùng; 0 là giữ luôn

[audio.tts]
model = "tts-vi-vais1000"   # thư mục giọng trong models_dir (giọng Piper/VITS bất kỳ của sherpa-onnx)
speed = 1.0                 # lớn hơn là đọc nhanh hơn
volume = 1.0                # nhân biên độ, 0..2
device = "Built-in"         # một phần tên loa; bỏ trống là loa mặc định. Xem: islet doctor
unload_after_s = 300        # bỏ giọng khỏi RAM sau 5 phút không đọc; 0 là giữ luôn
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

- `WaitWake`: chỉ VAD chạy; có tiếng nói thì KWS nhận cả 1 s trước đó. Bắt được từ khoá thì phát `Wake`, tự sang
  `Listen` và cắt câu bắt đầu ngay sau từ khoá, nên nói liền "hey neko chụp màn hình" vẫn được.
- `Listen`: phát `Level` (25 lần/giây), `SpeechStart`, rồi `Utterance` khi nói xong và tự về `WaitWake`. Không nói gì
  trong `no_speech_timeout_ms` thì phát `NoSpeech`. Câu chỉ toàn tiếng ồn (ASR ra chữ rỗng) thì nghe tiếp.
- `Barge`: nhận dạng mọi câu nói, gửi `Utterance { mode: Barge }` để daemon xét có phải câu huỷ không; không tự đổi chế độ.
- `Paused`: dừng luồng thu, biểu tượng micro của GNOME tắt.
- Rút micro ra thì phát `Error` và cứ 2 s thử mở lại.

## Đọc thành tiếng

`Speaker` chạy hai luồng: một luồng tổng hợp từng câu rồi đẩy vào bộ đệm của loa, một luồng theo dõi bộ đệm để báo mức
âm (`Level`) và báo đọc xong (`Finished`) khi bộ đệm đã cạn thêm 350 ms. Khoảng chờ đó lớn hơn bộ đệm loa (60 ms) cộng
phần 200 ms VAD lấy lùi lúc bắt đầu nghe, nên câu trả lời đầu tiên sau câu hỏi không lẫn đuôi giọng đọc. `stop()` bỏ câu
đang chờ và xoá bộ đệm ngay, không báo `Finished`.

**Âm vị.** sherpa-onnx từ 2.0 không còn kèm espeak-ng, nên giọng Piper cần âm vị đưa từ ngoài vào. `islet-audio` nạp
`libespeak-ng.so.1` lúc chạy (gói `libespeak-ng1`, thường đã có cùng speech-dispatcher), lấy âm vị IPA theo từng câu
giống Piper, kể cả đọc số ("20%" là "hai mươi phần trăm"). Thiếu thư viện thì bộ đọc tắt, phần còn lại vẫn chạy.

**Khử vọng.** Loa và micro cùng mở thì tiếng đọc lọt vào micro. Trong lúc đọc daemon chỉ dò từ đánh thức, nhưng để "hey
neko" vẫn bắt được khi loa đang phát, nên cài module khử vọng WebRTC của PipeWire:
`packaging/pipewire/islet-echo-cancel.conf` chép vào `~/.config/pipewire/pipewire.conf.d/` (`scripts/install.sh` làm
sẵn, `--no-aec` để bỏ). Nó tạo nguồn "Islet echo-cancel" lấy tham chiếu từ monitor của loa mặc định, nên không phải đổi
loa của app nào. Nguồn mặc định của máy không đổi; chỉ Islet dùng nguồn này. Tắt tự chỉnh âm lượng và lọc ồn để tiếng
nói giữ như model nhận dạng đã quen.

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
scripts/make-fixtures.py                                            # sinh lại tests/fixtures bằng TTS
```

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
