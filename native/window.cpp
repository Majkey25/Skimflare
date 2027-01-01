#include "io.h"
#include "paint.h"
#include "commands.h"
#include <commdlg.h>
#include <dwmapi.h>
#include <shellapi.h>
#include <array>
#include <filesystem>

namespace {
constexpr UINT chooseFile = WM_APP + 2;
constexpr UINT_PTR refresh = 7;

std::wstring choose(HWND owner) {
    std::wstring path(32768, L'\0');
    OPENFILENAMEW dialog{sizeof(dialog)};
    dialog.hwndOwner = owner;
    dialog.lpstrFile = path.data();
    dialog.nMaxFile = DWORD(path.size());
    dialog.lpstrFilter = L"All files\0*.*\0";
    dialog.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR |
                   OFN_EXPLORER | OFN_DONTADDTORECENT;
    if (!GetOpenFileNameW(&dialog)) return {};
    path.resize(wcslen(path.c_str()));
    return path;
}

constexpr size_t block = 256 * 1024;
struct Window : Draw {
    HWND hwnd, edit;
    HFONT font = nullptr;
    Worker worker;
    std::wstring path, query;
    std::shared_ptr<File> file;
    int original = 0, bom = 0, cols = 100, wheel = 0;
    bool media = false;
    Picture page;
    std::array<int64_t,141> positions{};
    std::array<int32_t,141> widths{}, levels{};
    // Blood fills only visible cells. Avoid touching a full block on every launch.
    static constexpr size_t maxUnits = 141 * 350;
    std::unique_ptr<uint16_t[]> content = std::make_unique_for_overwrite<uint16_t[]>(maxUnits);
    std::unique_ptr<uint8_t[]> buffer = std::make_unique_for_overwrite<uint8_t[]>(block);

    explicit Window(HWND target) : hwnd(target), worker(hwnd) {
        edit = CreateWindowExW(0, L"EDIT", L"", WS_CHILD | ES_AUTOHSCROLL,
            0, 0, 0, 0, hwnd, nullptr, GetModuleHandleW(nullptr), nullptr);
        if (!edit) throw std::runtime_error("Cannot create the Find field.");
        SendMessageW(edit, EM_SETLIMITTEXT, 512, 0);
        setDpi(GetDpiForWindow(hwnd));
        offsets = positions.data();
        lengths = widths.data();
        tones = levels.data();
        text = content.get();
    }
    ~Window() {
        if (IsWindow(hwnd)) {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            DestroyWindow(hwnd);
        }
        if (font) DeleteObject(font);
    }

    int d(int n) const { return (n * dpi + 48) / 96; }
    void redraw() { InvalidateRect(hwnd, nullptr, FALSE); }
    void setDpi(int value) {
        dpi = std::max(value, 96);
        auto next = CreateFontW(-d(16), 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH, L"Segoe UI");
        SendMessageW(edit, WM_SETFONT, WPARAM(next), TRUE);
        if (font) DeleteObject(font);
        font = next;
    }

    int64_t first() const { return mode == 3 ? 0 : std::min<int64_t>(bom, size); }
    void updateSize() {
        LARGE_INTEGER length;
        if (GetFileSizeEx(file->handle, &length)) size = length.QuadPart;
    }

