<script setup lang="ts">
// 轻量线性图标：只负责展示，不依赖外部图标库。
const props = withDefaults(
  defineProps<{
    name:
      | "profile"
      | "users"
      | "home"
      | "timeline"
      | "form"
      | "ai"
      | "resume"
      | "materials"
      | "settings"
      | "import"
      | "export"
      | "logout"
      | "leaf"
      | "sprout";
    size?: number;
  }>(),
  { size: 20 }
);
</script>

<template>
  <svg
    :width="props.size"
    :height="props.size"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="1.8"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <template v-if="name === 'profile'">
      <circle cx="12" cy="8" r="3.25" />
      <path d="M5.25 20c.65-4.1 3.1-6.15 6.75-6.15s6.1 2.05 6.75 6.15" />
    </template>
    <template v-else-if="name === 'users'">
      <circle cx="9" cy="8" r="3" />
      <path d="M3.5 19c.55-3.75 2.55-5.75 5.5-5.75s4.95 2 5.5 5.75M15 5.5a3 3 0 0 1 0 5.75M16 13.5c2.65.35 4.1 2.15 4.5 5" />
    </template>
    <template v-else-if="name === 'home'">
      <path d="m3.5 11.5 8.5-7 8.5 7" />
      <path d="M5.75 10.25v9.5h12.5v-9.5M9.5 19.75v-5.5h5v5.5" />
    </template>
    <template v-else-if="name === 'timeline'">
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 7v5l3.25 2M7 3.75 5.25 2.5M17 3.75l1.75-1.25" />
    </template>
    <template v-else-if="name === 'form'">
      <path d="M6 3.5h12v17H6zM9 3.5v17M12 8h3M12 11.5h3M12 15h3" />
    </template>
    <template v-else-if="name === 'ai'">
      <path d="M4 5.25h16v11.5H9.25L4 20.25z" />
      <path d="m12 8 .75 2.25L15 11l-2.25.75L12 14l-.75-2.25L9 11l2.25-.75z" />
    </template>
    <template v-else-if="name === 'resume'">
      <path d="M7 3.25h7l4 4v13.5H7zM14 3.25v4h4M10 12h5M10 15.5h5M10 8.5h1.5" />
    </template>
    <template v-else-if="name === 'materials'">
      <path d="M3.25 6.75h6.5l2 2h9v11.5h-17zM3.25 10.5h17.5" />
      <path d="M9 14.25h6" />
    </template>
    <template v-else-if="name === 'settings'">
      <circle cx="12" cy="12" r="3" />
      <path d="M12 3.5v2M12 18.5v2M3.5 12h2M18.5 12h2M5.99 5.99l1.42 1.42M16.59 16.59l1.42 1.42M18.01 5.99l-1.42 1.42M7.41 16.59l-1.42 1.42" />
      <circle cx="12" cy="12" r="7.25" stroke-dasharray="2.2 3.2" />
    </template>
    <template v-else-if="name === 'import'">
      <path d="M12 3.5v11M8 10.5l4 4 4-4M4 15.5v4h16v-4" />
    </template>
    <template v-else-if="name === 'export'">
      <path d="M12 15V4M8 8l4-4 4 4M4 15.5v4h16v-4" />
    </template>
    <template v-else-if="name === 'logout'">
      <path d="M10 4H5v16h5M14 8l4 4-4 4M8.5 12H18" />
    </template>
    <template v-else-if="name === 'leaf'">
      <path d="M19.75 4.25C12 4.5 6 7.25 6 13c0 3.5 2.5 6 6 6 5.75 0 7.75-7 7.75-14.75Z" />
      <path d="M4.25 20c2.25-5.5 6.25-8.75 12-11" />
    </template>
    <template v-else-if="name === 'sprout'">
      <path d="M12 20v-8M12 15c-5 0-7.5-2.5-7.5-7.5C9.5 7.5 12 10 12 15ZM12 12c0-5 2.5-7.5 7.5-7.5C19.5 9.5 17 12 12 12Z" />
      <path d="M7 20h10" />
    </template>
  </svg>
</template>
