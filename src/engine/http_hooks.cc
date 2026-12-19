/**
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
 *
 * ==================================================
 *
 * Copyright (c) 2026 Project Millennium
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */

#include "millennium/filesystem.h"
#include "millennium/http_hooks.h"
#include "millennium/auth.h"
#include "millennium/core_ipc.h"
#include "millennium/encoding.h"
#include "millennium/logger.h"
#include "millennium/mime_types.h"
#include "millennium/url_parser.h"
#include "millennium/virtfs.h"
#include "millennium/types.h"
#include "millennium/target_url.h"

#include <nlohmann/json_fwd.hpp>
#include <chrono>
#include <filesystem>
#include <mutex>
#include <thread>

std::atomic<unsigned long long> g_hookedModuleId{ 0 };

json make_headers(const std::vector<std::pair<std::string, std::string>>& headers)
{
    json j_headers = json::array();
    for (const auto& header : headers) {
        j_headers.push_back({
            { "name",  header.first  },
            { "value", header.second }
        });
    }
    return j_headers;
}

void network_hook_ctl::register_virtual_resource(const std::string& url, std::function<std::string()> producer)
{
    {
        std::unique_lock lock(m_virtual_res_mtx);
        m_virtual_resources[url] = std::move(producer);
    }
    clear_vfs_cache();
}

void network_hook_ctl::unregister_virtual_resource(const std::string& url)
{
    {
        std::unique_lock lock(m_virtual_res_mtx);
        m_virtual_resources.erase(url);
    }
    clear_vfs_cache();
}

std::shared_ptr<const std::vector<network_hook_ctl::hook_item>> network_hook_ctl::get_hook_list() const
{
    std::shared_lock<std::shared_mutex> lock(m_hook_list_mtx);
    return m_hook_list_ptr;
}

unsigned long long network_hook_ctl::add_hook(const hook_t& hook)
{
    std::unique_lock<std::shared_mutex> lock(m_hook_list_mtx);
    hook_item item{ hook, g_hookedModuleId.fetch_add(1) };

    auto next = std::make_shared<std::vector<hook_item>>();
    if (m_hook_list_ptr) next->reserve(m_hook_list_ptr->size() + 1);
    if (m_hook_list_ptr) next->assign(m_hook_list_ptr->begin(), m_hook_list_ptr->end());
    next->push_back(std::move(item));
    const unsigned long long id = next->back().id;
    m_hook_list_ptr = std::move(next);

    return id;
}

bool network_hook_ctl::remove_hook(unsigned long long moduleId)
{
    std::unique_lock<std::shared_mutex> lock(m_hook_list_mtx);
    if (!m_hook_list_ptr) return false;

    auto next = std::make_shared<std::vector<hook_item>>();
    next->reserve(m_hook_list_ptr->size());
    for (const auto& hook : *m_hook_list_ptr) {
        if (hook.id != moduleId) next->push_back(hook);
    }
    if (next->size() == m_hook_list_ptr->size()) return false;

    m_hook_list_ptr = std::move(next);
    return true;
}

bool network_hook_ctl::is_vfs_request(const nlohmann::basic_json<>& message)
{
    const auto& url_value = message["request"]["url"];
    if (!url_value.is_string()) return false;
    const std::string& request_url = url_value.get_ref<const std::string&>();

    for (const auto* url : m_ftpUrls) {
        if (request_url.find(url) != std::string::npos) return true;
    }
    return false;
}

bool network_hook_ctl::lookup_vfs_cache(const std::string& key, bool has_stamp, uint64_t file_size, int64_t file_mtime, std::string& out_base64,
                                        mime::file_type& out_type) const
{
    std::lock_guard<std::mutex> lock(m_vfs_cache_mutex);
    auto it = m_vfs_cache.find(key);
    if (it == m_vfs_cache.end()) return false;

    const auto& entry = it->second;
    if (entry.has_file_stamp != has_stamp) return false;
    if (has_stamp && (entry.file_size != file_size || entry.file_mtime != file_mtime)) return false;

    out_base64 = entry.base64;
    out_type = entry.file_type;
    return true;
}