    void seek(int64_t at) {
        if (!file || media) return;
        Ticket ticket{file->handle};
        pos = std::clamp(at, first(), size);
        count = sf_load(ticket.id(), size, first(), pos, mode, cols, lines, buffer.get(), block,
            positions.data(), positions.size(), content.get(), maxUnits, widths.data(), widths.size(),
            levels.data(), levels.size());
        if (count < 0) { count = 0; status = L"Cannot read this part of the file."; }
        if (count) pos = offsets[0];
        redraw();
    }
    int64_t before(int64_t end, int n) {
        Ticket ticket{file->handle};
        return sf_back(ticket.id(), first(), end, mode, cols, n, buffer.get(), block);
    }
    void bottom() {
        updateSize();
        auto at = before(size, lines);
        if (at >= 0) seek(at);
        else { status = L"Cannot read the end of the file."; redraw(); }
    }
    void layout() {
        RECT r{};
        GetClientRect(hwnd, &r);
        w = r.right;
        h = r.bottom;
        cols = std::clamp((w - d(148)) / d(10 + zoom / 2), 10, 350);
        lines = std::clamp((h - d(searching ? 116 : 64) - d(67)) / d(23 + zoom), 1, 140);
        MoveWindow(edit, d(32), d(78), std::max(35, w - d(402)), d(27), TRUE);
        if (!file || media) redraw();
        else if (follow) bottom();
        else seek(pos);
    }

    void render(unsigned index) {
        if (loading) return;
        loading = true;
        status = L"Rendering…";
        worker.submit([source = path, index](const auto& cancelled) {
            Result answer;
            auto& image = answer.image.emplace(decode(source, index, cancelled));
            sf_white(image.data.data(), image.data.size());
            return answer;
        });
        redraw();
    }

    void open(const std::wstring& requested, bool refreshFile = false) {
        std::wstring full = std::filesystem::absolute(requested).lexically_normal().make_preferred().wstring();
        auto next = std::make_shared<File>(full);
        if (refreshFile && follow && file->unchanged(*next) && size == next->size() && status.empty()) return;
        Ticket ticket{next->handle};
        int length = win_read(ticket.id(), 0, 8192, buffer.get(), block);
        if (length < 0) throw std::runtime_error("Cannot read file.");
        int detected = sf_detect(buffer.get(), length);
        bool overrideMode = refreshFile && mode != original;
        worker.cancel();
        if (!refreshFile) {
            KillTimer(hwnd, refresh);
            searching = follow = false;
            ShowWindow(edit, SW_HIDE);
            SetWindowTextW(edit, L"");
            findMode = zoom = wheel = 0;
            SetFocus(hwnd);
        }
        unsigned previous = refreshFile && pic ? pic->page : 0;
        pic = nullptr;
        page = {};
        loading = false;
        file = std::move(next);
        size = file->size();
        original = detected == 4 ? 0 : detected;
        bom = detected == 4 ? 3 : (detected == 1 || detected == 2 ? 2 : 0);
        if (!overrideMode) mode = original;
        path = std::move(full);
        name = std::filesystem::path(path).filename().wstring();
        // After a failed first decode, Follow and F5 must keep refreshing raw
        // rows. A new Open or drop is the explicit request to retry a codec.
        if (!refreshFile) media = supports(path);
        count = 0;
        status.clear();
        hit = -1;
        query.clear();
        if (!refreshFile) pos = first();
        SetWindowTextW(hwnd, (name + L"   ·   Skimflare").c_str());
        layout();
        if (media) render(previous);
        else if (refreshFile && !follow && pos >= size) bottom();
    }

    void setFollow(bool on) {
        if (media) return;
        follow = on;
        if (on) {
            if (searching) showFind(false);
            if (!SetTimer(hwnd, refresh, 700, nullptr)) { follow = false; status = L"Cannot follow log."; }
            bottom();
        } else {
            KillTimer(hwnd, refresh);
            redraw();
        }
    }

