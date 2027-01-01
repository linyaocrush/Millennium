#pragma once
#include <functional>
#include <string>
#include <vector>
namespace mep
{
struct crash_event
{
    std::string plugin_name; /* internal/directory name, used for plugin management */
    unsigned long exit_code;
    std::string crash_dump_dir; /* path to crash_dumps/<plugin>-<ts>/, empty if handler didn't run */
    std::string display_name;   /* common_name from plugin.json, empty if not yet resolved */
};
class crash_event_bus
{
  public:
    using listener_fn = std::function<void(const crash_event&)>;
    static crash_event_bus& instance();
    void notify(const crash_event& ev);
    int add_listener(listener_fn fn);
    void remove_listener(int id);
    std::vector<crash_event> get_pending_crashes() const;
    void acknowledge_crash(const std::string& plugin_name);

  private:
    crash_event_bus() = default;
};
} // namespace mep
