<p align="center"><b>简体中文</b> | <a href="docs/i18n/README.zh-Hant.md">繁體中文</a> | <a href="docs/i18n/README.en.md">English</a> | <a href="docs/i18n/README.ja.md">日本語</a> | <a href="docs/i18n/README.es.md">Español</a> | <a href="docs/i18n/README.vi.md">Tiếng Việt</a> | <a href="docs/i18n/README.de.md">Deutsch</a></p>

<p align="center">
  <img src="assets/icon/fengling-mark.svg" alt="风铃图标" height="108">
</p>

<h1 align="center">风铃 Fengling</h1>

<p align="center"><strong>本地智能，精准成句。</strong></p>

<p align="center">
  <a href="https://github.com/xjwzx88/fengling/releases"><img src="https://img.shields.io/github/v/release/xjwzx88/fengling?label=release" alt="release"></a>
  <a href="https://github.com/xjwzx88/fengling/actions/workflows/ci.yml?query=branch%3Afeat%2Fslim-win-android"><img src="https://img.shields.io/github/actions/workflow/status/xjwzx88/fengling/ci.yml?branch=feat%2Fslim-win-android&amp;label=CI" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue" alt="License: GPL-3.0-or-later"></a>
  <a href="https://github.com/xjwzx88/fengling/releases"><img src="https://img.shields.io/badge/Windows-10%2F11-blue" alt="Windows 10/11"></a>
  <a href="https://github.com/xjwzx88/fengling/releases"><img src="https://img.shields.io/badge/Android-8.0%2B-blue?logo=android&amp;logoColor=white" alt="Android 8.0+"></a>
</p>

风铃是一款开源、纯本地的智能拼音输入法（专注 Windows 10/11 与 Android 8.0+，基于上游 [qingjian-team/qingjian](https://github.com/qingjian-team/qingjian) 精简与定制）。整句、纠错与学习都在你的设备上完成，没有账号，不上传你的输入。

## 特色

- **端侧整句模型**：全程离线运行，默认启用纯 Rust SIMD 端侧神经重排，并可在设置的「实验功能」里下载端侧整句模型（知意 / 含章·通变）。
- **整句与纠错**：整句输入、简拼、拼写纠错与模糊音。
- **专注纯本地拼音**：支持全拼、九套双拼与模糊音（精简版移除了五笔、注音、外语方案、云联想/翻译/语音模块以及 macOS/Linux 平台外壳）。
- **记住你的习惯**：选过的词、自己造的词与常用的搭配会排到前面。
- **电脑与手机互传**：同一局域网的设备之间同步复制的文字和图片，不经过服务器。

## 下载与开始使用

| 平台 | 安装 |
|---|---|
| Windows 10 / 11 | 在 [GitHub Releases](https://github.com/xjwzx88/fengling/releases/latest) 下载安装程序，安装后在系统输入法中启用「风铃」 |
| Android 8.0+ | 在 [GitHub Releases](https://github.com/xjwzx88/fengling/releases/latest) 下载 arm64 APK；从源码构建见 [apps/android](apps/android/README.md) |

## 数据与隐私

- **无需账号，无统计上报，没有自己的服务器。**
- 拼音转换、词库、本地模型与输入习惯的学习都在本机完成，输入量与词汇记录也只存在本机。输入日志可以在设置中关闭或清空。
- 检查更新仅向 [GitHub Releases](https://github.com/xjwzx88/fengling/releases) 读取带 Ed25519 签名的版本索引，请求不带任何标识，且可在设置中关闭。

## 文档、反馈与参与开发

- [反馈问题或建议](https://github.com/xjwzx88/fengling/issues)
- 想参与开发？从[开发文档](docs/)和[开发约定](docs/contributing.md)开始。

代码采用 [GPL-3.0-or-later](LICENSE) 许可。随包数据有各自的来源与许可，见[数据来源清单](docs/design/landscape.md)。

## Star History

<p align="center">
  <a href="https://www.star-history.com/#xjwzx88/fengling&Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=xjwzx88/fengling&type=Date&theme=dark">
      <img src="https://api.star-history.com/svg?repos=xjwzx88/fengling&type=Date" alt="风铃的 GitHub Star 增长曲线" width="600">
    </picture>
  </a>
</p>
