#pragma once

#include <filesystem>

#define CONSTRUCTOR __attribute__((constructor))
#define DESTRUCTOR __attribute__((destructor))

namespace platform
{
inline std::filesystem::path get_steam_path()
{
    return {};
}
} // namespace platform

namespace platform::environment
{
inline void setup()
{
}
} // namespace platform::environment
