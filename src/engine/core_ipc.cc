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

#include "millennium/encoding.h"
#include "millennium/auth.h"
#include "millennium/core_ipc.h"
#include "millennium/logger.h"
#include "millennium/plugin_config.h"
#include "mep/ffi_recorder.h"

#include <chrono>
#include <cstdint>
#include <format>
#include <functional>

using namespace std::placeholders;

/** One-time helper installed in the frontend document; backend→frontend calls only pass JSON data. */
const char* get_frontend_dispatcher_script()
{
    static constexpr const char* kScript = R"JS(
(function () {
    if (typeof window === 'undefined') return;
    if (typeof window.MillenniumFrontEndError === 'undefined') {
        window.MillenniumFrontEndError = class MillenniumFrontEndError extends Error {
            constructor(message) {
                super(message);
                this.name = 'MillenniumFrontEndError';
            }
        };
    }
    if (typeof window.__millennium_dispatch !== 'function') {
        window.__millennium_dispatch = function (plugin, method, args) {
            if (typeof window.PLUGIN_LIST === 'undefined' || !window.PLUGIN_LIST || !window.PLUGIN_LIST[plugin]) {
                throw new window.MillenniumFrontEndError('frontend not loaded yet!');
            }
            return window.PLUGIN_LIST[plugin][method].apply(window.PLUGIN_LIST[plugin], args);
        };
    }
})();
)JS";
    return kScript;
}

json ipc_main::javascript_evaluation_result::to_json(const std::string& pluginName) const
{
    return {
        { "returnJson", std::get<0>(response) },
        { "pluginName", pluginName            },
        { "success",    valid                 }
    };
}

ipc_main::javascript_evaluation_result ipc_main::evaluate_javascript_expression(std::string script, bool return_by_value)
{
    try {
        std::tuple<json, bool> response;

        const json params = {
            { "expression",    script           },
            { "awaitPromise",  true             },
            { "returnByValue", return_by_value  }
        };

        auto result = m_cdp->send("Runtime.evaluate", params).get();

        if (result.contains("exceptionDetails")) {
            response = std::make_tuple(result["exceptionDetails"]["exception"]["description"], false);
        } else {
            response = std::make_tuple(result["result"], true);
        }

        if (!std::get<1>(response)) {
            return javascript_evaluation_result(std::move(response), false, std::get<0>(response).get<std::string>());
        }
        return javascript_evaluation_result(std::move(response), true);
    } catch (const nlohmann::detail::exception& ex) {
        return javascript_evaluation_result({}, false, std::format("Millennium couldn't decode the response from {}, reason: {}", script, ex.what()));
    } catch (const std::exception&) {
        return javascript_evaluation_result({}, false, "frontend is not loaded!");
    }
}

const std::string ipc_main::compile_javascript_expression(std::string plugin, std::string methodName, std::vector<javascript_parameter> fnParams)
{
    json args = json::array();
    for (const auto& param : fnParams) {
        std::visit([&args](auto&& arg)
        {
            args.push_back(std::forward<decltype(arg)>(arg));
        }, param);
    }

    return "window.__millennium_dispatch(" + json(plugin).dump() + ", " + json(methodName).dump() + ", " + args.dump() + ");";
}

/**
 * @brief Handles an internal "call server method" request by dispatching it to the appropriate core IPC handler.
 * This function constructs an EvalResult based on the response from the core IPC handler.
 *
 * @param {json} message - The JSON message containing the request data.
 * @returns {EvalResult} - The result of the core IPC method invocation.
 */
ipc_main::vm_call_result ipc_main::handle_core_server_method(const json& call)
{
    try {
        auto backend = m_millennium_backend.lock();
        if (!backend) {
            return { false, std::string("millennium_backend is no longer available") };
        }

        const auto& functionName = call["data"]["methodName"].get<std::string>();
        const auto& args = call["data"].contains("argumentList") ? call["data"]["argumentList"] : json::object();

        ordered_json result = backend->ipc_message_hdlr(functionName, args);
        return { true, std::move(result) };
    }
    /** the internal c ipc method threw an exception */
    catch (const std::exception& ex) {
        return { false, std::string(ex.what()) };
    }
}

