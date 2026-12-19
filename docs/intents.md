# Thư viện câu lệnh (lớp 1)

Lớp 1 nhận câu ASR vừa nghe, khớp với các mẫu câu trong `data/intents/vi/*.yaml`, rồi chạy hành động trong
`data/actions.yaml`. Câu không khớp đủ điểm thì rơi xuống lớp 2 (Claude). Crate làm việc này là `islet-nlu`.

## Thử nhanh

```sh
# Câu nào khớp intent nào, điểm bao nhiêu, slot gì, lệnh sẽ chạy là gì (không chạy thật):
cargo run --release -p islet-nlu --example nlu -- "chụp màn hình giúp tôi" "tăng âm lượng thêm 20%"
# Đo tốc độ:
cargo run --release -p islet-nlu --example nlu -- --bench
# Toàn bộ test, gồm test nạp thư viện thật:
cargo test -p islet-nlu
```

## File và cách gộp

| File | Chứa gì |
|---|---|
| `_common.yaml` | Từ đệm, luật dùng chung (`<lịch_sự>`, `<máy>`, `<âm_lượng>`…), list số |
| `apps.yaml` | Tên gọi khác của app (id desktop trên máy này), thư mục, trang web quen |
| `control.yaml` | Huỷ, đồng ý, từ chối, làm lại, trợ giúp |
| `info.yaml` | Hỏi giờ, ngày |
| `screen.yaml` | Chụp màn hình |
| `windows.yaml` | Cửa sổ, app, workspace, Overview |
| `audio.yaml` | Tắt/bật tiếng, âm lượng, trình phát nhạc |
| `system.yaml` | Khoá, ngủ, tắt máy, khởi động lại, đăng xuất, giao diện tối, không làm phiền, Wi-Fi, Bluetooth… |

Các file nạp theo thứ tự tên rồi gộp: intent cùng tên thì cộng câu, list và luật cùng tên thì file sau thay file
trước, `skip_words` cộng dồn. Daemon nạp `~/.config/islet/intents/` sau `data/`, nên muốn thêm câu riêng mà không sửa
repo thì đặt file ở đó.

## Cú pháp mẫu câu

