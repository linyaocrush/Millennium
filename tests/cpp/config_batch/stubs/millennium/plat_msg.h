#pragma once
#include <string>
namespace platform::messagebox
{
enum level
{
    error,
    warn,
    info,
    question
};
inline int show(const std::string&, const std::string&, level)
{
    return 0;
}
} // namespace platform::messagebox
