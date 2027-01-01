#include "io.h"

extern "C" int win_read(uint64_t raw, int64_t pos, int size, uint8_t* buf, size_t capacity) {
    auto& t = *reinterpret_cast<const Ticket*>(raw);
    if (!t.event || pos < 0 || size < 0 || size_t(size) > capacity) return -1;
    int used = 0;
    while (used < size) {
        if (t.cancel && t.cancel->load()) return -1;
        OVERLAPPED ov{};
        const uint64_t offset = uint64_t(pos) + used;
        ov.Offset = DWORD(offset);
        ov.OffsetHigh = DWORD(offset >> 32);
        ov.hEvent = t.event;
        DWORD n = 0;
        if (!ReadFile(t.file, buf + used, size - used, &n, &ov)) {
            DWORD error = GetLastError();
            if (error == ERROR_HANDLE_EOF) break;
            if (error != ERROR_IO_PENDING) return -1;
            // Cancel just this worker's read. Drain it before freeing the OVERLAPPED
            // and its buffer, even if the driver races cancellation with completion.
            if (t.cancel) {
                while (WaitForSingleObject(t.event, 40) == WAIT_TIMEOUT) {
                    if (t.cancel->load()) { CancelIoEx(t.file, &ov); break; }
                }
            }
            if (!GetOverlappedResult(t.file, &ov, &n, TRUE)) {
                if (GetLastError() == ERROR_HANDLE_EOF) break;
                return -1;
            }
        }
        if (!n) break;
        used += n;
    }
    return used;
}

void Worker::cancel() {
    std::lock_guard lock(guard);
    if (current) current->store(true);
    current.reset();
    pending = {};
    ready.reset();
}

void Worker::submit(Task task) {
    cancel();
    std::lock_guard lock(guard);
    if (!thread.joinable()) thread = std::thread([this] { run(); });
    current = std::make_shared<std::atomic_bool>(false);
    pending = std::move(task);
    changed.notify_one();
}

void Worker::run() {
    std::unique_lock lock(guard);
    while (true) {
        changed.wait(lock, [this] { return stopping || pending; });
        if (stopping) return;
        auto flag = current;
        auto job = std::exchange(pending, {});
        lock.unlock();
        Result result;
        try {
            result = job(*flag);
        } catch (const std::exception& e) {
            wchar_t message[512]{};
            if (MultiByteToWideChar(CP_UTF8, 0, e.what(), -1, message, 512))
                result.error = message;
            else result.error = L"Cannot preview this file.";
        }
        lock.lock();
        if (flag == current) {
            ready = std::move(result);
            PostMessageW(hwnd, done, 0, 0);
        }
    }
}

std::optional<Result> Worker::receive() {
    std::lock_guard lock(guard);
    return std::exchange(ready, std::nullopt);
}

Worker::~Worker() {
    cancel();
    {
        std::lock_guard lock(guard);
        stopping = true;
        changed.notify_one();
    }
    if (thread.joinable()) thread.join();
}
