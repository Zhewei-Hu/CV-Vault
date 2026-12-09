// 当前浏览器中的账号作用域：只用于选择该账号的本地缓存命名空间。
// 真正的数据权限始终由后端 token 校验决定，不能信任此处的 user id。
const ACTIVE_ACCOUNT_KEY = "cvvault-active-account";
const LEGACY_CLAIMS_KEY = "cvvault-legacy-local-owners";

// 升级前保存在 localStorage 中的单账号数据，只由首个使用的账号认领。
const MIGRATED_LOCAL_KEYS = [
  "cvvault-entries",
  "cvvault-profile",
  "cvvault-skills",
  "cvvault-ai-chat",
  "cvvault-ai-config",
  "cvvault-resume-templates"
];

function legacyClaims(): Record<string, string> {
  try {
    return JSON.parse(localStorage.getItem(LEGACY_CLAIMS_KEY) ?? "{}") as Record<string, string>;
  } catch {
    return {};
  }
}

export function accountStorageKey(base: string): string {
  const userId = localStorage.getItem(ACTIVE_ACCOUNT_KEY);
  if (!userId) throw new Error("请先登录后再访问个人数据");
  return `${base}:account:${userId}`;
}

export function activateAccount(userId: string): void {
  localStorage.setItem(ACTIVE_ACCOUNT_KEY, userId);
  const claims = legacyClaims();
  let claimsChanged = false;
  for (const base of MIGRATED_LOCAL_KEYS) {
    const legacy = localStorage.getItem(base);
    if (legacy === null || claims[base]) continue;
    const target = accountStorageKey(base);
    if (localStorage.getItem(target) === null) localStorage.setItem(target, legacy);
    claims[base] = userId;
    claimsChanged = true;
  }
  if (claimsChanged) localStorage.setItem(LEGACY_CLAIMS_KEY, JSON.stringify(claims));
}

export function clearActiveAccount(): void {
  localStorage.removeItem(ACTIVE_ACCOUNT_KEY);
}
