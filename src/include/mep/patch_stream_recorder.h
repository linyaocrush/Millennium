#pragma once
#include <cstdint>
#include <functional>
#include <string>
#include <vector>
namespace mep
{
struct patch_event
{
    std::string event_type;
    std::string plugin_name;
    std::string other_plugin;
    std::string filename;
    std::string detail;
    std::string find_pattern;
    std::string transform_patterns;
    std::string before_text;
    std::string after_text;
    uint64_t timestamp_ms = 0;
};
class patch_stream_recorder
{
  public:
    using listener_fn = std::function<void(const patch_event&)>;
    static patch_stream_recorder& instance();
    void notify(const patch_event& ev);
    std::vector<patch_event> get_recent(const std::string& plugin, std::size_t max = 200) const;
    int add_listener(const std::string& plugin, listener_fn fn);
    void remove_listener(int id);

  private:
    patch_stream_recorder() = default;
};
} // namespace mep
