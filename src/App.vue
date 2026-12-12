<script setup lang="ts">
// 主界面：本地账号门禁 → 个人信息引导 → 八个工作标签页。
// 登录 token 用于重启恢复；退出后立即吊销后端会话并清空页面中的个人数据。
import { onMounted, ref } from "vue";
import type { AuthSession, AuthUser, Entry, Profile } from "./types";
import {
  backendMode,
  createEntry,
  currentAccount,
  deleteEntry,
  exportBackup,
  importBackup,
  listEntries,
  loadAuthToken,
  loadProfile,
  logoutAccount,
  saveProfile,
  clearAuthToken,
  updateEntry,
  type BackendMode
} from "./services/data";
import AuthPage from "./components/AuthPage.vue";
import EntryForm from "./components/entry/EntryForm.vue";
import Timeline from "./components/Timeline.vue";
import AIChat from "./components/AIChat.vue";
import ResumeGenerator from "./components/ResumeGenerator.vue";
import ProfileForm from "./components/ProfileForm.vue";
import Dashboard from "./components/Dashboard.vue";
import MaterialsPage from "./components/MaterialsPage.vue";
import SettingsPage from "./components/SettingsPage.vue";
import AdminUsersPage from "./components/AdminUsersPage.vue";
import { downloadText } from "./utils/download";
import AppIcon from "./components/ui/AppIcon.vue";
import { API_BASE_URL } from "./services/api";

type Tab =
  | "profile"
  | "home"
  | "timeline"
  | "form"
  | "ai"
  | "resume"
  | "materials"
  | "settings"
  | "admin";

// 界面状态
const tab = ref<Tab>("home");
const entries = ref<Entry[]>([]);
const editing = ref<Entry | null>(null);
const notice = ref("");
const profile = ref<Profile | null>(null);
/** 是否处于首次完善资料流程；账号预填姓名不等于已完成个人信息登记 */
const profileOnboarding = ref(false);

// 登录状态：authChecked 防止启动时登录页与工作区闪烁切换
const authChecked = ref(false);
const currentUser = ref<AuthUser | null>(null);
const lastSyncAt = ref("");
const syncing = ref(false);
const startupError = ref("");
const startupServer = API_BASE_URL || window.location.origin;

function markSynced(): void {
  lastSyncAt.value = new Date().toISOString();
}

/** 后端模式徽标：桌面 / 服务端（网页·手机）/ 浏览器降级 */
const mode = ref<BackendMode>("mock");
const MODE_LABELS: Record<BackendMode, string> = {
  tauri: "桌面模式 · SQLite 本地存储",
  server: "服务端模式 · 网页 / 手机共用后端",
  mock: "浏览器预览 · localStorage 降级存储"
};

/** 重新拉取时间线数据 */
async function refresh(): Promise<void> {
  entries.value = await listEntries();
}

/** 登录后的统一初始化：账号信息预填档案 → 首次使用引导 → 加载成果。 */
async function openWorkspace(): Promise<void> {
  if (!currentUser.value) return;
  let loaded = await loadProfile();
  const needsOnboarding = !loaded.name;
  profileOnboarding.value = needsOnboarding;
  if (needsOnboarding) {
    loaded = {
      ...loaded,
      name: currentUser.value.name,
      email: loaded.email || currentUser.value.email
    };
    await saveProfile(loaded);
  }
  profile.value = loaded;
  // 用预填前的状态决定引导，避免账号姓名让系统误判为已完善资料
  tab.value = needsOnboarding ? "profile" : "home";
  await refresh();
  markSynced();
}

/** Web 与 App 共用服务器账号：按服务器 user.id + token 拉取同一份档案。 */
async function onSync(): Promise<void> {
  if (syncing.value) return;
  const token = loadAuthToken();
  if (!token) {
    notice.value = "请先登录后再同步";
    return;
  }
  syncing.value = true;
  try {
    const user = await currentAccount(token);
    if (!user) throw new Error("登录已失效，请重新登录");
    currentUser.value = user;
    const [latestEntries, latestProfile] = await Promise.all([listEntries(), loadProfile()]);
    entries.value = latestEntries;
    profile.value = latestProfile;
    markSynced();
    notice.value = `已通过账号 ${user.id.slice(0, 8)}… 同步 ${latestEntries.length} 条成果`;
  } catch (error) {
    notice.value = `同步失败：${error instanceof Error ? error.message : String(error)}`;
  } finally {
    syncing.value = false;
  }
}

async function onAuthenticated(session: AuthSession): Promise<void> {
  currentUser.value = session.user;
  notice.value = "";
  await openWorkspace();
}

async function onLogout(): Promise<void> {
  const token = loadAuthToken();
  try {
    if (token) await logoutAccount(token);
  } catch {
    // 即使服务暂时不可用，也清理本地登录态，避免账号停留在共享设备上
  } finally {
    clearAuthToken();
    currentUser.value = null;
    profile.value = null;
    profileOnboarding.value = false;
    entries.value = [];
    editing.value = null;
    lastSyncAt.value = "";
    tab.value = "home";
  }
}

