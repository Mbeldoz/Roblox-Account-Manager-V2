// Sample data for `npm run dev` in a plain browser. Never part of a build.
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { Account, Game, Proxy, Settings } from "../api";

const HOUR = 3_600_000;
const now = Date.now();
const account = (id: number, username: string, rest: Partial<Account> = {}): Account => ({
  id, username, displayName: username, alias: "", note: "", group: "", avatar: null, status: "unknown", proxy: { kind: "default" },
  added: now, lastUsed: null, lastChecked: null, lastRefreshed: null, hasPassword: id % 2 === 1, ...rest,
});
const game = (placeId: number, name: string, rest: Partial<Game> = {}): Game => ({ placeId, universeId: placeId, name, icon: null, favorite: false, lastPlayed: 0, ...rest });

let accounts = [
  account(1001, "contoh_utama", { alias: "Utama", status: "ok", lastUsed: now - 2 * HOUR, lastChecked: now - HOUR, note: "akun main bareng teman" }),
  account(1002, "contoh_dagang", { alias: "Trading", status: "ok", lastUsed: now - 26 * HOUR, lastChecked: now - HOUR }),
  account(1003, "contoh_alt01", { group: "Alt", proxy: { kind: "proxy", id: "p1" }, lastUsed: now - 80 * HOUR }),
  account(1004, "contoh_alt02", { group: "Alt", proxy: { kind: "proxy", id: "p1" }, note: "level 45" }),
  account(1005, "contoh_alt03", { group: "Alt", status: "expired", lastChecked: now - 5 * HOUR, lastUsed: now - 300 * HOUR }),
  account(1006, "contoh_build", { group: "Build", alias: "Studio", status: "ok", lastUsed: now - 50 * HOUR, lastChecked: now - HOUR }),
];
let proxies: Proxy[] = [
  { id: "p1", name: "Singapura", scheme: "http", address: "203.0.113.10:8080", user: "demo" },
  { id: "p2", name: "203.0.113.24:1080", scheme: "socks5", address: "203.0.113.24:1080", user: null },
];
let settings: Settings = {
  theme: "dark", language: "id", hideNames: false, checkOnStart: false, autoRefresh: false, refreshDays: 14, launchDelay: 3, defaultProxy: null,
  perf: { enabled: false, fps: null, quality: null, volume: null, priority: "normal", texture: null, msaa: null, renderer: "default", graySky: false, noGrass: false, lowDetail: false },
  games: [game(1818, "Contoh: Crossroads", { favorite: true, lastPlayed: now - 2 * HOUR }), game(2222, "Contoh: Menara Obby", { lastPlayed: now - 26 * HOUR }), game(3333, "Contoh: Kota Malam", { lastPlayed: now - 90 * HOUR })],
};
const password = new URLSearchParams(location.search).has("locked");
let locked = password;
if (new URLSearchParams(location.search).has("empty")) {
  accounts = [];
  proxies = [];
  settings.games = [];
}
let stop = false;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const fail = (code: string, detail: string | null = null) => {
  throw { code, detail };
};

const commands: Record<string, (a: any) => unknown> = {
  snapshot: () => ({ locked, hasPassword: password, accounts: locked ? [] : accounts, proxies, settings }),
  unlock: async (a) => {
    await sleep(300);
    if (a.password !== "demo") fail("wrongPassword");
    locked = false;
  },
  add_by_login: async () => (await sleep(1200), fail("cancelled")),
  add_by_cookies: () => fail("noCookies"),
  update_accounts: ({ ids, patch }) => void (accounts = accounts.map((x) => (ids.includes(x.id) ? { ...x, ...patch } : x))),
  move_accounts: ({ ids, before, group }) => {
    const moved = accounts.filter((x) => ids.includes(x.id)).map((x) => ({ ...x, group }));
    const rest = accounts.filter((x) => !ids.includes(x.id));
    const at = rest.findIndex((x) => x.id === before);
    rest.splice(at < 0 ? rest.length : at, 0, ...moved);
    accounts = rest;
  },
  remove_accounts: ({ ids }) => void (accounts = accounts.filter((x) => !ids.includes(x.id))),
  cookies: async ({ ids }) => {
    await sleep(900);
    accounts = accounts.map((x) => (ids.includes(x.id) ? { ...x, status: "ok", lastChecked: Date.now() } : x));
    return [];
  },
  add_proxies: ({ text }) => {
    for (const address of text.split("\n")) proxies = [...proxies, { id: address, name: address, scheme: "http", address, user: null }];
    return ["x"];
  },
  rename_proxy: ({ id, name }) => void (proxies = proxies.map((p) => (p.id === id ? { ...p, name: name || p.address } : p))),
  remove_proxy: ({ id }) => {
    const n = accounts.filter((x) => x.proxy.kind === "proxy" && x.proxy.id === id).length;
    if (n || settings.defaultProxy === id) fail("proxyInUse", String(n));
    proxies = proxies.filter((p) => p.id !== id);
  },
  test_proxy: async ({ id }) => (await sleep(700), id === "p1" ? 84 : fail("proxyFailed")),
  save_settings: ({ settings: s }) => void (settings = { ...s, games: settings.games }),
  roblox_install: () => ({ installed: true, launcher: "Bloxstrap", version: "version-contoh" }),
  game_info: async ({ game: g }) => {
    await sleep(150);
    if (g.startsWith("@")) return null;
    return settings.games.find((x) => String(x.placeId) === g.trim()) ?? fail("badTarget");
  },
  servers: () => ({
    servers: Array.from({ length: 12 }, (_, i) => ({ id: `0000000${(i + 10).toString(16)}-aaaa-4bbb-8ccc-1234567890ab`.slice(-36), playing: 2 + i, maxPlayers: 20, fps: 59.9, ping: 40 + i * 9 })),
    next: null,
  }),
  favorite_game: ({ placeId, favorite }) => void (settings = { ...settings, games: settings.games.map((x) => (x.placeId === placeId ? { ...x, favorite } : x)) }),
  forget_game: ({ placeId }) => void (settings = { ...settings, games: settings.games.filter((x) => x.placeId !== placeId) }),
  launch: async ({ ids }) => {
    stop = false;
    (async () => {
      let started = 0;
      for (const [index, id] of ids.entries()) {
        if (stop) break;
        await emit("launch", { kind: "starting", id, index, total: ids.length });
        await sleep(900);
        started++;
        for (let s = settings.launchDelay; s > 0 && index + 1 < ids.length && !stop; s--) {
          await emit("launch", { kind: "waiting", seconds: s });
          await sleep(1000);
        }
      }
      await emit("launch", { kind: "done", started, failed: 0 });
    })();
  },
  stop_launch: () => void (stop = true),
};

mockWindows("main");
mockIPC(
  async (cmd, args) => {
    const out = await commands[cmd]?.(args);
    if (!["snapshot", "game_info", "servers", "roblox_install", "test_proxy", "launch"].includes(cmd) && cmd in commands) setTimeout(() => emit("changed"), 0);
    return out;
  },
  { shouldMockEvents: true },
);
