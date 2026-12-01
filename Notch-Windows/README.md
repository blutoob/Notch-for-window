# Notch Windows

Thanh tiện ích tiếng Việt nằm ở mép trên màn hình Windows. Khi thu gọn, notch hiển thị đồng hồ. Bấm vào notch để mở các trang tiện ích. Ứng dụng dùng Rust cho phần Windows và WebView2 để hiển thị giao diện HTML, CSS và JavaScript.

## Build và chạy

Trên Windows x64, chuẩn bị Rust và Cargo với toolchain MSVC, Visual Studio Build Tools có **Desktop development with C++** và Windows SDK. Để chạy ứng dụng, máy cần Microsoft Edge WebView2 Runtime.

Mở PowerShell trong thư mục chứa `Cargo.toml` rồi chạy:

```powershell
cargo build --release --locked
.\target\release\notch-demo.exe
```

Lần build đầu cần Internet để Cargo tải các thư viện Rust. Cargo nhúng giao diện, phông chữ và bộ đọc lời vào tệp thực thi. Có thể chép riêng `notch-demo.exe` sang máy Windows x64 có WebView2 Runtime.

Để mở thẳng bảng tiện ích khi khởi động, chạy `.\target\release\notch-demo.exe --workspace`. Ứng dụng chỉ chạy một phiên tại một thời điểm.

## Tính năng trong bản này

| Trang | Có thể dùng |
| --- | --- |
| Đổi đơn vị | 28 nhóm đại lượng, có năng lượng J ↔ eV, năng lượng mol, nồng độ, áp suất và nhiệt độ. |
| Media & Lời | Chọn nguồn nhạc Windows, điều khiển phát và xem lời karaoke. Khả năng tua hoặc chuyển bài tùy thuộc trình phát. |
| OCR | Đọc chữ từ ảnh bằng công cụ OCR trên máy. Ngôn ngữ nhận dạng phụ thuộc gói OCR đã cài trong Windows. |
| Pomodoro, Việc & Nước | Bộ đếm tập trung, chu kỳ nghỉ và theo dõi lượng nước. Phiên tập trung và dữ liệu uống nước được lưu trên máy. |
| Tính toán, AI & Dịch | Tính biểu thức và mở ChatGPT trong trình duyệt. Phần gửi qua API và dịch trực tiếp đang tắt. |

Giao diện có 13 trang. Một số trang, gồm HUD, lịch và tỷ giá, dùng dữ liệu hoặc tương tác minh họa. Shelf và Clipboard có trang riêng và các mô-đun Rust được kiểm thử riêng. Phần kết nối với Windows hiện có thể tra cứu trong `src/windows_tools.rs`.

### Lời karaoke

1. Phát nhạc bằng ứng dụng cung cấp thông tin bài hát và vị trí phát cho Windows.
2. Mở **Media & Lời** và chọn nguồn đang phát. Notch dùng thông tin bản thu để tìm lời trên LRCLIB.
3. Phần chữ đã hát được tô xanh trong dòng hiện tại. Với bài có mốc từng từ, màu bám theo thời điểm của từng từ. Với bài chỉ có mốc từng dòng, notch ước lượng vị trí tô giữa hai mốc. Nút **−0,5 s** và **+0,5 s** cho phép chỉnh độ lệch.

Lời cũng có chế độ toàn khung. Tùy chọn **Lời khi thu nhỏ** mặc định tắt. Nếu nguồn phát thiếu vị trí hoặc bản thu chưa có lời đồng bộ, khung lời hiển thị lý do.

## Dữ liệu

Windows lưu trạng thái Pomodoro và nước ở `%LOCALAPPDATA%\NotchPreview\widgets-v1.json`. Hồ sơ WebView2 nằm trong thư mục `WebView` bên cạnh. Khi tra lời qua Internet, notch gửi tên bài, nghệ sĩ và thông tin album, thời lượng nếu có đến LRCLIB. Lời đã tra được giữ trong bộ nhớ cho tối đa tám bản thu trong phiên. OCR xử lý ảnh cục bộ.

## Bố cục mã nguồn

| Đường dẫn | Nội dung |
| --- | --- |
| `src/main.rs`, `src/workspace.rs` | Khởi động, cửa sổ notch, đường cắt theo hình notch và cầu nối WebView2. |
| `src/windows_tools.rs` | Lệnh Windows, phiên phát nhạc, OCR và kết nối widget. |
| `src/lib.rs` và các mô-đun còn lại | Clipboard, Shelf, việc cần làm, lưu trữ, tính toán và bộ đếm. |
| `ui/Notch.html` | Giao diện, điều hướng và animation. Có thể mở bằng trình duyệt để xem bản minh họa. |
| `ui/lyrics.js` | Tra LRCLIB, đọc mốc lời và tô chữ theo đồng hồ phát nhạc. |
| `ui/fonts/`, `ui/icons/`, `ui/vendor/` | Phông chữ, biểu tượng và thư viện đi kèm. |
| `tests/` | Kiểm thử Rust, giao diện và thao tác chuột trên Windows. |

## Kiểm thử

Chạy các bài kiểm thử lõi từ thư mục dự án:

```powershell
cargo test --locked
```

Để kiểm thử giao diện đổi đơn vị và karaoke, cài Node.js và Google Chrome. Các lệnh sau đặt thư viện kiểm thử trong thư mục tạm. Điều chỉnh biến `CHROME` nếu Chrome ở vị trí khác.

```powershell
$testTools = Join-Path $env:TEMP 'notch-ui-tests'
npm install --prefix $testTools --no-save playwright-core@1.65.1
$env:NODE_PATH = Join-Path $testTools 'node_modules'
$env:CHROME = Join-Path $env:ProgramFiles 'Google\Chrome\Application\chrome.exe'
node tests/converter.cjs
node tests/lyrics.cjs
```

Hai bài kiểm thử Python `tests/pill_click.py` và `tests/pill_hover.py` dùng thư viện chuẩn để thao tác chuột thật. Khởi động ứng dụng và thu gọn notch trước mỗi bài. Bài kiểm thử rê chuột cần bật chế độ mở bằng cách rê chuột.

## Thành phần bên thứ ba

Thông báo giấy phép đi kèm nằm tại [Inter](ui/fonts/Inter-OFL.txt), [JetBrains Mono](ui/fonts/JetBrainsMono-OFL.txt) và [js-yaml](ui/vendor/js-yaml-LICENSE.txt). Phiên bản chính xác của các thư viện Rust được ghi trong [Cargo.lock](Cargo.lock).