    void showFind(bool show) {
        if (media) return;
        if (show) setFollow(false);
        searching = show;
        ShowWindow(edit, show ? SW_SHOW : SW_HIDE);
        SetFocus(show ? edit : hwnd);
        if (show) SendMessageW(edit, EM_SETSEL, 0, -1);
        else resetMatch();
        layout();
    }
    void resetMatch() {
        worker.cancel();
        hit = -1;
        status.clear();
        query.clear();
        redraw();
    }
    void reveal(int64_t at) {
        hit = at;
        status = L"Match at byte " + std::to_wstring(at) + L"     /     Enter   Next      Shift + Enter   Previous";
        auto start = before(hit, std::min(lines, 8) - 1);
        seek(start < 0 ? hit : start);
        if (count < lines) bottom();
        if (pos > hit || (count > lines && offsets[lines] <= hit)) seek(hit);
    }
    void receive() {
        auto result = worker.receive();
        if (!result) return;
        loading = false;
        status.clear();
        if (!result->error.empty()) {
            status = L"Cannot preview  ·  " + result->error.substr(0, result->error.find_first_of(L"\r\n"));
            if (media && !pic) {
                media = false;
                seek(first());
            }
        } else if (result->image) {
            page = std::move(*result->image);
            pic = &page;
        } else if (result->hit >= 0) reveal(result->hit);
        else {
            hit = -1;
            status = result->hit == -1 ? L"No match" : L"File changed or could not be read. Press F5.";
        }
        redraw();
    }