void network_hook_ctl::store_vfs_cache(const std::string& key, vfs_cache_entry entry)
{
    constexpr std::size_t kMaxCacheEntries = 256;
    constexpr std::size_t kMaxCacheBytes = 16u * 1024u * 1024u;

    std::lock_guard<std::mutex> lock(m_vfs_cache_mutex);
    auto existing = m_vfs_cache.find(key);
    if (existing != m_vfs_cache.end()) {
        m_vfs_cache_bytes -= existing->second.base64.size();
        m_vfs_cache.erase(existing);
    }

    if (entry.base64.size() > kMaxCacheBytes) return;

    while (!m_vfs_cache.empty() && (m_vfs_cache.size() >= kMaxCacheEntries || m_vfs_cache_bytes + entry.base64.size() > kMaxCacheBytes)) {
        m_vfs_cache_bytes -= m_vfs_cache.begin()->second.base64.size();
        m_vfs_cache.erase(m_vfs_cache.begin());
    }

    m_vfs_cache_bytes += entry.base64.size();
    m_vfs_cache.emplace(key, std::move(entry));
}

void network_hook_ctl::clear_vfs_cache()
{
    std::lock_guard<std::mutex> lock(m_vfs_cache_mutex);
    m_vfs_cache.clear();
    m_vfs_cache_bytes = 0;
}

std::filesystem::path network_hook_ctl::path_from_url(const std::string& requestUrl)
{
    std::string_view url(requestUrl);

    std::string_view themes_prefix(m_themes_url);
    if (auto pos = url.find(themes_prefix); pos != std::string_view::npos) {
        std::string relativePath = std::string(url.substr(pos + themes_prefix.size()));
        if (auto q = relativePath.find('?'); q != std::string::npos) {
            relativePath = relativePath.substr(0, q);
        }
        return platform::get_millennium_path() / "themes" / utils::url::decode_url(relativePath);
    }

    for (std::string_view addr : m_ftpUrls) {
        if (auto pos = url.find(addr); pos != std::string_view::npos) {
            std::string cleaned = std::string(url.substr(0, pos)) + std::string(url.substr(pos + addr.size()));
            return utils::url::get_path_from_url(cleaned);
        }
    }
    return utils::url::get_path_from_url(requestUrl);
}

