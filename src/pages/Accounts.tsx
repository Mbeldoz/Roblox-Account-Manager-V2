import { AppWindow, AtSign, Cookie, Copy, FolderInput, Globe, Hash, KeyRound, Link, LogOut, MoreHorizontal, Pencil, Plus, RefreshCw, Search, ShieldCheck, Trash2, X } from "lucide-react";
import { type DragEvent, type MouseEvent, useMemo, useRef, useState } from "react";
import { type Account, type AppError, api, type Job } from "../api";
import { ago, errorText, t } from "../i18n";
import { useStore } from "../store";
import { Avatar, Button, Checkbox, IconButton, type MenuItem } from "../ui/kit";
import { AddAccount } from "./AddAccount";
import { EditAccount, NewGroup } from "./EditAccount";
import { LaunchPanel } from "./LaunchPanel";

export function AccountsPage() {
  const s = useStore();
  const { accounts, selected, select, run, toast, confirm } = s;
  const [query, setQuery] = useState("");
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<number | null>(null);
  const [grouping, setGrouping] = useState<number[] | null>(null);
  const [busy, setBusy] = useState<Set<number>>(new Set());
  const [drop, setDrop] = useState<string | null>(null);
  const anchor = useRef<number | null>(null);
  const dragged = useRef<number[]>([]);

  const q = query.trim().toLowerCase();
  const shown = useMemo(
    () => (q ? accounts.filter((a) => [a.username, a.displayName, a.alias, a.note, a.group, String(a.id)].some((x) => x.toLowerCase().includes(q))) : accounts),
    [accounts, q],
  );
  const groups = useMemo(() => {
    const m = new Map<string, Account[]>();
    for (const a of shown) m.set(a.group, [...(m.get(a.group) ?? []), a]);
    return [...m];
  }, [shown]);
  const order = groups.flatMap(([, list]) => list.map((a) => a.id));
  const groupNames = [...new Set(accounts.map((a) => a.group).filter(Boolean))];

  const pick = (e: MouseEvent, id: number, toggle: boolean) => {
    if (e.shiftKey && anchor.current !== null && order.includes(anchor.current)) {
      const [a, b] = [order.indexOf(anchor.current), order.indexOf(id)].sort((x, y) => x - y) as [number, number];
      return select([...selected, ...order.slice(a, b + 1)]);
    }
    anchor.current = id;
    if (!toggle && !e.ctrlKey && !e.metaKey) return select(selected.size === 1 && selected.has(id) ? [] : [id]);
    const next = new Set(selected);
    if (!next.delete(id)) next.add(id);
    select(next);
  };

  const job = async (ids: number[], kind: Job) => {
    setBusy((b) => new Set([...b, ...ids]));
    const failed = await run<AppError[]>(api.cookies(ids, kind));
    setBusy((b) => new Set([...b].filter((id) => !ids.includes(id))));
    if (!failed) return;
    if (failed[0]) toast(t("jobFailed", { n: failed.length, why: errorText(failed[0]) }), true);
    else toast(t("jobDone", { n: ids.length }));
  };
  const copy = async (text: string) => {
    if ((await run(api.copyText(text).then(() => true))) === true) toast(t("copied"));
  };
  const askRemove = (ids: number[]) =>
    confirm({ title: t("removeTitle", { n: ids.length }), text: t("removeText"), action: t("remove"), danger: true, run: () => void run(api.remove(ids)) });
  const askRefresh = (ids: number[]) =>
    confirm({ title: t("refreshTitle", { n: ids.length }), text: t("refreshText"), action: t("refreshDo"), run: () => void job(ids, "refresh") });

  const groupItems = (ids: number[]): MenuItem[] => {
    const now = new Set(accounts.filter((a) => ids.includes(a.id)).map((a) => a.group));
    return [
      { heading: t("moveToGroup") },
      ...["", ...groupNames].map((g) => ({ label: g || t("noGroup"), checked: now.size === 1 && now.has(g), run: () => void run(api.update(ids, { group: g })) })),
      { label: t("newGroup"), icon: <Plus size={16} />, run: () => setGrouping(ids) },
    ];
  };

  const openMenu = (e: MouseEvent, a: Account) => {
    e.preventDefault();
    e.stopPropagation();
    const at = { x: e.clientX, y: e.clientY };
    const many = selected.has(a.id) && selected.size > 1;
    const ids = many ? order.filter((id) => selected.has(id)) : [a.id];
    if (!many) select([a.id]);
    const one: MenuItem[] = [
      { label: t("openBrowser"), icon: <AppWindow size={16} />, run: () => void run(api.browse(a.id)) },
      { label: t("editAccount"), icon: <Pencil size={16} />, run: () => setEditing(a.id) },
    ];
    const copies: MenuItem[] = [
      "line",
      { label: t("copyUsername"), icon: <AtSign size={16} />, run: () => void copy(a.username) },
      ...(a.hasPassword
        ? [
            {
              label: t("copyPassword"),
              icon: <KeyRound size={16} />,
              run: async () => {
                if ((await run(api.copyPassword(a.id).then(() => true))) === true) toast(t("copied"));
              },
            },
          ]
        : []),
      { label: t("copyId"), icon: <Hash size={16} />, run: () => void copy(String(a.id)) },
      { label: t("copyProfile"), icon: <Link size={16} />, run: () => void copy(`https://www.roblox.com/users/${a.id}/profile`) },
      {
        label: t("copyCookie"),
        icon: <Copy size={16} />,
        run: () =>
          confirm({
            title: t("cookieTitle"),
            text: t("cookieText", { name: s.name(a) }),
            action: t("cookieDo"),
            run: async () => {
              if ((await run(api.copyCookie(a.id).then(() => true))) === true) toast(t("copied"));
            },
          }),
      },
    ];
    s.menu({
      ...at,
      items: [
        ...(many ? [{ heading: t("selected", { n: ids.length }) }] : one),
        { label: t("moveToGroup"), icon: <FolderInput size={16} />, run: () => s.menu({ ...at, items: groupItems(ids) }) },
        "line",
        { label: t("checkSession"), icon: <ShieldCheck size={16} />, run: () => void job(ids, "check") },
        { label: t("refreshCookie"), icon: <Cookie size={16} />, run: () => askRefresh(ids) },
        ...(many
          ? []
          : [
              {
                label: t("signOutOthers"),
                icon: <LogOut size={16} />,
                run: () => confirm({ title: t("signOutTitle"), text: t("signOutText", { name: s.name(a) }), action: t("signOutDo"), run: () => void job(ids, "signOutOthers") }),
              },
              ...copies,
            ]),
        "line",
        { label: t("removeAccount"), icon: <Trash2 size={16} />, danger: true, run: () => askRemove(ids) },
      ],
    });
  };

  const onDrop = (e: DragEvent, before: number | null, group: string) => {
    e.preventDefault();
    e.stopPropagation();
    setDrop(null);
    if (dragged.current.length) void run(api.move(dragged.current, before, group));
    dragged.current = [];
  };
  const over = (e: DragEvent, key: string) => {
    if (!dragged.current.length) return;
    e.preventDefault();
    e.stopPropagation();
    if (drop !== key) setDrop(key);
  };

  const editingAccount = accounts.find((a) => a.id === editing);
  const picked = order.filter((id) => selected.has(id));

  return (
    <div className="accounts">
      <section className="list-side">
        <header className="page-head">
          <h1>{t("accounts")}</h1>
          <Button kind={accounts.length ? "plain" : "primary"} onClick={() => setAdding(true)}>
            <Plus size={17} />
            {t("addAccount")}
          </Button>
        </header>
        {accounts.length > 0 && (
          <div className="tools">
            {selected.size > 0 ? (
              <>
                <IconButton label={t("clearSelection")} onClick={() => select([])}>
                  <X size={17} />
                </IconButton>
                <strong>{t("selected", { n: selected.size })}</strong>
                <span className="gap" />
                {selected.size < shown.length && (
                  <Button kind="quiet" onClick={() => select(order)}>
                    {t("selectAll")}
                  </Button>
                )}
                <IconButton label={t("checkSession")} onClick={() => void job(picked, "check")}>
                  <ShieldCheck size={17} />
                </IconButton>
                <IconButton label={t("moveToGroup")} onClick={(e) => s.menu({ x: e.clientX, y: e.clientY, items: groupItems([...selected]) })}>
                  <FolderInput size={17} />
                </IconButton>
                <IconButton label={t("removeAccount")} onClick={() => askRemove([...selected])}>
                  <Trash2 size={17} />
                </IconButton>
              </>
            ) : (
              <label className="search">
                <Search size={16} />
                <input type="search" value={query} placeholder={t("searchAccounts")} aria-label={t("searchAccounts")} onChange={(e) => setQuery(e.target.value)} />
              </label>
            )}
          </div>
        )}
        <div className="scroll">
          {accounts.length === 0 && (
            <div className="empty">
              <h2>{t("emptyTitle")}</h2>
              <p>{t("emptyText")}</p>
            </div>
          )}
          {accounts.length > 0 && shown.length === 0 && <p className="none">{t("noMatches", { q: query })}</p>}
          {groups.map(([group, list]) => (
            <section key={group} className={drop === `g:${group}` ? "group drop" : "group"} onDragOver={(e) => over(e, `g:${group}`)} onDrop={(e) => onDrop(e, null, group)}>
              {(groups.length > 1 || group) && (
                <h2>
                  <button type="button" onClick={() => select(list.every((a) => selected.has(a.id)) ? [] : list.map((a) => a.id))}>
                    {group || t("noGroup")} <span>{list.length}</span>
                  </button>
                </h2>
              )}
              <ul>
                {list.map((a) => {
                  const on = selected.has(a.id);
                  return (
                    <li
                      key={a.id}
                      className={[on && "on", drop === `a:${a.id}` && "drop"].filter(Boolean).join(" ")}
                      draggable={!q}
                      onDragStart={(e) => {
                        dragged.current = on ? picked : [a.id];
                        e.dataTransfer.effectAllowed = "move";
                        e.dataTransfer.setData("text/plain", "");
                      }}
                      onDragEnd={() => {
                        dragged.current = [];
                        setDrop(null);
                      }}
                      onDragOver={(e) => over(e, `a:${a.id}`)}
                      onDrop={(e) => onDrop(e, a.id, group)}
                      onClick={(e) => pick(e, a.id, false)}
                      onDoubleClick={(e) => !(e.target as Element).closest("button") && setEditing(a.id)}
                      onContextMenu={(e) => openMenu(e, a)}
                    >
                      <Checkbox
                        on={on}
                        label={s.name(a)}
                        onClick={(e) => {
                          e.stopPropagation();
                          pick(e, a.id, true);
                        }}
                      />
                      <Avatar id={a.id} name={s.settings.hideNames ? "•" : a.username} url={s.settings.hideNames ? null : a.avatar} />
                      <div className="who">
                        <span className="name">{s.name(a)}</span>
                        <span className="sub">
                          {s.handle(a)}
                          {a.note && <> · {a.note}</>}
                        </span>
                      </div>
                      {a.proxy.kind === "proxy" && (
                        <span className="proxied" title={s.proxies.find((p) => a.proxy.kind === "proxy" && p.id === a.proxy.id)?.name}>
                          <Globe size={14} />
                        </span>
                      )}
                      <span className="when">{a.lastUsed ? ago(a.lastUsed) : ""}</span>
                      {busy.has(a.id) ? (
                        <RefreshCw size={14} className="spin" />
                      ) : (
                        <span className={`dot ${a.status}`} role="img" aria-label={statusText(a)} title={statusText(a)} />
                      )}
                      <IconButton
                        label={t("openBrowser")}
                        onClick={(e) => {
                          e.stopPropagation();
                          void run(api.browse(a.id));
                        }}
                      >
                        <AppWindow size={17} />
                      </IconButton>
                      <IconButton label="Menu" onClick={(e) => openMenu(e, a)}>
                        <MoreHorizontal size={17} />
                      </IconButton>
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
        </div>
      </section>
      <LaunchPanel order={order} />
      {adding && <AddAccount groups={groupNames} close={() => setAdding(false)} />}
      {editingAccount && <EditAccount account={editingAccount} groups={groupNames} close={() => setEditing(null)} />}
      {grouping && <NewGroup ids={grouping} close={() => setGrouping(null)} />}
    </div>
  );
}

function statusText(a: Account) {
  const text = { ok: t("statusOk"), expired: t("statusExpired"), unknown: t("statusUnknown") }[a.status];
  return a.lastChecked ? `${text}, ${ago(a.lastChecked)}` : text;
}
