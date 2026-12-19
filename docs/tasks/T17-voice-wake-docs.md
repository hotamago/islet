# T17: tài liệu từ đánh thức theo mẫu giọng

Trạng thái: xong

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Code đã có từ đánh thức theo mẫu giọng (crate `islet-audio`, module `voice.rs`; daemon lưu mẫu và phục vụ D-Bus; cửa sổ
cài đặt có nhóm "Giọng của bạn" do việc T16 làm song song). Hợp đồng ở `docs/design.md` đã viết xong. Việc này cập nhật
tài liệu người dùng và tài liệu kỹ thuật cho khớp, không đổi code.

## Đọc trước

- `AGENTS.md`
- `docs/design.md`: mục "Luồng một lần gọi" bước 1–2, bảng interface Settings (các dòng `voice_*`, `WakeTestScore`,
  `StartVoiceEnroll`…), "Cài đặt và thứ tự ưu tiên", "Lưu trữ và cấu hình". Đây là nguồn đúng; tài liệu khác phải khớp.
- `crates/islet-audio/src/voice.rs` (chú thích đầu file và các hằng số), `crates/islet-audio/src/config.rs`
  (`WakeConfig.voice_samples`, `voice_threshold`), `crates/islet-audio/src/vad.rs` (`warm_up`, `WARM_TAIL_MIN_MS`).
- `docs/audio.md`, `docs/extension.md` mục "Cửa sổ cài đặt", `README.md` mục "Tính năng" và "Dùng",
  `data/config.example.toml` mục `[audio.wake]`, `CHANGELOG.md` mục `[Unreleased]`.
- Văn phong: câu ngắn, mỗi câu một ý, tiếng Việt có dấu, không gạch ngang dài (—), không viết "và/hoặc". Bắt chước giọng
  văn các mục sẵn có của từng file.

## Được sửa

- `docs/audio.md`
- `docs/extension.md`
- `README.md`
- `data/config.example.toml`
- `CHANGELOG.md`

## Không được sửa

- Mọi file khác. Đặc biệt `docs/design.md`, mọi file Rust, JS, Python, `docs/tasks/**` trừ mục Báo cáo của file này.
- Không commit, không push, không cài gì vào hệ thống.
- Không ghi tên, giọng, đường dẫn dữ liệu riêng của người dùng (ví dụ thư mục bản ghi đánh giá trên máy) vào tài liệu: repo
  public. Số đo chỉ ghi dạng tổng hợp như bên dưới.

## Việc cần làm