void network_hook_ctl::vfs_request_handler(const nlohmann::basic_json<>& message)
{
    std::string fileContent;
    mime::file_type fileType = mime::file_type::UNKNOWN;

    http_code responseCode = http_code::OK;
    std::string responseMessage = "OK millennium";

    const auto& request_url_value = message["request"]["url"];
    if (!request_url_value.is_string()) return;
    const std::string& strRequestFile = request_url_value.get_ref<const std::string&>();

    /** Handle packed plugin virtual resources */
    if (lookup_vfs_cache("virt:" + strRequestFile, false, 0, 0, fileContent, fileType)) {
        /* cache hit */
    } else {
        std::shared_ptr<std::string> encoded;
        {
            std::shared_lock lock(m_virtual_res_mtx);
            auto it = m_virtual_resources.find(strRequestFile);
            if (it != m_virtual_resources.end()) {
                try {
                    fileType = mime::file_type::JS;
                    encoded = std::make_shared<std::string>(Base64Encode(it->second()));
                } catch (const std::exception& ex) {
                    LOG_ERROR("virtual resource '{}' producer threw: {}", strRequestFile, ex.what());
                } catch (...) {
                    LOG_ERROR("virtual resource '{}' producer threw unknown exception", strRequestFile);
                }
            }
        }
        if (encoded && !encoded->empty()) {
            fileContent = *encoded;
            store_vfs_cache("virt:" + strRequestFile, vfs_cache_entry{ *encoded, fileType, 0, 0, false });
        }
    }

    /** Handle internal virtual FS request (pull virtfs from memory) */
    if (fileContent.empty()) {
        if (lookup_vfs_cache("intftp:" + strRequestFile, false, 0, 0, fileContent, fileType)) {
            /* cache hit */
        } else {
            auto it = INTERNAL_FTP_CALL_DATA.find(strRequestFile);
            if (it != INTERNAL_FTP_CALL_DATA.end()) {
                fileType = mime::file_type::JS;
                std::string encoded = Base64Encode(it->second());
                if (!encoded.empty()) {
                    store_vfs_cache("intftp:" + strRequestFile, vfs_cache_entry{ encoded, fileType, 0, 0, false });
                }
                fileContent = std::move(encoded);
            }
        }
    }

    /** Handle normal disk request */
    if (fileContent.empty()) {
        std::filesystem::path localFilePath = this->path_from_url(strRequestFile);
        std::error_code stat_ec;
        uint64_t file_size = 0;
        int64_t file_mtime = 0;
        bool has_stamp = false;
        if (std::filesystem::is_regular_file(localFilePath, stat_ec) && !stat_ec) {
            const auto size = std::filesystem::file_size(localFilePath, stat_ec);
            const auto mtime = std::filesystem::last_write_time(localFilePath, stat_ec);
            if (!stat_ec) {
                file_size = size;
                file_mtime = static_cast<int64_t>(mtime.time_since_epoch().count());
                has_stamp = true;
            }
        }

        const bool remap_classes = has_stamp && this->should_remap_theme_classes(message, localFilePath);
        const std::string cache_key = localFilePath.generic_string() + (remap_classes ? "|remap" : "|raw");

        if (has_stamp && lookup_vfs_cache(cache_key, true, file_size, file_mtime, fileContent, fileType)) {
            /* cache hit, file content unchanged */
        } else {
            std::ifstream localFileStream(localFilePath);

            bool bFailedRead = !localFileStream.is_open();
            if (bFailedRead) {
                responseCode = http_code::NOT_FOUND;
                responseMessage = "millennium couldn't read " + localFilePath.string();
            }

            fileType = mime::get_file_type(localFilePath.string());
            if (fileType == mime::file_type::UNKNOWN) {
                const std::filesystem::path requestPath = this->path_from_url(strRequestFile);
                fileType = mime::get_file_type(requestPath);
            }

            if (is_bin_file(fileType)) {
                try {
                    fileContent = Base64Encode(platform::read_file_bytes(localFilePath.string()));
                } catch (const std::exception& error) {
                    LOG_ERROR("Failed to read file bytes from disk: {}", error.what());
                    bFailedRead = true; /** force fail even if the file exists. */
                }
            } else {
                std::string text((std::istreambuf_iterator<char>(localFileStream)), std::istreambuf_iterator<char>());
                if (fileType == mime::file_type::CSS && !text.empty() && remap_classes) {
                    theme_class_remapper::stats counters;
                    text = m_class_remapper->rewrite(text, &counters);
                    if (counters.remapped || counters.expanded) {
                        logger.log("theme class remapper: {} remapped, {} expanded, {} unmapped in {}", counters.remapped, counters.expanded, counters.unmapped,
                                   localFilePath.filename().string());
                    }
                }
                if (fileType == mime::file_type::JS && !text.empty() && remap_classes) {
                    theme_class_remapper::stats counters;
                    const bool is_plugin_frontend = localFilePath.generic_string().ends_with("/.millennium/Dist/index.js");
                    text = m_class_remapper->rewrite_script(text, &counters, !is_plugin_frontend);
                    if (counters.remapped || counters.unmapped) {
                        logger.log("theme class remapper: {} remapped, {} unmapped in {}", counters.remapped, counters.unmapped, localFilePath.filename().string());
                    }
                }
                fileContent = Base64Encode(text);
            }

            if (has_stamp && responseCode == http_code::OK && !bFailedRead) {
                store_vfs_cache(cache_key, vfs_cache_entry{ fileContent, fileType, file_size, file_mtime, true });
            }
        }
    }

    std::vector<std::pair<std::string, std::string>> defaultHeaders = {
        { "Access-Control-Allow-Origin", "*"                                 },
        { "Content-Type",                mime::get_mime_str(fileType).data() }
    };

    json headers = make_headers(defaultHeaders);

    const json params = {
        { "responseCode",    responseCode         },
        { "requestId",       message["requestId"] },
        { "responseHeaders", headers              },
        { "responsePhrase",  responseMessage      },
        { "body",            fileContent          }
    };

    m_cdp->send_host("Fetch.fulfillRequest", params);
}