/** 个人信息保存：解锁标签页并跳到首页 */
function onProfileSaved(p: Profile): void {
  profile.value = p;
  profileOnboarding.value = false;
  notice.value = "个人信息已保存";
  markSynced();
  tab.value = "home";
}

/** 表单提交：编辑态走更新，否则新增；完成后回到时间线 */
async function onSubmit(entry: Entry): Promise<void> {
  if (editing.value) {
    await updateEntry(entry);
    editing.value = null;
    notice.value = "已保存修改";
  } else {
    await createEntry(entry);
    notice.value = "已录入一条成果";
  }
  await refresh();
  markSynced();
  tab.value = "timeline";
}

function onAISaved(count: number): void {
  notice.value = `AI 助手已更新 ${count} 条成果`;
  void refresh().then(markSynced);
}

function onEdit(entry: Entry): void {
  editing.value = entry;
  tab.value = "form";
}

function onCancelEdit(): void {
  editing.value = null;
  tab.value = "timeline";
}

async function onRemove(id: string): Promise<void> {
  await deleteEntry(id);
  await refresh();
  markSynced();
  notice.value = "已删除";
}

// ---------- 备份导出 / 导入 ----------

/** 导出：生成 JSON 字符串后以文件下载的方式交给用户 */
async function onExport(): Promise<void> {
  const json = await exportBackup();
  await downloadText(
    `cv-vault-backup-${new Date().toISOString().slice(0, 10)}.json`,
    json,
    "application/json;charset=utf-8"
  );
  notice.value = "备份已导出（JSON）";
}

const fileInput = ref<HTMLInputElement | null>(null);

function onImportClick(): void {
  fileInput.value?.click();
}

/** 完整覆盖导入；确认后再读取文件，取消时不产生任何修改。 */
async function onImportFile(e: Event): Promise<void> {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  const confirmed = window.confirm(
    `导入「${file.name}」将完全覆盖当前成果、个人信息和证明材料，且不会与现有档案合并。\n\n建议先导出当前备份。是否继续？`
  );
  if (!confirmed) {
    input.value = "";
    return;
  }
  try {
    if (file.size > 128 * 1024 * 1024) throw new Error("备份超过 128MB，请拆分材料后再导入");
    const summary = await importBackup(await file.text());
    notice.value =
      `已覆盖为备份内容：${summary.entries} 条成果、${summary.attachments} 份支撑材料` +
      (summary.missingAttachments ? `；${summary.missingAttachments} 份材料待补` : "") +
      (summary.profileImported ? "；个人信息已恢复" : "；个人信息为空");
    profile.value = await loadProfile();
    profileOnboarding.value = !profile.value.name;
    editing.value = null;
    await refresh();
    tab.value = profileOnboarding.value ? "profile" : "timeline";
  } catch (err) {
    notice.value = `导入失败：${String(err)}`;
  } finally {
    input.value = "";
  }
}

async function initializeApp(): Promise<void> {
  startupError.value = "";
  authChecked.value = false;
  try {
    mode.value = await backendMode();
    const token = loadAuthToken();
    if (token) {
      try {
        const user = await currentAccount(token);
        if (user) {
          currentUser.value = user;
          await openWorkspace();
        } else {
          clearAuthToken();
        }
      } catch {
        // 后端暂不可用时退回登录页，不把未校验的 token 当作已登录
        clearAuthToken();
      }
    }
  } catch (error) {
    startupError.value = error instanceof Error ? error.message : String(error);
  } finally {
    authChecked.value = true;
  }
}

onMounted(initializeApp);
</script>