/**
 * Calls a server method based on the provided JSON message and returns a response.
 *
 * @param {json} message - A JSON message containing the method to be called and its arguments.
 * @returns {json} - A JSON response with the result of the server method call.
 */
ordered_json ipc_main::call_server_method(const json& call)
{
    const auto& data = call["data"];
    if (!data.contains("pluginName")) {
        LOG_ERROR("no plugin backend specified, doing nothing...");
        return {
            { "success",    false                         },
            { "returnJson", "no plugin backend specified" }
        };
    }

    const std::string pluginName = data["pluginName"];

    const auto response = pluginName == "core" ? handle_core_server_method(call) : this->lua_evaluate(pluginName, call["data"]);

    ordered_json responseMessage{
        { "success",    response.success },
        { "pluginName", pluginName       }
    };

    std::visit([&](auto&& arg)
    {
        if constexpr (std::is_same_v<std::decay_t<decltype(arg)>, std::monostate>)
            responseMessage["returnJson"] = nullptr;
        else
            responseMessage["returnJson"] = arg;
    }, response.value);

    return responseMessage;
}

/**
 * Handles the event when the frontend is loaded by notifying the plugin backend via RPC.
 *
 * @param {json} message - A JSON message containing the plugin name and event data.
 * @returns {json} - A JSON response indicating success.
 */
ordered_json ipc_main::on_front_end_loaded(const json& call)
{
    const std::string pluginName = call["data"]["pluginName"];

    const auto plugins = m_plugin_manager->get_all_plugins();
    auto plugin = std::find_if(plugins.begin(), plugins.end(), [&pluginName](const auto& p)
    {
        return p.plugin_name == pluginName;
    });

    /** make sure the plugin has a backend that should be called. */
    if (plugin != plugins.end() && plugin->plugin_json.value("useBackend", true)) {
        logger.log("Delegating frontend load for plugin: {}", pluginName);
        this->lua_call_frontend_loaded(pluginName);
    }

    /** call["iteration"] is always null/0 as its not provided by the frontend since moving it from socket to http hook */
    return {
        { "id",      (call.contains("iteration") ? call["iteration"] : nlohmann::json(nullptr)) },
        { "success", true                                                                       }
    };
}

ordered_json ipc_main::plugin_config_method(const json& call)
{
    const auto& data = call["data"];
    if (!data.contains("pluginName")) {
        LOG_ERROR("plugin_config_method: no pluginName specified");
        return {};
    }

    const std::string pluginName = data["pluginName"];
    const int method = data.value("methodName", -1);

    if (method < 0 || method > config_method::CONFIG_DELETE_ALL) {
        return {
            { "success",    false                                              },
            { "returnJson", "unknown config method: " + std::to_string(method) }
        };
    }

    const auto response = handle_plugin_config(pluginName, static_cast<config_method>(method), data);

    ordered_json responseMessage{
        { "success",    response.success },
        { "pluginName", pluginName       }
    };
    std::visit([&](auto&& arg)
    {
        if constexpr (std::is_same_v<std::decay_t<decltype(arg)>, std::monostate>)
            responseMessage["returnJson"] = nullptr;
        else
            responseMessage["returnJson"] = arg;
    }, response.value);
    return responseMessage;
}

ipc_main::vm_call_result ipc_main::handle_plugin_config(const std::string& pluginName, ipc_main::config_method method, const json& data)
{
    const auto& args = data.contains("argumentList") ? data["argumentList"] : json::object();
    plugin_config::notify_targets targets{ {}, m_backend_manager.lock() };

    auto to_result = [](const plugin_config::result& r) -> vm_call_result
    {
        if (r.success) {
            return { true, ordered_json(r.value) };
        }
        return { false, r.value.get<std::string>() };
    };

    try {
        switch (method) {
            case CONFIG_SET:
            {
                json value = args.contains("value") ? args["value"] : json(nullptr);
                return to_result(plugin_config::set(targets, plugin_config::origin::frontend, pluginName, args.value("key", ""), value));
            }
            case CONFIG_GET:
                return to_result(plugin_config::get(pluginName, args.value("key", "")));
            case CONFIG_DELETE:
                return to_result(plugin_config::del(targets, plugin_config::origin::frontend, pluginName, args.value("key", "")));
            case CONFIG_GET_ALL:
                return to_result(plugin_config::get_all(pluginName));
            case CONFIG_DELETE_ALL:
                return to_result(plugin_config::delete_all(pluginName));

            default:
                return { false, std::string("unknown config method") };
        }
    } catch (const std::exception& ex) {
        return { false, std::string(ex.what()) };
    }
}