    void search(bool reverse, bool fromEnd = false) {
        if (media || !searching) return;
        updateSize();
        wchar_t value[513]{};
        int n = GetWindowTextW(edit, value, 513);
        if (!n) { resetMatch(); return; }
        if (value != query) { resetMatch(); query = value; }
        auto input = reinterpret_cast<const uint16_t*>(value);
        if (findMode == 3) {
            auto at = sf_offset(input, n, size);
            if (at < 0) status = L"Enter an in-range byte offset in decimal or 0x hexadecimal.";
            else {
                // Every byte has a row in hex, even a BOM or the tail of a UTF-8 character.
                hit = at;
                mode = 3;
                status = L"Byte " + std::to_wstring(at);
                seek(at);
            }
            redraw();
            return;
        }
        std::vector<uint8_t> key(2048);
        // Hex display must not change the source encoding of a later literal query.
        const int encoding = findMode == 2 ? 3 : (mode == 3 ? original : mode);
        int length = sf_query(input, n, encoding, findMode == 2, key.data(), key.size());
        if (length <= 0) {
            resetMatch();
            status = findMode == 2 ? L"Enter complete hex byte pairs, such as DE AD 00 FF." :
                L"The query contains invalid Unicode.";
            return;
        }
        if (findMode == 2 && mode != 3) { mode = 3; seek(pos); }
        key.resize(length);
        int64_t split = fromEnd ? size : hit >= 0 ? hit + !reverse :
            reverse ? (count > lines ? offsets[lines] : size) : pos;
        status = reverse ? L"Searching backward…" : L"Searching…";
        worker.submit([source = file, size = size, low = first(), split, encoding,
                       reverse, fold = findMode == 1, key = std::move(key)](const auto& cancelled) {
            Ticket ticket{source->handle, &cancelled};
            std::vector<uint8_t> data(block + key.size());
            Result answer;
            answer.hit = sf_scan(ticket.id(), size, low, split, encoding, reverse, fold,
                                 key.data(), key.size(), data.data(), data.size());
            return answer;
        });
        redraw();
    }
    void moveBy(int rows) {
        if (!rows) return;
        setFollow(false);
        if (pic) {
            unsigned next = unsigned(std::clamp<int64_t>(int64_t(pic->page) + (rows > 0 ? 1 : -1), 0, pic->pages - 1));
            if (next != pic->page) render(next);
        } else if (!media && rows < 0) {
            auto at = before(pos, -rows);
            if (at >= 0) seek(at);
        } else if (!media && count > lines) seek(offsets[std::min(lines, rows)]);
    }
    void jump(int point, int width) {
        if (media) {
            if (pic && pic->pages > 1) render(unsigned(sf_fraction(pic->pages - 1, point, width)));
            return;
        }
        setFollow(false);
        if (point >= width) bottom();
        else seek(sf_fraction(std::max<int64_t>(0, size - 1), point, width));
    }
    bool command(Command action, int x = 0) {
        if (!file) return false;
        switch (action) {
        case Command::PASS: return false;
        case Command::OPEN: PostMessageW(hwnd, chooseFile, 0, 0); break;
        case Command::CLOSE: PostMessageW(hwnd, WM_CLOSE, 0, 0); break;
        case Command::FIND:
            if (!media) {
                if (findMode == 3) { resetMatch(); findMode = 0; }
                showFind(true);
            }
            break;
        case Command::CANCEL: showFind(false); break;
        case Command::NEXT: search(false); break;
        case Command::PREVIOUS: if (findMode != 3) search(true); break;
        case Command::SELECT_ALL: SendMessageW(edit, EM_SETSEL, 0, -1); break;
        case Command::LAST_ERROR:
        case Command::LAST_WARN:
            if (!media) {
                findMode = 0;
                showFind(true);
                SetWindowTextW(edit, action == Command::LAST_ERROR ? L"ERROR" : L"WARN");
                SendMessageW(edit, EM_SETSEL, 0, -1);
                bottom();
                search(true, true);
            }
            break;
        case Command::FOLLOW: setFollow(!follow); break;
        case Command::HEX:
            if (!media) {
                resetMatch();
                mode = mode == 3 ? (original == 3 ? 0 : original) : 3;
                layout();
            }
            break;
        case Command::REFRESH: open(path, true); break;
        case Command::START: jump(0, 1); break;
        case Command::END: jump(1, 1); break;
        case Command::UP: moveBy(-1); break;
        case Command::DOWN: moveBy(1); break;
        case Command::PAGE_UP: moveBy(-lines); break;
        case Command::PAGE_DOWN: moveBy(lines); break;
        case Command::ZOOM_IN: zoom = std::min(12, zoom + 2); layout(); break;
        case Command::ZOOM_OUT: zoom = std::max(-4, zoom - 2); layout(); break;
        case Command::ZOOM_RESET: zoom = 0; layout(); break;
        case Command::MODE:
            resetMatch();
            findMode = (findMode + 1) % 4;
            SetFocus(edit);
            break;
        case Command::GOTO:
            if (!media) { resetMatch(); findMode = 3; showFind(true); }
            break;
        case Command::TRACK: jump(x - d(24), w - d(48)); break;
        case Command::FOCUS: SetFocus(hwnd); break;
        }
        return true;
    }
};

LRESULT CALLBACK procedure(HWND hwnd, UINT msg, WPARAM w, LPARAM l) {
    auto* a = reinterpret_cast<Window*>(GetWindowLongPtrW(hwnd, GWLP_USERDATA));
    if (msg == WM_GETMINMAXINFO) {
        int dpi = std::max<int>(96, GetDpiForWindow(hwnd));
        reinterpret_cast<MINMAXINFO*>(l)->ptMinTrackSize = {590 * dpi / 96, 340 * dpi / 96};
        return 0;
    }
    // Startup cleanup detaches the viewer. A pending quit would dismiss its error dialog.
    if (!a) return DefWindowProcW(hwnd, msg, w, l);
    if (msg == WM_DESTROY) { PostQuitMessage(0); return 0; }
    try {
        switch (msg) {
        case WM_DPICHANGED: {
            a->setDpi(LOWORD(w));
            auto r = reinterpret_cast<RECT*>(l);
            SetWindowPos(hwnd, nullptr, r->left, r->top, r->right - r->left, r->bottom - r->top,
                         SWP_NOZORDER | SWP_NOACTIVATE);
            break;
        }
        case WM_SIZE: if (w != SIZE_MINIMIZED) a->layout(); break;
        case WM_ERASEBKGND: return 1;
        case WM_PAINT: {
            PAINTSTRUCT ps{};
            HDC dc = BeginPaint(hwnd, &ps);
            paint(dc, *a);
            EndPaint(hwnd, &ps);
            break;
        }
        case WM_PRINTCLIENT: paint(reinterpret_cast<HDC>(w), *a); break;
        case WM_MOUSEWHEEL: a->moveBy(sf_wheel(&a->wheel, GET_WHEEL_DELTA_WPARAM(w))); break;
        case WM_LBUTTONDOWN: {
            int x = short(LOWORD(l)), y = short(HIWORD(l));
            a->command(Command(sf_click(MulDiv(a->w-x, 96, a->dpi), MulDiv(y, 96, a->dpi),
                        MulDiv(a->h-y, 96, a->dpi), a->media, a->searching)), x);
            break;
        }
        case WM_TIMER:
            if (w == refresh && a->follow) {
                try { a->open(a->path, true); }
                catch (const std::exception&) {
                    if (a->status.empty()) { a->status = L"Waiting for the log file…"; a->redraw(); }
                }
            }
            break;
        case WM_COMMAND:
            if (HWND(l) == a->edit && HIWORD(w) == EN_CHANGE && a->searching) a->resetMatch();
            break;
        case Worker::done: a->receive(); break;
        case WM_DROPFILES: {
            auto drop = reinterpret_cast<HDROP>(w);
            std::wstring name(DragQueryFileW(drop, 0, nullptr, 0) + 1, 0);
            auto length = DragQueryFileW(drop, 0, name.data(), UINT(name.size()));
            DragFinish(drop);
            name.resize(length);
            if (length) a->open(name);
            break;
        }
        case chooseFile: {
            auto selected = choose(hwnd);
            if (!selected.empty()) a->open(selected);
            break;
        }
        default: return DefWindowProcW(hwnd, msg, w, l);
        }
    } catch (const std::exception&) {
        a->status = L"Cannot open this file for reading.";
        a->redraw();
    }
    return 0;
}
} // namespace

