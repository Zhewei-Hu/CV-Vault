# 用户流程图

## 普通用户主流程

```mermaid
flowchart TD
    A[注册 / 登录] --> B[完善个人信息与证件照]
    B --> C{选择登记方式}
    C --> D[手动录入]
    C --> E[AI 对话 / 文件 / 邮件]
    D --> F[时间线维护成果]
    E --> F
    F --> G[上传或补传证明材料]
    G --> H{选择使用场景}
    H --> I[生成简历 HTML / PDF]
    H --> J[生成申请书与材料 ZIP]
    I --> K[下载或系统分享]
    J --> K
    K --> L[导出完整备份]
```

## Web 与 App 同步流程

```mermaid
flowchart LR
    A[同一账号登录] --> B[服务器返回 user.id + token]
    B --> C[Web 请求 /api]
    B --> D[Capacitor 通过 API Base URL 请求 /api]
    C --> E[(同一 SQLite 与附件目录)]
    D --> E
    E --> F[设置页查看账号 ID 和最近同步时间]
    F --> G[手动同步成果与个人信息]
```

## 管理员流程

```mermaid
flowchart TD
    A[服务器配置管理员邮箱] --> B[重启 cv-vault]
    B --> C[管理员重新登录]
    C --> D{后端计算 isAdmin}
    D -->|true| E[显示系统管理 / 用户管理]
    D -->|false| F[普通工作区]
    E --> G[查看账号列表与状态]
    G --> H[禁用普通账号]
    H --> I[后端吊销该账号全部会话]
    G --> J[重新启用账号]
    J --> K[用户使用原账号重新登录]
```

## 简历视觉模板流程

```mermaid
flowchart TD
    A[上传 XML / DOCX / PDF / 图片] --> B{模板类型}
    B -->|XML| C[经典渲染或文本 AI]
    B -->|参考文件| D[生成最多 3 张页面图]
    D --> E{模型是否支持视觉输入}
    E -->|是| F[学习版式并生成 HTML]
    E -->|否| G[提示更换视觉模型或改用 XML]
    F --> H[导出 HTML / A4 PDF]
    C --> H
```
