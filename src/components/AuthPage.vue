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
        <p class="privacy-note">每个账号拥有独立档案。账号与数据保存在当前本机或你启动的私有服务中，请勿将服务直接暴露到公网。</p>
      </form>
    </section>
  </main>
</template>

<style scoped>
.auth-page {
  min-height: 100vh;
  display: grid;
  grid-template-columns: minmax(0, 1.1fr) minmax(400px, 0.9fr);
  background: var(--panel);
}
.auth-hero {
  display: flex;
  flex-direction: column;
  padding: 38px clamp(36px, 7vw, 100px);
  color: var(--text);
  background:
    radial-gradient(ellipse at 77% 16%, rgba(255, 255, 255, 0.55) 0 7%, transparent 7.5%),
    radial-gradient(ellipse at 25% 35%, rgba(255, 255, 255, 0.34) 0 9%, transparent 9.5%),
    radial-gradient(ellipse at 85% 100%, rgba(124, 185, 168, 0.3), transparent 46%),
    linear-gradient(155deg, #b4e4f5, #dce9d6 56%, #f4e4bc);
}
.auth-brand { display: flex; align-items: center; gap: 12px; font-size: 20px; font-weight: 650; }
.auth-logo { display: grid; place-items: center; width: 44px; height: 44px; color: #fffdf5; border: 2px solid rgba(255,255,255,.45); border-radius: 50%; background: linear-gradient(145deg, var(--color-sky-teal), var(--primary-strong)); font-size: 15px; letter-spacing: 1px; transform: rotate(-4deg); }
.hero-copy { margin: auto 0; max-width: 580px; }
.eyebrow { color: var(--primary-strong); font-size: 11px; letter-spacing: 2px; }
.hero-copy h1 { margin: 18px 0; color: var(--text); font-size: clamp(32px, 4vw, 52px); font-weight: 600; line-height: 1.25; letter-spacing: -1px; }
.hero-copy > p:not(.eyebrow) { max-width: 510px; color: #75634f; font-size: 16px; line-height: 1.9; }
.hero-copy ul { list-style: none; padding: 0; margin: 34px 0 0; display: grid; gap: 15px; color: var(--text); font-size: 14px; }
.hero-copy li { display: flex; align-items: center; gap: 14px; }
.hero-copy li span { color: #b97850; font-size: 11px; font-variant-numeric: tabular-nums; }
.hero-foot { margin: 0; color: var(--primary-strong); font-size: 12px; }
.auth-form-wrap { display: grid; place-items: center; padding: 32px; background: rgba(244, 228, 188, 0.28); }
.auth-card { width: min(100%, 400px); padding: 34px; border: 2px solid var(--card-border); border-radius: 24px; background: rgba(255, 250, 240, 0.9); box-shadow: var(--shadow-card); }
.auth-tabs { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; padding: 4px; margin-bottom: 28px; border-radius: 999px; background: rgba(244, 228, 188, 0.55); }
.auth-tabs button { border: 0; border-radius: 999px; padding: 9px; color: var(--muted); background: transparent; cursor: pointer; transition: all 400ms ease-in-out; }
.auth-tabs button.active { color: var(--primary-strong); background: rgba(255,250,240,.9); box-shadow: 0 2px 8px rgba(90,74,58,.08); font-weight: 600; }
.auth-card h2 { margin: 0 0 8px; font-size: 25px; color: var(--text); }
.auth-subtitle { margin: 0 0 26px; color: var(--muted); font-size: 13px; }
.auth-card > label { display: block; margin-bottom: 17px; color: var(--text); font-size: 13px; font-weight: 550; }
.auth-card input { margin-top: 7px; padding: 11px 13px; border-color: var(--card-border); border-radius: 14px; }
.auth-card input:focus { outline: 3px solid rgba(124,185,168,.14); border-color: var(--color-sage); }
.auth-submit { width: 100%; margin-top: 5px; padding: 11px; border: 2px solid rgba(95,148,130,.25); border-radius: 999px; color: #fffdf5; background: linear-gradient(180deg, var(--color-sky-teal), var(--primary-strong)); box-shadow: 0 8px 20px rgba(124,185,168,.24); font-size: 14px; font-weight: 600; cursor: pointer; transition: all 500ms ease-in-out; }
.auth-submit:hover:not(:disabled) { box-shadow: 0 12px 28px rgba(124,185,168,.3); transform: translateY(-3px) scale(1.01) rotate(.8deg); }
.auth-submit:disabled { opacity: .6; cursor: wait; }
.auth-error { padding: 9px 11px; border-radius: 12px; color: #a85662; background: #f9e6e3; font-size: 12px; }
.privacy-note { margin: 20px 0 0; color: var(--muted); font-size: 11px; line-height: 1.7; text-align: center; }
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
