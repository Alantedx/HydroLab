# HydroLab

AI706M 储氢实验采集工具。作者 Zou。Windows 10 1803 及以上或 Windows 11，x64。

[获取最新便携版](https://github.com/Alantedx/HydroLab/releases/latest) · [本仓库中的已测试 EXE](portable/HydroLab-0.6.0.exe)

## 使用

1. 运行单文件 EXE。现代界面使用系统 WebView2，兼容界面可用 `--classic` 启动。
2. 确认串口对应 AI706M，结束其他程序对该端口的占用后，点击「传感器实时状态」核对四路数据。也可通过“辅助工具”选择模拟仪器。
3. 选择记录间隔、填写试样信息，点击“开始记录”。数据保存在当前用户目录下的 HydroLab 文件夹。TXT 保存未加温度偏移的原值，毫秒时间和修正值请看 details.csv。
4. 单窗与四窗共用同一份记录。计算模式需填写试样质量与压力零点。管路、小室、大室体积分别预设为 13.1、75.1、872.7 mL，设备标定不符时请选择仅记录。

本项目尚未通过真实仪器验证。采集只发送 9600 8N1 的 AIBUS 读取请求，按地址 1 至 4 依次读取室温、反应器温度、低压和高压。使用前须对照设备核实通道、读数、单位和标定。禁止用作安全监测或控制系统。

## 曲线预览

选择计算模式并填写质量、压力零点后，启动「传感器实时状态」或「开始记录」。点击「曲线预览」可在独立窗口查看截至点击时已收到的完整采样点，窗口显示最后一个采样时间。再次点击可对照两次结果。停止后仍可查看本次曲线，质量、零点和温度偏移取自采集开始时。仅记录模式不可用。

- TPD 使用修正后的反应器温度，取首次最高温为止的升温段。若首温高于 150 ℃，从 150 ℃ 补零基线。容量峰值对应温度达到 150 ℃ 时，峰后保持平台。升温尚未达到 150 ℃ 时也可查看已有数据。
- 放氢以 LP 减零点，保留首个正压差之前一个点，从保留段起点计算分钟数。
- 吸氢以零点减 HP，从第一点计算分钟数。

负压差按零处理。预览显示计算容量（wt%），不做拟合，不改动 TXT、CSV，也不调用 Origin。

## 更新

每次启动在后台通过 HTTPS 查询 GitHub 最新正式发布。若请求失败，再查询本仓库 main 分支的 latest.json。不上传实验数据。点击最新版本查看改动，确认后用系统浏览器下载；程序不会执行下载的文件，也不会打断记录。离线可继续采集。更新功能从 v0.5.0 开始提供。

## 开发

安装 Rust MSVC 工具链及 Windows SDK。在 Visual Studio 开发者 PowerShell 中构建，确保 rc.exe 在 PATH 中，或设置 RC 环境变量指向它。

```powershell
$env:RUSTFLAGS="-C target-feature=+crt-static"
cargo test --locked --release
cargo build --locked --release --bin HydroLab
./target/release/HydroLab.exe --ui-test
```

发布前更新 Cargo.toml、Cargo.lock、latest.json 和侧栏日期，在空目录验证便携版并更新 SHA256SUMS。推送对应版本标签后，由 GitHub Actions 发布同一个测试过的文件。请勿提交实验记录。
