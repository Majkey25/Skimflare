#include "paint.h"

#include <algorithm>
#include <cwchar>
#include <string_view>

#include "media.h"

namespace {

constexpr COLORREF rgb(uint32_t v) { return (v & 255) << 16 | (v & 0xff00) | v >> 16; }

constexpr COLORREF BG = rgb(0x101419);
constexpr COLORREF BAR = rgb(0x181e26);
constexpr COLORREF LINE = rgb(0x2a343f);
constexpr COLORREF FG = rgb(0xe4ebf3);
constexpr COLORREF MUTED = rgb(0x9aabba);
constexpr COLORREF TEAL = rgb(0x66e1cc);
constexpr COLORREF GOLD = rgb(0xf5c671);
constexpr COLORREF RED = rgb(0xff978b);
constexpr COLORREF HIT = rgb(0x153b39);
constexpr COLORREF WHITE = rgb(0xffffff);

struct Font {
    HFONT handle;
    Font(int height, int weight, const wchar_t* face)
        // Height 0 selects the default size, so stay at 1 or above.
        : handle(CreateFontW(-std::max(height, 1), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY,
                             0, face)) {}
    ~Font() { DeleteObject(handle); }
    Font(const Font&) = delete;
    Font& operator=(const Font&) = delete;
};

// An off-screen bitmap with the same size as the window.
class Canvas {
public:
    Canvas(HDC target, int w, int h) : dc(CreateCompatibleDC(target)), bitmap(CreateCompatibleBitmap(target, w, h)) {
        if (!ready()) return;
        oldBitmap = SelectObject(dc, bitmap);
        oldFont = GetCurrentObject(dc, OBJ_FONT);
        SetBkMode(dc, TRANSPARENT);
    }
    ~Canvas() {
        if (ready()) {
            SelectObject(dc, oldFont);
            SelectObject(dc, oldBitmap);
        }
        if (bitmap) DeleteObject(bitmap);
        if (dc) DeleteDC(dc);
    }
    Canvas(const Canvas&) = delete;
    Canvas& operator=(const Canvas&) = delete;

    bool ready() const { return dc && bitmap; }

    void font(const Font& f) const { SelectObject(dc, f.handle); }

    void fill(int x, int y, int w, int h, COLORREF color) const {
        if (w <= 0 || h <= 0) return;
        const RECT box{x, y, x + w, y + h};
        SetDCBrushColor(dc, color);
        FillRect(dc, &box, static_cast<HBRUSH>(GetStockObject(DC_BRUSH)));
    }

    void text(int x, int y, int w, int h, std::wstring_view s, COLORREF color, UINT format = 0) const {
        if (w <= 0 || h <= 0 || s.empty()) return;
        RECT box{x, y, x + w, y + h};
        SetTextColor(dc, color);
        DrawTextW(dc, s.data(), static_cast<int>(s.size()), &box,
                  DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | format);
    }

    int width(std::wstring_view s) const {
        SIZE size{};
        GetTextExtentPoint32W(dc, s.data(), static_cast<int>(s.size()), &size);
        return size.cx;
    }