Theo cú pháp của [hassil](https://github.com/home-assistant/hassil):

| Cú pháp | Nghĩa | Ví dụ |
|---|---|---|
| `(a\|b)` | Chọn một | `(tắt\|bật) tiếng` |
| `[a]` | Có thể bỏ | `[xin] chào` |
| `[a\|b]` | Chọn một hoặc bỏ | `[làm ơn\|giúp tôi] chụp màn hình` |
| `(a;b)` | Đủ các phần, thứ tự tuỳ ý (tối đa 4) | `(tắt;tiếng)` |
| `{list}` | Slot lấy giá trị từ `lists.list` | `mở {app}` |
| `{list:slot}` | Như trên nhưng đặt tên slot khác | `workspace {workspace_number:target}` |
| `<luật>` | Chèn `expansion_rules.luật` | `<lịch_sự> chụp màn hình` |

Nhóm lồng nhau thoải mái: `[{step} [phần trăm]]`. Chữ hoa, dấu câu trong mẫu được chuẩn hoá như câu nghe được.

### List

```yaml
lists:
  mute:
    values:
      - in: "(tắt|câm)"      # `in` là mẫu câu
        out: "1"             # `out` là giá trị trả về trong slot
      - in: "(bật|mở)"
        out: "0"
  color:
    values: ["đỏ", "xanh"]   # chữ nói cũng là giá trị
  percent:
    range: { from: 0, to: 100, step: 1 }
  query:
    wildcard: true           # nuốt một hay nhiều từ bất kỳ
```

- **`range`** nhận chữ số ("50", "50%") và số đọc bằng chữ: "năm mươi", "hai mươi mốt", "mười lăm", "ba lăm",
  "một trăm linh năm", "hai nghìn". Số chỉ được đọc ở chỗ có slot `range`, nên "một chút" vẫn là chữ.
- **`wildcard`** chỉ dùng khi thật cần: mỗi từ nó nuốt bị trừ điểm, và nó dễ làm câu tự do bị nhận nhầm là lệnh.
  Thư viện hiện không dùng wildcard.
- **`app`** có thêm tên app thật do daemon nạp lúc chạy (`ListApps` của extension). Trong YAML chỉ cần tên gọi khác mà
  tên hiển thị không có ("trình duyệt"), hoặc cách ASR nghe tên tiếng Anh ("gu gồ chrome").

### Slot cố định và luật riêng

```yaml
intents:
  DarkMode:
    data:
      - sentences: ["(bật|dùng) chế độ tối"]
        slots: { scheme: prefer-dark }         # mọi câu trong khối này mang slot này
      - sentences: ["(bật|dùng) chế độ sáng"]
        slots: { scheme: default }
  Confirm:
    data:
      - sentences: ["<đồng_ý> [<đồng_ý>]"]
        expansion_rules:                       # luật chỉ dùng trong khối này
          đồng_ý: "(ok|được|vâng|làm đi)"
```

## Khớp và chấm điểm

1. **Chuẩn hoá** câu nghe được: chữ thường, NFC, bỏ dấu câu, `%` thành "phần trăm", tách số khỏi chữ. Hai cách đặt
   dấu thanh ("huỷ", "hủy") coi là một.
2. **Khớp chặt:** mọi từ trong câu phải thuộc mẫu câu, hoặc là từ đệm (`skip_words`). Câu dài hơn mẫu không khớp, nên
   "chụp màn hình rồi gửi cho Claude" rơi xuống lớp 2 thay vì chỉ chụp.
3. **Khớp mờ** cho lỗi nghe nhẹ, mỗi từ bị trừ:

   | Lỗi | Ví dụ | Phạt |
   |---|---|---|
   | Khác dấu thanh | "chup" thay "chụp" | 0.12 |
   | Khác dấu mũ, móc, trăng, đ/d | "bat" thay "bật" | 0.18 |
   | Lệch một chữ cái (từ 4 chữ cái trở lên, cùng phụ âm đầu) | "chụb" thay "chụp" | 0.35 |
   | Từ đệm bị bỏ qua | "nhé" | 0.01 |
   | Một từ wildcard nuốt | | 0.08 |

   Đổi phụ âm đầu ("khởi" với "thôi", "động" với "dừng") không tính là lỗi nghe nhẹ.
4. **Điểm** = `1 - tổng phạt / số từ của câu`. Daemon chỉ làm theo khi điểm từ `min_score` (mặc định 0.75).
5. **Chọn:** điểm cao nhất; hoà thì mẫu nhiều từ cố định hơn, rồi ít wildcard hơn, rồi mẫu khai báo trước.

**Từ đệm** không bao giờ được là từ phủ định (không, đừng, chưa, chẳng): "không tắt máy" phải rơi xuống lớp 2.

## Hành động

```yaml
VolumeUp:
  exec: [wpctl, set-volume, -l, "1.0", "@DEFAULT_AUDIO_SINK@", "{step}%+"]
  defaults: { step: "10" }
  title: Tăng âm lượng
  reply: "Tăng {step}%"
```

| Trường | Ý nghĩa |
|---|---|
| `shell` | Hành động trong extension, xem bảng `Run` trong `docs/design.md` |
| `exec` | argv chạy thẳng, không qua shell. `~/` đầu một phần tử thành thư mục home |
| `builtin` | Daemon tự làm: `cancel`, `allow`, `deny`, `help`, `time`, `date`, `media`, `repeat`, `recall` |
| `args` | Tham số cho `shell`/`builtin`, giữ kiểu chuỗi/số/bool |
| `defaults` | Giá trị khi câu không nói slot đó (slot nằm trong `[...]`) |
| `confirm` | Hỏi lại câu này trước khi làm; trả lời bằng Confirm/Deny |
| `reply` | Chữ hiện trên hòn đảo khi xong |
| `title` | Mô tả ngắn, builtin `help` đọc ra |

Trong chuỗi: `{slot}` là giá trị, `{slot.text}` là chữ người dùng nói, `{{`/`}}` là dấu ngoặc thật.

## Thêm một lệnh

1. Viết câu vào file YAML hợp chủ đề, hoặc file mới. Nghĩ nhiều cách nói: có/không lời nhờ, từ đồng nghĩa, cách ASR
   có thể nghe từ tiếng Anh.
2. Thêm hành động cùng tên intent vào `data/actions.yaml`. Dùng `exec` khi có lệnh sẵn trên máy, `shell` khi chỉ
   GNOME Shell làm được.
3. Thử bằng ví dụ `nlu` ở trên, cả câu nên khớp lẫn câu gần giống mà không nên khớp.
4. Thêm ca vào `crates/islet-nlu/tests/library.rs`: `MATCHES` cho câu nên khớp, `UNMATCHED` cho câu phải rơi xuống
   lớp 2. Chạy `cargo test -p islet-nlu`. Test kiểm luôn: mọi intent có hành động và ngược lại, mọi câu điền được hành
   động, lệnh `exec` có trên PATH.

Nếu thêm builtin mới: thêm tên vào `BUILTINS` trong `crates/islet-nlu/src/actions.rs` và cài trong daemon.

## API cho daemon

```rust
let mut nlu = Nlu::from_dirs(&[data_dir.join("intents/vi"), user_dir.join("intents")])?;
nlu.set_list_values("app", apps)?;                       // Vec<ListValue { text, value }>
let m = nlu.recognize(text);                             // Option<Match>, tự so m.score với min_score
let m = nlu.recognize_among(text, &["Cancel"]);          // chế độ chen ngang
let hotwords = nlu.hotwords();                           // cụm từ cố định cho ASR

let mut actions = ActionCatalog::from_file(&data_dir.join("actions.yaml"))?;
actions.merge(ActionCatalog::from_file(&user_dir.join("actions.yaml"))?);   // nếu có
let r = actions.render(&m)?;                             // RenderedAction { kind, confirm, reply, .. }
```
