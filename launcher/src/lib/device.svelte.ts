import { invoke } from "@tauri-apps/api/core";

/** False on anything but the Claw 8 AI+: power, fan, charge limit and MSI rows are hidden then. */
export const device = $state({ supported: true });

if (typeof window !== "undefined") {
  invoke<boolean>("device_supported").then((ok) => (device.supported = ok !== false)).catch(() => {});
}
