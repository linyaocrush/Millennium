#pragma once

#include <chrono>
#include <functional>
#include <map>
#include <mutex>
#include <nlohmann/json.hpp>
#include <string>

namespace head::store
{
using json = nlohmann::json;

bool valid_catalog_id(const std::string& id);
json parse_catalog(const std::string& kind, const json& response);
json parse_detail(const std::string& kind, const std::string& id, const json& response);

class catalog
{
  public:
    using transport = std::function<std::string(const std::string&)>;
    explicit catalog(transport get = {});
    json list(const std::string& kind, bool force = false);
    json detail(const std::string& kind, const std::string& id, bool force = false);
    json resolve_install(const std::string& kind, const std::string& id);
    void count_download(const std::string& kind, const std::string& id);

  private:
    struct cache_entry
    {
        json value;
        std::chrono::steady_clock::time_point fetched;
    };
    transport m_get;
    std::mutex m_mutex;
    std::map<std::string, cache_entry> m_cache;
};
} // namespace head::store
