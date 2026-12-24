import { useState } from "react";
import { api, type Server } from "../api";
import { t } from "../i18n";
import { useStore } from "../store";
import { Button, Select } from "../ui/kit";

interface Result {
  placeId: number;
  name: string;
  servers: Server[];
  next: string | null;
}

export function ServersPage({ done }: { done: () => void }) {
  const { run, target, setTarget, toast } = useStore();
  const [game, setGame] = useState(target.game);
  const [sort, setSort] = useState<"few" | "full">("few");
  const [result, setResult] = useState<Result | null>(null);
  const [busy, setBusy] = useState(false);

  const load = async (order: "few" | "full", more?: Result) => {
    setBusy(true);
    const r = await run(
      (async () => {
        const info = more ?? (await api.gameInfo(game));
        if (!info) throw { code: "badTarget", detail: null };
        const page = await api.servers(info.placeId, order === "full", more?.next ?? null);
        const old = more?.servers ?? [];
        return { placeId: info.placeId, name: info.name, next: page.next, servers: [...old, ...page.servers.filter((x) => !old.some((o) => o.id === x.id))] };
      })(),
    );
    setBusy(false);
    if (r) setResult(r);
  };

  return (
    <div className="page wide">
      <header className="page-head">
        <h1>{t("servers")}</h1>
      </header>
      <p className="lead">{t("serversText")}</p>
      <form
        className="inline"
        onSubmit={(e) => {
          e.preventDefault();
          void load(sort);
        }}
      >
        <input aria-label={t("game")} value={game} placeholder={t("gamePlaceholder")} spellCheck={false} onChange={(e) => setGame(e.target.value)} />
        <Select
          value={sort}
          set={(v) => {
            setSort(v);
            if (result) void load(v);
          }}
          options={[
            ["few", t("fewest")],
            ["full", t("fullest")],
          ]}
        />
        <Button kind="primary" type="submit" disabled={busy || !game.trim()}>
          {t("showServers")}
        </Button>
      </form>
      {!result && <p className="none">{t("serversEmpty")}</p>}
      {result && (
        <>
          <h2>{result.name}</h2>
          {result.servers.length === 0 ? (
            <p className="none">{t("noServers")}</p>
          ) : (
            <table>
              <thead>
                <tr>
                  <th>{t("players")}</th>
                  <th>Ping</th>
                  <th>FPS</th>
                  <th>{t("serverId")}</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {result.servers.map((x) => (
                  <tr key={x.id}>
                    <td>
                      <span className="fill">
                        <i style={{ width: `${(100 * x.playing) / Math.max(1, x.maxPlayers)}%` }} />
                      </span>
                      {x.playing}/{x.maxPlayers}
                    </td>
                    <td>{x.ping ? `${Math.round(x.ping)} ms` : "–"}</td>
                    <td>{x.fps ? Math.round(x.fps) : "–"}</td>
                    <td className="mono">{x.id}</td>
                    <td>
                      <Button
                        onClick={() => {
                          setTarget({ game: String(result.placeId), job: x.id });
                          toast(t("usedToast"));
                          done();
                        }}
                      >
                        {t("use")}
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
          {result.next && (
            <Button disabled={busy} onClick={() => void load(sort, result)}>
              {t("loadMore")}
            </Button>
          )}
        </>
      )}
    </div>
  );
}
