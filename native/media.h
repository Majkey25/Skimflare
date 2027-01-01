#pragma once

#include <cstdint>
#include <atomic>
#include <string>
#include <vector>

// One image or PDF page, decoded by the codecs installed in Windows.
struct Picture {
    int w = 0, h = 0;              // Size after scaling and EXIF orientation.
    unsigned page = 0, pages = 1;  // The page index starts at 0.
    std::wstring label;            // "Page 1 of 3" or the full image size, "4000 × 3000 px".
    // Top-down BGRA rows, w * 4 bytes each, with premultiplied alpha.
    // GDI ignores alpha, so composite on a background before drawing.
    std::vector<uint8_t> data;
};

// Checks only the file extension.
bool supports(const std::wstring& path);

// Blocks, so call it on a background thread that is not a single-threaded apartment.
// The path must be absolute. A page request past the end returns the last page.
// Throws std::exception. The message is UTF-8.
Picture decode(const std::wstring& path, unsigned request, const std::atomic_bool& cancelled);
