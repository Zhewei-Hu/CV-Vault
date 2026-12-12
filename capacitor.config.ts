import type { CapacitorConfig } from "@capacitor/cli";

const config: CapacitorConfig = {
  appId: "com.cvvault.app",
  appName: "履历保险库",
  webDir: "dist",
  bundledWebRuntime: false,
  android: {
    allowMixedContent: false
  },
  ios: {
    contentInset: "always"
  }
};

export default config;