void network_hook_ctl::mime_doc_request_handler(const nlohmann::basic_json<>& message)
{
    const std::string requestId = message.value("requestId", std::string{});
    const std::string requestUrl = message["request"]["url"].get<std::string>();

    const nlohmann::json params = {
        { "requestId", message["requestId"] }
    };

    const std::string resourceType = message.value("resourceType", std::string{});
    if (resourceType != "Document") {
        m_cdp->send_host("Fetch.continueResponse", params);
        return;
    }

    const http_code statusCode = message["responseStatusCode"].get<http_code>();

    /** check if the request URL is a do-not-hook URL. */
    target_url target(requestUrl);
    if (!target.is_safe_for_network_hooks()) {
        m_cdp->send_host("Fetch.continueResponse", params);
        return;
    }

    const auto redirect_codes = { http_code::SEE_OTHER, http_code::MOVED_PERMANENTLY, http_code::FOUND, http_code::TEMPORARY_REDIRECT, http_code::PERMANENT_REDIRECT };

    for (const auto& code : redirect_codes) {
        if (statusCode == code) {
            m_cdp->send_host("Fetch.continueResponse", params);
            return;
        }
    }

    const processed_hooks hooks = apply_user_webkit_hooks(target);
    if (hooks.empty()) {
        m_cdp->send_host("Fetch.continueResponse", params);
        return;
    }

    auto response = m_cdp->send_host("Fetch.getResponseBody", params).get();

    std::string responseBody = response.value("body", std::string{});
    const bool isBase64 = response.value("base64Encoded", false);
    const std::string decodedBody = isBase64 ? Base64Decode(responseBody) : responseBody;

    if (requestUrl.empty() || decodedBody.empty()) {
        m_cdp->send_host("Fetch.continueResponse", params);
        return;
    }

    const std::string patchedContent = inject_into_document_head(decodedBody, hooks.preloads() + hooks.css() + hooks.scripts());
    const std::string responseMessage = message.value("responseStatusText", std::string{ "OK" });
    nlohmann::json responseHeaders = message.value("responseHeaders", nlohmann::json::array());

    const json fullfillParams = {
        { "requestId",       requestId                                        },
        { "responseCode",    statusCode                                       },
        { "responseHeaders", responseHeaders                                  },
        { "responsePhrase",  responseMessage.empty() ? "OK" : responseMessage },
        { "body",            Base64Encode(patchedContent)                     }
    };

    m_cdp->send_host("Fetch.fulfillRequest", fullfillParams);
}

network_hook_ctl::processed_hooks network_hook_ctl::apply_user_webkit_hooks(const target_url& target) const
{
    processed_hooks result;
    auto hookList = get_hook_list();
    if (!hookList) return result;
    bool anyHookMatched = false;
    bool safe_for_js = target.is_safe_for_js();

    for (const auto& hook : *hookList) {
        if (!std::regex_match(target.raw_url(), hook.hook.url_pattern)) continue;
        
        if (hook.hook.type == TagTypes::JAVASCRIPT && !safe_for_js) {
            continue;
        }

        anyHookMatched = true;

        if (hook.hook.type == TagTypes::STYLESHEET)
            result.add_stylesheet(m_themes_url + utils::url::plat_encode_url(hook.hook.path));
        else if (hook.hook.type == TagTypes::JAVASCRIPT)
            result.add_script_module(m_themes_url + utils::url::plat_encode_url(hook.hook.path));
    }

    if (anyHookMatched && m_dynamic_css_provider) {
        const auto [rootColors, sliderCss] = m_dynamic_css_provider();
        if (!rootColors.empty()) result.add_inline_style("RootColors", rootColors);
        if (!sliderCss.empty()) result.add_inline_style("MillenniumSliderConditions", sliderCss);
    }

    return result;
}

std::string network_hook_ctl::inject_into_document_head(const std::string& original, const std::string& content) const
{
    const size_t headPos = original.find("</head>");
    if (headPos == std::string::npos) {
        logger.warn("Failed to find </head> in document.");
        return original;
    }
    return original.substr(0, headPos) + content + original.substr(headPos);
}

void network_hook_ctl::set_dynamic_css_provider(std::function<std::pair<std::string, std::string>()> provider)
{
    m_dynamic_css_provider = std::move(provider);
}

void network_hook_ctl::init()
{
    m_cdp->on("Fetch.requestPaused", [this](const nlohmann::json& message)
    {
        try {
            const std::string requestUrl = message["request"]["url"].get<std::string>();

            if (this->is_vfs_request(message)) {
                this->vfs_request_handler(message);
                return;
            }

            this->mime_doc_request_handler(message);
        } catch (const std::exception& ex) {
            LOG_ERROR(ex.what());
        }
    });

    const auto hooks = { this->m_ftp_url, this->m_themes_url, this->m_legacy_hook_url, this->m_legacy_virt_js_url, this->m_legacy_virt_css_url };

    nlohmann::json patterns = nlohmann::json::array();
    for (const auto& hook : hooks) {
        patterns.push_back({
            { "urlPattern", std::format("{}*", hook) },
            { "requestStage", "Request" }
        });
    }

    patterns.push_back({
        { "urlPattern", std::format("https://{}/*", k_steam_loopback) },
        { "resourceType", "Document" },
        { "requestStage", "Response" }
    });
    for (const auto* tld : k_steam_tlds) {
        patterns.push_back({
            { "urlPattern", std::format("https://*.{}/*", tld) },
            { "resourceType", "Document" },
            { "requestStage", "Response" }
        });
        patterns.push_back({
            { "urlPattern", std::format("https://{}/*", tld) },
            { "resourceType", "Document" },
            { "requestStage", "Response" }
        });
    }

    const auto params = nlohmann::json::object({
        { "patterns", patterns }
    });

    try {
        m_cdp->send_host("Fetch.enable", params);
    } catch (const std::exception& e) {
        LOG_ERROR("Exception calling Fetch.enable in HttpHookManager::init(): {}", e.what());
    } catch (...) {
        LOG_ERROR("Unknown exception calling Fetch.enable in HttpHookManager::init()");
    }
}