1. **`docs/audio.md`.** Thêm mục "Từ đánh thức theo mẫu giọng" (sau mục cấu hình từ đánh thức hoặc trước "Nghe thử từ
   đánh thức"), gồm:
   - Vì sao có: model KWS tiếng Anh nghe giọng Việt nói nhanh "hey neko" thành chữ khác (OH MOBILE, HOLD MACRO…), nên với
     một số người không bắt được ở ngưỡng nào. Mẫu giọng nhận theo cách chính người đó phát âm, không phụ thuộc ngôn ngữ.
   - Cách hoạt động, ngắn: đặc trưng MFCC (khung 25 ms, bước 20 ms, 40 băng mel 80–7600 Hz, hệ số 2–19, chuẩn hoá L2
     từng khung); mỗi mẫu được cắt phần có tiếng (khối 10 ms có RMS từ 10 % khối to nhất, lùi đầu 20 ms) và kéo giãn về 5
     độ dài (nhanh hơn 25 % tới chậm hơn 18 %); điểm tại mỗi khung là trung bình tích vô hướng theo khung, lấy cao nhất
     trên mọi mẫu và độ dài; vượt ngưỡng thì lấy đỉnh trong 60 ms sau đó, báo cuối từ là cuối khung đỉnh lùi 40 ms, rồi
     khoá 0,9 s. Chỉ chạy khi cổng VAD mở, như KWS. Có mẫu thì thay KWS hẳn, không chạy cả hai.
   - Ghi mẫu: mặc định 4 lần (3–8), mỗi lần là một câu VAD cắt ra. Một lần bị từ chối khi: đỉnh dưới 0,03 (nhỏ quá),
     phần có tiếng dưới 0,25 s (ngắn quá) hay trên 1,6 s (dài quá), hoặc điểm khớp với các mẫu trước dưới 0,6 (khác các
     lần trước). Xong thì tính độ đều: so mỗi mẫu với các mẫu còn lại, lấy điểm thấp nhất. Mẹo: nói như lúc gọi thật, ở
     chỗ hay ngồi, cùng micro; ghi lại nếu đổi micro.
   - Lưu: `~/.local/share/islet/voice/sample-N.wav`, thư mục 0700, file 0600; ghi lại thì thay hết mẫu cũ; giữ âm thanh
     để đổi thuật toán không phải ghi lại. Cấu hình tay: `[audio.wake] voice_samples = ["…wav", …]` và
     `voice_threshold` (mặc định 0,80); mẫu ghi trong cửa sổ cài đặt thay giá trị trong `config.toml`.
   - Nghe thử: khi dùng mẫu giọng, nghe thử không có chữ model nghe được mà có điểm khớp từng câu
     (`WakeTestScore`).
   - Số đo, ghi thành bảng (2026-12-19, i5-14600K, micro USB, nguồn khử vọng của PipeWire):

     | Đo | Kết quả |
     |---|---|
     | KWS mặc định, giọng thật một người nói nhanh | 0/16 lần gọi ở mọi ngưỡng |
     | Mẫu giọng, 3–4 mẫu, ngưỡng 0,80, 16 lần gọi không dùng làm mẫu | bắt 14–16/16 (micro thô: 16/16) |
     | Báo nhầm, 7,3 giờ giọng đọc tiếng Việt và tiếng Anh của nhiều người (FLEURS), chạy liên tục không cổng VAD | 0–0,4 lần/giờ ở 0,80; 0 ở 0,82 |
     | TTS: cùng giọng nói "hey neko" so với giọng khác nói đúng câu đó | điểm 0,92 so với 0,35 |
     | CPU | khoảng 0,014 % một nhân (1,2 giờ âm thanh trong 0,6 s) |

   - Giới hạn (thêm vào mục "Giới hạn đã biết"): ồn to ngang giọng nói (SNR 0 dB) thì chỉ bắt khoảng 1/6 lần; đây không
     phải xác thực người nói, người giọng gần giống hay bản ghi giọng mình vẫn làm nó bật; vài giây đầu sau khi bộ khử vọng
     khởi động có thể lỡ một lần gọi.
2. **`docs/audio.md`, mục "Hành vi của engine"** (hoặc chỗ nói về đổ lại âm thanh sau từ đánh thức): thêm việc mồi VAD
   bằng 0,6 s cuối từ khoá để câu lệnh nói liền một hơi ("hey neko bật nhạc") vẫn được cắt ra; phần nói liền sau mồi
   ngắn hơn 0,4 s coi là đuôi từ khoá, bỏ. Thêm chế độ ghi mẫu của engine (`Engine::start_enroll`, sự kiện
   `AudioEvent::Enroll`) vào chỗ liệt kê chế độ hoặc API nếu tài liệu có liệt kê.
3. **`docs/audio.md`, mục "Công cụ"**: thêm `examples/voice_eval.rs` (`scores` đối chiếu điểm từng khung với bản Python,
   `spot` dò liên tục trên file hoặc thư mục wav, `--peaks` in điểm cao nhất từng file) và cờ mới của
   `examples/listen.rs`: `--voice a.wav,b.wav,…`, `--voice-threshold X`, `--fast`.
4. **`docs/extension.md`, mục "Cửa sổ cài đặt"**: mô tả nhóm "Giọng của bạn" trong trang Từ đánh thức: ghi mẫu từng
   bước (nói N lần, lần không nhận có lý do), công tắc dùng mẫu giọng, ngưỡng mẫu giọng 0,60–0,95 áp ngay, xoá mẫu có hỏi
   lại, cảnh báo khi độ đều thấp hơn ngưỡng, nghe thử hiện điểm khớp.
5. **`README.md`**: một gạch đầu dòng trong "Tính năng" (từ đánh thức theo giọng bạn, ghi vài lần trong cửa sổ cài đặt
   như voice match của trợ lý điện thoại); trong "Dùng" một câu chỉ chỗ ghi mẫu (Cài đặt, trang Từ đánh thức, "Ghi mẫu
   giọng") và nói khi nào nên dùng (KWS không bắt được giọng mình, hay bắt nhầm tiếng video). Mục "Riêng tư": mẫu giọng
   chỉ lưu trên máy, ở đâu, xoá được trong cửa sổ cài đặt.
6. **`data/config.example.toml`**: trong `[audio.wake]` thêm hai dòng có chú thích, để dạng chú thích (không bật):
   `# voice_samples = []` và `# voice_threshold = 0.80`, nói ngắn ý nghĩa và rằng thường ghi bằng cửa sổ cài đặt.
7. **`CHANGELOG.md`** mục `[Unreleased]`:
   - `### Thêm`: từ đánh thức theo mẫu giọng (ghi trong cửa sổ cài đặt, thay KWS khi có, D-Bus `StartVoiceEnroll`…,
     `GetWake`/`SetWake` có khoá `voice_*`, nghe thử có `WakeTestScore`).
   - `### Sửa`: câu lệnh nói liền một hơi sau từ đánh thức không còn bị mất (mồi VAD).
   Giữ bullet "Sửa" đã có (hòn đảo ghi đúng agent).

## Kiểm

```sh
grep -n "voice" docs/audio.md docs/extension.md README.md data/config.example.toml CHANGELOG.md | head -50
grep -nP "\x{2014}" docs/audio.md docs/extension.md README.md CHANGELOG.md || echo "không có gạch ngang dài"
python3 -c "import tomllib;tomllib.load(open('data/config.example.toml','rb'));print('toml ok')"
```

## Xong khi

- [ ] Đủ phần 1–7, khớp `docs/design.md` và code (tên khoá, khoảng giá trị, đường dẫn).
- [ ] Không có dữ liệu riêng của người dùng.
- [ ] Mọi lệnh ở mục Kiểm chạy qua
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

Đã sửa: `docs/audio.md` (mục mới "Từ đánh thức theo mẫu giọng" trước "Nghe thử từ đánh thức", mồi VAD và chế độ
`Enroll` trong "Hành vi của engine", `voice_eval` và cờ mới của `listen` trong "Công cụ", giới hạn mẫu giọng trong
"Giới hạn đã biết"), `docs/extension.md` (nhóm "Giọng của bạn" trong "Cửa sổ cài đặt"), `README.md` (Tính năng, Dùng,
Riêng tư), `data/config.example.toml` (`[audio.wake]`: `# voice_samples = []`, `# voice_threshold = 0.80`),
`CHANGELOG.md` (`[Unreleased]`: một bullet "Thêm", một bullet "Sửa" về mồi VAD; giữ bullet "Sửa" cũ).

Kiểm: `grep -n "voice" … | head -50` chạy qua (khớp ở audio.md, README.md, config.example.toml, CHANGELOG.md);
`grep -nP "\x{2014}" …` báo "không có gạch ngang dài"; `python3 -c "import tomllib;…"` báo "toml ok".

Nghi ngờ: `extension/prefs/wakePage.js` trong worktree này chưa có nhóm giọng (việc T16 làm song song), nên mô tả
nhóm "Giọng của bạn" viết theo `docs/design.md` (các dòng `voice_*`, `StartVoiceEnroll`, `VoiceEnrollStep`,
`VoiceEnrollDone`, `VoiceEnrollStopped`, `WakeTestScore`). Vì thế `docs/extension.md` không có chuỗi "voice" nào, lệnh
grep đầu tiên vẫn qua nhờ các file khác. Không đụng code, không commit.
