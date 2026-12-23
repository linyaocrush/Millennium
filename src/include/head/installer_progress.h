#pragma once

#include <functional>
#include <string>

namespace head
{
using installer_progress = std::function<void(const std::string& status, double progress, bool complete)>;
}
