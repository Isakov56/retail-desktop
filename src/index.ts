/**
 * NOTE: The actual bridge code lives in retail-frontend/src/tauri/.
 * This file exists only as documentation for the pos-desktop project structure.
 *
 * The bridge files are placed inside the frontend's source tree so Vite can
 * bundle them. They are guarded by __TAURI__ checks and use dynamic imports,
 * so they have zero impact on web builds.
 *
 * Bridge files in retail-frontend/src/tauri/:
 *   - index.ts              — bootstrap (initTauriBridge)
 *   - tauri-bridge.ts       — typed invoke() wrappers
 *   - offline-interceptor.ts — axios interceptor for offline routing
 *   - network-store.ts      — Zustand store for connectivity state
 *   - ConnectionStatus.tsx   — online/offline indicator component
 */
export {};
