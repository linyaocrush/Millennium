# 从源码构建

## Linux

### 前置要求

**Arch Linux**（其他发行版需要对应的软件包）：

[`rust`](https://repology.org/project/rust/versions)
[`cmake`](https://repology.org/project/cmake/versions)
[`ninja`](https://repology.org/project/ninja/versions)
[`bun`](https://repology.org/project/bun/versions)
[`libx11`](https://repology.org/project/libx11/versions)
[`libxtst`](https://repology.org/project/libxtst/versions)

32 位客户端树还需要以下 multilib 软件包：
`lib32-gcc-libs`
`lib32-openssl`
`lib32-libidn2`
`lib32-xz`
`lib32-zstd`
`lib32-brotli`
`lib32-libnghttp2`
`lib32-libpsl`

### 构建

Linux 预设默认面向 64 位 SteamRT3 Steam 客户端：

```bash
$ cmake --preset linux-debug
# 我们还提供 `linux-release`，运行
# cmake --list-presets 可列出所有预设

# 您还可以提供 -j$(nproc) 以进行多线程构建。
$ cmake --build build
```

`linux-release`、`linux-debug` 和 `linux-arch-pkgbuild` 会在 `build/` 中构建 64 位树。`-x64` 预设（`linux-release-x64`、`linux-debug-x64`、`linux-arch-pkgbuild-x64`）仍作为别名保留，用于在 `build64/` 和 `build64-debug/` 中构建同一棵树。

对于旧版 32 位客户端，请使用 `-x86` 预设，它们会使用 `-m32` 配置一个单独的目录：

```bash
$ cmake --preset linux-release-x86
$ cmake --build build32
```

为两种客户端打包使用 `linux-arch-pkgbuild`（64 位，`build/`）和 `linux-arch-pkgbuild-x86`（32 位，`build32/`）。`linux-debug-x86` 会构建到 `build32-debug/` 中。

> 在 64 位默认设置之前配置的构建目录会保留其缓存的 32 位标志；在其之上配置 64 位构建会因指针大小错误而中止。更新后请删除旧的构建目录并重新配置。

### 开发环境设置

构建完成后，运行设置脚本将构建输出符号链接到 Steam 的运行时目录中。
这只需运行**一次** — 符号链接指向构建树，因此重新构建会自动采用更改，无需重新运行脚本。重新构建后只需重启 Steam 即可。
该脚本会遵循给定构建目录的架构：64 位构建链接 `steamrt64/libXtst.so.6`，32 位构建链接 `ubuntu12_32/` 和 `ubuntu12_64/`。

```bash
# 将 Millennium 插入到您的 Steam 安装中
$ ./scripts/linux/setup_devenv.sh

# 移除 Millennium 并将 Steam 恢复到原始状态
$ ./scripts/linux/destroy_devenv.sh
```

开发时请使用调试预设 — 它们会嵌入构建树路径，因此代理无需安装即可加载新构建的库。`./scripts/linux/setup_devenv.sh build32` 可设置 32 位构建树。

## Windows

### 前置要求

- [Visual Studio Build Tools](https://aka.ms/vs/17/release/vs_buildtools.exe)（包含“使用 C++ 的桌面开发”工作负载 — 已包含 CMake 和 Ninja，请将其添加到 PATH）
- [Bun](https://bun.sh/)
- [Rust](https://rust-lang.org/)

### 构建

打开 **Developer PowerShell for VS**，然后：

```bash
# 默认输出到 build-debug/，并构建到 Steam 目录中
cmake --preset windows-debug
cmake --build build-debug

# Release 构建输出到 build-release/，默认不写入 Steam 目录
# cmake --preset windows-release
# cmake --build build-release

# 您还可以提供 -j<SOME_VALUE> 以进行多线程构建。
# 运行 cmake --list-presets 可列出所有预设。
# 如需启用编译缓存，可追加 -DMILLENNIUM_COMPILER_LAUNCHER=sccache 或 ccache。
```

在 Windows 上，CMake 会自动从注册表检测您的 Steam 安装。使用 `windows-debug` 时默认开启 `MILLENNIUM_BUILD_TO_STEAM_PATH`，会将二进制文件直接输出到 Steam 目录中；可将 `-DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF` 传给 `cmake --preset` 命令以避免写入 Steam。无需额外设置 — 只需在构建后重启 Steam 即可。

如已安装 `sccache` 或 `ccache`，可在配置时传入 `-DMILLENNIUM_COMPILER_LAUNCHER=sccache`（或 `ccache`）以加速增量编译；该功能默认关闭。

## 各配置的生成物

CMake 将 TypeScript 的维护输入复制到各自构建目录，Bun 安装、TTC、SDK、前端与资源生成都在该配置内完成。LuaJIT 的配置兼容补丁只写私有副本。常规构建不会改写源码目录中的生成文件或 vendored CMake 文件。

| 内容 | 路径（相对于所选构建目录） |
| --- | --- |
| virtfs 头文件 | `src/include/millennium/virtfs.h` |
| Windows Release / RelWithDebInfo 资源脚本 | `src/resources.rc` |
| Bun workspace、SDK/chunks、TTC、前端输出 | `src/typescript/` |
| locale 输入副本 | `src/locales/` |
| TypeScript 构建 stamps | `src/ts_stamps/` |
| LuaJIT 私有源码与配置补丁 | `src/dependencies/luajit-src/` |

Debug 从自己的构建目录读取 JS 资源，class map 仍读取维护源码；Release / RelWithDebInfo 将资源嵌入二进制。以前遗留在源码目录的 `virtfs.h`、`scripts/resources.rc` 或 TS 输出不会遮蔽当前配置。修改、增加或删除维护输入后，正常增量构建会同步对应副本并重新生成受影响的包。不要手工修改副本；应修改原始源码，再运行构建。

Windows 的 `build-debug/` 与 `build-release/` 可以并行构建。请先分别配置并明确关闭向 Steam 安装目录输出，再在两个终端运行；并行编译时按机器内存分配总并发量：

```powershell
cmake --preset windows-debug -DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF
cmake --preset windows-release -DMILLENNIUM_BUILD_TO_STEAM_PATH=OFF
# 终端一
cmake --build build-debug --parallel 4
# 终端二
cmake --build build-release --parallel 4
```

同一目录仍只能由一种配置拥有；例如默认 Linux Debug / Release 都使用 `build/`，需要并存时应通过 `-B` 选择不同目录。这里只保证不同构建目录的生成物隔离。

只重建前端资源可以运行 `cmake --build <build-dir> --target virtfs_header`；通常无需手动调用生成器。确需直接运行时，必须同时提供输出目录与对应 TS 输入目录（Windows 参数建议使用正斜杠）：

```powershell
cmake -DMILLENNIUM_BASE=<repo> -DMILLENNIUM_GENERATED_DIR=<build-dir>/src -DMILLENNIUM_TS_ROOT=<build-dir>/src/typescript -DCMAKE_BUILD_TYPE=Debug -P scripts/cmake/generate_virtfs.cmake
```

FFI CTest 自动使用同配置的私有 workspace。对该副本手动检查前端类型可运行 `bun run --cwd <build-dir>/src/typescript/frontend typecheck`。Nix 保留外部预构建的 TypeScript 输入，生成头文件仍写入 Nix 的构建目录。
