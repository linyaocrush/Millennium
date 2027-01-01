#pragma once
#include <memory>
#include <mutex>
#include <nlohmann/json.hpp>
#include <regex>
#include <string>
#include <vector>
class plugin_manager
{
  public:
    std::vector<std::string> get_unmet_specs(const std::vector<std::string>&)
    {
        return {};
    }
};
struct network_hook_ctl
{
    enum TagTypes
    {
        STYLESHEET,
        JAVASCRIPT
    };
    struct hook_t
    {
        std::string path;
        std::regex pattern;
        TagTypes type;
    };
};
namespace head
{
class theme_webkit_mgr
{
  public:
    void unregister_plugin_hooks()
    {
        plugin_hooks = 0;
    }
    void set_theme_hooks(std::vector<network_hook_ctl::hook_t> hooks)
    {
        std::lock_guard lock(mutex);
        current = std::move(hooks);
        ++publications;
    }
    void add_conditional_data(const nlohmann::json&, const std::string&, std::vector<network_hook_ctl::hook_t>&)
    {
    }
    void add_selected_patches(const nlohmann::json&, const std::string&, std::vector<network_hook_ctl::hook_t>&);
    std::mutex mutex;
    int plugin_hooks = 0;
    int publications = 0;
    std::vector<network_hook_ctl::hook_t> current;
};
} // namespace head
