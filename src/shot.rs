//! 开发用：把窗口渲染结果写成 BMP（不引第三方图像库）。
//! 配合 `--shot <路径>` 做界面自查，见 main.rs。

use eframe::egui::ColorImage;

pub fn write_bmp(path: &str, img: &ColorImage) -> std::io::Result<()> {
    let w = img.width();
    let h = img.height();
    let row_bytes = (w * 3 + 3) / 4 * 4;
    let data_size = row_bytes * h;

    let mut buf: Vec<u8> = Vec::with_capacity(54 + data_size);
    // BITMAPFILEHEADER
    buf.extend_from_slice(b"BM");
    buf.extend_from_slice(&((54 + data_size) as u32).to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER
    buf.extend_from_slice(&40u32.to_le_bytes());
    buf.extend_from_slice(&(w as i32).to_le_bytes());
    buf.extend_from_slice(&(h as i32).to_le_bytes()); // 正数 = 自下而上
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&24u16.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&(data_size as u32).to_le_bytes());
    buf.extend_from_slice(&2835i32.to_le_bytes());
    buf.extend_from_slice(&2835i32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());
    buf.extend_from_slice(&0u32.to_le_bytes());

    let px = img.pixels();
    let mut row = vec![0u8; row_bytes];
    for y in (0..h).rev() {
        let src = &px[y * w..(y + 1) * w];
        for (x, c) in src.iter().enumerate() {
            row[x * 3] = c.b();
            row[x * 3 + 1] = c.g();
            row[x * 3 + 2] = c.r();
        }
        buf.extend_from_slice(&row);
    }

    std::fs::write(path, buf)
}
