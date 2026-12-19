# Millennium SDK

## 简介

此库用于开发可与 [Millennium](https://github.com/SteamClientHomebrew/Millennium) 配合使用的插件。

此仓库是基于 [Decky Loader 的](https://github.com/SteamDeckHomebrew/decky-loader) 插件开发前端库（[decky-frontend-lib](https://github.com/SteamDeckHomebrew/decky-frontend-lib)）进行乐观重构的 fork。Decky Loader 是一个与本项目类似的 Steam Deck 插件加载器。Millennium 的插件加载器部分深受 Decky 启发，希望它能扩展现有 Decky 库，并为以前不受支持的 Steam 客户端部分添加功能。

话虽如此，您在开发过程中遇到的任何问题都应在此处反馈，而不是向 Decky 开发者反馈。

## 开发者与贡献者

此库专注于供开发者使用，以提供基于 Steam 客户端 React UI 中现有组件的自定义 React 组件。  
这种方法允许开发者添加 UI 元素和代码，而无需为此破坏客户端的现有 UI。  
理论上，此库也可用于扩展现有的 Steam 客户端 UI 元素，但这一点尚未经过广泛测试。

### 入门（贡献者）

1. 将仓库克隆到您喜欢的位置
2. 如果您希望添加新 UI 组件等功能，请创建一个功能分支并向原始仓库提交 PR。
3. 主分支可以接受 bug 修复/热修复。

### 入门（开发者）

如果您希望向库中添加某项功能，请通过 GitHub issue 提出请求。
