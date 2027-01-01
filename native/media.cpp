#include "media.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <string_view>
#include <windows.h>

#include <winrt/Windows.Data.Pdf.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Graphics.Imaging.h>
#include <winrt/Windows.Storage.Streams.h>
#include <winrt/Windows.Storage.h>

using namespace winrt::Windows::Data::Pdf;
using namespace winrt::Windows::Graphics::Imaging;
using namespace winrt::Windows::Storage;
using namespace winrt::Windows::Storage::Streams;

namespace {

constexpr uint64_t max_pixels = 120'000'000;
constexpr float pdf_side = 1800.f;
constexpr double image_side = 2048.;

struct Apartment {
    Apartment() { winrt::init_apartment(winrt::apartment_type::multi_threaded); }
    ~Apartment() {
        // Cached factories must not outlive the apartment. The next call starts a new one.
        winrt::clear_factory_cache();
        winrt::uninit_apartment();
    }
    Apartment(const Apartment&) = delete;
    Apartment& operator=(const Apartment&) = delete;
};

// Returns the lowercase extension without the dot. A name such as ".png" has none.
std::wstring extension(const std::wstring& path) {
    const auto slash = path.find_last_of(L"\\/");
    const auto name = slash == std::wstring::npos ? 0 : slash + 1;
    const auto dot = path.rfind(L'.');
    if (dot == std::wstring::npos || dot <= name) return {};
    auto ext = path.substr(dot + 1);
    for (auto& c : ext)
        if (c >= L'A' && c <= L'Z') c += L'a' - L'A';
    return ext;
}

void check(bool ok) {
    if (!ok) throw winrt::hresult_invalid_argument(L"Invalid dimensions or pixel count");
}

std::string describe(const winrt::hresult_error& e) {
    char code[16];
    std::snprintf(code, sizeof code, "0x%08X", static_cast<unsigned>(e.code().value));
    const auto message = winrt::to_string(e.message());
    return message.empty() ? code : message + " (" + code + ")";
}

// WinRT cancellation is cooperative. A codec may call Completed after the next
// request has started, so the callback owns the event and no viewer state.
template<typename Operation>
auto finish(const Operation& op, const std::atomic_bool& cancelled) {
    auto done = std::make_shared<winrt::handle>(CreateEventW(nullptr, TRUE, FALSE, nullptr));
    if (!*done) throw std::runtime_error("Cannot wait for the media decoder.");
    op.Completed([done](auto const&, auto) { SetEvent(done->get()); });
    while (!cancelled.load()) {
        auto state = WaitForSingleObject(done->get(), 40);
        if (state == WAIT_OBJECT_0) return op.GetResults();
        if (state != WAIT_TIMEOUT) break;
    }
    op.Cancel();
    throw std::runtime_error("Media request cancelled.");
}

IRandomAccessStream render_page(const StorageFile& file, unsigned request, Picture& out, const std::atomic_bool& cancelled) {
    const auto doc = finish(PdfDocument::LoadFromFileAsync(file), cancelled);
    out.pages = doc.PageCount();
    check(out.pages > 0);
    out.page = std::min(request, out.pages - 1);

    const auto page = doc.GetPage(out.page);
    const auto size = page.Size();
    check(size.Width > 0 && size.Height > 0 && std::isfinite(size.Width) && std::isfinite(size.Height));
    const float scale = pdf_side / std::max(size.Width, size.Height);
    // The upper bound keeps the cast defined if a tiny page makes the scale infinite.
    const auto pixels = [scale](float side) {
        return static_cast<uint32_t>(std::clamp(side * scale, 1.f, pdf_side));
    };
    PdfPageRenderOptions options;
    options.DestinationWidth(pixels(size.Width));
    options.DestinationHeight(pixels(size.Height));

    InMemoryRandomAccessStream stream;
    finish(page.RenderToStreamAsync(stream, options), cancelled);
    page.Close();
    stream.Seek(0);
    return stream;
}

Picture load(const std::wstring& path, unsigned request, const std::atomic_bool& cancelled) {
    const auto file = finish(StorageFile::GetFileFromPathAsync(path), cancelled);
    const bool pdf = extension(path) == L"pdf";
    Picture out;
    const IRandomAccessStream input = pdf ? render_page(file, request, out, cancelled) : finish(file.OpenReadAsync(), cancelled);

    const auto decoder = finish(BitmapDecoder::CreateAsync(input), cancelled);
    const uint32_t x = decoder.PixelWidth(), y = decoder.PixelHeight();
    check(x > 0 && y > 0 && uint64_t{x} * y <= max_pixels);
    const double scale = std::min(image_side / std::max(x, y), 1.);
    const auto scaled = [scale](uint32_t side) {
        return std::max(static_cast<uint32_t>(std::round(side * scale)), 1u);
    };
    uint32_t w = scaled(x), h = scaled(y);

    BitmapTransform transform;
    transform.ScaledWidth(w);
    transform.ScaledHeight(h);
    transform.InterpolationMode(BitmapInterpolationMode::Fant);
    const auto pixels = finish(decoder.GetPixelDataAsync(BitmapPixelFormat::Bgra8,
        BitmapAlphaMode::Premultiplied, transform, ExifOrientationMode::RespectExifOrientation,
        ColorManagementMode::DoNotColorManage), cancelled).DetachPixelData();

    // The transform size is set before EXIF orientation, which can swap the sides.
    const uint32_t ow = decoder.OrientedPixelWidth(), oh = decoder.OrientedPixelHeight();
    if (ow == y && x != y) std::swap(w, h);
    check(pixels.size() == size_t{w} * h * 4);

    out.w = static_cast<int>(w);
    out.h = static_cast<int>(h);
    out.data.assign(pixels.begin(), pixels.end());
    out.label = pdf ? L"Page " + std::to_wstring(out.page + 1) + L" of " + std::to_wstring(out.pages)
                    : std::to_wstring(ow) + L" \u00d7 " + std::to_wstring(oh) + L" px";
    return out;
}

}  // namespace

bool supports(const std::wstring& path) {
    constexpr std::wstring_view known[] = {L"png", L"jpg",  L"jpeg", L"gif",  L"bmp",
                                           L"tif", L"tiff", L"webp", L"heic", L"pdf"};
    return std::ranges::find(known, extension(path)) != std::end(known);
}

Picture decode(const std::wstring& path, unsigned request, const std::atomic_bool& cancelled) {
    // The factory cache belongs to the process. Overlapping calls could leave a stale factory in it.
    static std::mutex mutex;
    const std::lock_guard lock(mutex);

    std::string error;
    try {
        const Apartment apartment;
        // WinRT errors hold COM objects, so release them before the apartment closes.
        try {
            return load(path, request, cancelled);
        } catch (const winrt::hresult_error& e) {
            error = describe(e);
        }
    } catch (const winrt::hresult_error& e) {
        error = describe(e);
    }
    throw std::runtime_error(error);
}
