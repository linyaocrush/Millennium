# Millennium（个人修改版）

> [!NOTE]
> 本仓库是 [SteamClientHomebrew/Millennium](https://github.com/SteamClientHomebrew/Millennium) 的**个人修改版（Fork）**，并非官方仓库。
> 下方的主页、Discord 和文档链接均指向**官方**资源；本仓库与原版的区别请参见 [与原版的区别](.github/docs/FORK_DIFFERENCES.md)。

[主页](https://steambrew.app/)（官方） • [Discord](https://steambrew.app/discord)（官方） • [文档](https://docs.steambrew.app/)（官方）

用于创建和管理 Steam 客户端主题与插件的开源模组框架。

`Windows` `Linux` 

![Millennium 设置页面预览](https://github.com/user-attachments/assets/97478b09-4a98-487d-96de-e5ccb6282a73)

## 安装[^1]

安装 Millennium 只需几个步骤。更详细的指南请参见[此处](https://docs.steambrew.app/users/getting-started/installation)。

## 打包状态[^2]

Millennium 已被打包/移植到以下外部仓库。SteamClientHomebrew **仅维护部分**衍生版本，所有其他仓库均由社区维护。  

* NixOS：https://github.com/SteamClientHomebrew/Millennium/discussions/832
* Arch Linux (AUR)：https://github.com/SteamClientHomebrew/Millennium/discussions/833

可以通过 Pull Request 提交外部软件包。 

## 从源码构建[^3]

各平台的构建说明请参见 [BUILDING.md](.github/docs/BUILDING.md)。 

## 特性[^3]

* 自定义 CSS 与主题：内置 CSS 编辑器，支持实时编辑
* 插件支持，可完全掌控 Steam
* 极致优化，占用空间极小
* 注重隐私：开箱即用拦截 Steam 分析数据与崩溃报告，且不含内置遥测
* 完全便携
* 维护非常积极，大多数常见 bug 会在数小时内修复
* 属于你。按*你*想要的方式使用它。

## 语言支持[^5]

### 添加新语言区域

只有 Steam 官方支持的语言才能添加到 Millennium。
请在**“全平台支持语言（Full Platform Supported Languages）”**部分查看[列表](https://partner.steamgames.com/doc/store/localization/languages)。
以现有的[英语](./src/locales/english.json)语言区域为基础，将其放入[现有](./src/locales)语言区域中。
将文件命名为 **lang.json**，其中 *lang* 是[受支持语言列表](https://partner.steamgames.com/doc/store/localization/languages)中的**“API 语言代码”**，
并将目标文件追加到[此处](./src/typescript/frontend/utils/localization-manager.ts)的 **localizationFiles** 中。

### 更新现有语言区域

将语言区域与 [english.json](./src/locales/english.json) 进行对比，并翻译任何缺失的条目。保持键名一致，保留 `{0}` 和 `{1}` 等占位符，并在译文中保留链接和命令。现有语言区域已在 `localizationFiles` 中注册。

### 语言区域由社区管理

SteamClientHomebrew 仅维护英语语言区域。如果对英语语言区域所做的更改破坏了其他语言，贡献者有责任进行更新。

### 翻译覆盖率

各语言相对于英语的翻译覆盖率。覆盖率统计英语语言区域中键对应的非空条目数；缺失的条目将回退为英语。

尚未翻译英语语言区域近期新增内容的语言区域，这些字符串将回退为英语。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/i18n-coverage-dark.svg">
  <img alt="各语言本地化覆盖率" src=".github/assets/i18n-coverage-light.svg">
</picture>

## 赞助商[^6]

Windows 上的免费代码签名由 [SignPath.io](https://signpath.io/) 提供，证书由 [SignPath Foundation](https://signpath.org/) 提供。

[^1]: 安装和使用 Millennium
[^2]: 外部仓库打包状态
[^3]: 使用 Millennium 源码进行构建和开发
[^4]: 查看 Millennium 功能列表
[^5]: Millennium 语言支持
[^6]: 代码签名证书赞助
