# T02: Thêm cách nói tự nhiên cho lệnh lớp 1

Trạng thái: mới

Repo: `/home/hotamago/work/personal/project/islet`. Mọi đường dẫn dưới đây tính từ thư mục này; `cd` vào đó trước khi chạy lệnh.

## Mục tiêu

Người dùng nói lệnh theo nhiều cách. Thêm cách nói tiếng Việt tự nhiên còn thiếu vào thư viện câu để lớp 1 bắt được
nhiều câu hơn, đồng thời không bắt nhầm câu hỏi tự do (câu đó phải rơi xuống Claude). Mỗi câu mới phải có ca test.

## Đọc trước

- `AGENTS.md`
- `docs/intents.md`: cú pháp mẫu câu, luật dùng chung, cách thêm lệnh. Đọc hết mục "Cú pháp mẫu câu"
- `data/intents/vi/*.yaml`: mẫu câu hiện có. Bắt chước đúng cách viết ở đây
- `crates/islet-nlu/tests/library.rs`: danh sách `MATCHES` (câu phải khớp) và `UNMATCHED` (câu phải rơi xuống lớp 2)

## Được sửa

- `data/intents/vi/audio.yaml`, `control.yaml`, `info.yaml`, `screen.yaml`, `system.yaml`, `windows.yaml`
- `crates/islet-nlu/tests/library.rs`: chỉ thêm phần tử vào `MATCHES` và `UNMATCHED`

## Không được sửa

- Mọi file khác. Đặc biệt: `data/intents/vi/_common.yaml`, `data/intents/vi/apps.yaml`, `data/actions.yaml`, mọi file
  `.rs` khác, `docs/design.md`
- Không đổi tên intent, không đổi tên slot, không đổi giá trị slot (`slots: { op: play }`…): daemon và extension
  dựa vào chúng
- Không xoá câu mẫu hay ca test có sẵn
- Không commit, không push, không cài gì vào hệ thống

## Việc cần làm

1. Chạy `cargo test -p islet-nlu` trước để biết mọi test đang qua.
2. Với mỗi file được sửa, nghĩ cách người Việt hay nói các lệnh trong đó mà mẫu câu chưa bắt được. Thử từng câu bằng
   `cargo run --release -p islet-nlu --example nlu -- "câu thử"`. Câu nào ra đúng intent với điểm >= 0.75 rồi thì bỏ
   qua, không thêm.
3. Câu chưa khớp thì thêm vào mẫu câu của đúng intent. Ưu tiên mở rộng mẫu có sẵn bằng `(a|b)` và `[tuỳ chọn]` thay
   vì viết dòng mới. Dùng luật có sẵn (`<lịch_sự>`, `<máy>`…) như các dòng bên cạnh.
4. Mỗi câu đã làm cho khớp được thì thêm một ca vào `MATCHES`, đặt cạnh các ca cùng intent, có slot nếu intent có slot.
   Mục tiêu: thêm ít nhất 40 ca mới, mỗi file được sửa có ít nhất 4 ca.
5. Thêm ít nhất 15 câu vào `UNMATCHED`: câu nghe giống lệnh nhưng là câu hỏi tự do hoặc câu phủ định, phải rơi xuống
   Claude. Ví dụ dạng: "làm sao để chụp màn hình trên Windows", "đừng tắt máy nhé", "tại sao máy tôi hay tự ngủ",
   "âm lượng bao nhiêu thì hại tai". Nếu câu nào lại khớp lớp 1, sửa mẫu câu cho chặt hơn chứ không bỏ ca test.
6. Không thêm từ phủ định (không, đừng, chưa, chẳng) vào mẫu câu của lệnh làm việc. "không tắt máy" không được thành
   lệnh tắt máy.
7. Chạy lại mục Kiểm cho tới khi mọi lệnh qua.

## Kiểm

```sh
cargo test -p islet-nlu
cargo run --release -p islet-nlu --example nlu -- --bench
cargo test -p islet
```

## Xong khi

- [ ] Thêm ít nhất 40 ca vào `MATCHES` và 15 câu vào `UNMATCHED`, mọi ca đều qua
- [ ] Mọi lệnh ở mục Kiểm chạy qua; bench không chậm quá 2 lần so với lúc bắt đầu (ghi cả hai số)
- [ ] `git diff --stat` chỉ có các file ở mục Được sửa
- [ ] Đã ghi mục Báo cáo bên dưới

## Báo cáo

<Worker ghi: đã sửa file nào, số ca thêm vào MATCHES và UNMATCHED, kết quả lệnh kiểm, số bench trước/sau, câu nào
muốn thêm mà không làm được (và vì sao).>
