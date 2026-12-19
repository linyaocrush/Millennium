#pragma once

#include <string>

struct cpp_test_logger
{
    template <typename... Args> void log(const std::string&, Args&&...)
    {
    }
    template <typename... Args> void warn(const std::string&, Args&&...)
    {
    }
    template <typename... Args> void error(const std::string&, Args&&...)
    {
    }
    template <typename... Args> void private_error_do_not_use(const std::string&, const char*, int, const char*, Args&&...)
    {
    }
};

inline cpp_test_logger logger;
#define LOG_ERROR(...) logger.log(__VA_ARGS__)