    const HDC dc;

private:
    const HBITMAP bitmap;
    HGDIOBJ oldBitmap = nullptr, oldFont = nullptr;
};

std::wstring human(int64_t bytes) {
    constexpr struct {
        int shift;
        const wchar_t* name;
    } units[] = {{40, L"TiB"}, {30, L"GiB"}, {20, L"MiB"}, {10, L"KiB"}};
    for (const auto& unit : units) {
        const int64_t one = int64_t{1} << unit.shift;
        if (bytes < one) continue;
        wchar_t out[32];
        swprintf_s(out, L"%.2f %s", static_cast<double>(bytes) / static_cast<double>(one), unit.name);
        return out;
    }
    return std::to_wstring(bytes) + L" B";
}

const wchar_t* encoding(int mode) {
    switch (mode) {
        case 1: return L"UTF-16 LE";
        case 2: return L"UTF-16 BE";
        case 3: return L"HEX";
        default: return L"UTF-8";
    }
}

const wchar_t* find_label(int mode) {
    switch (mode) {
        case 1: return L"Ignore case";
        case 2: return L"Hex bytes";
        case 3: return L"Go to byte";
        default: return L"Exact";
    }
}

COLORREF tone(int value) {
    switch (value) {
        case 1: return GOLD;
        case 2: return RED;
        case 3: return TEAL;
        case 4: return MUTED;
        default: return FG;
    }
}

// Centers the image in the space between top and bottom, scaled to fit inside the margins.
void picture(const Canvas& c, const Picture& p, int w, int top, int bottom, int marginX, int marginY) {
    const double factor = std::clamp(std::min(static_cast<double>(w - marginX) / p.w,
                                              static_cast<double>(bottom - top - marginY) / p.h), 0.01, 2.);
    const int x = static_cast<int>(factor * p.w), y = static_cast<int>(factor * p.h);
    BITMAPINFO info{};
    info.bmiHeader.biSize = sizeof info.bmiHeader;
    info.bmiHeader.biWidth = p.w;
    info.bmiHeader.biHeight = -p.h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    SetStretchBltMode(c.dc, HALFTONE);
    SetBrushOrgEx(c.dc, 0, 0, nullptr);
    StretchDIBits(c.dc, (w - x) / 2, top + (bottom - top - y) / 2, x, y, 0, 0, p.w, p.h,
                  p.data.data(), &info, DIB_RGB_COLORS, SRCCOPY);
}

// Returns the keyboard help for the footer. The longer variants need enough room.
std::wstring_view hint(const Canvas& c, const Draw& a, int room) {
    const auto fit = [&](std::wstring_view full, std::wstring_view brief) {
        return c.width(full) <= room ? full : brief;
    };
    if (a.pic) return L"←  →   Pages       Ctrl + O   Open       Esc   Close";
    if (a.searching && a.findMode == 3) return L"Enter   Go       Ctrl + M   Mode";
    if (a.searching)
        return fit(L"Ctrl + M   Mode       F3   Next       Shift + F3   Previous     ·     Wraps at end",
                   L"Ctrl + M   Mode       F3   Next       Shift + F3   Previous");
    return fit(L"E   Last ERROR       End   Tail       H   Hex       Ctrl + F   Find       "
               L"Ctrl + G   Go to byte       Esc   Close",
               L"E   Last ERROR       End   Tail       H   Hex       Ctrl + F   Find       Esc   Close");
}

}  // namespace

