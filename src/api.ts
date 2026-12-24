import { invoke } from "@tauri-apps/api/core";

export type ProxyChoice = { kind: "default" } | { kind: "direct" } | { kind: "proxy"; id: string };
export type Status = "unknown" | "ok" | "expired";
export type AppError = { code: string; detail: string | null };

export interface Account {
  id: number;
  username: string;
  displayName: string;
  alias: string;
  note: string;
  group: string;
  avatar: string | null;
  status: Status;
  proxy: ProxyChoice;
  added: number;
  lastUsed: number | null;
  lastChecked: number | null;
  lastRefreshed: number | null;
  hasPassword: boolean;
}
export interface Proxy {
  id: string;
  name: string;
  scheme: string;
  address: string;
  user: string | null;
}
export interface Perf {
  enabled: boolean;
  fps: number | null;
  quality: number | null;
  volume: number | null;
  priority: "normal" | "belowNormal" | "low";
  texture: number | null;
  msaa: number | null;
  renderer: "default" | "d3d11" | "vulkan" | "opengl";
  graySky: boolean;
  noGrass: boolean;
  lowDetail: boolean;
}
export interface Game {
  placeId: number;
  universeId: number;
  name: string;
  icon: string | null;
  favorite: boolean;
  lastPlayed: number;
}
export interface Settings {
  theme: "system" | "light" | "dark";
  language: "id" | "en";
  hideNames: boolean;
  checkOnStart: boolean;
  autoRefresh: boolean;
  refreshDays: number;
  launchDelay: number;
  defaultProxy: string | null;
  perf: Perf;
  games: Game[];
}
export interface Snapshot {
  locked: boolean;
  hasPassword: boolean;
  accounts: Account[];
  proxies: Proxy[];
  settings: Settings;
}
export interface Added {
  added: number;
  updated: number;
  failed: AppError[];
}
export interface Server {
  id: string;
  playing: number;
  maxPlayers: number;
  fps: number | null;
  ping: number | null;
}
export interface Install {
  installed: boolean;
  launcher: string | null;
  version: string | null;
}
export type Job = "check" | "refresh" | "signOutOthers";
export type LaunchEvent =
  | { kind: "starting"; id: number; index: number; total: number }
  | { kind: "started"; id: number }
  | { kind: "failed"; id: number; error: AppError }
  | { kind: "waiting"; seconds: number }
  | { kind: "done"; started: number; failed: number };

type Patch = Partial<Pick<Account, "alias" | "note" | "group" | "proxy">> & { password?: string };

export const api = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  unlock: (password: string) => invoke<void>("unlock", { password }),
  setPassword: (current: string | null, next: string | null) => invoke<void>("set_password", { current, new: next }),
  addByLogin: (title: string, proxy: ProxyChoice, group: string) => invoke<Added>("add_by_login", { title, proxy, group }),
  addByCookies: (text: string, proxy: ProxyChoice, group: string) => invoke<Added>("add_by_cookies", { text, proxy, group }),
  importLegacy: (path: string, password: string | null) => invoke<Added>("import_legacy", { path, password }),
  update: (ids: number[], patch: Patch) => invoke<void>("update_accounts", { ids, patch }),
  move: (ids: number[], before: number | null, group: string) => invoke<void>("move_accounts", { ids, before, group }),
  remove: (ids: number[]) => invoke<void>("remove_accounts", { ids }),
  copyCookie: (id: number) => invoke<void>("copy_cookie", { id }),
  copyPassword: (id: number) => invoke<void>("copy_password", { id }),
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  cookies: (ids: number[], job: Job) => invoke<AppError[]>("cookies", { ids, job }),
  browse: (id: number) => invoke<void>("browse", { id }),
  addProxies: (text: string) => invoke<string[]>("add_proxies", { text }),
  renameProxy: (id: string, name: string) => invoke<void>("rename_proxy", { id, name }),
  removeProxy: (id: string) => invoke<void>("remove_proxy", { id }),
  testProxy: (id: string) => invoke<number>("test_proxy", { id }),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  install: () => invoke<Install>("roblox_install"),
  gameInfo: (game: string) => invoke<Game | null>("game_info", { game }),
  servers: (placeId: number, fullestFirst: boolean, cursor: string | null) =>
    invoke<{ servers: Server[]; next: string | null }>("servers", { placeId, fullestFirst, cursor }),
  favoriteGame: (placeId: number, favorite: boolean) => invoke<void>("favorite_game", { placeId, favorite }),
  forgetGame: (placeId: number) => invoke<void>("forget_game", { placeId }),
  launch: (ids: number[], game: string, job: string) => invoke<void>("launch", { ids, game, job }),
  stopLaunch: () => invoke<void>("stop_launch"),
};
