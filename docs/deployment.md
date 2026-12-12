# 云端部署与运维

本文档对应当前实际使用的阿里云 ECS + Ubuntu + Rust/Axum + Nginx 部署。示例中的域名、邮箱、密钥和路径应按你的环境替换。

## 1. 生产架构

```text
Web / Android / iOS
→ Nginx（HTTP 80 或 HTTPS 443）
→ cv-vault-server（127.0.0.1:1421）
→ SQLite + attachments + users/<账号ID>/ai.config.json
```

主要目录：

```text
程序：/opt/cv-vault/cv-vault-server
前端：/opt/cv-vault/dist
数据：/var/lib/cv-vault
每日备份：/var/backups/cv-vault
部署记录：/opt/cv-vault/DEPLOYMENT.txt
```

## 2. 构建

建议在 Linux 构建环境或 CI 中生成对应平台二进制，不要直接使用 Windows 桌面 EXE。

```bash
npm ci
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
cargo build --release \
  --manifest-path src-tauri/Cargo.toml \
  --bin cv-vault-server
```

得到：

```text
dist/
src-tauri/target/release/cv-vault-server
```

Tauri Linux 构建需要 `icon.png`；如果上游只有 `icons/icon.ico`，可以从现有图标转换生成，不影响业务逻辑。

## 3. systemd

`/etc/systemd/system/cv-vault.service` 使用专用 `cvvault` 用户运行：

```ini
[Unit]
Description=CV Vault Server
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=cvvault
Group=cvvault
WorkingDirectory=/opt/cv-vault
Environment=CVVAULT_DATA_DIR=/var/lib/cv-vault
Environment=CVVAULT_DIST=/opt/cv-vault/dist
ExecStart=/opt/cv-vault/cv-vault-server
Restart=on-failure
RestartSec=5
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/lib/cv-vault

[Install]
WantedBy=multi-user.target
```

启动与检查：

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now cv-vault
sudo systemctl status cv-vault --no-pager
curl http://127.0.0.1:1421/api/health
```

## 4. Nginx

`/etc/nginx/sites-available/cv-vault` 将 80 端口代理到内部 1421：

```nginx
server {
    listen 80 default_server;
    listen [::]:80 default_server;
    server_name _;
    client_max_body_size 128m;

    location / {
        proxy_pass http://127.0.0.1:1421;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_connect_timeout 30s;
        proxy_send_timeout 600s;
        proxy_read_timeout 600s;
    }
}
```

启用：

```bash
sudo ln -sfn /etc/nginx/sites-available/cv-vault /etc/nginx/sites-enabled/cv-vault
sudo nginx -t
sudo systemctl enable --now nginx
sudo systemctl restart nginx
```

安全组只开放必要端口。1421 不直接对公网开放；正式版本使用域名 + HTTPS，并只开放 80/443 和受限的 SSH 22。

## 5. 环境变量

| 变量 | 用途 |
| --- | --- |
| `CVVAULT_DATA_DIR` | SQLite、附件和各账号配置的数据目录 |
| `CVVAULT_DIST` | 前端静态文件目录 |
| `CVVAULT_AI_CONFIG` | 部署级公共 AI 配置兜底路径 |
| `CVVAULT_ADMIN_EMAILS` | 管理员邮箱，多个用英文逗号分隔 |
| `CVVAULT_CORS_ORIGINS` | 额外 CORS 来源，多个用英文逗号分隔 |

管理员示例（请替换为真实邮箱）：

```bash
sudo systemctl edit cv-vault
```

```ini
[Service]
Environment=CVVAULT_ADMIN_EMAILS=owner@example.com,teammate@example.com
```

重启：

```bash
sudo systemctl daemon-reload
sudo systemctl restart cv-vault
sudo systemctl show cv-vault -p Environment
```

管理员身份由后端实时计算。配置后重新登录，网页和 App 使用同一邮箱即可显示用户管理入口。

## 6. 更新发布

更新前先备份：

```bash
sudo /usr/local/sbin/cv-vault-backup
sudo systemctl start cv-vault
```

部署新版二进制与前端后：

```bash
sudo systemctl restart cv-vault
curl http://127.0.0.1/api/health
curl -I http://127.0.0.1/assets/pdf.worker.min-yatZIOMy.mjs
curl -i http://127.0.0.1/api/admin/users
```

预期：

- 健康检查返回 `ok`；
- PDF.js Worker 返回 `text/javascript`；
- 无 token 的管理员接口返回 `401`。

**不要修改 `CVVAULT_DATA_DIR` 到新的空目录，也不要用新备份覆盖当前档案。**

## 7. 备份与恢复

每日 03:17 执行 `/usr/local/sbin/cv-vault-backup`，备份到 `/var/backups/cv-vault`，保留 7 天。备份包含数据库、附件和账号 AI 配置，目录仅 root 可读。

还应定期：

1. 在应用中导出各账号完整 JSON 备份；
2. 下载到服务器之外的设备；
3. 做一次恢复验证；
4. 服务器到期或释放前完成最终导出。

## 8. Capacitor 与 CORS

原生 App 使用：

```text
VITE_API_BASE_URL=https://你的域名
```

不要携带 `/api`。构建时使用：

```bash
npm run cap:sync
```

服务端已允许常见 Capacitor 来源；自定义来源通过 `CVVAULT_CORS_ORIGINS` 追加。网页和 API 同源时无需额外 CORS。

正式 HTTPS 后，应移除：

- `capacitor.config.ts` 中的 `allowMixedContent: true`；
- Android `usesCleartextTraffic`；
- iOS ATS 的 HTTP 例外。

## 9. 当前试用环境说明

当前短期入口：

- Web：`http://47.114.43.238`
- Android：`http://47.114.43.238/cv-vault-debug.apk`
- 私有备用：`https://cv-vault-prod.tailb667e9.ts.net`

HTTP 只是用户明确接受的短期试用，不是长期安全方案。正式公网发布前应完成 HTTPS、慢哈希、限流、会话过期、注册保护和安全审计。

## 10. SSH 协作

服务器使用 `ecs-user`，不要为队友开放 root 密码登录。推荐每名队友生成独立 SSH 公钥，由管理员添加到：

```text
/home/ecs-user/.ssh/authorized_keys
```

私钥和 passphrase 不得写入仓库或聊天中。部署文档、AI Key、签名证书和用户数据库也不得提交到公开仓库。
