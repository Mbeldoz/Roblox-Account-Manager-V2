import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { createContext, type ReactNode, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { type Account, type AppError, api, type LaunchEvent, type Settings, type Snapshot } from "./api";
import { errorText, setLanguage, t } from "./i18n";
import { type Confirm, ConfirmModal, Menu, type MenuAt } from "./ui/kit";

interface Toast {
  id: number;
  text: string;
  bad: boolean;
}

interface Store extends Snapshot {
  reload: () => Promise<void>;
  toast: (text: string, bad?: boolean) => void;
  /** Runs it and shows what went wrong, if anything. */
  run: <T>(p: Promise<T>) => Promise<T | undefined>;
  confirm: (c: Confirm) => void;
  menu: (m: MenuAt) => void;
  save: (patch: Partial<Settings>) => void;
  selected: Set<number>;
  select: (ids: Iterable<number>) => void;
  target: { game: string; job: string };
  setTarget: (t: { game: string; job: string }) => void;
  launch: LaunchEvent | null;
  /** Alias or display name, or dots while names are hidden. */
  name: (a: Account) => string;
  handle: (a: Account) => string;
}

const Ctx = createContext<Store | null>(null);

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("no store");
  return s;
}

function remembered(): { game: string; job: string } {
  try {
    const v = JSON.parse(localStorage.getItem("target") ?? "");
    return { game: String(v.game ?? ""), job: String(v.job ?? "") };
  } catch {
    return { game: "", job: "" };
  }
}

export function StoreProvider({ children, fallback }: { children: ReactNode; fallback: (error: unknown, retry: () => void) => ReactNode }) {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [error, setError] = useState<unknown>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [ask, setAsk] = useState<Confirm | null>(null);
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [target, setTargetState] = useState(remembered);
  const [launch, setLaunch] = useState<LaunchEvent | null>(null);
  const next = useRef(0);
  const saving = useRef<Promise<unknown>>(Promise.resolve());
  const current = useRef<Snapshot | null>(null);
  current.current = snap;

  const toast = useCallback((text: string, bad = false) => {
    const id = next.current++;
    setToasts((all) => [...all.slice(-3), { id, text, bad }]);
    setTimeout(() => setToasts((all) => all.filter((x) => x.id !== id)), bad ? 7000 : 3000);
  }, []);

  const reload = useCallback(async () => {
    try {
      const s = await api.snapshot();
      setSnap(s);
      setError(null);
      setSelected((old) => {
        const kept = [...old].filter((id) => s.accounts.some((a) => a.id === id));
        return kept.length === old.size ? old : new Set(kept);
      });
    } catch (e) {
      setError(e);
    }
  }, []);

  const run = useCallback(
    async <T,>(p: Promise<T>) => {
      try {
        return await p;
      } catch (e) {
        if ((e as AppError)?.code !== "cancelled") toast(errorText(e), true);
        return undefined;
      }
    },
    [toast],
  );

  useEffect(() => {
    reload();
    const subs = [
      listen("changed", reload),
      listen<AppError>("notice", (e) => toast(errorText(e.payload), true)),
      listen<LaunchEvent>("launch", ({ payload }) => {
        if (payload.kind === "failed") {
          const a = current.current?.accounts.find((x) => x.id === payload.id);
          const hidden = current.current?.settings.hideNames;
          toast(`${a && !hidden ? `${a.alias || a.displayName}: ` : ""}${errorText(payload.error)}`, true);
        } else if (payload.kind === "done") {
          setLaunch(null);
          if (payload.started) toast(t("launchDone", { n: payload.started }));
        } else if (payload.kind !== "started") setLaunch(payload);
      }),
    ];
    return () => subs.forEach((s) => void s.then((off) => off()));
  }, [reload, toast]);

  // The top layer, re-entered for each toast, or an open dialog would cover it.
  const tray = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (tray.current?.matches(":popover-open")) tray.current.hidePopover();
    if (toasts.length) tray.current?.showPopover();
  }, [toasts]);

  const settings = snap?.settings;
  if (settings) setLanguage(settings.language);
  useEffect(() => {
    if (!settings) return;
    if (settings.theme === "system") delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = settings.theme;
    // The title bar.
    getCurrentWindow().setTheme(settings.theme === "system" ? null : settings.theme).catch(console.error);
  }, [settings?.theme]);

  const save = useCallback(
    (patch: Partial<Settings>) => {
      const now = current.current;
      if (!now) return;
      const merged = { ...now, settings: { ...now.settings, ...patch } };
      current.current = merged;
      setSnap(merged);
      // In order, so an older change can't land on top of a newer one.
      saving.current = saving.current
        .then(() => api.saveSettings(merged.settings))
        .catch((e) => {
          toast(errorText(e), true);
          return reload();
        });
    },
    [reload, toast],
  );

  const value = useMemo<Store | null>(() => {
    if (!snap) return null;
    const hide = snap.settings.hideNames;
    return {
      ...snap,
      reload,
      toast,
      run,
      save,
      confirm: setAsk,
      menu: setMenu,
      selected,
      select: (ids) => setSelected(new Set(ids)),
      target,
      setTarget: (v) => {
        localStorage.setItem("target", JSON.stringify(v));
        setTargetState(v);
      },
      launch,
      name: (a) => (hide ? "••••••••" : a.alias || a.displayName || a.username),
      handle: (a) => (hide ? "@••••••" : `@${a.username}`),
    };
  }, [snap, reload, toast, run, save, selected, target, launch]);

  if (!value) return error ? fallback(error, reload) : null;
  return (
    <Ctx.Provider value={value}>
      {children}
      {ask && <ConfirmModal ask={ask} close={() => setAsk(null)} />}
      {menu && <Menu at={menu} close={() => setMenu(null)} />}
      <div ref={tray} popover="manual" className="toasts" role="status">
        {toasts.map((x) => (
          <div key={x.id} className={x.bad ? "toast bad" : "toast"}>
            {x.text}
          </div>
        ))}
      </div>
    </Ctx.Provider>
  );
}
