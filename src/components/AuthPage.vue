<script setup lang="ts">
// 登录 / 注册页：产品价值介绍与账号表单分栏，模拟成熟网站的入口结构。
// 注册成功后自动登录，姓名和邮箱由 App.vue 预填到个人信息档案。
import { ref } from "vue";
import type { AuthSession } from "../types";
import { loginAccount, registerAccount, storeAuthSession } from "../services/data";

const emit = defineEmits<{
  (e: "authenticated", session: AuthSession): void;
}>();

const mode = ref<"login" | "register">("login");
const name = ref("");
const email = ref("");
const password = ref("");
const confirmation = ref("");
const pending = ref(false);
const error = ref("");

function switchMode(next: "login" | "register"): void {
  mode.value = next;
  error.value = "";
  password.value = "";
  confirmation.value = "";
}

async function submit(): Promise<void> {
  if (pending.value) return;
  if (mode.value === "register" && password.value !== confirmation.value) {
    error.value = "两次输入的密码不一致";
    return;
  }
  pending.value = true;
  error.value = "";
  try {
    const session =
      mode.value === "register"
        ? await registerAccount(name.value, email.value, password.value)
        : await loginAccount(email.value, password.value);
    storeAuthSession(session);
    emit("authenticated", session);
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    pending.value = false;
  }
}
</script>

<template>
  <main class="auth-page">
    <section class="auth-hero">
      <div class="auth-brand"><span class="auth-logo">CV</span>履历保险库</div>
      <div class="hero-copy">
        <p class="eyebrow">YOUR ACHIEVEMENTS, ALWAYS READY</p>
        <h1>把大学里的每一步，<br />变成随时可用的履历。</h1>
        <p>集中保存竞赛、科研、证书与实习证明，让 AI 帮你整理，在保研、评奖和求职时直接使用。</p>
        <ul>
          <li><span>01</span> AI 对话登记，资料卡随时修改</li>
          <li><span>02</span> 证明材料本地保存，一键打包</li>
          <li><span>03</span> 一份档案，生成不同场景的简历</li>
        </ul>
      </div>
      <p class="hero-foot">本地优先 · 数据由你掌握 · 桌面 / 网页 / 手机</p>
    </section>

    <section class="auth-form-wrap">
      <form class="auth-card" @submit.prevent="submit">
        <div class="auth-tabs" role="tablist">
          <button type="button" :class="{ active: mode === 'login' }" @click="switchMode('login')">登录</button>
          <button type="button" :class="{ active: mode === 'register' }" @click="switchMode('register')">注册</button>
        </div>
        <h2>{{ mode === "login" ? "欢迎回来" : "创建你的档案账号" }}</h2>
        <p class="auth-subtitle">
          {{ mode === "login" ? "登录后继续维护你的个人履历。" : "只需一分钟，之后不必重复填写基本信息。" }}
        </p>

        <label v-if="mode === 'register'">
          姓名
          <input v-model="name" autocomplete="name" placeholder="你的真实姓名" required maxlength="30" />
        </label>
        <label>
          邮箱
          <input v-model="email" type="email" autocomplete="email" placeholder="name@example.com" required />
        </label>
        <label>
          密码
          <input
            v-model="password"
            type="password"
            :autocomplete="mode === 'login' ? 'current-password' : 'new-password'"
            placeholder="至少 8 个字符"
            required
            minlength="8"
            maxlength="72"
          />
        </label>
        <label v-if="mode === 'register'">
          确认密码
          <input v-model="confirmation" type="password" autocomplete="new-password" placeholder="再次输入密码" required />
        </label>

        <p v-if="error" class="auth-error" role="alert">{{ error }}</p>
        <button class="auth-submit" type="submit" :disabled="pending">
          {{ pending ? "请稍候…" : mode === "login" ? "登录" : "注册并进入" }}
        </button>
        <p class="privacy-note">账号保存在当前本机或你启动的私有服务中。当前版本为个人档案模式，不用于公网多人共享。</p>
      </form>
    </section>
  </main>
</template>

