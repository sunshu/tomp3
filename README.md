<p align="center">
  <img src="assets/logo.svg" width="128" alt="toMP3 logo" />
</p>

<h1 align="center">toMP3</h1>

<p align="center">把视频拖进来，得到 MP3。支持 Windows 和 Linux 的桌面小工具。</p>

<p align="center">
  <a href="https://github.com/sunshu/tomp3/actions/workflows/ci.yml"><img src="https://github.com/sunshu/tomp3/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/sunshu/tomp3/releases/latest"><img src="https://img.shields.io/github/v/release/sunshu/tomp3?label=%E4%B8%8B%E8%BD%BD" alt="下载" /></a>
</p>

<p align="center">
  <img src="docs/screenshots/main.png" width="720" alt="toMP3 主界面" />
</p>

## 功能

- **拖进来就能转**：把视频拖到窗口里，或者点“添加视频”，支持一次处理一批文件
- **右键菜单**：勾选“添加到右键菜单”后，在文件管理器里右键视频，选“用 toMP3 提取音频”就能打开；再取消勾选就会移除
- **不覆盖、不动原文件**：同名 MP3 已存在时，默认跳过，也可以选自动重命名或覆盖。原视频永远不会被修改
- **多音轨**：视频有多条音轨时，可以给每个文件单独选择用哪一条
- **音质可选**：VBR V0 / V2 / V4，或 CBR 320 / 192 / 128 kbps，默认 V2（约 190 kbps）
- **并行转换**：可以同时转 1/2/4/8 个文件，每个文件都有进度条，也能单独取消
- **体积小**：自带精简版 ffmpeg，只保留提取音频需要的部分，几 MB 而已，完整版有 100 多 MB

支持的格式：

| 类型 | 格式 |
|---|---|
| 视频容器 | mp4、m4v、mov、mkv、webm、avi、flv、wmv/asf、ts/m2ts、mpg/vob、3gp、rm/rmvb、ogv、mxf、dv、wtv |
| 音频编码 | AAC、MP3、MP2、AC3、E-AC3、DTS、TrueHD、Opus、Vorbis、FLAC、ALAC、APE、WavPack、WMA（含 Pro/Lossless）、AMR、Cook、PCM 等 |

## 下载安装

到 [Releases](https://github.com/sunshu/tomp3/releases/latest) 下载对应的文件：

| 系统 | 文件 | 说明 |
|---|---|---|
| Windows 10/11 | `toMP3_x.y.z_x64-setup.exe` | 安装版，装在当前用户下，不需要管理员权限 |
| Windows 10/11 | `toMP3_x.y.z_x64_portable.zip` | 免安装版，解压后运行 `toMP3.exe` |
| Debian / Ubuntu | `toMP3_x.y.z_amd64.deb` | `sudo apt install ./toMP3_x.y.z_amd64.deb` |
| 其他 Linux | `toMP3_x.y.z_amd64.AppImage` | `chmod +x` 后直接运行 |

> 安装包目前没有代码签名。Windows 第一次运行时可能弹出 SmartScreen 提示，点“更多信息”再点“仍要运行”即可。

## 使用

1. 打开 toMP3，把视频拖进窗口，或者点“添加视频”
2. 按需调整输出位置、音质、同名文件的处理方式
3. 点“开始转换”。完成后点“打开位置”，就能跳到生成的 MP3

也可以把视频直接拖到 toMP3 的图标上。

### 右键菜单

在设置栏勾选“添加到右键菜单”即可，取消勾选就会移除。只修改当前用户的配置，不需要管理员权限。

- **Windows**：写入 `HKCU\Software\Classes\SystemFileAssociations\.<扩展名>\shell\toMP3`。Windows 11 上这个菜单在“显示更多选项”里。卸载程序时会自动清理
- **Linux**：支持 GNOME Files（Nautilus，在“脚本”子菜单里）、Nemo 和 Dolphin（KDE 5/6）。配置文件写在 `~/.local/share/` 下

一次选中多个视频再右键也没问题，所有文件都会进入同一个窗口。

## 从源码构建

需要：Node 22+、Rust stable、Docker（用来编译精简版 ffmpeg）。Linux 上还需要 [Tauri 的系统依赖](https://v2.tauri.app/start/prerequisites/#linux)。

```powershell
npm install

# 编译精简版 ffmpeg，产物放到 src-tauri/binaries/
.\ffmpeg-build\build.ps1                    # 两个平台都编
.\ffmpeg-build\build.ps1 -Target windows    # 只编一个平台

npm run tauri dev      # 开发模式运行
npm run tauri build    # 打包
```

国内网络慢的话，可以让 Docker 用国内镜像源，并且不走代理：

```powershell
$env:TOMP3_APK_MIRROR = 'https://mirrors.ustc.edu.cn'
$env:TOMP3_APT_MIRROR = 'mirrors.ustc.edu.cn'
.\ffmpeg-build\build.ps1 -NoProxy
```

如果没有设 `-NoProxy`，脚本会把 `HTTP_PROXY`/`HTTPS_PROXY` 传给 Docker，并自动把 `127.0.0.1` 换成 `host.docker.internal`。

想支持更多格式，就编辑 `ffmpeg-build/build-ffmpeg.sh` 里的 `DEMUXERS`、`DECODERS`、`PARSERS` 列表，然后重新编译。

### 测试

```powershell
# 生成测试视频：需要一个完整版 ffmpeg，用来生成 20 多种格式和带特殊字符的文件名
.\scripts\gen-testdata.ps1 -Ffmpeg C:\path\to\full\ffmpeg.exe

cd src-tauri
$env:TOMP3_FFMPEG = "$PWD\binaries\tomp3-ffmpeg-x86_64-pc-windows-msvc.exe"
cargo test --lib    # 单元测试，以及用测试视频跑的端到端测试
```

### CI/CD

每次推送和 PR 都会触发 [GitHub Actions](.github/workflows/ci.yml)：

1. 在 Docker 里编译两个平台的精简版 ffmpeg（有缓存，只有 `ffmpeg-build/` 改动时才会重新编译）
2. 用完整版 ffmpeg 生成测试视频
3. 在 Windows 和 Ubuntu 22.04 上跑测试：用精简版 ffmpeg 把每个测试视频都转一遍
4. 打包 NSIS 安装包、免安装 zip、deb、AppImage，并上传为构建产物

发布新版本：先修改 `src-tauri/tauri.conf.json` 和 `package.json` 里的版本号，然后推送标签。CI 会自动创建 Release 并上传安装包。

```bash
git tag v0.1.0
git push origin v0.1.0
```

## 项目结构

```
src/                    前端（原生 TypeScript + Vite）
src-tauri/
  src/ffmpeg.rs         解析 ffmpeg 输出、决定输出文件名（纯函数）
  src/runner.rs         调用 ffmpeg 进程、读取进度、处理取消
  src/context_menu.rs   添加和移除右键菜单（Windows 注册表 / Linux 文件管理器）
  src/lib.rs            提供给前端调用的 Tauri 命令、单实例
  windows/hooks.nsh     卸载时清理右键菜单
ffmpeg-build/           精简版 ffmpeg 的编译脚本（Docker）
scripts/                生成测试视频
assets/logo.svg         Logo 源文件（用 `npx tauri icon assets/logo.svg` 重新生成图标）
```

## 许可

FFmpeg 使用 LGPL 2.1+，LAME 3.100 使用 LGPL 2+；构建时禁用了 LAME 中 GPL 许可的 MP3 解码器。详见 [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt)。
