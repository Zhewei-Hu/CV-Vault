// 纯浏览器预览的本地账号实现：与 Rust 后端保持相同的接口和校验。
// 密码经 Web Crypto 加盐哈希后存 localStorage，仅用于单机预览，不是服务端安全边界。
import type { AuthSession, AuthUser } from "../types";

const USERS_KEY = "cvvault-mock-users";
const SESSIONS_KEY = "cvvault-mock-sessions";

interface MockAccount {
  user: AuthUser;
  salt: string;
  passwordHash: string;
}

function loadMap<T>(key: string): Record<string, T> {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "{}") as Record<string, T>;
  } catch {
    return {};
  }
}

function randomHex(byteLength: number): string {
  const bytes = crypto.getRandomValues(new Uint8Array(byteLength));
  return [...bytes].map((b) => b.toString(16).padStart(2, "0")).join("");
}

async function hashPassword(salt: string, password: string): Promise<string> {
  const data = new TextEncoder().encode(`cv-vault-preview-auth-v1\0${salt}\0${password}`);
  const digest = await crypto.subtle.digest("SHA-256", data);
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

function normalizeEmail(email: string): string {
  const normalized = email.trim().toLowerCase();
  const parts = normalized.split("@");
  if (parts.length !== 2 || !parts[0] || !parts[1]) {
    throw new Error("请输入有效的邮箱地址");
  }
  return normalized;
}

function validate(name: string, password: string): void {
  if (!name.trim() || name.trim().length > 30) throw new Error("姓名需为 1～30 个字符");
  if (password.length < 8 || password.length > 72) throw new Error("密码长度需为 8～72 个字符");
}

function createSession(user: AuthUser): AuthSession {
  // 纯浏览器预览没有服务端环境变量，不提供伪造的管理员权限。
  const previewUser: AuthUser = { ...user, isAdmin: false };
  const token = randomHex(32);
  const sessions = loadMap<AuthUser>(SESSIONS_KEY);
  sessions[token] = previewUser;
  localStorage.setItem(SESSIONS_KEY, JSON.stringify(sessions));
  return { token, user: previewUser };
}

export async function mockRegister(
  name: string,
  email: string,
  password: string
): Promise<AuthSession> {
  validate(name, password);
  const normalized = normalizeEmail(email);
  const users = loadMap<MockAccount>(USERS_KEY);
  if (users[normalized]) throw new Error("该邮箱已注册，请直接登录");
  const user: AuthUser = {
    id: randomHex(16),
    name: name.trim(),
    email: normalized,
    isAdmin: false
  };
  const salt = randomHex(16);
  users[normalized] = { user, salt, passwordHash: await hashPassword(salt, password) };
  localStorage.setItem(USERS_KEY, JSON.stringify(users));
  return createSession(user);
}

export async function mockLogin(email: string, password: string): Promise<AuthSession> {
  const normalized = normalizeEmail(email);
  const account = loadMap<MockAccount>(USERS_KEY)[normalized];
  if (!account || (await hashPassword(account.salt, password)) !== account.passwordHash) {
    throw new Error("邮箱或密码错误");
  }
  return createSession(account.user);
}

export function mockLogout(token: string): void {
  const sessions = loadMap<AuthUser>(SESSIONS_KEY);
  delete sessions[token];
  localStorage.setItem(SESSIONS_KEY, JSON.stringify(sessions));
}

export function mockCurrentUser(token: string): AuthUser | null {
  return loadMap<AuthUser>(SESSIONS_KEY)[token] ?? null;
}
