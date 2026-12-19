## [2.29.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.29.0...v2.29.1) (2025-09-01)

### 问题修复

-   正确发布 Millennium 的已签名产物 🤦 ([2a67879](https://github.com/SteamClientHomebrew/Millennium/commit/2a67879d241e22ae9f50f6fced116207bfd99e47))

# [2.29.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.28.0...v2.29.0) (2025-09-01)

### 问题修复

-   改进 Millennium 更新器的错误处理 ([4a15f8c](https://github.com/SteamClientHomebrew/Millennium/commit/4a15f8c6ebc64158faa0d3ea69b3dedfd156db79))
-   修复主题安装页面卡死的问题。关闭 [#415](https://github.com/SteamClientHomebrew/Millennium/issues/415) ([35f2397](https://github.com/SteamClientHomebrew/Millennium/commit/35f239795fd0d7c30628b4dcd6b54d11e38353b1))
-   **Linux：** 修复更新器模块，使其正确显示如何更新 Millennium ([c5a03ef](https://github.com/SteamClientHomebrew/Millennium/commit/c5a03ef6015d3a6083f9edfcf565ac1120072a4f))
-   **nix：** 将 pnpm 的 fetcherVersion 设置为受支持的值 ([62128bc](https://github.com/SteamClientHomebrew/Millennium/commit/62128bc7cc7cbd3689640da18093ebca6540ec1c))
-   插件更新器改为合并而非替换 ([1695b7a](https://github.com/SteamClientHomebrew/Millennium/commit/1695b7a63134d7de2b547759f9a14d874bc5ba3d))
-   正确增加主题和插件的下载计数 ([c341d44](https://github.com/SteamClientHomebrew/Millennium/commit/c341d44c5d3ce7ec5c6708c6dc205dd3fc101b16))

### 新特性

-   添加 SignPath 测试签名 ([d580d61](https://github.com/SteamClientHomebrew/Millennium/commit/d580d618954229d61b66fabb390b8f30ec4eaadb))

# [2.28.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.27.1...v2.28.0) (2025-07-29)

### 新特性

-   在另行通知之前移除 Millennium 快速访问。 ([ac542d7](https://github.com/SteamClientHomebrew/Millennium/commit/ac542d76aca866999217ed9c1a2499de86cbcecd))

## [2.27.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.27.0...v2.27.1) (2025-07-28)

### 问题修复

-   修复“更新”选项卡中 Millennium 更新器无法正常工作的问题 ([f008f99](https://github.com/SteamClientHomebrew/Millennium/commit/f008f9983c95a639dcbd88f5ea9b10b81cd98566))
-   可能修复部分用户 Millennium 卡在“Plugin 'core' finished delegating callback function...”的问题 ([82f5ad7](https://github.com/SteamClientHomebrew/Millennium/commit/82f5ad71b38a3b04ff5293338edd62db71c47533))

# [2.27.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.1...v2.27.0) (2025-07-28)

### 新特性

-   通过移除静态依赖导出来减小二进制文件体积 ([3b47fdc](https://github.com/SteamClientHomebrew/Millennium/commit/3b47fdcb55eb8d8e906b59ce073565f2072387aa))

## [2.26.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0...v2.26.1) (2025-07-28)

### 问题修复

-   延迟加载 Python 运行时库 ([a779d65](https://github.com/SteamClientHomebrew/Millennium/commit/a779d653802b7b7cf0f71a9deefd7ecfb2b55b7f))
-   从发布构建中移除 PE 函数导出器 ([805bd11](https://github.com/SteamClientHomebrew/Millennium/commit/805bd110e7f4f465331e8a99ba4a40f46558fd2b))
-   回退 Python 版本更新 ([d1d3bda](https://github.com/SteamClientHomebrew/Millennium/commit/d1d3bda740e57167f17d8c7bdba6770ef11bbae2))

# [2.26.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.25.1...v2.26.0) (2025-07-27)

### 问题修复

-   开发构建中意外将客户端链接到 webkit ([844fd0b](https://github.com/SteamClientHomebrew/Millennium/commit/844fd0ba4aff617ab2865054403e61f2a101d052))
-   安装/卸载 AUR 软件包时添加和移除远程调试标志 ([40e7787](https://github.com/SteamClientHomebrew/Millennium/commit/40e77877ba4fe879d9bb5e4fa12bdd6489d341d7))
-   将 pnpm 添加到 PKGBUILD。 ([a74fc44](https://github.com/SteamClientHomebrew/Millennium/commit/a74fc440da4a81802b81f0d0b72f4d48363c1026))
-   允许 ftp 文件协议中的查询参数 ([f0e5ee8](https://github.com/SteamClientHomebrew/Millennium/commit/f0e5ee81187617773251a55c4b8b4954d648d9e2))
-   assets 依赖哈希 ([b6066eb](https://github.com/SteamClientHomebrew/Millennium/commit/b6066eb326e9c00b2047cc03e611457642c4e183))
-   **AUR：** 升级或安装时移除旧版补丁。 ([1385399](https://github.com/SteamClientHomebrew/Millennium/commit/1385399f963feb3f48f996ed80d927dc077923a1))
-   **AUR：** 从 pkgver 中移除 v 后缀以符合 vercmp ([b96aa36](https://github.com/SteamClientHomebrew/Millennium/commit/b96aa36ad18f187aefc8ede48740632a77d4814b))
-   自动升级旧设置数据。关闭 [#398](https://github.com/SteamClientHomebrew/Millennium/issues/398) ([89494de](https://github.com/SteamClientHomebrew/Millennium/commit/89494de6490d7a154f48a58c7ad3227f30a7c26e))
-   **构建：** 为 setTimeout 使用 ESM window 类型，而非隐式全局用法。 ([1fe9946](https://github.com/SteamClientHomebrew/Millennium/commit/1fe994698303d9c14ed592d35aeb82050968af3d))
-   **CI：** 使用 pnpm 替代 npm，并正确缓存 vcpkg ([d58e2a8](https://github.com/SteamClientHomebrew/Millennium/commit/d58e2a859fd2739bf0787824a28b30e9e77a341c))
-   **依赖：** 在 pkgbuild 的依赖中添加 pnpm ([5a081f7](https://github.com/SteamClientHomebrew/Millennium/commit/5a081f77c1fc27ee16e477eb30741bc43fd04bb1))
-   **dev-tools：** 确保端口不被截断，并改用 127.0.0.1 而非解析 localhost。 ([c69bcf4](https://github.com/SteamClientHomebrew/Millennium/commit/c69bcf42f80669f4ffffabefe088e6e81362a91e))
-   **FFI 数组处理：** 处理分配失败和递归调用失败 ([2bba7ef](https://github.com/SteamClientHomebrew/Millennium/commit/2bba7efe6e79d57fb5fd46108328e94deadf8989))
-   修复 AUR 软件包构建 ([e6156d5](https://github.com/SteamClientHomebrew/Millennium/commit/e6156d5e8e274d4491c524f37d500bc126b5d7e3))
-   修复 Windows 上的构建结构 ([88236a8](https://github.com/SteamClientHomebrew/Millennium/commit/88236a861cf319c4ca43783e546154143d59d830))
-   修复 CI ([997747d](https://github.com/SteamClientHomebrew/Millennium/commit/997747dabdca59c87268b56356f1540651ecb275))
-   修复 CI ([0465205](https://github.com/SteamClientHomebrew/Millennium/commit/0465205991313d833ef9321fcb0c0e136d05a26d))
-   修复 CI ([6704435](https://github.com/SteamClientHomebrew/Millennium/commit/6704435d1a000ec84e53ea0892b91031060caa05))
-   修复 CI 未正确构建 Millennium API 的问题 ([9564eb2](https://github.com/SteamClientHomebrew/Millennium/commit/9564eb2d075f950b939442624441d24a8a62e95a))
-   修复颜色选择器输出十六进制而非正确格式的问题 ([99f705a](https://github.com/SteamClientHomebrew/Millennium/commit/99f705af6c106dbe10629f5dcdec4841ed01126b))
-   修复 Steam Beta 上 ConfirmModal 未定义的问题。 ([c84577a](https://github.com/SteamClientHomebrew/Millennium/commit/c84577a8764b02ad352f49d1eeb0f17b4e747750))
-   修复从后端调用 JS 方法时的编码问题。 ([d03134c](https://github.com/SteamClientHomebrew/Millennium/commit/d03134ce679dfc7dfe4e5c77a3e4462e577011b0))
-   修复 FFI 调用失败时有时不记录 Python 错误的问题 ([a28075a](https://github.com/SteamClientHomebrew/Millennium/commit/a28075abd612741c93c1185d249250558bec96e9))
-   修复 FFI InvokePythonFunction 无法处理数组的问题 ([591bd10](https://github.com/SteamClientHomebrew/Millennium/commit/591bd10ddfc5f10a61f3e6e0add22c57ee7dee7e))
-   修复 FFI 在无后端的插件上传播后端调用的问题。 ([cbb873d](https://github.com/SteamClientHomebrew/Millennium/commit/cbb873dd06d3afddf4dee7b283a8a2262915e101))
-   修复 FFI 对返回 true 的函数返回 false 的问题。 ([90d879a](https://github.com/SteamClientHomebrew/Millennium/commit/90d879ad4290507b0045b99337f8210aeaea0ad8))
-   修复用户名为“user”时安装脚本失败的问题。关闭 [#343](https://github.com/SteamClientHomebrew/Millennium/issues/343) ([e3c04c6](https://github.com/SteamClientHomebrew/Millennium/commit/e3c04c67422d1fe4c4b016736320f0bbed869b43))
-   修复将配置保存到文件时的锁问题 ([ee4080a](https://github.com/SteamClientHomebrew/Millennium/commit/ee4080a8b8959645bc175b500ad0fa320ed0e541))
-   修复 macOS 构建。注意：并未积极开发任何 macOS 发布版本。这只是一个构建修复，仅此而已。 ([560245f](https://github.com/SteamClientHomebrew/Millennium/commit/560245fd3b6192bb69b827304f14012a77dd2713))
-   修复 Millennium 查找错误的 API 模块的问题。 ([906e6a4](https://github.com/SteamClientHomebrew/Millennium/commit/906e6a456f951e992a7bfbc2a505c6e84adfaa1f))
-   修复实际没有可用更新时 Millennium 显示更新的问题 ([ee26150](https://github.com/SteamClientHomebrew/Millennium/commit/ee2615032b3c0b2b1c093cc60368c9b83f02644c))
-   修复 OpenSSL 问题 ([78f8fa4](https://github.com/SteamClientHomebrew/Millennium/commit/78f8fa4276bd897bff5c838858e8ca1f3a74e0cb))
-   修复 Linux 上的插件下载器 ([f1c8f51](https://github.com/SteamClientHomebrew/Millennium/commit/f1c8f5194bbbdd75b3531999b9ee8c32ba2dd90f))
-   修复插件安装器弹出主窗口的问题。 ([3058d43](https://github.com/SteamClientHomebrew/Millennium/commit/3058d43b69775b85c8cf4fa6d87147cc674b8b6f))
-   修复插件更新器有时解压到错误路径、在插件运行时更新以及后端内存管理问题。， ([7c47e88](https://github.com/SteamClientHomebrew/Millennium/commit/7c47e887a948c2f83d51ba5108814f35e0ff62d0))
-   修复插件安装到错误文件夹的问题 ([20a9ad7](https://github.com/SteamClientHomebrew/Millennium/commit/20a9ad7c76a6211613dcf4a341e02ac328418da1))
-   修复路径中包含空格时 Python venv 无法生成的问题 ([0da9b1d](https://github.com/SteamClientHomebrew/Millennium/commit/0da9b1d7798d7270675c7f6328d0269e62c7cfaa))
-   修复没有可配置插件时快速访问菜单为空的问题。 ([c37b200](https://github.com/SteamClientHomebrew/Millennium/commit/c37b20048ceb6f45c54ae3d2727d1046dcf4bc2b))
-   修复并发后端调用导致 Python 解释器崩溃的问题。 ([1272230](https://github.com/SteamClientHomebrew/Millennium/commit/12722306c3112fdd73d3928b9e1d7d1ca52647e6))
-   修复卸载主题时某些浏览器 CSS 和 JS 未正确移除的问题。关闭 [#356](https://github.com/SteamClientHomebrew/Millennium/issues/356) ([677e6cc](https://github.com/SteamClientHomebrew/Millennium/commit/677e6ccc9126ccd2227cef90a182556716409c6e))
-   修复传递给 Python 的 JSON 整数被截断的问题 ([79315b1](https://github.com/SteamClientHomebrew/Millennium/commit/79315b16af02c55c6afdbe90978a0a0de23ec90d))
-   修复不安全的 setenv 调用警告。 ([2ca55b8](https://github.com/SteamClientHomebrew/Millennium/commit/2ca55b88e024a3775e891110056a4ee6bb97fb65))
-   修复移除 webkit 处理器模块时抛出错误的问题 ([779ded3](https://github.com/SteamClientHomebrew/Millennium/commit/779ded3c4385c0c0bfd6e116b8e09257b9b3c76d))
-   修复欢迎模态框不显示的问题。 ([702a53e](https://github.com/SteamClientHomebrew/Millennium/commit/702a53ea13e9cb579d8d614fecc37ebf4edda5ad))
-   修复 Windows 构建无法工作的问题。 ([5b63615](https://github.com/SteamClientHomebrew/Millennium/commit/5b63615e182b55982ed9a53cd6077c0e7edee915))
-   AUR 通用 bug 修复 ([fa1c2c8](https://github.com/SteamClientHomebrew/Millennium/commit/fa1c2c8dbe7616c56caa5a0e4c114b6954943c4f))
-   改进对 PyList_SetItem 调用的处理 ([1d3e786](https://github.com/SteamClientHomebrew/Millennium/commit/1d3e78657717f219f7be4f161d005c5da857f6ae))
-   库路径补丁 ([9fb91d1](https://github.com/SteamClientHomebrew/Millennium/commit/9fb91d122390dd42c9a070f96eef2ea4833865f7))
-   **Linux：** 修复 Millennium 意外对 Steam 的 webhelper 造成 DoS，导致 Steam 崩溃的问题。 ([29c841a](https://github.com/SteamClientHomebrew/Millennium/commit/29c841a735ad11367d37bb0df6a2362d69227e0b))
-   **Linux：** 修复 Millennium 意外加载到 Steam 覆盖层进程，破坏已加载实例的问题。 ([26aeaa1](https://github.com/SteamClientHomebrew/Millennium/commit/26aeaa18e18015c3f4837e91b6d932ca5a2f38e2))
-   让 AUR 软件包使用 git 标签 ([a770e90](https://github.com/SteamClientHomebrew/Millennium/commit/a770e90b43fdba7e0cabb87a62d7609e095c71ac))
-   仅当系统强调色不是原始强调色时才显示“重置”。 ([4266b17](https://github.com/SteamClientHomebrew/Millennium/commit/4266b1746a21391ffc984af7c087668893e99c21))
-   重新创建 nix 构建补丁 ([9ed674d](https://github.com/SteamClientHomebrew/Millennium/commit/9ed674d928d575d58f01057dd353a8bfce113ce0))
-   移除 stdout 补丁，因为它导致太多问题 ([75e5d08](https://github.com/SteamClientHomebrew/Millennium/commit/75e5d0838b128e819be02edcc60cee2a3d48f9d4))
-   从 CI 中移除 vcpkg 缓存 ([dd3d74d](https://github.com/SteamClientHomebrew/Millennium/commit/dd3d74d9eac5a29cad773d2eeb5bc46de7b2dfd1))
-   **安全：** 阻止 FFI 直接执行原始 Python 代码。 ([d338e25](https://github.com/SteamClientHomebrew/Millennium/commit/d338e2529d4a6235e0e11ba31555cfa8b2b63cf0))
-   显示没有可配置插件，而不是渲染空的快速访问菜单。 ([5a4236e](https://github.com/SteamClientHomebrew/Millennium/commit/5a4236e61ddd271f785bd6f3d7eb909bc38ccfb1))
-   start-script 补丁 ([afb98ae](https://github.com/SteamClientHomebrew/Millennium/commit/afb98aef9f4e8efb0be5c677932743e03a16c46f))
-   更新 PKGBUILD 以反映新的 Millennium 引导程序 ([558526f](https://github.com/SteamClientHomebrew/Millennium/commit/558526f163f4aca937b3c9e22c2191f8b2fa99b2))
-   更新 pnpmDeps 哈希 ([3b751e2](https://github.com/SteamClientHomebrew/Millennium/commit/3b751e2cebefb0405d2f716e7b125f9c0f2e0587))

### 新特性

-   改进插件加载/安装依赖失败时的错误日志记录 ([9830da0](https://github.com/SteamClientHomebrew/Millennium/commit/9830da04ae28ebf02755533795d9702b287cb4e0))
-   添加 `constSysfsExpr`，一种在编译时将资源嵌入插件包的方式。 ([4a8d1d0](https://github.com/SteamClientHomebrew/Millennium/commit/4a8d1d0bd43e44abdb309d4f125b8e019e62b867))
-   为 IPC 添加身份验证，并阻止外部应用连接到它。 ([2f58684](https://github.com/SteamClientHomebrew/Millennium/commit/2f586844921df29155a6b5f9692e3e06d02e1b84))
-   添加 dll 代理，无需自定义启动脚本即可将 Millennium 直接加载到 Steam 中。 ([e77cca0](https://github.com/SteamClientHomebrew/Millennium/commit/e77cca0b0083dad63f991ebecadc46ed45b01c20))
-   添加插件设置 [#183](https://github.com/SteamClientHomebrew/Millennium/issues/183) ([643c1a0](https://github.com/SteamClientHomebrew/Millennium/commit/643c1a0c695b89a65f4e637c1f5229135b42915f))
-   添加插件更新器。 ([5c28c7e](https://github.com/SteamClientHomebrew/Millennium/commit/5c28c7ef96e576ace25a6be111535c6fa0768cdf))
-   为 Millennium 添加快速访问菜单 ([b22f3c7](https://github.com/SteamClientHomebrew/Millennium/commit/b22f3c7b6782a24a31ac5fe10b354f94544b233c))
-   为文件代理添加更多受支持的文件类型 ([15cf14a](https://github.com/SteamClientHomebrew/Millennium/commit/15cf14a4b05b2b5d14da0438d3ca78f10c20a886))
-   assets nix 软件包 ([cc668d3](https://github.com/SteamClientHomebrew/Millennium/commit/cc668d3f86a8c39afc9ee997cdf851b7b14ca887))
-   更好的错误日志记录，包含 GitHub 源文件 URL ([e6eca68](https://github.com/SteamClientHomebrew/Millennium/commit/e6eca688bbc1c174996169b18c4d352aebd95b3f))
-   更好的插件面包屑导航。现在您可以在 CSS 中使用 `html[data-millennium-plugin~="plugin-name"]` 检查哪些插件已启用 ([03bc509](https://github.com/SteamClientHomebrew/Millennium/commit/03bc5093ff02c053673df8f61f99f676463a711c))
-   使用 cmake 配置替代补丁 ([89ba4b0](https://github.com/SteamClientHomebrew/Millennium/commit/89ba4b0c14aa0766f8bec5a51cadf544228d8c17))
-   完全虚拟化 FTP 和 IPC，使其在 Steam 外部无法访问。 ([a5ede25](https://github.com/SteamClientHomebrew/Millennium/commit/a5ede254cd524ece3474604ae1bb6e943dda54a3))
-   CTRL+2 打开 Millennium 快速访问 ([0b06a10](https://github.com/SteamClientHomebrew/Millennium/commit/0b06a1001c905e921cbd4a0385de6b5db24ac286))
-   **开发：** 能够使用 CUSTOM_LD_PRELOAD 运行 start.sh/steam 来加载自定义 Millennium 构建。 ([e90c4a3](https://github.com/SteamClientHomebrew/Millennium/commit/e90c4a31daa8d2054d332f822d3f25a5faaecc35))
-   nix 构建时禁用 CLI ([a3c68e3](https://github.com/SteamClientHomebrew/Millennium/commit/a3c68e3ae70302d6129bc571860c46efb67f63d7))
-   flake init ([0cf03d3](https://github.com/SteamClientHomebrew/Millennium/commit/0cf03d339893e02e495335ddc3859a746ccef704))
-   flake 软件包 ([23b959a](https://github.com/SteamClientHomebrew/Millennium/commit/23b959a8177163aff940bb2eb59555453da4c1b1))
-   不可变 Python 环境 ([49f793f](https://github.com/SteamClientHomebrew/Millennium/commit/49f793f9f7338082ab77c5ce91cb88c75690c83c))
-   nix 构建时链接 openssl ([13b541b](https://github.com/SteamClientHomebrew/Millennium/commit/13b541bfb7a3e4a62c9f581d0978fcc16c281c44))
-   MacOS 支持。目前尚无官方构建，也不会提供构建帮助或故障排除。 ([3942bc4](https://github.com/SteamClientHomebrew/Millennium/commit/3942bc46219e97b35b98443fc02f54bf9d014a26))
-   主 nix 软件包 ([9d8bb55](https://github.com/SteamClientHomebrew/Millennium/commit/9d8bb55aff6ab242464becc1f3d9518a2baf4ba5))
-   millennium coreutils Python 软件包 ([78a2b71](https://github.com/SteamClientHomebrew/Millennium/commit/78a2b713413ebede2d058dfec931454151282de2))
-   millennium Python 软件包 ([76cffdd](https://github.com/SteamClientHomebrew/Millennium/commit/76cffdd6ae2cc014be4795c2e395fe96f71fff4e))
-   nix 构建补丁 ([8553854](https://github.com/SteamClientHomebrew/Millennium/commit/85538548df36adde71b4facb1dbf6c8d110f1462))
-   在 env.cc 中直接使用 nix 路径 ([7a608e2](https://github.com/SteamClientHomebrew/Millennium/commit/7a608e2b46e11ab275657da8c55f901808b0dd0e))
-   nixpkgs overlay ([5a530f0](https://github.com/SteamClientHomebrew/Millennium/commit/5a530f09e6ba199b71e7008555ff9a7c2082d2e0))
-   全面重做瑞典语翻译。 ([013763a](https://github.com/SteamClientHomebrew/Millennium/commit/013763a28aa26d58fda827cfa63772898e796ce2))
-   正确使用 Steam 的内部组件来创建 Millennium 的设置窗口。 ([c2a4285](https://github.com/SteamClientHomebrew/Millennium/commit/c2a4285df72630fb6a41ff645afc4f75c19e297d))
-   shims nix 软件包 ([1527664](https://github.com/SteamClientHomebrew/Millennium/commit/1527664d82b47bb193c85b722ac617e27cfce537))

### 性能改进

-   将 webkit 加载性能提高了约 350ms ([f0100c4](https://github.com/SteamClientHomebrew/Millennium/commit/f0100c4fd0e6dda71d2a65d5f23da5d379756f6e))

# [2.26.0-beta.24](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.23...v2.26.0-beta.24) (2025-07-26)

### 问题修复

-   修复欢迎模态框不显示的问题。 ([702a53e](https://github.com/SteamClientHomebrew/Millennium/commit/702a53ea13e9cb579d8d614fecc37ebf4edda5ad))

### 新特性

-   改进插件加载/安装依赖失败时的错误日志记录 ([9830da0](https://github.com/SteamClientHomebrew/Millennium/commit/9830da04ae28ebf02755533795d9702b287cb4e0))

# [2.26.0-beta.23](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.22...v2.26.0-beta.23) (2025-07-23)

### 问题修复

-   安装/卸载 AUR 软件包时添加和移除远程调试标志 ([40e7787](https://github.com/SteamClientHomebrew/Millennium/commit/40e77877ba4fe879d9bb5e4fa12bdd6489d341d7))

### 新特性

-   更好的插件面包屑导航。现在您可以在 CSS 中使用 `html[data-millennium-plugin~="plugin-name"]` 检查哪些插件已启用 ([03bc509](https://github.com/SteamClientHomebrew/Millennium/commit/03bc5093ff02c053673df8f61f99f676463a711c))

# [2.26.0-beta.22](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.21...v2.26.0-beta.22) (2025-07-23)

### 问题修复

-   允许 ftp 文件协议中的查询参数 ([f0e5ee8](https://github.com/SteamClientHomebrew/Millennium/commit/f0e5ee81187617773251a55c4b8b4954d648d9e2))
-   更新 pnpmDeps 哈希 ([3b751e2](https://github.com/SteamClientHomebrew/Millennium/commit/3b751e2cebefb0405d2f716e7b125f9c0f2e0587))

### 新特性

-   MacOS 支持。目前尚无官方构建，也不会提供构建帮助或故障排除。 ([3942bc4](https://github.com/SteamClientHomebrew/Millennium/commit/3942bc46219e97b35b98443fc02f54bf9d014a26))

# [2.26.0-beta.21](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.20...v2.26.0-beta.21) (2025-07-10)

### 问题修复

-   修复不安全的 setenv 调用警告。 ([2ca55b8](https://github.com/SteamClientHomebrew/Millennium/commit/2ca55b88e024a3775e891110056a4ee6bb97fb65))
-   **Linux：** 修复 Millennium 意外加载到 Steam 覆盖层进程，破坏已加载实例的问题。 ([26aeaa1](https://github.com/SteamClientHomebrew/Millennium/commit/26aeaa18e18015c3f4837e91b6d932ca5a2f38e2))

# [2.26.0-beta.20](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.19...v2.26.0-beta.20) (2025-07-08)

### 问题修复

-   修复 Steam Beta 上 ConfirmModal 未定义的问题。 ([c84577a](https://github.com/SteamClientHomebrew/Millennium/commit/c84577a8764b02ad352f49d1eeb0f17b4e747750))

# [2.26.0-beta.19](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.18...v2.26.0-beta.19) (2025-07-07)

### 问题修复

-   自动升级旧设置数据。关闭 [#398](https://github.com/SteamClientHomebrew/Millennium/issues/398) ([89494de](https://github.com/SteamClientHomebrew/Millennium/commit/89494de6490d7a154f48a58c7ad3227f30a7c26e))
-   **构建：** 为 setTimeout 使用 ESM window 类型，而非隐式全局用法。 ([1fe9946](https://github.com/SteamClientHomebrew/Millennium/commit/1fe994698303d9c14ed592d35aeb82050968af3d))

# [2.26.0-beta.18](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.17...v2.26.0-beta.18) (2025-07-06)

### 问题修复

-   **AUR：** 升级或安装时移除旧版补丁。 ([1385399](https://github.com/SteamClientHomebrew/Millennium/commit/1385399f963feb3f48f996ed80d927dc077923a1))

# [2.26.0-beta.17](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.16...v2.26.0-beta.17) (2025-07-06)

### 问题修复

-   AUR 通用 bug 修复 ([fa1c2c8](https://github.com/SteamClientHomebrew/Millennium/commit/fa1c2c8dbe7616c56caa5a0e4c114b6954943c4f))
-   更新 PKGBUILD 以反映新的 Millennium 引导程序 ([558526f](https://github.com/SteamClientHomebrew/Millennium/commit/558526f163f4aca937b3c9e22c2191f8b2fa99b2))

# [2.26.0-beta.16](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.15...v2.26.0-beta.16) (2025-07-06)

### 新特性

-   添加 dll 代理，无需自定义启动脚本即可将 Millennium 直接加载到 Steam 中。 ([e77cca0](https://github.com/SteamClientHomebrew/Millennium/commit/e77cca0b0083dad63f991ebecadc46ed45b01c20))
-   更好的错误日志记录，包含 GitHub 源文件 URL ([e6eca68](https://github.com/SteamClientHomebrew/Millennium/commit/e6eca688bbc1c174996169b18c4d352aebd95b3f))
-   使用 cmake 配置替代补丁 ([89ba4b0](https://github.com/SteamClientHomebrew/Millennium/commit/89ba4b0c14aa0766f8bec5a51cadf544228d8c17))
-   nix 构建时禁用 CLI ([a3c68e3](https://github.com/SteamClientHomebrew/Millennium/commit/a3c68e3ae70302d6129bc571860c46efb67f63d7))
-   nix 构建时链接 openssl ([13b541b](https://github.com/SteamClientHomebrew/Millennium/commit/13b541bfb7a3e4a62c9f581d0978fcc16c281c44))
-   在 env.cc 中直接使用 nix 路径 ([7a608e2](https://github.com/SteamClientHomebrew/Millennium/commit/7a608e2b46e11ab275657da8c55f901808b0dd0e))

# [2.26.0-beta.15](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.14...v2.26.0-beta.15) (2025-07-04)

### 问题修复

-   将 pnpm 添加到 PKGBUILD。 ([a74fc44](https://github.com/SteamClientHomebrew/Millennium/commit/a74fc440da4a81802b81f0d0b72f4d48363c1026))
-   **AUR：** 从 pkgver 中移除 v 后缀以符合 vercmp ([b96aa36](https://github.com/SteamClientHomebrew/Millennium/commit/b96aa36ad18f187aefc8ede48740632a77d4814b))
-   **dev-tools：** 确保端口不被截断，并改用 127.0.0.1 而非解析 localhost。 ([c69bcf4](https://github.com/SteamClientHomebrew/Millennium/commit/c69bcf42f80669f4ffffabefe088e6e81362a91e))
-   **FFI 数组处理：** 处理分配失败和递归调用失败 ([2bba7ef](https://github.com/SteamClientHomebrew/Millennium/commit/2bba7efe6e79d57fb5fd46108328e94deadf8989))
-   修复 FFI InvokePythonFunction 无法处理数组的问题 ([591bd10](https://github.com/SteamClientHomebrew/Millennium/commit/591bd10ddfc5f10a61f3e6e0add22c57ee7dee7e))
-   修复传递给 Python 的 JSON 整数被截断的问题 ([79315b1](https://github.com/SteamClientHomebrew/Millennium/commit/79315b16af02c55c6afdbe90978a0a0de23ec90d))
-   改进对 PyList_SetItem 调用的处理 ([1d3e786](https://github.com/SteamClientHomebrew/Millennium/commit/1d3e78657717f219f7be4f161d005c5da857f6ae))
-   重新创建 nix 构建补丁 ([9ed674d](https://github.com/SteamClientHomebrew/Millennium/commit/9ed674d928d575d58f01057dd353a8bfce113ce0))

### 新特性

-   **开发：** 能够使用 CUSTOM_LD_PRELOAD 运行 start.sh/steam 来加载自定义 Millennium 构建。 ([e90c4a3](https://github.com/SteamClientHomebrew/Millennium/commit/e90c4a31daa8d2054d332f822d3f25a5faaecc35))

# [2.26.0-beta.14](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.13...v2.26.0-beta.14) (2025-07-01)

### 问题修复

-   **Linux：** 修复 Millennium 意外对 Steam 的 webhelper 造成 DoS，导致 Steam 崩溃的问题。 ([29c841a](https://github.com/SteamClientHomebrew/Millennium/commit/29c841a735ad11367d37bb0df6a2362d69227e0b))

# [2.26.0-beta.13](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.12...v2.26.0-beta.13) (2025-06-29)

### 问题修复

-   修复颜色选择器输出十六进制而非正确格式的问题 ([99f705a](https://github.com/SteamClientHomebrew/Millennium/commit/99f705af6c106dbe10629f5dcdec4841ed01126b))
-   修复 FFI 调用失败时有时不记录 Python 错误的问题 ([a28075a](https://github.com/SteamClientHomebrew/Millennium/commit/a28075abd612741c93c1185d249250558bec96e9))
-   修复将配置保存到文件时的锁问题 ([ee4080a](https://github.com/SteamClientHomebrew/Millennium/commit/ee4080a8b8959645bc175b500ad0fa320ed0e541))
-   修复移除 webkit 处理器模块时抛出错误的问题 ([779ded3](https://github.com/SteamClientHomebrew/Millennium/commit/779ded3c4385c0c0bfd6e116b8e09257b9b3c76d))
-   让 AUR 软件包使用 git 标签 ([a770e90](https://github.com/SteamClientHomebrew/Millennium/commit/a770e90b43fdba7e0cabb87a62d7609e095c71ac))

### 新特性

-   为文件代理添加更多受支持的文件类型 ([15cf14a](https://github.com/SteamClientHomebrew/Millennium/commit/15cf14a4b05b2b5d14da0438d3ca78f10c20a886))

# [2.26.0-beta.12](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.11...v2.26.0-beta.12) (2025-06-29)

### 问题修复

-   开发构建中意外将客户端链接到 webkit ([844fd0b](https://github.com/SteamClientHomebrew/Millennium/commit/844fd0ba4aff617ab2865054403e61f2a101d052))
-   assets 依赖哈希 ([b6066eb](https://github.com/SteamClientHomebrew/Millennium/commit/b6066eb326e9c00b2047cc03e611457642c4e183))
-   **依赖：** 在 pkgbuild 的依赖中添加 pnpm ([5a081f7](https://github.com/SteamClientHomebrew/Millennium/commit/5a081f77c1fc27ee16e477eb30741bc43fd04bb1))
-   修复 AUR 软件包构建 ([e6156d5](https://github.com/SteamClientHomebrew/Millennium/commit/e6156d5e8e274d4491c524f37d500bc126b5d7e3))
-   修复 FFI 对返回 true 的函数返回 false 的问题。 ([90d879a](https://github.com/SteamClientHomebrew/Millennium/commit/90d879ad4290507b0045b99337f8210aeaea0ad8))
-   修复 macOS 构建。注意：并未积极开发任何 macOS 发布版本。这只是一个构建修复，仅此而已。 ([560245f](https://github.com/SteamClientHomebrew/Millennium/commit/560245fd3b6192bb69b827304f14012a77dd2713))
-   修复路径中包含空格时 Python venv 无法生成的问题 ([0da9b1d](https://github.com/SteamClientHomebrew/Millennium/commit/0da9b1d7798d7270675c7f6328d0269e62c7cfaa))
-   修复卸载主题时某些浏览器 CSS 和 JS 未正确移除的问题。关闭 [#356](https://github.com/SteamClientHomebrew/Millennium/issues/356) ([677e6cc](https://github.com/SteamClientHomebrew/Millennium/commit/677e6ccc9126ccd2227cef90a182556716409c6e))
-   库路径补丁 ([9fb91d1](https://github.com/SteamClientHomebrew/Millennium/commit/9fb91d122390dd42c9a070f96eef2ea4833865f7))
-   start-script 补丁 ([afb98ae](https://github.com/SteamClientHomebrew/Millennium/commit/afb98aef9f4e8efb0be5c677932743e03a16c46f))

### 新特性

-   assets nix 软件包 ([cc668d3](https://github.com/SteamClientHomebrew/Millennium/commit/cc668d3f86a8c39afc9ee997cdf851b7b14ca887))
-   flake init ([0cf03d3](https://github.com/SteamClientHomebrew/Millennium/commit/0cf03d339893e02e495335ddc3859a746ccef704))
-   flake 软件包 ([23b959a](https://github.com/SteamClientHomebrew/Millennium/commit/23b959a8177163aff940bb2eb59555453da4c1b1))
-   不可变 Python 环境 ([49f793f](https://github.com/SteamClientHomebrew/Millennium/commit/49f793f9f7338082ab77c5ce91cb88c75690c83c))
-   主 nix 软件包 ([9d8bb55](https://github.com/SteamClientHomebrew/Millennium/commit/9d8bb55aff6ab242464becc1f3d9518a2baf4ba5))
-   millennium coreutils Python 软件包 ([78a2b71](https://github.com/SteamClientHomebrew/Millennium/commit/78a2b713413ebede2d058dfec931454151282de2))
-   millennium Python 软件包 ([76cffdd](https://github.com/SteamClientHomebrew/Millennium/commit/76cffdd6ae2cc014be4795c2e395fe96f71fff4e))
-   nix 构建补丁 ([8553854](https://github.com/SteamClientHomebrew/Millennium/commit/85538548df36adde71b4facb1dbf6c8d110f1462))
-   nixpkgs overlay ([5a530f0](https://github.com/SteamClientHomebrew/Millennium/commit/5a530f09e6ba199b71e7008555ff9a7c2082d2e0))
-   shims nix 软件包 ([1527664](https://github.com/SteamClientHomebrew/Millennium/commit/1527664d82b47bb193c85b722ac617e27cfce537))

# [2.26.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.25.1...v2.26.0) (2025-06-23)

### 问题修复

-   **CI：** 使用 pnpm 替代 npm，并正确缓存 vcpkg ([d58e2a8](https://github.com/SteamClientHomebrew/Millennium/commit/d58e2a859fd2739bf0787824a28b30e9e77a341c))
-   修复 Windows 上的构建结构 ([88236a8](https://github.com/SteamClientHomebrew/Millennium/commit/88236a861cf319c4ca43783e546154143d59d830))
-   修复 CI ([997747d](https://github.com/SteamClientHomebrew/Millennium/commit/997747dabdca59c87268b56356f1540651ecb275))
-   修复 CI ([0465205](https://github.com/SteamClientHomebrew/Millennium/commit/0465205991313d833ef9321fcb0c0e136d05a26d))
-   修复 CI ([6704435](https://github.com/SteamClientHomebrew/Millennium/commit/6704435d1a000ec84e53ea0892b91031060caa05))
-   修复 CI 未正确构建 Millennium API 的问题 ([9564eb2](https://github.com/SteamClientHomebrew/Millennium/commit/9564eb2d075f950b939442624441d24a8a62e95a))
-   修复从后端调用 JS 方法时的编码问题。 ([d03134c](https://github.com/SteamClientHomebrew/Millennium/commit/d03134ce679dfc7dfe4e5c77a3e4462e577011b0))
-   修复 FFI 在无后端的插件上传播后端调用的问题。 ([cbb873d](https://github.com/SteamClientHomebrew/Millennium/commit/cbb873dd06d3afddf4dee7b283a8a2262915e101))
-   修复用户名为“user”时安装脚本失败的问题。关闭 [#343](https://github.com/SteamClientHomebrew/Millennium/issues/343) ([e3c04c6](https://github.com/SteamClientHomebrew/Millennium/commit/e3c04c67422d1fe4c4b016736320f0bbed869b43))
-   修复 Millennium 查找错误的 API 模块的问题。 ([906e6a4](https://github.com/SteamClientHomebrew/Millennium/commit/906e6a456f951e992a7bfbc2a505c6e84adfaa1f))
-   修复实际没有可用更新时 Millennium 显示更新的问题 ([ee26150](https://github.com/SteamClientHomebrew/Millennium/commit/ee2615032b3c0b2b1c093cc60368c9b83f02644c))
-   修复 OpenSSL 问题 ([78f8fa4](https://github.com/SteamClientHomebrew/Millennium/commit/78f8fa4276bd897bff5c838858e8ca1f3a74e0cb))
-   修复 Linux 上的插件下载器 ([f1c8f51](https://github.com/SteamClientHomebrew/Millennium/commit/f1c8f5194bbbdd75b3531999b9ee8c32ba2dd90f))
-   修复插件安装器弹出主窗口的问题。 ([3058d43](https://github.com/SteamClientHomebrew/Millennium/commit/3058d43b69775b85c8cf4fa6d87147cc674b8b6f))
-   修复插件更新器有时解压到错误路径、在插件运行时更新以及后端内存管理问题。， ([7c47e88](https://github.com/SteamClientHomebrew/Millennium/commit/7c47e887a948c2f83d51ba5108814f35e0ff62d0))
-   修复插件安装到错误文件夹的问题 ([20a9ad7](https://github.com/SteamClientHomebrew/Millennium/commit/20a9ad7c76a6211613dcf4a341e02ac328418da1))
-   修复没有可配置插件时快速访问菜单为空的问题。 ([c37b200](https://github.com/SteamClientHomebrew/Millennium/commit/c37b20048ceb6f45c54ae3d2727d1046dcf4bc2b))
-   修复并发后端调用导致 Python 解释器崩溃的问题。 ([1272230](https://github.com/SteamClientHomebrew/Millennium/commit/12722306c3112fdd73d3928b9e1d7d1ca52647e6))
-   修复 Windows 构建无法工作的问题。 ([5b63615](https://github.com/SteamClientHomebrew/Millennium/commit/5b63615e182b55982ed9a53cd6077c0e7edee915))
-   仅当系统强调色不是原始强调色时才显示“重置”。 ([4266b17](https://github.com/SteamClientHomebrew/Millennium/commit/4266b1746a21391ffc984af7c087668893e99c21))
-   移除 stdout 补丁，因为它导致太多问题 ([75e5d08](https://github.com/SteamClientHomebrew/Millennium/commit/75e5d0838b128e819be02edcc60cee2a3d48f9d4))
-   从 CI 中移除 vcpkg 缓存 ([dd3d74d](https://github.com/SteamClientHomebrew/Millennium/commit/dd3d74d9eac5a29cad773d2eeb5bc46de7b2dfd1))
-   **安全：** 阻止 FFI 直接执行原始 Python 代码。 ([d338e25](https://github.com/SteamClientHomebrew/Millennium/commit/d338e2529d4a6235e0e11ba31555cfa8b2b63cf0))
-   显示没有可配置插件，而不是渲染空的快速访问菜单。 ([5a4236e](https://github.com/SteamClientHomebrew/Millennium/commit/5a4236e61ddd271f785bd6f3d7eb909bc38ccfb1))

### 新特性

-   添加 `constSysfsExpr`，一种在编译时将资源嵌入插件包的方式。 ([4a8d1d0](https://github.com/SteamClientHomebrew/Millennium/commit/4a8d1d0bd43e44abdb309d4f125b8e019e62b867))
-   为 IPC 添加身份验证，并阻止外部应用连接到它。 ([2f58684](https://github.com/SteamClientHomebrew/Millennium/commit/2f586844921df29155a6b5f9692e3e06d02e1b84))
-   添加插件设置 [#183](https://github.com/SteamClientHomebrew/Millennium/issues/183) ([643c1a0](https://github.com/SteamClientHomebrew/Millennium/commit/643c1a0c695b89a65f4e637c1f5229135b42915f))
-   添加插件更新器。 ([5c28c7e](https://github.com/SteamClientHomebrew/Millennium/commit/5c28c7ef96e576ace25a6be111535c6fa0768cdf))
-   为 Millennium 添加快速访问菜单 ([b22f3c7](https://github.com/SteamClientHomebrew/Millennium/commit/b22f3c7b6782a24a31ac5fe10b354f94544b233c))
-   完全虚拟化 FTP 和 IPC，使其在 Steam 外部无法访问。 ([a5ede25](https://github.com/SteamClientHomebrew/Millennium/commit/a5ede254cd524ece3474604ae1bb6e943dda54a3))
-   CTRL+2 打开 Millennium 快速访问 ([0b06a10](https://github.com/SteamClientHomebrew/Millennium/commit/0b06a1001c905e921cbd4a0385de6b5db24ac286))
-   全面重做瑞典语翻译。 ([013763a](https://github.com/SteamClientHomebrew/Millennium/commit/013763a28aa26d58fda827cfa63772898e796ce2))
-   正确使用 Steam 的内部组件来创建 Millennium 的设置窗口。 ([c2a4285](https://github.com/SteamClientHomebrew/Millennium/commit/c2a4285df72630fb6a41ff645afc4f75c19e297d))

### 性能改进

-   将 webkit 加载性能提高了约 350ms ([f0100c4](https://github.com/SteamClientHomebrew/Millennium/commit/f0100c4fd0e6dda71d2a65d5f23da5d379756f6e))

# [2.26.0-beta.11](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.10...v2.26.0-beta.11) (2025-06-23)

### 问题修复

-   修复 CI 未正确构建 Millennium API 的问题 ([9564eb2](https://github.com/SteamClientHomebrew/Millennium/commit/9564eb2d075f950b939442624441d24a8a62e95a))

# [2.26.0-beta.10](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.9...v2.26.0-beta.10) (2025-06-22)

### 问题修复

-   修复插件安装器弹出主窗口的问题。 ([3058d43](https://github.com/SteamClientHomebrew/Millennium/commit/3058d43b69775b85c8cf4fa6d87147cc674b8b6f))
-   修复 Windows 构建无法工作的问题。 ([5b63615](https://github.com/SteamClientHomebrew/Millennium/commit/5b63615e182b55982ed9a53cd6077c0e7edee915))

# [2.26.0-beta.9](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.8...v2.26.0-beta.9) (2025-06-22)

### 问题修复

-   **CI：** 使用 pnpm 替代 npm，并正确缓存 vcpkg ([d58e2a8](https://github.com/SteamClientHomebrew/Millennium/commit/d58e2a859fd2739bf0787824a28b30e9e77a341c))
-   修复没有可配置插件时快速访问菜单为空的问题。 ([c37b200](https://github.com/SteamClientHomebrew/Millennium/commit/c37b20048ceb6f45c54ae3d2727d1046dcf4bc2b))
-   移除 stdout 补丁，因为它导致太多问题 ([75e5d08](https://github.com/SteamClientHomebrew/Millennium/commit/75e5d0838b128e819be02edcc60cee2a3d48f9d4))

# [2.26.0-beta.8](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.7...v2.26.0-beta.8) (2025-06-22)

### 问题修复

-   修复插件安装到错误文件夹的问题 ([20a9ad7](https://github.com/SteamClientHomebrew/Millennium/commit/20a9ad7c76a6211613dcf4a341e02ac328418da1))

# [2.26.0-beta.7](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.6...v2.26.0-beta.7) (2025-06-22)

### 问题修复

-   修复并发后端调用导致 Python 解释器崩溃的问题。 ([1272230](https://github.com/SteamClientHomebrew/Millennium/commit/12722306c3112fdd73d3928b9e1d7d1ca52647e6))

# [2.26.0-beta.6](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.5...v2.26.0-beta.6) (2025-06-21)

### 问题修复

-   修复 Windows 上的构建结构 ([88236a8](https://github.com/SteamClientHomebrew/Millennium/commit/88236a861cf319c4ca43783e546154143d59d830))
-   修复 Millennium 查找错误的 API 模块的问题。 ([906e6a4](https://github.com/SteamClientHomebrew/Millennium/commit/906e6a456f951e992a7bfbc2a505c6e84adfaa1f))
-   修复 Linux 上的插件下载器 ([f1c8f51](https://github.com/SteamClientHomebrew/Millennium/commit/f1c8f5194bbbdd75b3531999b9ee8c32ba2dd90f))
-   显示没有可配置插件，而不是渲染空的快速访问菜单。 ([5a4236e](https://github.com/SteamClientHomebrew/Millennium/commit/5a4236e61ddd271f785bd6f3d7eb909bc38ccfb1))

# [2.26.0-beta.5](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.4...v2.26.0-beta.5) (2025-06-21)

### 问题修复

-   从 CI 中移除 vcpkg 缓存 ([dd3d74d](https://github.com/SteamClientHomebrew/Millennium/commit/dd3d74d9eac5a29cad773d2eeb5bc46de7b2dfd1))
-   **安全：** 阻止 FFI 直接执行原始 Python 代码。 ([d338e25](https://github.com/SteamClientHomebrew/Millennium/commit/d338e2529d4a6235e0e11ba31555cfa8b2b63cf0))

### 新特性

-   为 IPC 添加身份验证，并阻止外部应用连接到它。 ([2f58684](https://github.com/SteamClientHomebrew/Millennium/commit/2f586844921df29155a6b5f9692e3e06d02e1b84))
-   完全虚拟化 FTP 和 IPC，使其在 Steam 外部无法访问。 ([a5ede25](https://github.com/SteamClientHomebrew/Millennium/commit/a5ede254cd524ece3474604ae1bb6e943dda54a3))

# [2.26.0-beta.4](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.3...v2.26.0-beta.4) (2025-06-13)

### 问题修复

-   修复 CI ([997747d](https://github.com/SteamClientHomebrew/Millennium/commit/997747dabdca59c87268b56356f1540651ecb275))
-   修复 CI ([0465205](https://github.com/SteamClientHomebrew/Millennium/commit/0465205991313d833ef9321fcb0c0e136d05a26d))
-   修复 CI ([6704435](https://github.com/SteamClientHomebrew/Millennium/commit/6704435d1a000ec84e53ea0892b91031060caa05))
-   修复从后端调用 JS 方法时的编码问题。 ([d03134c](https://github.com/SteamClientHomebrew/Millennium/commit/d03134ce679dfc7dfe4e5c77a3e4462e577011b0))
-   修复 FFI 在无后端的插件上传播后端调用的问题。 ([cbb873d](https://github.com/SteamClientHomebrew/Millennium/commit/cbb873dd06d3afddf4dee7b283a8a2262915e101))
-   修复用户名为“user”时安装脚本失败的问题。关闭 [#343](https://github.com/SteamClientHomebrew/Millennium/issues/343) ([e3c04c6](https://github.com/SteamClientHomebrew/Millennium/commit/e3c04c67422d1fe4c4b016736320f0bbed869b43))
-   修复实际没有可用更新时 Millennium 显示更新的问题 ([ee26150](https://github.com/SteamClientHomebrew/Millennium/commit/ee2615032b3c0b2b1c093cc60368c9b83f02644c))
-   修复 OpenSSL 问题 ([78f8fa4](https://github.com/SteamClientHomebrew/Millennium/commit/78f8fa4276bd897bff5c838858e8ca1f3a74e0cb))

### 新特性

-   添加 `constSysfsExpr`，一种在编译时将资源嵌入插件包的方式。 ([4a8d1d0](https://github.com/SteamClientHomebrew/Millennium/commit/4a8d1d0bd43e44abdb309d4f125b8e019e62b867))
-   添加插件设置 [#183](https://github.com/SteamClientHomebrew/Millennium/issues/183) ([643c1a0](https://github.com/SteamClientHomebrew/Millennium/commit/643c1a0c695b89a65f4e637c1f5229135b42915f))
-   为 Millennium 添加快速访问菜单 ([b22f3c7](https://github.com/SteamClientHomebrew/Millennium/commit/b22f3c7b6782a24a31ac5fe10b354f94544b233c))
-   CTRL+2 打开 Millennium 快速访问 ([0b06a10](https://github.com/SteamClientHomebrew/Millennium/commit/0b06a1001c905e921cbd4a0385de6b5db24ac286))
-   全面重做瑞典语翻译。 ([013763a](https://github.com/SteamClientHomebrew/Millennium/commit/013763a28aa26d58fda827cfa63772898e796ce2))
-   正确使用 Steam 的内部组件来创建 Millennium 的设置窗口。 ([c2a4285](https://github.com/SteamClientHomebrew/Millennium/commit/c2a4285df72630fb6a41ff645afc4f75c19e297d))

### 性能改进

-   将 webkit 加载性能提高了约 350ms ([f0100c4](https://github.com/SteamClientHomebrew/Millennium/commit/f0100c4fd0e6dda71d2a65d5f23da5d379756f6e))

# [2.26.0-beta.3](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.2...v2.26.0-beta.3) (2025-04-18)

### 问题修复

-   仅当系统强调色不是原始强调色时才显示“重置”。 ([4266b17](https://github.com/SteamClientHomebrew/Millennium/commit/4266b1746a21391ffc984af7c087668893e99c21))

# [2.26.0-beta.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.26.0-beta.1...v2.26.0-beta.2) (2025-04-14)

### 问题修复

-   修复插件更新器有时解压到错误路径、在插件运行时更新以及后端内存管理问题。， ([7c47e88](https://github.com/SteamClientHomebrew/Millennium/commit/7c47e887a948c2f83d51ba5108814f35e0ff62d0))

# [2.26.0-beta.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.25.1...v2.26.0-beta.1) (2025-04-13)

### 新特性

-   添加插件更新器。 ([5c28c7e](https://github.com/SteamClientHomebrew/Millennium/commit/5c28c7ef96e576ace25a6be111535c6fa0768cdf))

## [2.25.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.25.0...v2.25.1) (2025-04-12)

### 问题修复

-   修复 Millennium 未正确解析符号链接的问题 ([46e34f7](https://github.com/SteamClientHomebrew/Millennium/commit/46e34f7d2b0cb0fc4370f4c9221af0ff76b99c96))

# [2.25.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.24.0...v2.25.0) (2025-04-12)

### 问题修复

-   为基于非 Arch 的发行版添加启动脚本支持。 ([cda3843](https://github.com/SteamClientHomebrew/Millennium/commit/cda3843693a18e44ae7fdc1bfe9d0c3b6340fa4a))
-   修复 Linux 上的 Millennium ([30f400d](https://github.com/SteamClientHomebrew/Millennium/commit/30f400de02c56fd394d1b9c42d492298cf36c571))

### 新特性

-   添加 AUR 助手自动检测 ([c8d20be](https://github.com/SteamClientHomebrew/Millennium/commit/c8d20bea1b13476c44dcb65616d4796286e8decf))

# [2.24.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.23.0...v2.24.0) (2025-04-10)

### 问题修复

-   修复启动时 Steam UI 不显示的问题。 ([52ad028](https://github.com/SteamClientHomebrew/Millennium/commit/52ad0289042de64d16b35a8429c610a96ae55667))
-   修复 Steam webhelper 挂起的问题，强制使其崩溃，而不是依赖 CEF 重新加载。 ([df65b37](https://github.com/SteamClientHomebrew/Millennium/commit/df65b37a7d7cbfbe00fe21a11c056108c9c88186))
-   修复 AUR PKGBUILD（希望如此） ([3fbacbf](https://github.com/SteamClientHomebrew/Millennium/commit/3fbacbf2484227de78c02442f75b92808de08a4a))
-   改进错误恢复步骤。 ([11cde53](https://github.com/SteamClientHomebrew/Millennium/commit/11cde53b7baa5bc09a0a276c66e4e00a504f36f7))
-   移除测试错误 ([f965201](https://github.com/SteamClientHomebrew/Millennium/commit/f965201dd6f503a1ab846f7eb9d43bd403bb2e63))
-   移除 PIPX 模块的写入权限 ([f9d9931](https://github.com/SteamClientHomebrew/Millennium/commit/f9d9931622bdcce9d64cdb6783edafdbcf1826c7))

### 新特性

-   更好的错误堆栈跟踪 ([e3518c3](https://github.com/SteamClientHomebrew/Millennium/commit/e3518c3cb32bcde50089ab449b80babc5f513b09))

# [2.24.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.23.0...v2.24.0) (2025-04-10)

### 问题修复

-   修复 Steam webhelper 挂起的问题，强制使其崩溃，而不是依赖 CEF 重新加载。 ([df65b37](https://github.com/SteamClientHomebrew/Millennium/commit/df65b37a7d7cbfbe00fe21a11c056108c9c88186))
-   修复 AUR PKGBUILD（希望如此） ([3fbacbf](https://github.com/SteamClientHomebrew/Millennium/commit/3fbacbf2484227de78c02442f75b92808de08a4a))
-   改进错误恢复步骤。 ([11cde53](https://github.com/SteamClientHomebrew/Millennium/commit/11cde53b7baa5bc09a0a276c66e4e00a504f36f7))
-   移除测试错误 ([f965201](https://github.com/SteamClientHomebrew/Millennium/commit/f965201dd6f503a1ab846f7eb9d43bd403bb2e63))
-   移除 PIPX 模块的写入权限 ([f9d9931](https://github.com/SteamClientHomebrew/Millennium/commit/f9d9931622bdcce9d64cdb6783edafdbcf1826c7))

### 新特性

-   更好的错误堆栈跟踪 ([e3518c3](https://github.com/SteamClientHomebrew/Millennium/commit/e3518c3cb32bcde50089ab449b80babc5f513b09))

# [2.24.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.23.0...v2.24.0) (2025-04-10)

### 问题修复

-   修复 Steam webhelper 挂起的问题，强制使其崩溃，而不是依赖 CEF 重新加载。 ([df65b37](https://github.com/SteamClientHomebrew/Millennium/commit/df65b37a7d7cbfbe00fe21a11c056108c9c88186))
-   修复 AUR PKGBUILD（希望如此） ([3fbacbf](https://github.com/SteamClientHomebrew/Millennium/commit/3fbacbf2484227de78c02442f75b92808de08a4a))
-   改进错误恢复步骤。 ([11cde53](https://github.com/SteamClientHomebrew/Millennium/commit/11cde53b7baa5bc09a0a276c66e4e00a504f36f7))
-   移除 PIPX 模块的写入权限 ([f9d9931](https://github.com/SteamClientHomebrew/Millennium/commit/f9d9931622bdcce9d64cdb6783edafdbcf1826c7))

### 新特性

-   更好的错误堆栈跟踪 ([e3518c3](https://github.com/SteamClientHomebrew/Millennium/commit/e3518c3cb32bcde50089ab449b80babc5f513b09))

## [2.23.1-beta.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.23.0...v2.23.1-beta.1) (2025-04-08)

### 问题修复

-   修复 Steam webhelper 挂起的问题，强制使其崩溃，而不是依赖 CEF 重新加载。 ([df65b37](https://github.com/SteamClientHomebrew/Millennium/commit/df65b37a7d7cbfbe00fe21a11c056108c9c88186))
-   移除 PIPX 模块的写入权限 ([f9d9931](https://github.com/SteamClientHomebrew/Millennium/commit/f9d9931622bdcce9d64cdb6783edafdbcf1826c7))

# [2.23.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.22.0...v2.23.0) (2025-04-08)

### 问题修复

-   修复系统错误消息框 ([8751660](https://github.com/SteamClientHomebrew/Millennium/commit/8751660b3ffb1db36d4f7b3d065c0870343ee856))

### 新特性

-   添加丹麦语语言区域 ([8b93e91](https://github.com/SteamClientHomebrew/Millennium/commit/8b93e911f5daff1899ad8feac34a211a47cc80bc))

# [2.22.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.21.0...v2.22.0) (2025-04-06)

### 问题修复

-   修复颜色分析器未正确解析颜色名称和描述的问题。 ([8f8893b](https://github.com/SteamClientHomebrew/Millennium/commit/8f8893bf752ff813b59f18f5c184a4a0ac55b3a5))
-   修复简体中文语言区域 ([d061953](https://github.com/SteamClientHomebrew/Millennium/commit/d061953b65022e9ccb0c0c63ae1f3848d36aaa35))
-   修复西班牙语语言区域 ([57de823](https://github.com/SteamClientHomebrew/Millennium/commit/57de823c89084c9cc36d67754c5c897d069f1c53))
-   修复西班牙语本地化 ([594b7d1](https://github.com/SteamClientHomebrew/Millennium/commit/594b7d1aef34d910f29ff32ed7a6706903984bde))
-   **Linux：** Arch 移除了“-runtime”后缀。 ([cf39193](https://github.com/SteamClientHomebrew/Millennium/commit/cf39193a3999bb86563fed5d993df5ff1adcab47))

### 新特性

-   添加法语本地化。 ([54114e5](https://github.com/SteamClientHomebrew/Millennium/commit/54114e5727b64d4ef6196e73a5cc094dc38e7987))
-   通过运行 `steam://millennium/devtools/open` 打开 Steam 开发者工具 ([b2d6aae](https://github.com/SteamClientHomebrew/Millennium/commit/b2d6aae6f1bd26215726e9a429f0149436e02668))

# [2.21.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.20.1...v2.21.0) (2025-03-30)

### 问题修复

-   修复瑞典语本地化中的错误 ([71211ca](https://github.com/SteamClientHomebrew/Millennium/commit/71211ca5150f88f87854155076f422649165a03f))
-   修复巴西葡萄牙语本地化 ([a2dd9f5](https://github.com/SteamClientHomebrew/Millennium/commit/a2dd9f534e7bff838ec61ef7e36299d6105654b4))
-   修复“错误报告”选项卡无法工作的问题 🤦‍♂️ ([236b68e](https://github.com/SteamClientHomebrew/Millennium/commit/236b68e8bbab34f768d7f63aaf376aced20afbac))
-   修复 Linux 构建 ([8936dcf](https://github.com/SteamClientHomebrew/Millennium/commit/8936dcf6fdfd34caa0b889b9d4b267fa0cfc2449))

### 新特性

-   修复并重新实现 steam://millennium URL 支持 ([5198a6a](https://github.com/SteamClientHomebrew/Millennium/commit/5198a6aa8e189edb9f321fc4aad84379b53b1198))
-   支持 steam://millennium URL ([bb69d19](https://github.com/SteamClientHomebrew/Millennium/commit/bb69d1900a42252de44ccf3c54114071d297e180))

## [2.20.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.20.0...v2.20.1) (2025-03-30)

### 问题修复

-   修复巴西葡萄牙语语言区域 ([2596ffb](https://github.com/SteamClientHomebrew/Millennium/commit/2596ffba381e5084e115a3ee80aa886b38f446ea))
-   修复德语语言区域 ([f9b4347](https://github.com/SteamClientHomebrew/Millennium/commit/f9b4347fcfd7f5dff3d8a31d61266a7c7ba66365))
-   修复 Millennium 破坏某些网页，并阻止其与 PayPal 等敏感 URL 交互的问题。 ([106b286](https://github.com/SteamClientHomebrew/Millennium/commit/106b286fcd2a4000eafccaa0b54ee8dbfd069c46))
-   意大利语语言区域的小修复。 ([541aeb0](https://github.com/SteamClientHomebrew/Millennium/commit/541aeb0786a3ea19d4b48ba15b42aba7074754f7))

# [2.20.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.19.5...v2.20.0) (2025-03-29)

### 问题修复

-   防止每次 UI 重新加载（例如切换主题）时都显示更新器模态框。 ([0ef02bf](https://github.com/SteamClientHomebrew/Millennium/commit/0ef02bf5e4978d3bd71e7fe22e8d228fefcfa083))

### 新特性

-   更新意大利语本地化。 ([5856765](https://github.com/SteamClientHomebrew/Millennium/commit/585676535ab58778d0f95244363135d1129948bd))

## [2.19.5](https://github.com/SteamClientHomebrew/Millennium/compare/v2.19.4...v2.19.5) (2025-03-29)

### 问题修复

-   语法更正和瑞典语本地化 ([#289](https://github.com/SteamClientHomebrew/Millennium/issues/289)) ([d4f433c](https://github.com/SteamClientHomebrew/Millennium/commit/d4f433cb9e993b6ba131d81334946aa5b403a343))

## [2.19.4](https://github.com/SteamClientHomebrew/Millennium/compare/v2.19.3...v2.19.4) (2025-03-29)

### 问题修复

-   修复某些语言下 Millennium 按钮不显示的问题。 ([b1c107c](https://github.com/SteamClientHomebrew/Millennium/commit/b1c107c9b92d5f1aafd411dd674ce8f12cc10764))

## [2.19.3](https://github.com/SteamClientHomebrew/Millennium/compare/v2.19.2...v2.19.3) (2025-03-28)

### 问题修复

-   修复开发者控制台标题显示错误 Millennium 版本的问题。 ([41cfeef](https://github.com/SteamClientHomebrew/Millennium/commit/41cfeef5f4174337c293a5950fc0329433f8302d))

## [2.19.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.19.1...v2.19.2) (2025-03-28)

### 问题修复

-   修复在安装所需软件包之前未更新 setuptools 的问题。 ([cf6b67b](https://github.com/SteamClientHomebrew/Millennium/commit/cf6b67b43c6160f491a06b3671d15db215fe8d24))
-   临时禁用 'steam://open/millennium，因为它破坏了好友列表中的“查看个人资料”按钮。 ([d329f7a](https://github.com/SteamClientHomebrew/Millennium/commit/d329f7adb306eaba4a9659807ef538ad5f363614))

## [2.19.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.19.0...v2.19.1) (2025-03-28)

### 问题修复

-   修复 CI ([f416425](https://github.com/SteamClientHomebrew/Millennium/commit/f4164253ee85991907b93ad54bfb16e9025af504))
-   修复 CI 针对错误的 Millennium 版本进行构建的问题。 ([e12f160](https://github.com/SteamClientHomebrew/Millennium/commit/e12f1609e681a11b676515a67cc4df264ecb53e4))
-   修复欢迎模态框中的拼写错误。 ([e06c3c1](https://github.com/SteamClientHomebrew/Millennium/commit/e06c3c163f4e6bb1ed17fc44ddcec7f09e411651))

# [2.19.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.18.0...v2.19.0) (2025-03-28)

### 问题修复

-   使用正确的排队垫片路径 ([ddddbb4](https://github.com/SteamClientHomebrew/Millennium/commit/ddddbb43b42981917491206ee6c597cb845b0546))

### 新特性

-   添加 steam://open/millennium URL 以打开设置 ([7bcc7e2](https://github.com/SteamClientHomebrew/Millennium/commit/7bcc7e2aeebfa2750fbe0b1cc8d25ceccea9e074))

# [2.19.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.18.0...v2.19.0) (2025-03-28)

### 新特性

-   添加 steam://open/millennium URL 以打开设置 ([7bcc7e2](https://github.com/SteamClientHomebrew/Millennium/commit/7bcc7e2aeebfa2750fbe0b1cc8d25ceccea9e074))

# [2.19.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.18.0...v2.19.0) (2025-03-28)

### 新特性

-   添加 steam://open/millennium URL 以打开设置 ([7bcc7e2](https://github.com/SteamClientHomebrew/Millennium/commit/7bcc7e2aeebfa2750fbe0b1cc8d25ceccea9e074))

# [2.18.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.17.2...v2.18.0) (2025-03-28)

### 问题修复

-   允许前端函数向后端发送布尔值和数字 ([#198](https://github.com/SteamClientHomebrew/Millennium/issues/198)) ([aa4f054](https://github.com/SteamClientHomebrew/Millennium/commit/aa4f0547ca68ed3f3480a401de9b81c7e28f26bb))
-   允许从 webkit 导入字体、图像等原始文件。 ([fd82cd1](https://github.com/SteamClientHomebrew/Millennium/commit/fd82cd1ad9fae9c8e956d53b3e627164659a88bb))
-   关闭 [#159](https://github.com/SteamClientHomebrew/Millennium/issues/159) ([2f43350](https://github.com/SteamClientHomebrew/Millennium/commit/2f433503b506bf3c1366df1bec6abfe4eef5cfa4))
-   在 Windows 上启用自动代理检测 ([#219](https://github.com/SteamClientHomebrew/Millennium/issues/219)) ([f15c932](https://github.com/SteamClientHomebrew/Millennium/commit/f15c9324fe8187c6acdf35ae176f6d9814f9cc18))
-   修复 [#253](https://github.com/SteamClientHomebrew/Millennium/issues/253) [#159](https://github.com/SteamClientHomebrew/Millennium/issues/159) [#148](https://github.com/SteamClientHomebrew/Millennium/issues/148) ？？ ([bebdfb5](https://github.com/SteamClientHomebrew/Millennium/commit/bebdfb5b08f183e0793e80204accf90ab5c6ee6e))
-   修复 AUR PKGBUILD ([3badb80](https://github.com/SteamClientHomebrew/Millennium/commit/3badb80b5c687a21e636d2871dda480a3365e67c))
-   修复自定义强调色使用 RGBA 而非 RGB 的问题。关闭 [#229](https://github.com/SteamClientHomebrew/Millennium/issues/229) ([4b095d6](https://github.com/SteamClientHomebrew/Millennium/commit/4b095d68693d18575ebde21a9b29c3bd8b6f9c28))
-   修复调试器端口未使用时报告错误的问题。 ([00d1b89](https://github.com/SteamClientHomebrew/Millennium/commit/00d1b89dd54581d4b618a67564e417caee6cf3df))
-   修复插件对无法获取 GIL 的后端发起 FFI 调用时 Millennium 冻结的问题。 ([a7e3e1c](https://github.com/SteamClientHomebrew/Millennium/commit/a7e3e1c3d9d476d9078d238c45750cef4b34bf04))
-   修复 Millennium 未正确关闭的问题，并改进针对潜在问题的开发者警告 ([b960bfe](https://github.com/SteamClientHomebrew/Millennium/commit/b960bfe070effe26a5e55d80202089fe77155798))
-   修复 Millennium 尝试将 CSS 作为 JS 注入的问题 ([4e1cc7f](https://github.com/SteamClientHomebrew/Millennium/commit/4e1cc7f01476847716760602a231dbe179b8b0b1))
-   修复在 beta/alpha 版本上时 Millennium 尝试更新到旧版本的问题。 ([328aedd](https://github.com/SteamClientHomebrew/Millennium/commit/328aedd06b9b2a1b79bebbb4c04de7f2a0ac13ce))
-   修复包管理器以保持与旧 requirements.txt 格式的向后兼容性 ([aee4361](https://github.com/SteamClientHomebrew/Millennium/commit/aee4361bae99dbee8088ff2ad58fffaa3ec27e82))
-   修复 PKGBUILD 以使用基于 Arch 的文件系统 ([b9c78f8](https://github.com/SteamClientHomebrew/Millennium/commit/b9c78f80c57211a88490d6c5580bf7082eaeb73f))
-   修复启用插件后插件 webkit 垫片未注入的问题。 ([3c6de9f](https://github.com/SteamClientHomebrew/Millennium/commit/3c6de9fdfbd6913e43de0582d99c0dc52ea99e50))
-   修复 README.md 代码行统计 ([afafdf7](https://github.com/SteamClientHomebrew/Millennium/commit/afafdf7f24aa920ededb16dfdd9c9a53e8595bbd))
-   修复欢迎模态框未正确高亮 Millennium 的问题 ([703e9d3](https://github.com/SteamClientHomebrew/Millennium/commit/703e9d376b748e2b878859d81e4169eaba8c0e24))
-   通用 bug 修复 ([82a0b11](https://github.com/SteamClientHomebrew/Millennium/commit/82a0b11664d2f8949064ccdc421cae39f86ce433))
-   将 stdout 管道连接到 Millennium 日志记录器。 ([8db49ac](https://github.com/SteamClientHomebrew/Millennium/commit/8db49ac70d873cc4476fa293b72a8d71526e5447))
-   插件在 UNIX 上无法加载 ([58bc696](https://github.com/SteamClientHomebrew/Millennium/commit/58bc696d4d219da1e1f91bd606ab714820f4d488))
-   正确设置 Python home 目录 ([904ad08](https://github.com/SteamClientHomebrew/Millennium/commit/904ad0814d4bbcca2b4ae08247514616c9b01fb0))
-   移除 pkgver 前导的“v” ([#279](https://github.com/SteamClientHomebrew/Millennium/issues/279)) ([1fb9920](https://github.com/SteamClientHomebrew/Millennium/commit/1fb99205ac82451579f2e87b58c09e36fe9c4738))
-   **安全：** 修复任何网站都可以连接到 Millennium 并安装主题的漏洞。 ([47639c3](https://github.com/SteamClientHomebrew/Millennium/commit/47639c30aebb6e398537661a2c30a089c60912e3))
-   在所有插件加载完成后再显示 Steam UI，而不是在 SharedJSContext 连接时显示 ([b5730a3](https://github.com/SteamClientHomebrew/Millennium/commit/b5730a325b5790a3cb9cdc60c6bbf3f9d6b0adcb))
-   一些 UNIX bug 修复 ([d6d8c9c](https://github.com/SteamClientHomebrew/Millennium/commit/d6d8c9c292635bccc0a294c88a970477347daac8))
-   更新德语本地化 ([#276](https://github.com/SteamClientHomebrew/Millennium/issues/276)) ([d528b57](https://github.com/SteamClientHomebrew/Millennium/commit/d528b5745a45f3b824ca1d99a3ace3c13c4ba425))
-   使用 XDG 基础目录变量 ([b2dc64d](https://github.com/SteamClientHomebrew/Millennium/commit/b2dc64d54c4a728d03f564aef65d275e65193305))
-   哎呀，不小心提交了那些内容。关闭 [#249](https://github.com/SteamClientHomebrew/Millennium/issues/249) ([ef2f0fa](https://github.com/SteamClientHomebrew/Millennium/commit/ef2f0fa2bb973ddc58acf3d788c528ffcdf1491c))

### 新特性

-   能够在重新加载前启用/禁用多个插件。关闭 [#281](https://github.com/SteamClientHomebrew/Millennium/issues/281) ([5858811](https://github.com/SteamClientHomebrew/Millennium/commit/5858811c4127501c24b8aa6e745b5b28f7975bc7))
-   添加嵌入式更新器 ([24de43b](https://github.com/SteamClientHomebrew/Millennium/commit/24de43b8a22f116922c05b12e5538f7045370130))
-   将已启用插件的名称添加到 <html> 元素，以便更轻松地进行 CSS 样式设计。[#258](https://github.com/SteamClientHomebrew/Millennium/issues/258) ([938bb82](https://github.com/SteamClientHomebrew/Millennium/commit/938bb82c06a82f1d916bf9c28947e5c37f22bdfa))
-   添加意大利语本地化 ([#209](https://github.com/SteamClientHomebrew/Millennium/issues/209)) ([de5a9d2](https://github.com/SteamClientHomebrew/Millennium/commit/de5a9d238062366fcc1b1e9e379ffd980223541d))
-   添加在 Docker 容器内构建 Linux 的功能 ([#262](https://github.com/SteamClientHomebrew/Millennium/issues/262)) ([dbf913c](https://github.com/SteamClientHomebrew/Millennium/commit/dbf913ccc9ec6416228d381a44711181b331b690))
-   为插件页面添加更多信息 ([1e3a955](https://github.com/SteamClientHomebrew/Millennium/commit/1e3a955b2a84532cb46a044a6001fcae46a260bd))
-   添加越南语本地化 ([#208](https://github.com/SteamClientHomebrew/Millennium/issues/208)) ([3e83de5](https://github.com/SteamClientHomebrew/Millennium/commit/3e83de5c5434fd2d71cc40c28024513859cda0be))
-   询问用户是希望自动更新、审查更新，还是完全禁用更新。 ([62553cf](https://github.com/SteamClientHomebrew/Millennium/commit/62553cf11599a532cec605cc6b61e68476c495c8))
-   更好的 UNIX 系统文件夹层级 ([#247](https://github.com/SteamClientHomebrew/Millennium/issues/247)) ([cbe1fa1](https://github.com/SteamClientHomebrew/Millennium/commit/cbe1fa16e3c08cc6a39e83822b5456a4f4016585))，关闭 [#230](https://github.com/SteamClientHomebrew/Millennium/issues/230) [#234](https://github.com/SteamClientHomebrew/Millennium/issues/234)
-   移除 CLI 工具，很可能会重做它。 ([83c0a56](https://github.com/SteamClientHomebrew/Millennium/commit/83c0a568ac17d8ab8ad0707a6562d5fa2e627d19))
-   向新用户显示欢迎模态框 ([7ea8358](https://github.com/SteamClientHomebrew/Millennium/commit/7ea8358649270044a35c4bf1e091f7b4bead894e))
-   警告用户存在不兼容的 Steam.cfg 文件。 ([197e574](https://github.com/SteamClientHomebrew/Millennium/commit/197e5742e9c3862cd9d395405f315d1db345ef81))
-   未找到主题时警告用户，而不是显示空下拉列表。 ([6731867](https://github.com/SteamClientHomebrew/Millennium/commit/6731867ff83505e6302369349957c3e53983eecc))

# [2.18.0-beta.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.17.2...v2.18.0-beta.1) (2025-03-21)

### 问题修复

-   允许前端函数向后端发送布尔值和数字 ([#198](https://github.com/SteamClientHomebrew/Millennium/issues/198)) ([aa4f054](https://github.com/SteamClientHomebrew/Millennium/commit/aa4f0547ca68ed3f3480a401de9b81c7e28f26bb))
-   允许从 webkit 导入字体、图像等原始文件。 ([fd82cd1](https://github.com/SteamClientHomebrew/Millennium/commit/fd82cd1ad9fae9c8e956d53b3e627164659a88bb))
-   关闭 [#159](https://github.com/SteamClientHomebrew/Millennium/issues/159) ([2f43350](https://github.com/SteamClientHomebrew/Millennium/commit/2f433503b506bf3c1366df1bec6abfe4eef5cfa4))
-   在 Windows 上启用自动代理检测 ([#219](https://github.com/SteamClientHomebrew/Millennium/issues/219)) ([f15c932](https://github.com/SteamClientHomebrew/Millennium/commit/f15c9324fe8187c6acdf35ae176f6d9814f9cc18))
-   修复 [#253](https://github.com/SteamClientHomebrew/Millennium/issues/253) [#159](https://github.com/SteamClientHomebrew/Millennium/issues/159) [#148](https://github.com/SteamClientHomebrew/Millennium/issues/148) ？？ ([bebdfb5](https://github.com/SteamClientHomebrew/Millennium/commit/bebdfb5b08f183e0793e80204accf90ab5c6ee6e))
-   修复 AUR PKGBUILD ([3badb80](https://github.com/SteamClientHomebrew/Millennium/commit/3badb80b5c687a21e636d2871dda480a3365e67c))
-   修复自定义强调色使用 RGBA 而非 RGB 的问题。关闭 [#229](https://github.com/SteamClientHomebrew/Millennium/issues/229) ([4b095d6](https://github.com/SteamClientHomebrew/Millennium/commit/4b095d68693d18575ebde21a9b29c3bd8b6f9c28))
-   修复调试器端口未使用时报告错误的问题。 ([00d1b89](https://github.com/SteamClientHomebrew/Millennium/commit/00d1b89dd54581d4b618a67564e417caee6cf3df))
-   修复插件对无法获取 GIL 的后端发起 FFI 调用时 Millennium 冻结的问题。 ([a7e3e1c](https://github.com/SteamClientHomebrew/Millennium/commit/a7e3e1c3d9d476d9078d238c45750cef4b34bf04))
-   修复 Millennium 未正确关闭的问题，并改进针对潜在问题的开发者警告 ([b960bfe](https://github.com/SteamClientHomebrew/Millennium/commit/b960bfe070effe26a5e55d80202089fe77155798))
-   修复 Millennium 尝试将 CSS 作为 JS 注入的问题 ([4e1cc7f](https://github.com/SteamClientHomebrew/Millennium/commit/4e1cc7f01476847716760602a231dbe179b8b0b1))
-   修复包管理器以保持与旧 requirements.txt 格式的向后兼容性 ([aee4361](https://github.com/SteamClientHomebrew/Millennium/commit/aee4361bae99dbee8088ff2ad58fffaa3ec27e82))
-   修复 PKGBUILD 以使用基于 Arch 的文件系统 ([b9c78f8](https://github.com/SteamClientHomebrew/Millennium/commit/b9c78f80c57211a88490d6c5580bf7082eaeb73f))
-   修复启用插件后插件 webkit 垫片未注入的问题。 ([3c6de9f](https://github.com/SteamClientHomebrew/Millennium/commit/3c6de9fdfbd6913e43de0582d99c0dc52ea99e50))
-   修复 README.md 代码行统计 ([afafdf7](https://github.com/SteamClientHomebrew/Millennium/commit/afafdf7f24aa920ededb16dfdd9c9a53e8595bbd))
-   通用 bug 修复 ([82a0b11](https://github.com/SteamClientHomebrew/Millennium/commit/82a0b11664d2f8949064ccdc421cae39f86ce433))
-   将 stdout 管道连接到 Millennium 日志记录器。 ([8db49ac](https://github.com/SteamClientHomebrew/Millennium/commit/8db49ac70d873cc4476fa293b72a8d71526e5447))
-   插件在 UNIX 上无法加载 ([58bc696](https://github.com/SteamClientHomebrew/Millennium/commit/58bc696d4d219da1e1f91bd606ab714820f4d488))
-   正确设置 Python home 目录 ([904ad08](https://github.com/SteamClientHomebrew/Millennium/commit/904ad0814d4bbcca2b4ae08247514616c9b01fb0))
-   **安全：** 修复任何网站都可以连接到 Millennium 并安装主题的漏洞。 ([47639c3](https://github.com/SteamClientHomebrew/Millennium/commit/47639c30aebb6e398537661a2c30a089c60912e3))
-   在所有插件加载完成后再显示 Steam UI，而不是在 SharedJSContext 连接时显示 ([b5730a3](https://github.com/SteamClientHomebrew/Millennium/commit/b5730a325b5790a3cb9cdc60c6bbf3f9d6b0adcb))
-   一些 UNIX bug 修复 ([d6d8c9c](https://github.com/SteamClientHomebrew/Millennium/commit/d6d8c9c292635bccc0a294c88a970477347daac8))
-   哎呀，不小心提交了那些内容。关闭 [#249](https://github.com/SteamClientHomebrew/Millennium/issues/249) ([ef2f0fa](https://github.com/SteamClientHomebrew/Millennium/commit/ef2f0fa2bb973ddc58acf3d788c528ffcdf1491c))

### 新特性

-   添加嵌入式更新器 ([24de43b](https://github.com/SteamClientHomebrew/Millennium/commit/24de43b8a22f116922c05b12e5538f7045370130))
-   将已启用插件的名称添加到 <html> 元素，以便更轻松地进行 CSS 样式设计。[#258](https://github.com/SteamClientHomebrew/Millennium/issues/258) ([938bb82](https://github.com/SteamClientHomebrew/Millennium/commit/938bb82c06a82f1d916bf9c28947e5c37f22bdfa))
-   添加意大利语本地化 ([#209](https://github.com/SteamClientHomebrew/Millennium/issues/209)) ([de5a9d2](https://github.com/SteamClientHomebrew/Millennium/commit/de5a9d238062366fcc1b1e9e379ffd980223541d))
-   为插件页面添加更多信息 ([1e3a955](https://github.com/SteamClientHomebrew/Millennium/commit/1e3a955b2a84532cb46a044a6001fcae46a260bd))
-   添加越南语本地化 ([#208](https://github.com/SteamClientHomebrew/Millennium/issues/208)) ([3e83de5](https://github.com/SteamClientHomebrew/Millennium/commit/3e83de5c5434fd2d71cc40c28024513859cda0be))
-   询问用户是希望自动更新、审查更新，还是完全禁用更新。 ([62553cf](https://github.com/SteamClientHomebrew/Millennium/commit/62553cf11599a532cec605cc6b61e68476c495c8))
-   更好的 UNIX 系统文件夹层级 ([#247](https://github.com/SteamClientHomebrew/Millennium/issues/247)) ([cbe1fa1](https://github.com/SteamClientHomebrew/Millennium/commit/cbe1fa16e3c08cc6a39e83822b5456a4f4016585))，关闭 [#230](https://github.com/SteamClientHomebrew/Millennium/issues/230) [#234](https://github.com/SteamClientHomebrew/Millennium/issues/234)
-   移除 CLI 工具，很可能会重做它。 ([83c0a56](https://github.com/SteamClientHomebrew/Millennium/commit/83c0a568ac17d8ab8ad0707a6562d5fa2e627d19))
-   向新用户显示欢迎模态框 ([7ea8358](https://github.com/SteamClientHomebrew/Millennium/commit/7ea8358649270044a35c4bf1e091f7b4bead894e))
-   警告用户存在不兼容的 Steam.cfg 文件。 ([197e574](https://github.com/SteamClientHomebrew/Millennium/commit/197e5742e9c3862cd9d395405f315d1db345ef81))
-   未找到主题时警告用户，而不是显示空下拉列表。 ([6731867](https://github.com/SteamClientHomebrew/Millennium/commit/6731867ff83505e6302369349957c3e53983eecc))

## [2.17.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.17.1...v2.17.2) (2024-12-29)

### 问题修复

-   修复覆盖层浏览器在无响应短语的页面上无法加载的问题。 ([7d0fbcf](https://github.com/SteamClientHomebrew/Millennium/commit/7d0fbcf365f0d6a7f3d163a3f265c1cf45c595ec))

## [2.17.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.17.0...v2.17.1) (2024-12-29)

### 问题修复

-   修复创意工坊页面不渲染 HTML 的问题。 ([4614cc8](https://github.com/SteamClientHomebrew/Millennium/commit/4614cc81776ed0731d5324723a0466a2a74537d0))

# [2.17.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.16.2...v2.17.0) (2024-12-29)

### 问题修复

-   为 Steam 内的 Web 请求添加代理支持。 ([71dabc6](https://github.com/SteamClientHomebrew/Millennium/commit/71dabc6c5299de1f3b5dd2053dad5f3d4a8856a7))
-   修复安装脚本 ([fb4053d](https://github.com/SteamClientHomebrew/Millennium/commit/fb4053dcb299311daac5df20dcca3409d3298af7))
-   修复 webkit 和 CSP 相关问题。关闭 [#197](https://github.com/SteamClientHomebrew/Millennium/issues/197)、[#196](https://github.com/SteamClientHomebrew/Millennium/issues/196)、[#194](https://github.com/SteamClientHomebrew/Millennium/issues/194) ([e2cd49d](https://github.com/SteamClientHomebrew/Millennium/commit/e2cd49dd7b4911ededf5d16c5446f0221de35d4e))
-   修复 webkit 问题，关闭 [#194](https://github.com/SteamClientHomebrew/Millennium/issues/194)、[#196](https://github.com/SteamClientHomebrew/Millennium/issues/196) ([2c91a95](https://github.com/SteamClientHomebrew/Millennium/commit/2c91a9517bbe662e5227304c63dafdbfabee7ac9))
-   修复 webkit 补丁程序在重定向时的边缘情况 ([2573215](https://github.com/SteamClientHomebrew/Millennium/commit/25732155fc5c4cb8a2d1b036b63a404b495eae94))
-   修复 webkit 补丁程序跳过非安全请求的问题。 ([b9a6d0d](https://github.com/SteamClientHomebrew/Millennium/commit/b9a6d0d0fef4f66f5bf0bd027dd45e98f710ff21))

### 新特性

-   向 webkit 添加系统强调色 ([af602c3](https://github.com/SteamClientHomebrew/Millennium/commit/af602c30e140a1588d901417d9b6d83a590ed4f6))

## [2.16.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.16.1...v2.16.2) (2024-12-21)

### 问题修复

-   修复安装程序崩溃（再次） ([bfafcb7](https://github.com/SteamClientHomebrew/Millennium/commit/bfafcb79253fb0fb3475b35e87229dfa11c2471a))

## [2.16.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.16.0...v2.16.1) (2024-12-20)

### 问题修复

-   捕获安装程序套接字已被使用的情况，而不是崩溃。 ([8817735](https://github.com/SteamClientHomebrew/Millennium/commit/88177355d74b53ad7671e35831f6c050f842172c))
-   修复新安装时的崩溃 ([9b7e1e5](https://github.com/SteamClientHomebrew/Millennium/commit/9b7e1e52b21556c6935112b92233ea75b52b69ba))
-   修复 Unix 路径问题 ([07dc66c](https://github.com/SteamClientHomebrew/Millennium/commit/07dc66cc0d707153e976d52b3fe981694c1fa5b3))
-   正确处理带有无效属性的主题配置。 ([d25461d](https://github.com/SteamClientHomebrew/Millennium/commit/d25461d34f6e9790d18cc667395268a32508fb2a))

# [2.16.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.15.0...v2.16.0) (2024-12-19)

### 问题修复

-   **CI：** 修复 CI ([b897b49](https://github.com/SteamClientHomebrew/Millennium/commit/b897b4901fa53ba8a76860c368a30b240ff129e6))
-   **CI：** 修复 CI ([914df34](https://github.com/SteamClientHomebrew/Millennium/commit/914df34aef0f8b531f01e9c7dde8be5dd6543a3d))
-   成功安装后关闭安装程序 ([cfd961c](https://github.com/SteamClientHomebrew/Millennium/commit/cfd961c54b59808b625a9dfbe077ae29940998b5))
-   修复选择新主题时插件 JS 从 webkit 中被移除的问题。 ([a29c7df](https://github.com/SteamClientHomebrew/Millennium/commit/a29c7df0aeb1114bfb0c1c515231ce5fa7faf5fb))
-   修复设置图标未居中以及插件设置按钮样式不正确的问题 ([#184](https://github.com/SteamClientHomebrew/Millennium/issues/184)) ([5fddc2d](https://github.com/SteamClientHomebrew/Millennium/commit/5fddc2db498d84a1da321c1301fafa1baac106fc))
-   修复系统强调色在某些启动过程中不生效的问题 ([2eb7a94](https://github.com/SteamClientHomebrew/Millennium/commit/2eb7a943a951fe965d5e749c6b04b0573918d1d8))
-   修复产物 CI ([3faf711](https://github.com/SteamClientHomebrew/Millennium/commit/3faf7111cbecab18d6351abc9a8d55746c88085e))
-   修复 install.sh 中的拼写错误 ([#178](https://github.com/SteamClientHomebrew/Millennium/issues/178)) ([76349b3](https://github.com/SteamClientHomebrew/Millennium/commit/76349b3aa7374a67b408fad9583b0073164abb8d))，关闭 [#4](https://github.com/SteamClientHomebrew/Millennium/issues/4)
-   修复主题页面上的拼写错误 [#168](https://github.com/SteamClientHomebrew/Millennium/issues/168) ([e05ec19](https://github.com/SteamClientHomebrew/Millennium/commit/e05ec1962999e57a4662b8391a0b379e3a2c82ee))
-   防止调试信息变得异常庞大 [#176](https://github.com/SteamClientHomebrew/Millennium/issues/176) ([d23bec9](https://github.com/SteamClientHomebrew/Millennium/commit/d23bec9832d8dbe9888a95d765f36d0cf9e6a5b4))
-   **Unix：** 修复 LD_PRELOAD 变量干扰 Steam 游戏的问题。 ([cbfd653](https://github.com/SteamClientHomebrew/Millennium/commit/cbfd653b3980d42dd529fc4c84028271e0c6d4e2))
-   为 Field 使用正确的类 ([#189](https://github.com/SteamClientHomebrew/Millennium/issues/189)) ([4ce6b5d](https://github.com/SteamClientHomebrew/Millennium/commit/4ce6b5d084eb5dfce022e5a4bcc7e68833f3a902))

### 新特性

-   为插件添加更好的 webkit 支持 ([33b6cde](https://github.com/SteamClientHomebrew/Millennium/commit/33b6cde0091dab72761ebb4e0b051471d20b94ca))
-   添加瑞典语本地化。 ([#180](https://github.com/SteamClientHomebrew/Millennium/issues/180)) ([0d9e8b4](https://github.com/SteamClientHomebrew/Millennium/commit/0d9e8b49cbfac3950e6a0bb280ca3cc6d22739c4))
-   添加 CPS 绕过，并向 webkit 模块添加 Millennium API ([eda0f54](https://github.com/SteamClientHomebrew/Millennium/commit/eda0f5460061075e0e389c9cacbd270a97c18739))
-   基于 URL 的正则表达式条件化 webkit 补丁 [#127](https://github.com/SteamClientHomebrew/Millennium/issues/127) ([bf36bd5](https://github.com/SteamClientHomebrew/Millennium/commit/bf36bd537c19ae5c5a10fdc6b3e86db3947dd862))
-   **安全：** 将某些页面（如结账页面）加入黑名单，禁止插件注入。 ([54edc4c](https://github.com/SteamClientHomebrew/Millennium/commit/54edc4c6f82f6f6b41fed29ce7f0e7b01ba200c9))
-   稍微改进俄语翻译 ([#187](https://github.com/SteamClientHomebrew/Millennium/issues/187)) ([639390d](https://github.com/SteamClientHomebrew/Millennium/commit/639390dab1c9367cc72a3bff98dc454fa55ccbb0))
-   更柔和、更好的崩溃检测。 ([fc5e756](https://github.com/SteamClientHomebrew/Millennium/commit/fc5e7568757f72e020cfa3def59cb9c6026284d2))
-   更新插件支持以实现更好的 webkit 模组化。 ([1a8daf0](https://github.com/SteamClientHomebrew/Millennium/commit/1a8daf048515c8c01b8ce703838c7da6efb40771))

# [2.15.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.14.2...v2.15.0) (2024-11-12)

### 新特性

-   对发布模块进行二进制剥离，大幅减小二进制文件体积 ([45734f2](https://github.com/SteamClientHomebrew/Millennium/commit/45734f2be936a2ed58072f96d52c5d68945d6e71))

## [2.14.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.14.1...v2.14.2) (2024-11-12)

### 问题修复

-   修复 CI ([7c29d23](https://github.com/SteamClientHomebrew/Millennium/commit/7c29d23fecaf2f3f6b760bf95f5d368db87e2a3f))
-   修复主题安装器无法工作的问题 ([559ae66](https://github.com/SteamClientHomebrew/Millennium/commit/559ae6617d79f2772bace63d3df1b4f049b764c2))
-   希望有助于防止误报 ([d448ab1](https://github.com/SteamClientHomebrew/Millennium/commit/d448ab12ed0b8bda10a17ced92123b91a2ef06ad))

## [2.14.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.14.0...v2.14.1) (2024-11-09)

### 问题修复

-   修复主题编辑器。 ([6446ebe](https://github.com/SteamClientHomebrew/Millennium/commit/6446ebe8b7d60dce828ce318a83009f9d1634a0b))

# [2.14.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.13.1...v2.14.0) (2024-11-09)

### 问题修复

-   **Linux：** 修复关闭时挂起的问题 [#142](https://github.com/SteamClientHomebrew/Millennium/issues/142) ([e8e9790](https://github.com/SteamClientHomebrew/Millennium/commit/e8e9790099c50ef804301995d56a21ade8b7295d))

### 新特性

-   为插件后端提供更好的错误日志记录 ([45433c0](https://github.com/SteamClientHomebrew/Millennium/commit/45433c03842227c80c9482d649b9aff2641c55d0))
-   **Unix：** 添加主题自动安装器和更新管理器 ([2a8a880](https://github.com/SteamClientHomebrew/Millennium/commit/2a8a8803a160f5abfd503c2a84be8371c7f13e81))

## [2.13.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.13.0...v2.13.1) (2024-11-03)

### 问题修复

-   修复启动时的竞态条件 ([b4131ef](https://github.com/SteamClientHomebrew/Millennium/commit/b4131efa0650e480ee064782e9f5b27ec4875eb2))
-   修复启动崩溃 ([b00dd37](https://github.com/SteamClientHomebrew/Millennium/commit/b00dd378e63daa976ae5e1fa0770a1133b742ee3))
-   修复启动崩溃 [#153](https://github.com/SteamClientHomebrew/Millennium/issues/153) ([256bc77](https://github.com/SteamClientHomebrew/Millennium/commit/256bc778d47e2b2428c5366310ddd725334f4bb1))

# [2.13.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.12.4...v2.13.0) (2024-11-02)

### 问题修复

-   添加文件描述和详细信息以帮助防止误报。 ([0fd35ad](https://github.com/SteamClientHomebrew/Millennium/commit/0fd35ad6e91f84b2e0119cad9e478de79eb050f1))
-   从安装程序而非 Millennium 创建调试器标志 ([652945d](https://github.com/SteamClientHomebrew/Millennium/commit/652945d0bd377e34cfef4ee7be127c74db515f5f))
-   修复 Steam 重新打开时无皮肤以及 UI 冻结的所有问题 ([6f5cd67](https://github.com/SteamClientHomebrew/Millennium/commit/6f5cd6715b6c7201c9b246ec8d887a893917d753))
-   通过互斥锁修复 std::future_error ([75dd852](https://github.com/SteamClientHomebrew/Millennium/commit/75dd852d1991e17c0aa17c34a80ad41d9036ac1a))
-   修复卸载器 bug 并改进清理 ([a923e2a](https://github.com/SteamClientHomebrew/Millennium/commit/a923e2aca843c44ff8063db5169f33be8bce8ef7))
-   完全修复插件热重载。现在插件可以随时以任意顺序加载/卸载 ([af651b5](https://github.com/SteamClientHomebrew/Millennium/commit/af651b5482044be0128b302131a2a6f31c5638ac))
-   在 Windows 上临时禁用 Millennium 的 CLI 支持。 ([02d9a76](https://github.com/SteamClientHomebrew/Millennium/commit/02d9a76e92498b52a59c1212a04d7d42a5232ebc))

### 新特性

-   能够覆盖系统强调色 ([a850936](https://github.com/SteamClientHomebrew/Millennium/commit/a850936e40688345a90646d92600cd6e506ea623))
-   为 webkit 补丁添加正则表达式支持 ([#147](https://github.com/SteamClientHomebrew/Millennium/issues/147)) ([0c87da1](https://github.com/SteamClientHomebrew/Millennium/commit/0c87da152c1e8a5a00bc787978214ba4839efe70))，关闭 [#127](https://github.com/SteamClientHomebrew/Millennium/issues/127) [#140](https://github.com/SteamClientHomebrew/Millennium/issues/140)

## [2.12.4](https://github.com/SteamClientHomebrew/Millennium/compare/v2.12.3...v2.12.4) (2024-10-11)

### 问题修复

-   修复插件示例崩溃的问题。 ([8624fab](https://github.com/SteamClientHomebrew/Millennium/commit/8624fab5942c684291edc1c0b8a090731dcd91c0))

## [2.12.3](https://github.com/SteamClientHomebrew/Millennium/compare/v2.12.2...v2.12.3) (2024-10-07)

### 问题修复

-   真正修复 CI。 ([6051ee2](https://github.com/SteamClientHomebrew/Millennium/commit/6051ee2fa4e307633cd143fced91c2507a39bf24))

## [2.12.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.12.1...v2.12.2) (2024-10-07)

### 问题修复

-   修复 CI ([966fc22](https://github.com/SteamClientHomebrew/Millennium/commit/966fc22422e1b38c6f09c81984f57b53c8445ba7))
-   修复 CI 输出路径 ([9bf0b09](https://github.com/SteamClientHomebrew/Millennium/commit/9bf0b09e3ed3c8b8c160e5f30198f86b66b9e967))
-   平台 bug 修复 ([2b63f68](https://github.com/SteamClientHomebrew/Millennium/commit/2b63f682c9e5b5d969251a2ed0b39c2d7a1f098c))
-   无需关闭并重新打开设置即可更新下拉列表中的已安装主题 ([e7303c1](https://github.com/SteamClientHomebrew/Millennium/commit/e7303c174eb6fb2f0974a6fe3a014ab60c839b08))

## [2.12.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.12.0...v2.12.1) (2024-10-06)

### 问题修复

-   修复更新器 bug。 ([acb0437](https://github.com/SteamClientHomebrew/Millennium/commit/acb0437367736cecbd5d65123e08620ed043f24b))

# [2.12.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.11.1...v2.12.0) (2024-10-06)

### 问题修复

-   检查是否安装了 jq ([#109](https://github.com/SteamClientHomebrew/Millennium/issues/109)) ([319c814](https://github.com/SteamClientHomebrew/Millennium/commit/319c81453331370ca63bc3ed8cf8227fef4712d7))
-   修复目标端口实际处于开放可用状态却被视为“被占用”的问题。[#122](https://github.com/SteamClientHomebrew/Millennium/issues/122) ([ffce333](https://github.com/SteamClientHomebrew/Millennium/commit/ffce333834b8e255c815def3b2d68d5bf4045310))
-   修复更新器未正确重启 Steam 的问题 ([2ece336](https://github.com/SteamClientHomebrew/Millennium/commit/2ece33607904656847ac1594f6e3b8a7094e5a2f))
-   防止日志文件变得过大 ([e2aa7fd](https://github.com/SteamClientHomebrew/Millennium/commit/e2aa7fd1927e1caf78628e97b25e8b1aa05ff8fc))
-   动态更新主题对话框下拉列表内容。 ([1944410](https://github.com/SteamClientHomebrew/Millennium/commit/194441091a7dfa13fd0bd2d6eadbb85a98a55dc6))

### 新特性

-   添加“webkitCSS”和“webkitJS”选项 ([019565e](https://github.com/SteamClientHomebrew/Millennium/commit/019565e60f68d51a45a20acf8a67255cd50f8ad2))
-   添加自动主题安装器 ([b732bc9](https://github.com/SteamClientHomebrew/Millennium/commit/b732bc93684753b1164154a1f4bc2ee605d4357e))
-   在 skin.json 中添加 webkit JS 选项 ([3d360a4](https://github.com/SteamClientHomebrew/Millennium/commit/3d360a4d4a98bc366b807fcd46248980a092f21a))

## [2.11.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.11.0...v2.11.1) (2024-09-01)

### 问题修复

-   修复退出 BPM 后皮肤不应用的问题 [#96](https://github.com/SteamClientHomebrew/Millennium/issues/96) ([ba9e001](https://github.com/SteamClientHomebrew/Millennium/commit/ba9e001c92f24e0d5420e41ae696789601b0285f))

# [2.11.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.10.1...v2.11.0) (2024-08-31)

### 新特性

-   主题选项选项卡 ([#94](https://github.com/SteamClientHomebrew/Millennium/issues/94)) ([cc6e339](https://github.com/SteamClientHomebrew/Millennium/commit/cc6e339ef454478c9945a8512851ff79a3a12c1b))

## [2.10.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.10.0...v2.10.1) (2024-08-28)

### 问题修复

-   修复导致启动循环的竞态条件 ([f3c9e88](https://github.com/SteamClientHomebrew/Millennium/commit/f3c9e881eca3642885eb953801dc6dcc4bcd0058))
-   修复 Unix 启动脚本路径 ([f4f2bb7](https://github.com/SteamClientHomebrew/Millennium/commit/f4f2bb7675e5e3a0ead907f69385683624624d63))

# [2.10.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.9.4...v2.10.0) (2024-08-28)

### 问题修复

-   在启动查询的插件之前检查其是否已加载 ([5fa6d99](https://github.com/SteamClientHomebrew/Millennium/commit/5fa6d998b5938c410689dbeb9bb6461425813c87))
-   减小 Linux 上的发布二进制文件体积 ([dd0600a](https://github.com/SteamClientHomebrew/Millennium/commit/dd0600ac8906d81ffc281566ea4ec839f54a2a64))
-   修复 CI ([c952fbf](https://github.com/SteamClientHomebrew/Millennium/commit/c952fbf10f0af532e86430bbc8b37c99fff44aa8))
-   修复 CLI 路径以使用更新的引用 ([59b91dd](https://github.com/SteamClientHomebrew/Millennium/commit/59b91ddd70e8593f55e3731850ce16d0eb392a48))
-   修复关闭 Steam 时的崩溃 ([4d09aa6](https://github.com/SteamClientHomebrew/Millennium/commit/4d09aa688dd31758a222f5a9d44761fcb4086e14))
-   修复边缘情况下的 SEGV ([b17146d](https://github.com/SteamClientHomebrew/Millennium/commit/b17146d3febe448c577bf19ac9107f931e93144b))
-   修复 Linux 启动问题 [#75](https://github.com/SteamClientHomebrew/Millennium/issues/75) ([dad87ba](https://github.com/SteamClientHomebrew/Millennium/commit/dad87ba8ba76f4df4ff033f14f68d2c53651a85f))
-   修复 Mac OS 支持。 ([6b9997b](https://github.com/SteamClientHomebrew/Millennium/commit/6b9997be621223c0fb1ce64c4c09aa8fc7d68f93))
-   修复导致 Millennium 卡在“Notifying frontend of backend load...”的竞态条件 ([63973b2](https://github.com/SteamClientHomebrew/Millennium/commit/63973b293cfb22f6f1803cc3e46eee8353f4b5cb))
-   修复 Windows 上的启动 bug [#76](https://github.com/SteamClientHomebrew/Millennium/issues/76) ([b86c537](https://github.com/SteamClientHomebrew/Millennium/commit/b86c537b42ae5e11bf9793b2d7ab696e9fedcd96))
-   修复 Linux 上的启动问题 ([9fcf293](https://github.com/SteamClientHomebrew/Millennium/commit/9fcf29307737bee8b1ca9473548b3958756f474d))
-   修复 Windows 上的启动问题 [#76](https://github.com/SteamClientHomebrew/Millennium/issues/76) ([aa2ade2](https://github.com/SteamClientHomebrew/Millennium/commit/aa2ade25f58da642c68b8305778d8b2619253369))
-   修复线程竞态条件 ([08ab88d](https://github.com/SteamClientHomebrew/Millennium/commit/08ab88dc37a614c965b1b6f4d83d7953a7c688a6))
-   修复 Steam 过早显示的问题 ([486e892](https://github.com/SteamClientHomebrew/Millennium/commit/486e89232140ebe0512ce921f3a32b324d8f00ea))
-   Unix 构建 bug 修复 ([0745446](https://github.com/SteamClientHomebrew/Millennium/commit/0745446a6596b0a2435ad76d0e248686eb5dcfd7))

### 新特性

-   为 Linux 提供更好、更易于查看的安装程序 ([fd27c80](https://github.com/SteamClientHomebrew/Millennium/commit/fd27c802b49c150cd8ef6f701297041a810faeea))
-   插件热重载 ([cdacaba](https://github.com/SteamClientHomebrew/Millennium/commit/cdacaba73197fd8a985ff96aaa19a8b122f5c652))
-   在“关于主题”中显示主题版本 [#87](https://github.com/SteamClientHomebrew/Millennium/issues/87) ([f99046e](https://github.com/SteamClientHomebrew/Millennium/commit/f99046e053e6a4503564b74b2e71e93c9185bd0f))
-   暂存完全可热重载的插件 ([79d4a27](https://github.com/SteamClientHomebrew/Millennium/commit/79d4a2744fb89a2b5836f013223fc2c439f82453))

### 性能改进

-   提高 Linux 上的关闭速度 ([b0a026f](https://github.com/SteamClientHomebrew/Millennium/commit/b0a026fd388cb8a706a8971312583e80c50ec072))
-   启动性能改进 ([6a138d3](https://github.com/SteamClientHomebrew/Millennium/commit/6a138d39b44e37e16a81c8b8a0be89591885e8aa))

## [2.9.5](https://github.com/SteamClientHomebrew/Millennium/compare/v2.9.4...v2.9.5) (2024-08-09)

### 问题修复

-   修复 Linux 启动问题 [#75](https://github.com/SteamClientHomebrew/Millennium/issues/75) ([dad87ba](https://github.com/SteamClientHomebrew/Millennium/commit/dad87ba8ba76f4df4ff033f14f68d2c53651a85f))
-   修复 Windows 上的启动 bug [#76](https://github.com/SteamClientHomebrew/Millennium/issues/76) ([b86c537](https://github.com/SteamClientHomebrew/Millennium/commit/b86c537b42ae5e11bf9793b2d7ab696e9fedcd96))

## [2.9.5](https://github.com/SteamClientHomebrew/Millennium/compare/v2.9.4...v2.9.5) (2024-08-09)

### 问题修复

-   修复 Linux 启动问题 [#75](https://github.com/SteamClientHomebrew/Millennium/issues/75) ([dad87ba](https://github.com/SteamClientHomebrew/Millennium/commit/dad87ba8ba76f4df4ff033f14f68d2c53651a85f))

## [2.9.4](https://github.com/SteamClientHomebrew/Millennium/compare/v2.9.3...v2.9.4) (2024-08-08)

### 问题修复

-   （Linux）权限和 bug 修复 ([56af75f](https://github.com/SteamClientHomebrew/Millennium/commit/56af75f8cee7bfd33d78badadfb3aa63cc5605ea))

## [2.9.3](https://github.com/SteamClientHomebrew/Millennium/compare/v2.9.2...v2.9.3) (2024-08-08)

### 问题修复

-   修复 Linux 上的配置路径 ([07576b9](https://github.com/SteamClientHomebrew/Millennium/commit/07576b9ea51af006eecb050039a16ccedbf6240b))

## [2.9.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.9.1...v2.9.2) (2024-08-08)

### 问题修复

-   （Linux）修复 Python 二进制路径 ([76b40ff](https://github.com/SteamClientHomebrew/Millennium/commit/76b40ffaaec77eccf99ce85a2e30cf9fe05d85b6))

## [2.9.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.9.0...v2.9.1) (2024-08-08)

### 问题修复

-   正确附带 Python 库 ([92ec03c](https://github.com/SteamClientHomebrew/Millennium/commit/92ec03c5843fb65222cf952142fe2890f9ccaa93))

## [2.9.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.9.0...v2.9.1) (2024-08-08)

### 问题修复

-   正确附带 Python 库 ([92ec03c](https://github.com/SteamClientHomebrew/Millennium/commit/92ec03c5843fb65222cf952142fe2890f9ccaa93))

# [2.9.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.8.0...v2.9.0) (2024-08-08)

### 问题修复

-   为兼容性禁用主题更新器，直至另行通知 ([6861a45](https://github.com/SteamClientHomebrew/Millennium/commit/6861a456bf868113af201f817646b075ac1c083b))
-   修复看门狗线程错误 ([cd0531b](https://github.com/SteamClientHomebrew/Millennium/commit/cd0531b44826ccb781f9286d4cb6734a5cba7844))
-   正确区分安装路径和 Steam 路径 ([41f8ca8](https://github.com/SteamClientHomebrew/Millennium/commit/41f8ca8e4b96a06a1c7bf0286bd677f492b8d766))
-   在 Unix 上移除 boxer 以避免不必要的依赖 ([6b9953a](https://github.com/SteamClientHomebrew/Millennium/commit/6b9953a81e5eac96fb7d0a1cc26c17a2f0b7d488))
-   更简单、更简洁的日志 ([0c3e90a](https://github.com/SteamClientHomebrew/Millennium/commit/0c3e90aeea94061f443cd37be69ff2fd43981900))

### 新特性

-   修复 32 位可 LD_PRELOAD 二进制文件的平台架构 ([515cb9e](https://github.com/SteamClientHomebrew/Millennium/commit/515cb9eb966c9d2adf9e5b3b2f51614b43bacabb))

# [2.8.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.7.2...v2.8.0) (2024-08-04)

### 问题修复

-   **CI：** 修复 Linux 上的依赖问题 ([7e91f54](https://github.com/SteamClientHomebrew/Millennium/commit/7e91f54d19c4b4735e5dd15fdf43ee13013865a5))

### 新特性

-   添加 Linux 安装脚本 ([950ffa8](https://github.com/SteamClientHomebrew/Millennium/commit/950ffa8eccd131d35e101f4e195a1594ecb68d3a))

## [2.7.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.7.1...v2.7.2) (2024-08-03)

### 问题修复

-   **CI：** 修复资源处理器 ([bdedd20](https://github.com/SteamClientHomebrew/Millennium/commit/bdedd20abea101f09afc512c7196466b71974356))
-   修复安装程序提取幽灵文件的问题 ([96e238e](https://github.com/SteamClientHomebrew/Millennium/commit/96e238e86d2bc4ba35d550f40a54c8d3322f3c41))
-   在 CLI 中正确将默认皮肤加入白名单 ([1d8faef](https://github.com/SteamClientHomebrew/Millennium/commit/1d8faef57bde9ca8b08578e08be0f3685f719c3c))

## [2.7.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.7.1...v2.7.2) (2024-08-03)

### 问题修复

-   修复安装程序提取幽灵文件的问题 ([96e238e](https://github.com/SteamClientHomebrew/Millennium/commit/96e238e86d2bc4ba35d550f40a54c8d3322f3c41))
-   在 CLI 中正确将默认皮肤加入白名单 ([1d8faef](https://github.com/SteamClientHomebrew/Millennium/commit/1d8faef57bde9ca8b08578e08be0f3685f719c3c))

## [2.7.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.7.0...v2.7.1) (2024-08-03)

### 问题修复

-   修复卸载器核心 ([cd5c5e3](https://github.com/SteamClientHomebrew/Millennium/commit/cd5c5e3aff4efc95516442b609d3fc4cc99fbf22))
-   仅当 CLI 尚未在 PATH 中时才添加它 ([9d794ce](https://github.com/SteamClientHomebrew/Millennium/commit/9d794ce1e0838cbfb67f705b9ae6f302e64bd426))

## [2.7.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.7.0...v2.7.1) (2024-08-03)

### 问题修复

-   修复卸载器核心 ([cd5c5e3](https://github.com/SteamClientHomebrew/Millennium/commit/cd5c5e3aff4efc95516442b609d3fc4cc99fbf22))
-   仅当 CLI 尚未在 PATH 中时才添加它 ([9d794ce](https://github.com/SteamClientHomebrew/Millennium/commit/9d794ce1e0838cbfb67f705b9ae6f302e64bd426))

## [2.7.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.7.0...v2.7.1) (2024-08-03)

### 问题修复

-   修复卸载器核心 ([cd5c5e3](https://github.com/SteamClientHomebrew/Millennium/commit/cd5c5e3aff4efc95516442b609d3fc4cc99fbf22))
-   仅当 CLI 尚未在 PATH 中时才添加它 ([9d794ce](https://github.com/SteamClientHomebrew/Millennium/commit/9d794ce1e0838cbfb67f705b9ae6f302e64bd426))

## [2.7.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.7.0...v2.7.1) (2024-08-03)

### 问题修复

-   修复卸载器核心 ([cd5c5e3](https://github.com/SteamClientHomebrew/Millennium/commit/cd5c5e3aff4efc95516442b609d3fc4cc99fbf22))
-   仅当 CLI 尚未在 PATH 中时才添加它 ([9d794ce](https://github.com/SteamClientHomebrew/Millennium/commit/9d794ce1e0838cbfb67f705b9ae6f302e64bd426))

# [2.7.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.6.1...v2.7.0) (2024-08-02)

### 新特性

-   将 Millennium CLI 添加到 PATH ([05c5fa5](https://github.com/SteamClientHomebrew/Millennium/commit/05c5fa5e9746ade1b8cce9e6cbd15dbbffaceb60))

## [2.6.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.6.0...v2.6.1) (2024-08-02)

### 问题修复

-   修复 CI 资源打包器 ([47cf6c6](https://github.com/SteamClientHomebrew/Millennium/commit/47cf6c66409ae94b4c00f1a29f4889c564378c71))

# [2.6.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.5.1...v2.6.0) (2024-08-02)

### 新特性

-   移除 LibGit2 并依赖 CI 资源 ([5db0ebd](https://github.com/SteamClientHomebrew/Millennium/commit/5db0ebd6f571007b0fa3ea66c958a67dd93e64dd))

## [2.5.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.5.0...v2.5.1) (2024-08-02)

### 问题修复

-   修复 Semantic Release 文档 ([1f1a36c](https://github.com/SteamClientHomebrew/Millennium/commit/1f1a36ce0ab10d967269055108bcded0f0a9bb7f))
-   安装 @semantic-release/changelog ([61d6356](https://github.com/SteamClientHomebrew/Millennium/commit/61d6356c29ea9fd279c069b5da86072eb4df1ec1))
-   安装 @semantic-release/git ([9e483e8](https://github.com/SteamClientHomebrew/Millennium/commit/9e483e8adb4193b6db34cd9b859f46c0bc4b86d4))

# [2.5.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.4.0...v2.5.0) (2024-08-02)

### 问题修复

-   为日志记录器模块添加时间 ([80da7fb](https://github.com/SteamClientHomebrew/Millennium/commit/80da7fba4cf03b44bef70994ded5141fce659d9c))
-   修复包管理器的“object not found”错误。 ([bb01e9c](https://github.com/SteamClientHomebrew/Millennium/commit/bb01e9cc201e5af74170033ac935586d0054d9ec))
-   在一定程度上修复插件关闭问题 ([738919c](https://github.com/SteamClientHomebrew/Millennium/commit/738919c789dab9b99df186febb910311fc264e68))
-   修复某些边缘情况下遗漏 SharedJSContext 的问题 ([364e1c0](https://github.com/SteamClientHomebrew/Millennium/commit/364e1c087f3e1f17e842c283f1ea2bda349ec6b6))
-   修复调试 Steam 时 SharedJSContext 不连接的问题。 ([1095977](https://github.com/SteamClientHomebrew/Millennium/commit/10959772484d8f255a12337c65fd54ccf75f5123))
-   修复 PC 睡眠后 Steam 冻结的问题 ([8c3dcbd](https://github.com/SteamClientHomebrew/Millennium/commit/8c3dcbd6c7d474a59fc299a975eefccd9f32f53b))
-   回退浅克隆选项，直至另行通知 ([63da377](https://github.com/SteamClientHomebrew/Millennium/commit/63da3777ded625f110e3da8e8755c2c37f5eea2f))
-   暂存插件热重载 ([7d1972a](https://github.com/SteamClientHomebrew/Millennium/commit/7d1972ab2ccdce3f348360b64c2af8bfb7b56032))
-   在 Steam 未加载时抑制连接错误（Linux） ([34b5e91](https://github.com/SteamClientHomebrew/Millennium/commit/34b5e91d2ffcdeec9d6762759e56602f645e8a7c))
-   在 Unix 上使用 Ninja 以加快构建 ([70d4a5d](https://github.com/SteamClientHomebrew/Millennium/commit/70d4a5df2d787ad1e0e5473781d576e3536d382c))

### 新特性

-   为插件添加“useBackend”能力 ([86c1943](https://github.com/SteamClientHomebrew/Millennium/commit/86c1943a9ba34e306dc6dfac3176a9ea22588690))
-   暂存 CLI 支持 ([f5cda3d](https://github.com/SteamClientHomebrew/Millennium/commit/f5cda3dde657fb8cc1ebe535ff83d27589cc5b80))
-   将套接字管道切换为单线 ([53e6978](https://github.com/SteamClientHomebrew/Millennium/commit/53e6978abf6789bb4eb5c8a93f353710e5ca4e60))

# [2.4.0](https://github.com/SteamClientHomebrew/Millennium/compare/v2.3.1...v2.4.0) (2024-07-21)

### 问题修复

-   修复 libcurl 和令人困惑的日志 ([c997a8c](https://github.com/SteamClientHomebrew/Millennium/commit/c997a8c549ab3f7c8cf9097e5137ee00eb8d664e))
-   Linux 兼容性修复。 ([dd4c227](https://github.com/SteamClientHomebrew/Millennium/commit/dd4c227cdeee58af7b415307743fffada37511d0))
-   在安装程序中正确记录终端颜色 ([892a7c8](https://github.com/SteamClientHomebrew/Millennium/commit/892a7c81c82df827c139352938c3a17f5750ec4e))
-   移除令人困惑的日志 ([cf19708](https://github.com/SteamClientHomebrew/Millennium/commit/cf197085e648b4244997ab60824c662d71ad9487))
-   移除未使用的代码 ([0606641](https://github.com/SteamClientHomebrew/Millennium/commit/0606641248428d6a85dcb20838cf497eff7b9755))

### 新特性

-   改进安装程序 ([134cce5](https://github.com/SteamClientHomebrew/Millennium/commit/134cce5fc01cfb86250e8ee5bc22342443dbe6b8))

## [2.3.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.3.0...v2.3.1) (2024-07-18)

### 新特性

-   针对 git_clone_options 更新至 libgit2@1.8.0 #64 ([6feced6](https://github.com/SteamClientHomebrew/Millennium/commit/6feced638ce16a4ceccf9cc5ac478355b54ee480))
-   由 @AHOHNMYC 在 https://github.com/SteamClientHomebrew/Millennium/pull/64 中大幅减小克隆仓库体积

### 问题修复

-   降低版本号 ([de72207](https://github.com/SteamClientHomebrew/Millennium/commit/de72207047dd3a02cbdb14ca4a4262aaf2ebe682))
-   回滚 [#66](https://github.com/SteamClientHomebrew/Millennium/issues/66) ([07bb1d6](https://github.com/SteamClientHomebrew/Millennium/commit/07bb1d6318589aa3882ead1456dccaa0b3c9ca26))
-   修复版本号 ([0581521](https://github.com/SteamClientHomebrew/Millennium/commit/05815210ffbf5d9f60c9d6108113ecbef3ca715c))
-   **安装程序：** 更详细的提示 ([4e9af5b](https://github.com/SteamClientHomebrew/Millennium/commit/4e9af5b5653559404b1726b20fed75bb3bfcac0e))
-   回退 vcpkg 基线 ([a8fe40d](https://github.com/SteamClientHomebrew/Millennium/commit/a8fe40dea4e89c9dbe39a54d6162d18538cc5063))
-   **脚本：** 安装程序 bug 修复 ([51bc183](https://github.com/SteamClientHomebrew/Millennium/commit/51bc183b05b3622750978eb17bd7498f6ad3e553))
-   **卸载程序：** 检查损坏的安装 ([f65d5eb](https://github.com/SteamClientHomebrew/Millennium/commit/f65d5eb51dfefb7e933f4e9f4c94a62f7c5a029d))

### 回滚

-   回滚 "Merge pull request [#66](https://github.com/SteamClientHomebrew/Millennium/issues/66) from AHOHNMYC/update_libgit2" ([f4fa174](https://github.com/SteamClientHomebrew/Millennium/commit/f4fa17441c54ad23f7d0c61c112bd401178d3605))

## [2.2.2](https://github.com/SteamClientHomebrew/Millennium/compare/v2.2.1...v2.2.2) (2024-07-16)

### 问题修复

-   优化 semantic release ([685cce3](https://github.com/SteamClientHomebrew/Millennium/commit/685cce311de6437e2e9db715172a6a1b892a054a))

## [2.2.1](https://github.com/SteamClientHomebrew/Millennium/compare/v2.2.0...v2.2.1) (2024-07-16)

### 问题修复

-   修复 semantic release 版本存根 ([7b436d7](https://github.com/SteamClientHomebrew/Millennium/commit/7b436d783c35c6637bfd045f5989822497867f96))
-   使用 powershell 语法 🤦 ([eb1b75b](https://github.com/SteamClientHomebrew/Millennium/commit/eb1b75b9ac5f9d0009625898ba8b8c6a930ad5c9))
