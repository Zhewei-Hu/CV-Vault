<script setup lang="ts">
// 管理员账号管理：只处理账号元数据与启停状态，不读取用户个人档案。
import { computed, onMounted, ref } from "vue";
import type { ManagedUser } from "../types";
import { listManagedUsers, setManagedUserDisabled } from "../services/data";

const props = defineProps<{
  currentUserId: string;
}>();

const users = ref<ManagedUser[]>([]);
const loading = ref(true);
const refreshing = ref(false);
const busyUserId = ref("");
const errorMessage = ref("");
const message = ref("");

const activeCount = computed(() => users.value.filter((user) => !user.disabledAt).length);
const disabledCount = computed(() => users.value.length - activeCount.value);

function formatTime(value: string): string {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
}

async function loadUsers(showRefresh = false): Promise<void> {
  if (showRefresh) refreshing.value = true;
  else loading.value = true;
  errorMessage.value = "";
  try {
    users.value = await listManagedUsers();
  } catch (error) {
    errorMessage.value = error instanceof Error ? error.message : String(error);
  } finally {
    loading.value = false;
    refreshing.value = false;
  }
}

async function toggleUser(user: ManagedUser): Promise<void> {
  if (busyUserId.value || user.isAdmin || user.id === props.currentUserId) return;
  const disabling = !user.disabledAt;
  message.value = "";
  errorMessage.value = "";
  if (
    disabling &&
    !window.confirm(
      `确定禁用账号「${user.name}（${user.email}）」吗？\n\n该账号的登录会话会立即失效，但个人成果和附件不会被删除。`
    )
  ) {
    return;
  }
  busyUserId.value = user.id;
  try {
    await setManagedUserDisabled(user.id, disabling);
    users.value = await listManagedUsers();
    message.value = disabling
      ? `已禁用 ${user.name}，其个人数据仍保留`
      : `已重新启用 ${user.name}，该用户现在可以登录`;
  } catch (error) {
    errorMessage.value = error instanceof Error ? error.message : String(error);
  } finally {
    busyUserId.value = "";
  }
}

onMounted(() => loadUsers());
</script>

<template>
  <section class="panel admin-users" aria-labelledby="admin-users-title">
    <div class="admin-heading">
      <div>
        <h2 id="admin-users-title">用户管理</h2>
        <p class="notice">
          仅管理账号元数据和登录状态，不读取用户成果、附件、个人信息或 AI 密钥。
        </p>
      </div>
      <button
        class="secondary"
        type="button"
        :disabled="loading || refreshing || !!busyUserId"
        @click="loadUsers(true)"
      >
        {{ refreshing ? "刷新中…" : "刷新" }}
      </button>
    </div>

    <div class="account-stats" aria-label="账号统计">
      <span>共 {{ users.length }} 个账号</span>
      <span>正常 {{ activeCount }}</span>
      <span>已禁用 {{ disabledCount }}</span>
    </div>

    <p v-if="message" class="notice success" role="status">{{ message }}</p>
    <p v-if="errorMessage" class="notice error" role="alert">{{ errorMessage }}</p>
    <p v-if="loading" class="notice">正在读取用户列表…</p>

    <div v-else class="user-table-wrap">
      <table class="user-table">
        <caption class="sr-only">注册用户列表与账号状态</caption>
        <thead>
          <tr>
            <th scope="col">用户</th>
            <th scope="col">角色</th>
            <th scope="col">注册时间</th>
            <th scope="col">状态</th>
            <th scope="col">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="user in users" :key="user.id" :class="{ disabled: user.disabledAt }">
            <td data-label="用户">
              <strong>{{ user.name }}</strong>
              <span class="user-email">{{ user.email }}</span>
              <code class="user-id" :title="user.id">ID：{{ user.id }}</code>
            </td>
            <td data-label="角色">
              <span class="role-badge" :class="{ admin: user.isAdmin }">
                {{ user.isAdmin ? "管理员" : "普通用户" }}
              </span>
            </td>
            <td data-label="注册时间">{{ formatTime(user.createdAt) }}</td>
            <td data-label="状态">
              <span class="status-badge" :class="{ disabled: user.disabledAt }">
                {{ user.disabledAt ? "已禁用" : "正常" }}
              </span>
            </td>
            <td data-label="操作">
              <button
                v-if="!user.isAdmin && user.id !== props.currentUserId"
                class="link-btn"
                :class="{ danger: !user.disabledAt }"
                type="button"
                :disabled="!!busyUserId"
                @click="toggleUser(user)"
              >
                {{
                  busyUserId === user.id
                    ? "处理中…"
                    : user.disabledAt
                      ? "重新启用"
                      : "禁用账号"
                }}
              </button>
              <span v-else class="no-action" :title="user.isAdmin ? '管理员账号不可在此禁用' : '不能禁用当前账号'">
                不可操作
              </span>
            </td>
          </tr>
        </tbody>
      </table>
      <p v-if="!users.length" class="notice">暂无注册用户。</p>
    </div>

    <p class="admin-footnote">
      禁用不会删除任何个人数据；重新启用后，用户需要使用原邮箱和密码重新登录。
    </p>
  </section>
