#pragma once

#include <cstdint>
#include <string>

#include <windows.h>

struct Picture;

// One frame of the viewer. The caller owns every pointer, and paint() keeps none of them.
struct Draw {
    int w = 0, h = 0;  // Client size in pixels.
    int dpi = 96;
    int zoom = 0;
    int lines = 0;     // Rows that fit in the viewport.
    int mode = 0;      // 0 UTF-8, 1 UTF-16 LE, 2 UTF-16 BE, 3 hex.
    int64_t size = 0;  // File size in bytes.
    int64_t pos = 0;
    int64_t hit = -1;  // Byte offset of the match, or -1.
    bool searching = false, follow = false;
    bool loading = false;  // An image or a page is being decoded.
    int findMode = 0;      // 0 exact, 1 ignore ASCII case, 2 hex bytes, 3 go to byte.
    std::wstring name, status;
    const Picture* pic = nullptr;
    // Each array has `count` entries. The row at index `lines`, if present, only marks the viewport end.
    const int64_t* offsets = nullptr;
    const uint16_t* text = nullptr;    // UTF-16 rows back to back, without terminators.
    const int32_t* lengths = nullptr;  // UTF-16 units in each row.
    const int32_t* tones = nullptr;    // 0 normal, 1 warning, 2 error, 3 success, 4 debug.
    int count = 0;
};

// Draws the frame off-screen, then copies it to the target.
void paint(HDC target, const Draw& a);
