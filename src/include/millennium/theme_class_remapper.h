#pragma once
#include <filesystem>
#include <functional>
#include <memory>
#include <string>
#include <string_view>
#include <unordered_set>

class theme_class_remapper
{
  public:
    struct stats
    {
        size_t remapped = 0;
        size_t expanded = 0;
        size_t unmapped = 0;
    };

    theme_class_remapper(std::function<std::string()> table_loader, std::function<std::unordered_set<std::string>()> live_class_loader);
    theme_class_remapper(std::function<std::string()> table_loader, const std::filesystem::path& steam_ui);
    ~theme_class_remapper();

    theme_class_remapper(const theme_class_remapper&) = delete;
    theme_class_remapper& operator=(const theme_class_remapper&) = delete;
    theme_class_remapper(theme_class_remapper&&) = delete;
    theme_class_remapper& operator=(theme_class_remapper&&) = delete;

    bool active() const;
    const std::string& status() const;
    std::string rewrite(std::string_view css, stats* out = nullptr) const;
    std::string rewrite_script(std::string_view script, stats* out = nullptr, bool expand_names = true) const;

    static std::unordered_set<std::string> scan_class_tokens(std::string_view css);
    static std::unordered_set<std::string> scan_directory(const std::filesystem::path& directory);
    static std::unordered_set<std::string> scan_steam_ui(const std::filesystem::path& directory);

  private:
    struct impl;
    std::unique_ptr<impl> m_impl;
};
