//! Render one viewport into an off-screen buffer. No idle animation or browser process.
use super::*;
const fn rgb(v: u32) -> u32 {
    (v & 255) << 16 | (v & 0xff00) | v >> 16
}
const BG: u32 = rgb(0x101419);
const BAR: u32 = rgb(0x181e26);
const LINE: u32 = rgb(0x2a343f);
const FG: u32 = rgb(0xe4ebf3);
const MUTED: u32 = rgb(0x9aabba);
const TEAL: u32 = rgb(0x66e1cc);
const GOLD: u32 = rgb(0xf5c671);
const RED: u32 = rgb(0xff978b);
pub unsafe fn font(h: i32, bold: bool, mono: bool) -> HFONT {
    CreateFontW(
        -h,
        0,
        0,
        0,
        if bold { 600 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide(if mono { "Consolas" } else { "Segoe UI" }).as_ptr(),
    )
}
struct Canvas {
    dc: HDC,
}
impl Canvas {
    unsafe fn fill(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let b = CreateSolidBrush(color);
        FillRect(
            self.dc,
            &RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            b,
        );
        DeleteObject(b);
    }
    #[allow(clippy::too_many_arguments)]
    unsafe fn text(&self, x: i32, y: i32, w: i32, h: i32, s: &str, color: u32, fmt: u32) {
        if w <= 0 {
            return;
        }
        let chars = wide(s);
        SetTextColor(self.dc, color);
        DrawTextW(
            self.dc,
            chars.as_ptr(),
            (chars.len() - 1) as i32,
            &mut RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | fmt,
        );
    }
}
fn tone(row: &str) -> u32 {
    let text: String = row
        .chars()
        .take(105)
        .collect::<String>()
        .to_ascii_uppercase();
    if ["ERROR", "FATAL", "PANIC"].iter().any(|k| text.contains(k)) {
        RED
    } else if text.contains("WARN") {
        GOLD
    } else if text.contains("SUCCESS") || text.contains("[OK]") {
        TEAL
    } else if text.contains("DEBUG") {
        MUTED
    } else {
        FG
    }
}
pub unsafe fn draw(a: &App, target: HDC) {
    let (w, h) = (a.w, a.h);
    if w <= 0 || h <= 0 {
        return;
    }
    let d = |n| a.d(n);
    let dc = CreateCompatibleDC(target);
    let bitmap = CreateCompatibleBitmap(target, w, h);
    if dc.is_null() || bitmap.is_null() {
        if !dc.is_null() {
            DeleteDC(dc);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        return;
    }
    let old = SelectObject(dc, bitmap);
    let c = Canvas { dc };
    let regular = font(d(14), false, false);
    let bold = font(d(15), true, false);
    let mono = font(d(16 + a.zoom), false, true);
    let small = font(d(13), false, true);
    let previous = SelectObject(dc, regular);
    SetBkMode(dc, TRANSPARENT as i32);
    c.fill(0, 0, w, h, BG);
    c.fill(0, 0, w, d(60), BAR);
    c.fill(0, d(60), w, d(1), LINE);
    for i in 0..3 {
        c.fill(
            d(22 + i * 7),
            d([23, 16, 20][i as usize]),
            d(4),
            d([14, 28, 20][i as usize]),
            TEAL,
        );
    }
    SelectObject(dc, bold);
    c.text(d(58), d(6), w - d(370), d(24), &name(&a.path), FG, 0);
    SelectObject(dc, regular);
    let mode = if let Some(p) = &a.pic {
        p.label.clone()
    } else {
        a.src.mode.label().to_string()
    };
    c.text(
        d(58),
        d(29),
        w - d(370),
        d(23),
        &format!(
            "{}     /     {}     /     Read only",
            human(a.src.size),
            mode
        ),
        MUTED,
        0,
    );
    let button = |right: i32, width: i32, s: &str, active: bool| {
        let x = w - d(right);
        let width = d(width);
        c.fill(x, d(13), width, d(34), if active { TEAL } else { LINE });
        c.text(
            x,
            d(13),
            width,
            d(34),
            s,
            if active { BG } else { FG },
            DT_CENTER,
        );
    };
    if let Some(p) = &a.pic {
        if p.pages > 1 {
            button(295, 86, "Previous", false);
            button(199, 89, "Next", false)
        }
    } else {
        button(
            295,
            86,
            if a.follow { "Live   ●" } else { "Follow   L" },
            a.follow,
        );
        button(199, 89, "Find  Ctrl+F", a.searching)
    }
    button(100, 78, "Open…", false);
    if a.searching {
        c.fill(d(24), d(73), w - d(330), d(35), rgb(0xffffff));
        c.text(
            w - d(303),
            d(71),
            d(120),
            d(36),
            "↑  Shift + Enter",
            TEAL,
            DT_CENTER,
        );
        c.text(w - d(178), d(71), d(96), d(36), "↓  Enter", TEAL, DT_CENTER);
        c.text(w - d(78), d(71), d(64), d(36), "Esc", MUTED, DT_CENTER);
    }
    let top = a.top() + d(6);
    let footer = h - d(54);
    if let Some(p) = &a.pic {
        let factor = ((w - d(32)) as f64 / p.w as f64)
            .min((footer - top - d(16)) as f64 / p.h as f64)
            .clamp(0.01, 2.);
        let (x, y) = ((factor * p.w as f64) as i32, (factor * p.h as f64) as i32);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = p.w;
        info.bmiHeader.biHeight = -p.h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, null_mut());
        StretchDIBits(
            dc,
            (w - x) / 2,
            top + (footer - top - y) / 2,
            x,
            y,
            0,
            0,
            p.w,
            p.h,
            p.data.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    } else if a.src.size == 0 {
        c.text(0, top, w, footer - top, "Empty file", MUTED, DT_CENTER);
    } else if a.job.is_some() && media::supports(&a.path) && a.query.is_empty() {
        c.text(0, top, w, footer - top, "Rendering…", MUTED, DT_CENTER);
    } else {
        c.fill(d(110), top, d(1), a.line() * a.lines as i32, LINE);
        for (i, r) in a.rows.iter().take(a.lines).enumerate() {
            let y = top + i as i32 * a.line();
            let hit = a
                .hit
                .is_some_and(|p| p >= r.pos && p < a.rows.get(i + 1).map_or(a.src.size, |r| r.pos));
            if hit {
                c.fill(0, y, w, a.line(), rgb(0x153b39));
                c.fill(0, y, d(4), a.line(), TEAL)
            }
            SelectObject(dc, small);
            c.text(
                d(3),
                y,
                d(92),
                a.line(),
                &format!("{:08X}", r.pos),
                if hit { TEAL } else { MUTED },
                DT_RIGHT,
            );
            SelectObject(dc, mono);
            c.text(
                d(128),
                y,
                w - d(137),
                a.line(),
                &r.text,
                if hit { TEAL } else { tone(&r.text) },
                0,
            );
        }
    }
    let end = a.rows.get(a.lines).map_or(a.src.size, |r| r.pos);
    let frac = if let Some(p) = &a.pic {
        (p.page + 1) as f64 / p.pages as f64
    } else {
        end as f64 / a.src.size.max(1) as f64
    }
    .clamp(0., 1.);
    let track = w - d(48);
    let at = (track as f64 * frac) as i32;
    c.fill(d(24), footer + d(6), track, d(4), LINE);
    c.fill(d(24), footer + d(6), at, d(4), TEAL);
    c.fill(d(24) + at - d(3), footer + d(3), d(6), d(10), TEAL);
    SelectObject(dc, regular);
    let status = if !a.status.is_empty() {
        a.status.clone()
    } else if a.pic.is_some() {
        "←  →   Pages       Ctrl + O   Open       Esc   Close".into()
    } else if a.searching {
        "Exact text     ·     F3  Next      Shift + F3  Previous     ·     Wraps at end".into()
    } else {
        "E   Last ERROR       End   Tail       H   Hex       Ctrl + F   Find       Esc   Close"
            .into()
    };
    c.text(
        d(24),
        h - d(39),
        w - d(142),
        d(33),
        &status,
        if !a.status.is_empty() { GOLD } else { MUTED },
        0,
    );
    SelectObject(dc, small);
    c.text(
        w - d(113),
        h - d(39),
        d(89),
        d(33),
        &format!("{:.2}%", frac * 100.),
        TEAL,
        DT_RIGHT,
    );
    BitBlt(target, 0, 0, w, h, dc, 0, 0, SRCCOPY);
    SelectObject(dc, previous);
    for obj in [regular, bold, mono, small] {
        DeleteObject(obj);
    }
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
}
