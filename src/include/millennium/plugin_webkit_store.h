#pragma once
#include "millennium/logger.h"
#include "millennium/plugin_manager.h"
#include <filesystem>
#include <memory>
#include <string>
#include <vector>
class plugin_webkit_store
{
  public:
    struct item
    {
        std::string plugin_name;
        std::filesystem::path abs_webkit_path;
        plugin_manager::plugin_format format = plugin_manager::plugin_format::loose_files;
        bool operator==(const item& other) const
        {
            return plugin_name == other.plugin_name && abs_webkit_path == other.abs_webkit_path;
        }
    };
    explicit plugin_webkit_store(std::shared_ptr<plugin_manager> plugin_manager);
    ~plugin_webkit_store();
    std::vector<item> get();
    void add(const item& webkit_item);
    bool remove(const item& webkit_item);
    void clear();

  private:
    struct impl;
    std::unique_ptr<impl> m_impl;
};
