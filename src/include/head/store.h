#pragma once

#include "millennium/fwd_decl.h"
#include <memory>
#include <nlohmann/json.hpp>
#include <string>
class plugin_manager;

namespace head
{
class library_updater;
class theme_config_store;
namespace store
{
class service : public std::enable_shared_from_this<service>
{
  public:
    service(std::shared_ptr<plugin_manager> plugins, std::shared_ptr<library_updater> updater, std::shared_ptr<theme_config_store> themes);
    ~service();
    nlohmann::json list(const std::string& kind, bool force);
    nlohmann::json detail(const std::string& kind, const std::string& id, bool force);
    nlohmann::json status();
    nlohmann::json install(const std::string& kind, const std::string& id);
    nlohmann::json add_github(const std::string& input);
    nlohmann::json associate(const std::string& kind, const std::string& local_name, const std::string& input);
    nlohmann::json check_updates(const std::string& kind, bool force);
    nlohmann::json update(const std::string& id);
    void forget(const std::string& kind, const std::string& local_name);

  private:
    struct implementation;
    std::unique_ptr<implementation> m;
    nlohmann::json start(const std::string& kind, const std::string& id, const std::string& input, bool update);
    void run(int op_id, const std::string& kind, const std::string& id, const std::string& input, bool update);
    void save_sources();
    nlohmann::json installed();
};
} // namespace store
} // namespace head