<template>
  <div v-if="startupError" class="auth-loading startup-error">
    <div class="startup-card">
      <h2>暂时无法连接服务器</h2>
      <p>{{ startupError }}</p>
      <p class="startup-server">服务器：{{ startupServer }}</p>
      <button class="primary" type="button" @click="initializeApp">重新连接</button>
    </div>
  </div>

  <AuthPage v-else-if="authChecked && !currentUser" @authenticated="onAuthenticated" />

  <div v-else-if="authChecked && currentUser" class="app">
    <header class="site-header">
      <div class="brand">
        <div class="brand-logo" aria-hidden="true">
          <AppIcon name="leaf" :size="25" />
        </div>
        <div class="brand-text">
          <h1>履历保险库</h1>
          <span class="brand-sub">{{ MODE_LABELS[mode] }}</span>
        </div>
      </div>
      <div class="header-actions">
        <span class="account-label" :title="currentUser.email">
          <span class="account-dot" aria-hidden="true"></span>
          {{ currentUser.isAdmin ? "管理员 · " : "" }}{{ currentUser.name }}
        </span>
        <button class="secondary" title="导入备份" @click="onImportClick">
          <AppIcon name="import" :size="17" />
          <span class="action-label">导入备份</span>
        </button>
        <button class="secondary" title="导出备份" @click="onExport">
          <AppIcon name="export" :size="17" />
          <span class="action-label">导出备份</span>
        </button>
        <button class="secondary" title="退出登录" @click="onLogout">
          <AppIcon name="logout" :size="17" />
          <span class="action-label">退出</span>
        </button>
        <input
          ref="fileInput"
          type="file"
          accept=".json,application/json"
          class="hidden-input"
          @change="onImportFile"
        />
      </div>
    </header>

    <div class="workspace">
      <aside class="sidebar">
        <nav class="tabs" aria-label="工作区导航">
          <span class="nav-section-label">个人档案</span>
          <button :class="{ active: tab === 'profile' }" @click="tab = 'profile'">
            <span class="nav-icon"><AppIcon name="profile" /></span>
            <span>个人信息</span>
          </button>
          <template v-if="currentUser.isAdmin">
            <span class="nav-section-label nav-section-spaced">系统管理</span>
            <button :class="{ active: tab === 'admin' }" @click="tab = 'admin'">
              <span class="nav-icon"><AppIcon name="users" /></span>
              <span>用户管理</span>
            </button>
          </template>
          <template v-if="profile && !profileOnboarding">
            <span class="nav-section-label nav-section-spaced">成果与创作</span>
            <button :class="{ active: tab === 'home' }" @click="tab = 'home'">
              <span class="nav-icon"><AppIcon name="home" /></span>
              <span>首页</span>
            </button>
            <button :class="{ active: tab === 'timeline' }" @click="tab = 'timeline'">
              <span class="nav-icon"><AppIcon name="timeline" /></span>
              <span>时间线</span>
            </button>
            <button :class="{ active: tab === 'form' }" @click="tab = 'form'">
              <span class="nav-icon"><AppIcon name="form" /></span>
              <span>{{ editing ? "编辑成果" : "录入成果" }}</span>
            </button>
            <button :class="{ active: tab === 'ai' }" @click="tab = 'ai'">
              <span class="nav-icon"><AppIcon name="ai" /></span>
              <span>AI 助手</span>
            </button>
            <span class="nav-section-label nav-section-spaced">申请与输出</span>
            <button :class="{ active: tab === 'resume' }" @click="tab = 'resume'">
              <span class="nav-icon"><AppIcon name="resume" /></span>
              <span>生成简历</span>
            </button>
            <button :class="{ active: tab === 'materials' }" @click="tab = 'materials'">
              <span class="nav-icon"><AppIcon name="materials" /></span>
              <span>材料与申请</span>
            </button>
            <button :class="{ active: tab === 'settings' }" @click="tab = 'settings'">
              <span class="nav-icon"><AppIcon name="settings" /></span>
              <span>设置</span>
            </button>
          </template>
        </nav>

        <div v-if="profile && !profileOnboarding" class="sidebar-note" aria-hidden="true">
          <span class="sidebar-note-icon"><AppIcon name="sprout" :size="26" /></span>
          <p>把每一段经历，<br />种成未来的风景。</p>
        </div>
      </aside>

      <main class="workspace-main">
        <div class="sky-cloud cloud-one" aria-hidden="true"></div>
        <div class="sky-cloud cloud-two" aria-hidden="true"></div>
        <div class="sky-cloud cloud-three" aria-hidden="true"></div>
        <div class="page-content">
          <ProfileForm
            v-if="tab === 'profile'"
            :onboarding="profileOnboarding"
            @saved="onProfileSaved"
          />
          <AdminUsersPage
            v-else-if="tab === 'admin'"
            :current-user-id="currentUser.id"
          />
          <div v-else-if="tab === 'home'" class="dashboard-wrap">
            <Dashboard :entries="entries" :profile="profile" @navigate="(t) => (tab = t)" />
          </div>
          <div v-else-if="tab === 'timeline'" class="panel">
            <Timeline :entries="entries" @edit="onEdit" @remove="onRemove" />
          </div>
          <EntryForm
            v-else-if="tab === 'form'"
            :editing="editing"
            @submit="onSubmit"
            @cancel="onCancelEdit"
          />
          <AIChat
            v-else-if="tab === 'ai'"
            @saved="onAISaved"
            @open-settings="tab = 'settings'"
          />
          <SettingsPage
            v-else-if="tab === 'settings'"
            :account-id="currentUser.id"
            :last-sync-at="lastSyncAt"
            :syncing="syncing"
            @sync="onSync"
          />
          <!-- 材料页仅隐藏不销毁：切走后输入、结果和正在生成的任务都会保留。 -->
          <MaterialsPage
            v-if="profile && !profileOnboarding"
            v-show="tab === 'materials'"
          />
          <!-- 简历页仅隐藏不销毁：切换标签后 AI 生成与进度仍在后台继续。 -->
          <ResumeGenerator
            v-if="profile && !profileOnboarding"
            v-show="tab === 'resume'"
            :active="tab === 'resume'"
            :entries="entries"
          />

          <p class="notice">{{ notice }}</p>
        </div>
      </main>
    </div>
  </div>

  <div v-else class="auth-loading">正在打开履历保险库…</div>
</template>
