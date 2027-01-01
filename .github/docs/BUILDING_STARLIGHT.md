# 从源码构建

以下构建命令从仓库根目录开始执行。

## Linux

### 前置要求

**Arch Linux**（其他发行版需要对应的软件包）：

[`rust`](https://repology.org/project/rust/versions)

### 构建

```bash
$ cd starlight

# 二进制文件位于 target/release/starlight
$ cargo build --release

# 构建调试版本
$ cargo build 
```

## Windows

### 前置要求

- [Rust](https://rust-lang.org/)

### 构建

```powershell
cd starlight

# 二进制文件位于 target/release/starlight.exe
cargo build --release

# 构建调试版本
cargo build
```

# 使用 starlight

使用本地编译的 starlight 来编译插件：

```bash
$ cd ./plugin

# 使用本地编译的 starlight 编译插件
$ cargo run --manifest-path /path/to/starlight/Cargo.toml
```
