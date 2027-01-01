#pragma once
#include <chrono>
#include <functional>
#include <string>
#include <vector>
namespace mep
{
struct ffi_call_entry
{
    std::string plugin;
    std::string method;
    std::string direction; // "fe_to_be" or "be_to_fe"
    std::string args;
    std::string result;
    double duration_ms;
    std::chrono::system_clock::time_point timestamp;
    std::string caller; // e.g. "main.lua:42" — empty if unavailable
};
class ffi_recorder
{
  public:
    using listener_fn = std::function<void(const ffi_call_entry&)>;
    static ffi_recorder& instance();
    void record(ffi_call_entry entry);
    bool has_listener_for(const std::string& plugin) const;
    std::vector<ffi_call_entry> get_recent(const std::string& plugin, std::size_t max = 200) const;
    int add_listener(const std::string& plugin, listener_fn fn);
    void remove_listener(int id);

  private:
    ffi_recorder() = default;
};
} // namespace mep
