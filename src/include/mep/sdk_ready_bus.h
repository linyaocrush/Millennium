#pragma once
#include <functional>
#include <optional>
#include <string>
#include <vector>
namespace mep
{
struct sdk_ready_event
{
    std::string sdk_version;
    std::string millennium_version;
    int api_total = 0;
    std::vector<std::string> api_missing;
};
class sdk_ready_bus
{
  public:
    using listener_fn = std::function<void(const sdk_ready_event&)>;
    static sdk_ready_bus& instance();
    void notify(const sdk_ready_event& ev);
    int add_listener(listener_fn fn, bool replay_last = true);
    void remove_listener(int id);
    std::optional<sdk_ready_event> get_last() const;

  private:
    sdk_ready_bus() = default;
};
} // namespace mep