void network_hook_ctl::shutdown()
{
    if (m_shutdown.exchange(true)) {
        logger.log("HttpHookManager::shutdown() called more than once, ignoring.");
        return;
    }

    if (m_thread_pool) {
        m_thread_pool->shutdown();
    }
    logger.log("Successfully shut down network_hook_ctl...");
}

network_hook_ctl::network_hook_ctl(std::shared_ptr<plugin_manager> plugin_manager)
    : m_plugin_manager(std::move(plugin_manager)), m_thread_pool(std::make_unique<thread_pool>(std::thread::hardware_concurrency())),
      m_hook_list_ptr(std::make_shared<const std::vector<hook_item>>())
{
    m_class_remapper = std::make_unique<theme_class_remapper>(
        []()
    {
        const auto entry = INTERNAL_FTP_CALL_DATA.find(std::format("https://millennium.ftp/{}/theme-class-map.json", GetScrambledApiPathToken()));
        return entry == INTERNAL_FTP_CALL_DATA.end() ? std::string{} : entry->second();
    },
        []() { return theme_class_remapper::scan_steam_ui(platform::get_steam_path() / "steamui"); });
}

bool network_hook_ctl::should_remap_theme_classes(const nlohmann::basic_json<>& message, const std::filesystem::path& local_file_path) const
{
    if (std::getenv("MILLENNIUM_DISABLE_THEME_CLASS_REMAP")) return false;
    if (!m_class_remapper) return false;

    static std::once_flag status_logged;
    std::call_once(status_logged, [this]() { logger.log("theme class remapper: {}", m_class_remapper->status()); });
    if (!m_class_remapper->active()) return false;

    const std::string relative = local_file_path.lexically_relative(platform::get_millennium_path() / "themes").generic_string();
    const bool in_themes = !relative.empty() && !relative.starts_with("..");
    const bool is_plugin_frontend = local_file_path.generic_string().ends_with("/.millennium/Dist/index.js");
    if (!in_themes && !is_plugin_frontend) return false;

    const auto& request = message["request"];
    if (request.contains("headers") && request["headers"].is_object()) {
        for (const auto& [name, value] : request["headers"].items()) {
            std::string lowered = name;
            std::transform(lowered.begin(), lowered.end(), lowered.begin(), [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
            if (lowered != "referer" || !value.is_string()) continue;

            const std::string referer = value.get<std::string>();
            const size_t scheme_end = referer.find("://");
            if (scheme_end == std::string::npos) break;
            const size_t host_begin = scheme_end + 3;
            const size_t host_end = referer.find_first_of("/:?#", host_begin);
            const std::string host = referer.substr(host_begin, host_end == std::string::npos ? std::string::npos : host_end - host_begin);

            for (const auto* tld : k_steam_tlds) {
                const std::string suffix = std::format(".{}", tld);
                if (host == tld || (host.size() > suffix.size() && host.compare(host.size() - suffix.size(), suffix.size(), suffix) == 0)) return false;
            }
            break;
        }
    }

    return true;
}

network_hook_ctl::~network_hook_ctl()
{
    this->shutdown();
}

void network_hook_ctl::set_cdp_client(std::shared_ptr<cdp_client> cdp)
{
    m_cdp = std::move(cdp);
}

std::string get_cdp_isolated_ctx_script()
{
    return R"(!function(){"use strict";const i="__millennium_cdp_proxy__";window.__millennium_isolated_ctx__={handleResponse:function(n,o,l){void 0!==l?window[i](JSON.stringify({action:"relay_error",callbackId:n,error:l})):window[i](JSON.stringify({action:"relay",callbackId:n,result:o}))}}}();)";
}
