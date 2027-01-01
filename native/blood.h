#pragma once
#include <cstddef>
#include <cstdint>

// Native side of the executable's Blood exports. Slices borrow (pointer, length)
// for one call. None of the Win32 callbacks retain a borrowed buffer.
extern "C" {
int sf_detect(const uint8_t*, size_t);
int sf_load(uint64_t, int64_t, int64_t, int64_t, int, int, int,
            uint8_t*, size_t, int64_t*, size_t, uint16_t*, size_t, int32_t*, size_t, int32_t*, size_t);
int64_t sf_back(uint64_t, int64_t, int64_t, int, int, int, uint8_t*, size_t);
int64_t sf_scan(uint64_t, int64_t, int64_t, int64_t, int, int, int,
                const uint8_t*, size_t, uint8_t*, size_t);
int sf_query(const uint16_t*, size_t, int, int, uint8_t*, size_t);
void sf_white(uint8_t*, size_t);
int sf_key(int, int, int, int, int);
int sf_click(int, int, int, int, int);
int sf_wheel(int*, int);
int64_t sf_offset(const uint16_t*, size_t, int64_t);
int64_t sf_fraction(int64_t, int, int);
}
