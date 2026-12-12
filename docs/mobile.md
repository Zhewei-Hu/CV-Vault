# 手机端开发与发布

## 架构

Web 与 App 复用 Vue；Capacitor App 通过 `VITE_API_BASE_URL` 连接云端 `cv-vault-server`。登录后服务器返回 `user.id + token`，两端使用同一账号读取同一份 SQLite 档案。设置页可查看账号 ID、服务器地址、最近同步时间并手动同步成果与个人信息。

## API 配置

- 网页：默认请求当前同源 `/api`。
- 原生 App：`.env.capacitor` 中设置 `VITE_API_BASE_URL`，不要带 `/api`。
- 当前短期试用：`http://47.114.43.238`。正式版本应改为 `https://你的域名`，并移除 Android cleartext 和 iOS ATS 的 HTTP 例外。
- 服务端通过 `CVVAULT_CORS_ORIGINS` 可追加允许的 Capacitor/自定义来源，多个来源用逗号分隔。

## Android

构建依赖位于 D 盘时，设置 `JAVA_HOME`、`ANDROID_HOME` 和 `ANDROID_SDK_ROOT`。Capacitor 7 的 Android 插件要求 Java 21。

```bash
npm ci
npm run cap:sync
cd android
./gradlew assembleDebug
```

输出：`android/app/build/outputs/apk/debug/app-debug.apk`。Debug APK 用于本人测试，不用于商店发布。安装时允许浏览器或文件管理器“安装未知来源应用”。

## iOS 构建验证

`.github/workflows/ios-build.yml` 在 macOS 上安装 CocoaPods 并做免签名模拟器编译。切换到正式 macOS/Xcode 环境也可执行：

```bash
npm run cap:sync
cd ios/App
pod install
xcodebuild -workspace App.xcworkspace -scheme App -configuration Debug \
  -destination 'generic/platform=iOS Simulator' CODE_SIGNING_ALLOWED=NO build
```

## TestFlight 签名

前提：有效 Apple Developer 账号、App Store Connect 中已创建 `com.cvvault.app` 应用记录、iOS Distribution 证书和 App Store Provisioning Profile。

在仓库 Settings → Secrets and variables → Actions 中添加以下 **Secrets**，不要把它们提交到仓库或发到聊天中：

- `APPLE_CERTIFICATE_BASE64`：Distribution `.p12` 的 Base64。
- `APPLE_CERTIFICATE_PASSWORD`：`.p12` 密码。
- `APPLE_PROVISIONING_PROFILE_BASE64`：App Store `.mobileprovision` 的 Base64。
- `APPLE_PROVISIONING_PROFILE_SPECIFIER`：描述文件名称。
- `APPLE_TEAM_ID`：Apple Developer Team ID。
- `APPLE_API_KEY_ID`：App Store Connect API Key ID。
- `APPLE_API_ISSUER_ID`：App Store Connect API Issuer ID。
- `APPLE_API_PRIVATE_KEY`：API `.p8` 文件完整文本。

Base64 可在 macOS 终端生成：

```bash
base64 -i signing.p12 -o signing-base64.txt
base64 -i cv-vault.mobileprovision -o profile-base64.txt
```

然后在 Actions → iOS Build and TestFlight → Run workflow 中将 `upload_testflight` 设为 `true`。工作流会归档、导出 IPA 并上传 TestFlight。上传后仍需在 App Store Connect 中添加测试员。

## 原生文件与照片

- 文件选择沿用 Web `<input type=file>`。
- 原生下载写入应用 Documents，并调用系统分享，覆盖 HTML、PDF、ZIP 和 JSON 备份。
- 当前 HTTP 配置只用于短期试用，不应作为长期公网方案。
