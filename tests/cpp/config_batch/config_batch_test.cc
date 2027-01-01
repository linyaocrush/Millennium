#include "millennium/config.h"
#include "millennium/environment.h"
#include "head/default_cfg.h"
#include <atomic>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <thread>
#include <vector>

namespace
{
std::filesystem::path config_root;
void require(bool value, const char* message)
{
    if (!value) throw std::runtime_error(message);
}
json read_saved()
{
    std::ifstream file(config_root / "config.json");
    json value;
    file >> value;
    return value;
}
} // namespace
std::string platform::environment::get(std::string)
{
    return config_root.string();
}
json head::get_default_config()
{
    return {
        { "themes", { { "value", 0 } } }
    };
}

int main()
{
    try {
        config_root = std::filesystem::temp_directory_path() / ("millennium-config-batch-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
        std::filesystem::create_directories(config_root);
        auto& config = CONFIG;
        struct config_event
        {
            std::string key;
            json old_value, new_value, observed_value;
        };
        std::vector<config_event> notifications;
        config.register_listener([&](const std::string& key, const json& old_value, const json& new_value)
        {
            notifications.push_back({ key, old_value, new_value, config.get({ key }) });
        });
        const auto initial = config.get({ "themes" });
        require(config.compare_exchange(
                    {
                        "themes"
        },
                    initial, { { "value", 1 } }, true) == config_manager::compare_result::updated,
                "silent batch applies");
        require(notifications.empty(), "skipPropagation suppresses notifications");
        require(config.compare_exchange(
                    {
                        "themes"
        },
                    initial, { { "value", 9 } }, true) == config_manager::compare_result::conflict,
                "stale snapshot conflicts");
        require(config.compare_exchange(
                    {
                        "themes"
        },
                    { { "value", 1 } }, { { "value", 1 } }, false) == config_manager::compare_result::unchanged,
                "equal update is unchanged");
        config.shutdown_writer();
        require(read_saved()["themes"]["value"] == 0, "silent batch does not schedule a save");
        require(config.compare_exchange(
                    {
                        "themes"
        },
                    { { "value", 1 } }, { { "value", 2 } }, false) == config_manager::compare_result::updated,
                "propagated batch applies");
        require(notifications.size() == 1, "one notification for a subtree");
        require(notifications[0].key == "themes", "batch notification uses subtree key");
        require(notifications[0].old_value["value"] == 1, "notification retains old value");
        require(notifications[0].new_value["value"] == 2, "notification retains new value");
        require(notifications[0].observed_value == notifications[0].new_value, "listener sees whole published subtree");
        config.save_to_disk();
        require(read_saved()["themes"]["value"] == 2, "explicit save persists published batch");
        {
            config_manager scheduled_config;
            require(scheduled_config.compare_exchange(
                        {
                            "themes"
            },
                        { { "value", 2 } }, { { "value", 5 } }) == config_manager::compare_result::updated,
                    "active writer batch applies");
            scheduled_config.shutdown_writer();
            require(read_saved()["themes"]["value"] == 5, "propagated batch schedules persistence before writer shutdown");
        }
        config.set({ "counter" }, 0, true);
        std::atomic<bool> failed = false;
        std::vector<std::thread> workers;
        for (int index = 0; index < 4; ++index)
            workers.emplace_back([&]
            {
                for (int step = 0; step < 100; ++step) {
                    for (;;) {
                        const auto old_value = config.get({ "counter" });
                        const auto result = config.compare_exchange({ "counter" }, old_value, old_value.get<int>() + 1, true);
                        if (result == config_manager::compare_result::updated) break;
                        if (result != config_manager::compare_result::conflict) failed = true;
                    }
                }
            });
        for (auto& worker : workers)
            worker.join();
        require(!failed && config.get_int({ "counter" }) == 400, "competing batches retain every update");

        notifications.clear();
        const json enabled_plugins = {
            { "enabledPlugins", json::array({ "alpha" }) }
        };
        config.set_all(
            {
                { "plugins", enabled_plugins    },
                { "themes",  { { "value", 2 } } }
        },
            true);
        require(notifications.empty(), "silent replacement suppresses added and removed key notifications");
        const json replacement = {
            { "appearance", true               },
            { "themes",     { { "value", 3 } } }
        };
        require(config.set_all(replacement) == replacement, "replacement returns the published config");
        require(notifications.size() == 3, "replacement notifies new keys and removed plugins");
        require(notifications[0].key == "appearance" && notifications[1].key == "themes", "replacement preserves new-key notification order");
        require(notifications[2].key == "plugins", "removed plugin subtree gets a notification");
        require(notifications[2].old_value == enabled_plugins && notifications[2].new_value.is_null(), "removed subtree notification retains old value and publishes null");
        require(notifications[2].observed_value.is_null(), "listener observes the removed plugin subtree");
        notifications.clear();
        config.set_all(
            {
                { "themes", { { "value", 4 } } }
        },
            true);
        require(notifications.empty(), "silent replacement suppresses removed-key notifications");
        std::filesystem::remove_all(config_root);
        std::cout << "config batch: conflict, unchanged, propagation, persistence, concurrency, removed-key notifications passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
