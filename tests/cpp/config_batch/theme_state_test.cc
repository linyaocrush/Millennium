#include "head/theme_cfg.h"
#include "head/scan.h"
#include "head/css_parser.h"
#include "head/default_cfg.h"
#include "head/sys_accent_col.h"
#include "millennium/environment.h"
#include "millennium/filesystem.h"
#include <condition_variable>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <thread>

namespace
{
std::filesystem::path config_root;
thread_local int role = 0;
std::mutex gate_mutex;
std::condition_variable gate_cv;
bool old_ready = false, new_ready = false, release_old = false, release_new = false, pause_new = true;
void require(bool value, const char* message)
{
    if (!value) throw std::runtime_error(message);
}
void wait_for(bool& flag)
{
    std::unique_lock lock(gate_mutex);
    require(gate_cv.wait_for(lock, std::chrono::seconds(5),
                             [&]
    {
        return flag;
    }),
            "barrier timed out");
}
void release(bool& flag)
{
    {
        std::lock_guard lock(gate_mutex);
        flag = true;
    }
    gate_cv.notify_all();
}
} // namespace
std::string platform::environment::get(std::string)
{
    return config_root.string();
}
std::filesystem::path platform::get_millennium_path()
{
    return config_root;
}
std::filesystem::path platform::path_from_utf8(const std::string& text)
{
    return std::filesystem::u8path(text);
}
std::string platform::path_to_utf8(const std::filesystem::path& path)
{
    const auto bytes = path.generic_u8string();
    return { reinterpret_cast<const char*>(bytes.data()), bytes.size() };
}
json head::get_default_config()
{
    return {
        { "themes", { { "activeTheme", "default" }, { "conditions", { { "default", { { "version", "0" } } } } } } }
    };
}
json head::system_accent_color::plat_get_accent_color(const std::string&)
{
    return {};
}
std::optional<std::string> head::css_parser::convert_from_hex(const std::string& color, color_type)
{
    return color;
}
std::optional<std::string> head::css_parser::convert_to_hex(const std::string& color, color_type)
{
    return color;
}
std::string head::css_parser::generate_theme_colors_css(const json&)
{
    return ":root {}";
}
bool head::Themes::IsValid(const std::string&)
{
    return true;
}
nlohmann::ordered_json head::Themes::GetThemeFromName(const std::string& name)
{
    return {
        { "native", name                             },
        { "data",   nlohmann::ordered_json::object() }
    };
}
head::Themes::ThemePlan head::Themes::BuildThemePlan(const json& settings, const std::string& active, uint64_t known)
{
    if (role == 2 && pause_new) {
        release(new_ready);
        wait_for(release_new);
    }
    const auto version = settings["conditions"]["default"]["version"].get<std::string>();
    const auto revision = static_cast<uint64_t>(std::stoul(version) + 1);
    const json colors = {
        { "default", json::array({ { { "color", "--color" }, { "type", 5 }, { "generation", version } } }) }
    };
    return {
        active,
        GetThemeFromName(active),
        { { "conditions", settings["conditions"] },
                  { "themeColors", json::object() },
                  { "colorRevision", revision },
                  { "colors", known == revision ? json(nullptr) : colors },
                  { "sliderCss", version },
                  { "patchError", nullptr },
                  { "patches", json::array({ version }) } }
    };
}
void head::theme_webkit_mgr::add_selected_patches(const json& patches, const std::string&, std::vector<network_hook_ctl::hook_t>& hooks)
{
    if (role == 1) {
        release(old_ready);
        wait_for(release_old);
    }
    hooks.push_back({ patches[0].get<std::string>(), std::regex(".*"), network_hook_ctl::STYLESHEET });
}

int main()
{
    try {
        config_root = std::filesystem::temp_directory_path() / ("millennium-theme-state-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
        std::filesystem::create_directories(config_root);
        auto hooks = std::make_shared<head::theme_webkit_mgr>();
        head::theme_config_store store(nullptr, hooks);
        hooks->plugin_hooks = 3;
        const auto publications = hooks->publications;
        std::thread old([&]
        {
            role = 1;
            store.setup_theme_hooks(false);
        });
        wait_for(old_ready);
        CONFIG.set({ "themes", "conditions", "default", "version" }, "1", true);
        std::thread newer([&]
        {
            role = 2;
            store.setup_theme_hooks(false);
        });
        wait_for(new_ready);
        release(release_old);
        old.join();
        require(hooks->publications == publications, "older rebuild must not publish after a newer rebuild starts");
        require(store.get_slider_css() == "0", "old plan must not alter styles during new rebuild");
        release(release_new);
        newer.join();
        require(hooks->current[0].path == "1", "new hooks published");
        require(store.get_slider_css() == "1", "new styles published");
        require(store.get_color_options("default")[0]["generation"] == "1", "new metadata published with hooks");
        old_ready = release_old = false;
        pause_new = false;
        std::thread stale([&]
        {
            role = 1;
            store.setup_theme_hooks(false);
        });
        wait_for(old_ready);
        store.set_condition("default", "2", "version");
        release(release_old);
        stale.join();
        require(hooks->current[0].path == "2" && store.get_slider_css() == "2", "late old plan cannot replace published hooks/styles");
        require(store.get_color_options("default")[0]["generation"] == "2", "late old plan cannot replace published colors");
        require(hooks->plugin_hooks == 3, "condition updates preserve plugin hooks");
        CONFIG.shutdown_writer();
        std::filesystem::remove_all(config_root);
        std::cout << "theme state: concurrent generation, colors/styles, plugin hooks passed\n";
        return 0;
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
