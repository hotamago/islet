# Lớp âm thanh (`islet-audio`)

Mọi thứ chạy cục bộ qua [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (crate `sherpa-onnx` chính thức, liên kết
tĩnh) và thu âm bằng `cpal`. Không gửi âm thanh đi đâu.

```
micro (Pulse của PipeWire, đoạn 100 ms, 16 kHz mono)
  └─> cổng VAD Silero ──có tiếng nói──> KWS "hey xbot" ──bắt được──> chế độ Listen
                                                                     └─> VAD cắt câu ─> ASR tiếng Việt ─> Utterance
```

## Model

Tải bằng `scripts/fetch-models.sh` về `/data/ai/islet/models` (kiểm sha256, chạy lại không tải lại).

| Việc | Model mặc định | Vì sao |
|---|---|---|
| Từ đánh thức | `kws-gigaspeech-3.3M` (zipformer streaming, BPE tiếng Anh) | Bắt đủ 6/6 mẫu "hey ex bot"; bản `kws-zh-en-3M` (âm vị) bỏ sót 6/8 |
| Cắt câu | `vad-silero` (`silero_vad.onnx`) | Chỉ tốn 0,17 % một nhân khi chạy liên tục |
| Nhận dạng | `asr-vi-int8-2025-04-20` (zipformer offline, 70 nghìn giờ tiếng Việt) | 27/45 câu lệnh đúng nguyên văn, bản `asr-vi-30M-int8` 24/45 |

`--alt` tải thêm hai model để so sánh, `--dev` tải giọng TTS để sinh file kiểm thử.

Model tiếng Việt là offline: VAD cắt xong câu thì mới giải mã. Câu lệnh ngắn nên giải mã chỉ 15–25 ms.

## Cấu hình (`[audio]` trong `config.toml`)

Mọi trường có mặc định; chỉ ghi cái cần đổi.

```toml
[audio]
models_dir = "/data/ai/islet/models"

[audio.input]
device = "USB Audio"        # một phần tên micro; bỏ trống là nguồn mặc định. Xem: listen --devices
buffer_ms = 100             # đoạn thu; ngắn hơn thì trễ ít hơn nhưng tốn CPU hơn

[audio.wake]
keywords = ["HEY X BOT", "HEY EX BOT", "HEY XBOT"]
threshold = 0.25            # thấp: dễ bắt hơn, dễ bắt nhầm hơn
vad_gate = true             # chỉ chạy KWS khi có tiếng nói

[audio.vad]
endpoint_silence_ms = 700   # im lặng bao lâu thì coi là nói xong
no_speech_timeout_ms = 5000
max_utterance_ms = 10000

[audio.asr]
hotwords_score = 1.5        # ưu tiên các cụm từ trong thư viện câu mẫu; 0 là tắt
unload_after_s = 300        # bỏ model khỏi RAM sau 5 phút không dùng; 0 là giữ luôn
```

**Từ đánh thức** ghi bằng chữ; Islet tự tách thành token của model KWS (SentencePiece cho model BPE, từ điển phát âm cho
model âm vị). Mỗi cách viết cho ra một chuỗi token khác nhau ("HEY X BOT" là `▁HE Y ▁ X ▁BO T`, "HEY XBOT" là
`▁HE Y ▁ X B O T`), nên ghi vài cách viết thì bắt được nhiều cách đọc hơn. Muốn thử cách đọc lạ thì ghi thẳng token:

```toml
[audio.wake]
keywords = [
  "HEY X BOT",
  { phrase = "hey ích bót", tokens = "▁HE Y ▁I CH ▁BO T", threshold = 0.2 },
]
```

Token phải có trong `tokens.txt` của model, không có thì daemon báo lỗi ngay lúc khởi động.

**Bắt nhầm nhiều:** tăng `threshold` (0,3–0,4) hoặc bỏ bớt cách viết. **Hay bị lỡ:** giảm `threshold` (0,15), thêm cách
viết, hoặc đặt `vad_gate = false` nếu lỡ là do âm đầu bị nuốt.

## Hành vi của engine

- `WaitWake`: chỉ VAD chạy; có tiếng nói thì KWS nhận cả 1 s trước đó. Bắt được từ khoá thì phát `Wake`, tự sang
  `Listen` và cắt câu bắt đầu ngay sau từ khoá, nên nói liền "hey xbot chụp màn hình" vẫn được.
- `Listen`: phát `Level` (25 lần/giây), `SpeechStart`, rồi `Utterance` khi nói xong và tự về `WaitWake`. Không nói gì
  trong `no_speech_timeout_ms` thì phát `NoSpeech`. Câu chỉ toàn tiếng ồn (ASR ra chữ rỗng) thì nghe tiếp.
- `Barge`: nhận dạng mọi câu nói, gửi `Utterance { mode: Barge }` để daemon xét có phải câu huỷ không; không tự đổi chế độ.
- `Paused`: dừng luồng thu, biểu tượng micro của GNOME tắt.
- Rút micro ra thì phát `Error` và cứ 2 s thử mở lại.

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

Phần lớn CPU lúc chờ là của host Pulse trong `cpal` (luồng hỏi độ trễ định kỳ). Host PipeWire gốc của `cpal` cần
`libpipewire-0.3-dev` và clang lúc build, chưa dùng.

## Giới hạn đã biết

- **Kiểm thử dùng giọng TTS.** Fixture tiếng Việt chỉ dùng giọng `vais1000` vì hai giọng Piper còn lại bỏ mất dấu thanh
  với espeak-ng đi kèm sherpa-onnx 1.13.8. Câu dài đúng hết; câu lệnh ngắn hay sai dấu ("tác âm thanh") và lớp khớp câu
  mẫu phải chịu được kiểu sai này. Độ chính xác với giọng thật chưa đo.
- **"hủy" một tiếng** rất khó nhận dạng khi đứng một mình (TTS: ra "bởi", "bưởi"). Nên để câu huỷ có hai tiếng trở lên
  trong thư viện câu mẫu ("hủy bỏ", "thôi dừng lại", "dừng lại") và cho phép nói lại từ đánh thức để huỷ.
- **Từ đánh thức dùng model tiếng Anh.** Chưa thử với giọng Việt đọc "hey xbot"; nếu hay lỡ thì thêm cách viết theo
  cách đọc thật (mục cấu hình ở trên) hoặc giảm ngưỡng.
- Không bị bắt nhầm trên khoảng 2 phút lời nói tổng hợp tiếng Việt và tiếng Anh. Tỉ lệ bắt nhầm mỗi giờ với âm thanh
  thật (phim, nhạc, hội thoại) chưa đo.
