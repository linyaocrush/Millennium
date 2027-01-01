#pragma once
#include <cstddef>
#include <functional>
#include <memory>

class thread_pool
{
  public:
    thread_pool(size_t numThreads = 4);
    ~thread_pool();
    void enqueue(std::function<void()> f);
    void shutdown();

  private:
    struct impl;
    std::unique_ptr<impl> m_impl;
};