ordered_json ipc_main::call_frontend_method(const json& call)
{
    std::vector<javascript_parameter> params;

    if (call["data"].contains("argumentList")) {
        for (const auto& arg : call["data"]["argumentList"]) {

            if (arg.is_string())
                params.push_back(arg.get<std::string>());
            else if (arg.is_boolean())
                params.push_back(arg.get<bool>());
            else if (arg.is_number_float())
                params.push_back(arg.get<double>());
            else if (arg.is_number_integer())
                params.push_back(arg.get<int64_t>());
            else if (arg.is_number_unsigned())
                params.push_back(arg.get<uint64_t>());
        }
    }

    const std::string pluginName = call["data"]["pluginName"];
    const std::string methodName = call["data"]["methodName"];
    const bool return_by_value = call["data"].value("return_by_value", false);

    const std::string script = this->compile_javascript_expression(pluginName, methodName, params);

    const auto t0 = std::chrono::steady_clock::now();
    auto eval_result = this->evaluate_javascript_expression(script, return_by_value);
    const auto t1 = std::chrono::steady_clock::now();
    auto result_json = eval_result.to_json(pluginName);

    /* record the FFI call (backend → frontend). */
    if (!pluginName.empty()) {
        const double dur = std::chrono::duration<double, std::milli>(t1 - t0).count();

        auto& recorder = mep::ffi_recorder::instance();
        std::string args_json;
        std::string result_dump;
        if (recorder.has_listener_for(pluginName)) {
            args_json = call["data"].dump();
            result_dump = result_json.dump();
        }
        recorder.record({ pluginName, methodName, "be_to_fe", std::move(args_json), std::move(result_dump), dur, std::chrono::system_clock::now(),
                          call["data"].value("caller", std::string{}) });
    }

    return result_json;
}

/**
 * Handles incoming WebSocket messages and dispatches them to the appropriate handler function.
 *
 * @param {socketServer*} serv - A pointer to the WebSocket server instance.
 * @param {websocketpp::connection_hdl} hdl - The connection handle.
 * @param {socketServer::message_ptr} msg - The WebSocket message received.
 *
 * This function checks the message's `id` field and invokes the appropriate server method handler,
 * such as `CallServerMethod` or `OnFrontEndLoaded`. If any exceptions are caught, they are sent back
 * as error messages.
 */
ordered_json ipc_main::process_message(const json payload)
{
    try {
        const int messageId = payload["id"].get<int>();
        switch (messageId) {
            case ipc_main::ipc_method::CALL_SERVER_METHOD:
                return this->call_server_method(payload);
            case ipc_main::ipc_method::FRONT_END_LOADED:
                return this->on_front_end_loaded(payload);
            case ipc_main::ipc_method::CALL_FRONTEND_METHOD:
                return this->call_frontend_method(payload);
            case ipc_main::ipc_method::PLUGIN_CONFIG:
                return this->plugin_config_method(payload);
            default:
                return nlohmann::ordered_json{};
        }
    } catch (const nlohmann::detail::exception& ex) {
        return {
            { "error", std::format("JSON parsing error: {}", ex.what()) },
            { "type", ipc_main::ipc_error::INTERNAL_ERROR }
        };
    } catch (const std::exception& ex) {
        return {
            { "error", std::format("An error occurred while processing the message: {}", ex.what()) },
            { "type", ipc_main::ipc_error::INTERNAL_ERROR }
        };
    }
}