extern "C" int win_run() try {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    int argc = 0;
    auto argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    std::wstring initial = argc > 1 ? argv[1] : L"";
    LocalFree(argv);
    if (initial.empty()) initial = choose(nullptr);
    if (initial.empty()) return 0;
    WNDCLASSW cls{};
    cls.hInstance = GetModuleHandleW(nullptr);
    cls.lpfnWndProc = procedure;
    cls.lpszClassName = L"Skimflare.Preview";
    cls.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    cls.hIcon = LoadIconW(cls.hInstance, MAKEINTRESOURCEW(1));
    if (!RegisterClassW(&cls)) return 1;
    RECT area{};
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &area, 0);
    int dpi = GetDpiForSystem();
    int w = std::min<int>(1060 * dpi / 96, area.right - area.left - 20);
    int h = std::min<int>(710 * dpi / 96, area.bottom - area.top - 20);
    HWND hwnd = CreateWindowExW(WS_EX_ACCEPTFILES, cls.lpszClassName, L"Skimflare",
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, (area.left + area.right - w) / 2,
        (area.top + area.bottom - h) / 2, w, h, nullptr, nullptr, cls.hInstance, nullptr);
    if (!hwnd) return 1;
    BOOL dark = TRUE;
    DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, sizeof(dark));
    Window viewer(hwnd);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, LONG_PTR(&viewer));
    viewer.open(initial);
    ShowWindow(hwnd, SW_SHOW);
    UpdateWindow(hwnd);
    MSG m{};
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {
        if (m.message == WM_KEYDOWN && (m.hwnd == hwnd || m.hwnd == viewer.edit) &&
            GetKeyState(VK_MENU) >= 0) { // Leave AltGr combinations to the keyboard layout.
            auto action = Command(sf_key(int(m.wParam), GetKeyState(VK_CONTROL) < 0,
                GetKeyState(VK_SHIFT) < 0, viewer.searching, m.hwnd == viewer.edit));
            try { if (viewer.command(action)) continue; }
            catch (const std::exception&) { viewer.status = L"File unavailable. Press F5 to retry."; viewer.redraw(); }
        }
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    return 0;
} catch (const std::exception&) {
    MessageBoxW(nullptr, L"Cannot start the preview. Choose an accessible local file.", L"Skimflare", MB_ICONERROR);
    return 1;
}
