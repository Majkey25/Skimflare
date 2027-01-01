#pragma once
#include "blood.h"
#include "media.h"
#include <windows.h>
#include <algorithm>
#include <atomic>
#include <condition_variable>
#include <functional>
#include <memory>
#include <mutex>
#include <optional>
#include <stdexcept>
#include <thread>
#include <utility>

extern "C" int win_read(uint64_t, int64_t, int, uint8_t*, size_t);

// Separate OVERLAPPED positions let the UI and search worker share one file,
// even when its original path now refers to a different file.
struct File {
    HANDLE handle;
    BY_HANDLE_FILE_INFORMATION info{};

    static std::wstring absoluteName(const std::wstring& path) {
        if (path.size() < MAX_PATH || path.starts_with(L"\\\\?\\") || path.starts_with(L"\\\\.\\")) return path;
        if (path.starts_with(L"\\\\")) return L"\\\\?\\UNC\\" + path.substr(2);
        return L"\\\\?\\" + path;
    }

    explicit File(const std::wstring& path) : handle(CreateFileW(absoluteName(path).c_str(), GENERIC_READ,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, nullptr, OPEN_EXISTING,
        FILE_FLAG_OVERLAPPED, nullptr)) {
        if (handle == INVALID_HANDLE_VALUE || GetFileType(handle) != FILE_TYPE_DISK ||
            !GetFileInformationByHandle(handle, &info) || (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY)) {
            if (handle != INVALID_HANDLE_VALUE) CloseHandle(handle);
            throw std::runtime_error("Cannot open this file for reading.");
        }
    }
    File(const File&) = delete;
    File& operator=(const File&) = delete;
    ~File() { CloseHandle(handle); }

    int64_t size() const { return (int64_t(info.nFileSizeHigh) << 32) | info.nFileSizeLow; }
    bool unchanged(const File& other) const {
        const auto& b = other.info;
        return info.dwVolumeSerialNumber == b.dwVolumeSerialNumber && info.nFileIndexLow == b.nFileIndexLow &&
            info.nFileIndexHigh == b.nFileIndexHigh && size() == other.size() &&
            !CompareFileTime(&info.ftLastWriteTime, &b.ftLastWriteTime);
    }
};

struct Ticket {
    HANDLE file;
    const std::atomic_bool* cancel = nullptr;
    HANDLE event = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    ~Ticket() { if (event) CloseHandle(event); }
    uint64_t id() const { return reinterpret_cast<uint64_t>(this); }
};

struct Result {
    std::optional<Picture> image;
    int64_t hit = -1;
    std::wstring error;
};

// One worker, one replaceable request. Only the latest response can reach the UI.
class Worker {
    using Task = std::function<Result(const std::atomic_bool&)>;
    HWND hwnd;
    std::mutex guard;
    std::condition_variable changed;
    std::shared_ptr<std::atomic_bool> current;
    Task pending;
    std::optional<Result> ready;
    bool stopping = false;
    std::thread thread;
    void run();
public:
    static constexpr UINT done = WM_APP + 10;
    explicit Worker(HWND target) : hwnd(target) {}
    ~Worker();
    void cancel();
    void submit(Task task);
    std::optional<Result> receive();
};
