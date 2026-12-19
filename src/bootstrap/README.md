> [!WARNING]  
> 请注意，此目录中的所有子文件夹都是与 Millennium “分离”的项目，它们不会编译到同一个二进制文件中。
> 它们是将 Millennium 引导至 Steam 所需的垫片（shim）。
>
- Windows -> wsock32.dll
- Linux（32 位客户端，`ubuntu12_32/steam`）-> `libXtst.so.6` 代理钩子（`libmillennium_bootstrap_x86.so`，由可选的 `-x86` 预设构建）
- Linux（SteamRT3 64 位客户端，`steamrt64/steam`）-> `libXtst.so.6` 代理钩子（`libmillennium_bootstrap_x64.so`，由默认的 Linux 预设构建）
- macOS（安装，默认）-> `Steam Millennium.app` 包装器 + 由 `scripts/install_macos.sh` 安装的运行时负载
> -   macOS（旧版安装）-> 通过 `scripts/install_macos.sh --tier0-legacy` 的 `libtier0_s.dylib` 重导出代理
> -   macOS（调试）-> `steam_osx` 包装器 + 引导 dylib 预加载 + 通过 `execve` 重新注入 Steam 主进程 + 子进程钩子（在 Steam Helper 中加载 `hhx64`）

## Linux 运行时依赖

同时支持 x86 客户端和 SteamRT3。64 位 SteamRT3 树是默认的 Linux 构建；32 位客户端树需要通过 `-x86` 预设启用。为两种客户端打包时请同时构建两者；x64 树也可以独立构建。

非 Nix 的 64 位负载和辅助程序使用 `DT_RPATH` 来查找 SteamRT3 内部暴露在 `/run/host` 下的宿主机库。这包括旧版构建生成的 64 位辅助程序。默认目录为 `/run/host/usr/lib64`、`/run/host/usr/lib` 和 `/run/host/usr/lib/x86_64-linux-gnu`。对于其他布局，可以覆盖 CMake 列表 `MILLENNIUM_LINUX_HOST_LIBRARY_PATHS`，或将其设置为空字符串以禁用这些路径。构建和安装 RPATH 都会设置，因为包配方也会直接从构建树复制产物。Nix 构建则保留其 store 路径配置。

代理使用 `dlopen` 加载 Millennium，因此它们加载的库不得使用 `-Wl,-z,nodlopen` 进行链接。