<style scoped>
.auth-page {
  min-height: 100vh;
  display: grid;
  grid-template-columns: minmax(0, 1.1fr) minmax(400px, 0.9fr);
  background: #fff;
}
.auth-hero {
  display: flex;
  flex-direction: column;
  padding: 38px clamp(36px, 7vw, 100px);
  color: #fff;
  background: radial-gradient(circle at 80% 15%, rgba(96, 165, 250, 0.35), transparent 32%), linear-gradient(145deg, #172554, #1d4ed8 68%, #3b82f6);
}
.auth-brand { display: flex; align-items: center; gap: 12px; font-size: 20px; font-weight: 650; }
.auth-logo { display: grid; place-items: center; width: 42px; height: 42px; border: 1px solid rgba(255,255,255,.35); border-radius: 12px; background: rgba(255,255,255,.14); font-size: 15px; letter-spacing: 1px; }
.hero-copy { margin: auto 0; max-width: 580px; }
.eyebrow { color: #bfdbfe; font-size: 11px; letter-spacing: 2px; }
.hero-copy h1 { margin: 18px 0; font-size: clamp(32px, 4vw, 52px); line-height: 1.25; letter-spacing: -1px; }
.hero-copy > p:not(.eyebrow) { max-width: 510px; color: #dbeafe; font-size: 16px; line-height: 1.9; }
.hero-copy ul { list-style: none; padding: 0; margin: 34px 0 0; display: grid; gap: 15px; color: #eff6ff; font-size: 14px; }
.hero-copy li { display: flex; align-items: center; gap: 14px; }
.hero-copy li span { color: #93c5fd; font-size: 11px; font-variant-numeric: tabular-nums; }
.hero-foot { margin: 0; color: #bfdbfe; font-size: 12px; }
.auth-form-wrap { display: grid; place-items: center; padding: 32px; background: #f8fafc; }
.auth-card { width: min(100%, 400px); padding: 34px; border: 1px solid #e2e8f0; border-radius: 18px; background: #fff; box-shadow: 0 18px 45px rgba(15, 23, 42, 0.08); }
.auth-tabs { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; padding: 4px; margin-bottom: 28px; border-radius: 10px; background: #f1f5f9; }
.auth-tabs button { border: 0; border-radius: 7px; padding: 9px; color: #64748b; background: transparent; cursor: pointer; }
.auth-tabs button.active { color: #1d4ed8; background: #fff; box-shadow: 0 1px 4px rgba(15,23,42,.1); font-weight: 600; }
.auth-card h2 { margin: 0 0 8px; font-size: 25px; color: #0f172a; }
.auth-subtitle { margin: 0 0 26px; color: #64748b; font-size: 13px; }
.auth-card > label { display: block; margin-bottom: 17px; color: #334155; font-size: 13px; font-weight: 550; }
.auth-card input { margin-top: 7px; padding: 11px 12px; border-color: #dbe2ea; border-radius: 8px; }
.auth-card input:focus { outline: 3px solid #dbeafe; border-color: #3b82f6; }
.auth-submit { width: 100%; margin-top: 5px; padding: 12px; border: 0; border-radius: 9px; color: #fff; background: #2563eb; font-size: 14px; font-weight: 600; cursor: pointer; }
.auth-submit:hover { background: #1d4ed8; }
.auth-submit:disabled { opacity: .6; cursor: wait; }
.auth-error { padding: 9px 11px; border-radius: 7px; color: #b91c1c; background: #fef2f2; font-size: 12px; }
.privacy-note { margin: 20px 0 0; color: #94a3b8; font-size: 11px; line-height: 1.7; text-align: center; }
@media (max-width: 800px) {
  .auth-page { grid-template-columns: 1fr; }
  .auth-hero { min-height: auto; padding: 24px; }
  .hero-copy { margin: 48px 0; }
  .hero-copy h1 { font-size: 32px; }
  .hero-copy ul, .hero-foot { display: none; }
  .auth-form-wrap { padding: 24px 16px 40px; }
  .auth-card { padding: 24px; }
}
</style>