void paint(HDC target, const Draw& a) {
    const int w = a.w, h = a.h;
    if (w <= 0 || h <= 0) return;
    const auto d = [&a](int n) { return (n * a.dpi + 48) / 96; };

    // The canvas comes last, so it releases the selected font before the fonts are deleted.
    const Font regular(d(14), FW_NORMAL, L"Segoe UI");
    const Font bold(d(15), FW_SEMIBOLD, L"Segoe UI");
    const Font mono(d(16 + a.zoom), FW_NORMAL, L"Consolas");
    const Font numbers(d(13), FW_NORMAL, L"Consolas");
    const Canvas c(target, w, h);
    if (!c.ready()) return;

    c.fill(0, 0, w, h, BG);
    c.fill(0, 0, w, d(60), BAR);
    c.fill(0, d(60), w, d(1), LINE);
    c.fill(d(22), d(23), d(4), d(14), TEAL);
    c.fill(d(29), d(16), d(4), d(28), TEAL);
    c.fill(d(36), d(20), d(4), d(20), TEAL);

    c.font(bold);
    c.text(d(58), d(6), w - d(370), d(24), a.name, FG);
    c.font(regular);
    c.text(d(58), d(29), w - d(370), d(23),
           human(a.size) + L"     /     " + (a.pic ? a.pic->label : encoding(a.mode)) + L"     /     Read only", MUTED);

    const auto button = [&](int right, int width, std::wstring_view label, bool active) {
        const int x = w - d(right);
        c.fill(x, d(13), d(width), d(34), active ? TEAL : LINE);
        c.text(x, d(13), d(width), d(34), label, active ? BG : FG, DT_CENTER);
    };
    if (!a.pic) {
        button(295, 86, a.follow ? L"Live   ●" : L"Follow   L", a.follow);
        button(199, 89, L"Find  Ctrl+F", a.searching);
    } else if (a.pic->pages > 1) {
        button(295, 86, L"Previous", false);
        button(199, 89, L"Next", false);
    }
    button(100, 78, L"Open…", false);

    if (a.searching) {
        // The labels sit in the click areas, measured from the right edge: 350, 249, 154 and 69.
        c.fill(d(24), d(73), w - d(386), d(35), WHITE);
        c.fill(w - d(350), d(73), d(100), d(35), LINE);
        c.text(w - d(350), d(73), d(100), d(35), find_label(a.findMode), FG, DT_CENTER);
        if (a.findMode != 3) c.text(w - d(249), d(73), d(94), d(35), L"↑  Previous", TEAL, DT_CENTER);
        c.text(w - d(154), d(73), d(84), d(35), a.findMode == 3 ? L"Go" : L"↓  Next", TEAL, DT_CENTER);
        c.text(w - d(69), d(73), d(47), d(35), L"Esc", MUTED, DT_CENTER);
    }

    const int top = d(a.searching ? 116 : 64) + d(6);
    const int footer = h - d(54);
    const int line = d(23 + a.zoom);
    if (a.pic) {
        picture(c, *a.pic, w, top, footer, d(32), d(16));
    } else if (a.size == 0) {
        c.text(0, top, w, footer - top, L"Empty file", MUTED, DT_CENTER);
    } else if (a.loading) {
        c.text(0, top, w, footer - top, L"Rendering…", MUTED, DT_CENTER);
    } else {
        c.fill(d(110), top, d(1), line * a.lines, LINE);
        const auto* text = reinterpret_cast<const wchar_t*>(a.text);
        for (int i = 0; i < std::min(a.count, a.lines); ++i) {
            const int y = top + i * line;
            const int64_t next = i + 1 < a.count ? a.offsets[i + 1] : a.size;
            const bool hit = a.hit >= a.offsets[i] && a.hit < next;
            if (hit) {
                c.fill(0, y, w, line, HIT);
                c.fill(0, y, d(4), line, TEAL);
            }
            wchar_t offset[17];
            swprintf_s(offset, L"%08llX", static_cast<unsigned long long>(a.offsets[i]));
            c.font(numbers);
            c.text(d(3), y, d(92), line, offset, hit ? TEAL : MUTED, DT_RIGHT);
            c.font(mono);
            c.text(d(128), y, w - d(137), line, {text, static_cast<size_t>(a.lengths[i])},
                   hit ? TEAL : tone(a.tones[i]));
            text += a.lengths[i];
        }
    }

    const int64_t end = a.count > a.lines ? a.offsets[a.lines] : a.size;
    const double part = a.pic ? (a.pic->page + 1.) / a.pic->pages
                              : static_cast<double>(end) / static_cast<double>(std::max<int64_t>(a.size, 1));
    const double fraction = std::clamp(part, 0., 1.);
    const int track = w - d(48);
    const int at = static_cast<int>(track * fraction);
    c.fill(d(24), footer + d(6), track, d(4), LINE);
    c.fill(d(24), footer + d(6), at, d(4), TEAL);
    c.fill(d(24) + at - d(3), footer + d(3), d(6), d(10), TEAL);

    c.font(regular);
    const int room = w - d(142);
    c.text(d(24), h - d(39), room, d(33), a.status.empty() ? hint(c, a, room) : a.status,
           a.status.empty() ? MUTED : GOLD);

    wchar_t percent[16];
    swprintf_s(percent, L"%.2f%%", fraction * 100.);
    c.font(numbers);
    c.text(w - d(113), h - d(39), d(89), d(33), percent, TEAL, DT_RIGHT);

    BitBlt(target, 0, 0, w, h, c.dc, 0, 0, SRCCOPY);
}