</template>

<style scoped>
.admin-heading {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}
.admin-heading h2 { margin-bottom: 6px; }
.admin-heading .notice { margin: 0; }
.account-stats { display: flex; flex-wrap: wrap; gap: 8px; margin: 18px 0; }
.account-stats span { padding: 5px 11px; border-radius: 999px; background: var(--primary-soft); color: var(--primary-strong); font-size: 12px; }
.success { color: var(--primary-strong); }
.user-table-wrap { overflow-x: auto; }
.user-table { width: 100%; border-collapse: collapse; font-size: 13px; }
.user-table th { padding: 10px 12px; color: var(--muted); background: rgba(124,185,168,.08); text-align: left; white-space: nowrap; }
.user-table td { padding: 13px 12px; border-bottom: 1px solid var(--border); vertical-align: middle; }
.user-table tr.disabled { opacity: .68; }
.user-table td:first-child { min-width: 220px; }
.user-table strong, .user-email, .user-id { display: block; }
.user-email { margin-top: 3px; overflow-wrap: anywhere; }
.user-id { margin-top: 4px; color: var(--muted); font-size: 10px; overflow-wrap: anywhere; }
.role-badge, .status-badge { display: inline-block; padding: 3px 9px; border-radius: 999px; background: rgba(136,118,100,.1); color: var(--muted); font-size: 12px; white-space: nowrap; }
.role-badge.admin { background: var(--warn-soft); color: var(--warn); }
.status-badge { background: var(--primary-soft); color: var(--primary-strong); }
.status-badge.disabled { background: rgba(184,111,120,.12); color: var(--danger); }
.no-action { color: var(--muted); font-size: 12px; }
.admin-footnote { margin: 16px 0 0; color: var(--muted); font-size: 12px; }
.sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip: rect(0,0,0,0); white-space: nowrap; border: 0; }
@media (max-width: 720px) {
  .admin-heading { align-items: stretch; flex-direction: column; }
  .admin-heading button { align-self: flex-start; }
  .user-table, .user-table tbody, .user-table tr, .user-table td { display: block; width: 100%; }
  .user-table thead { display: none; }
  .user-table tr { margin-bottom: 12px; padding: 10px 14px; border: 1px solid var(--border); border-radius: 12px; background: rgba(255,255,255,.45); }
  .user-table td { display: grid; grid-template-columns: 76px minmax(0,1fr); gap: 8px; padding: 6px 0; border: 0; }
  .user-table td::before { content: attr(data-label); color: var(--muted); font-size: 12px; }
  .user-table td:first-child { min-width: 0; }
}
</style>
