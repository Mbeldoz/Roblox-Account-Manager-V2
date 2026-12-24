import { Gamepad2, Info, MoreHorizontal, Play, Square, Star, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api, type AppError, type Game } from "../api";
import { ago, errorText, t } from "../i18n";
import { useStore } from "../store";
import { Avatar, Button, Field, IconButton } from "../ui/kit";

export function GameIcon({ game, size = 40 }: { game: Game; size?: number }) {
  return (
    <span className="game-icon" style={{ width: size, height: size }}>
      {game.icon ? <img src={game.icon} alt="" draggable={false} /> : <Gamepad2 size={size / 2} />}
    </span>
  );
}

export function LaunchPanel({ order }: { order: number[] }) {
  const s = useStore();
  const { target, setTarget, selected, launch, settings, run } = s;
  const [info, setInfo] = useState<{ for: string; game: Game | null; error: string } | null>(null);
  const text = target.game.trim();

  useEffect(() => {
    if (!text) return;
    let live = true;
    const wait = setTimeout(async () => {
      try {
        const game = await api.gameInfo(text);
        if (live) setInfo({ for: text, game, error: "" });
      } catch (e) {
        if (live) setInfo({ for: text, game: null, error: errorText(e as AppError) });
      }
    }, 450);
    return () => {
      live = false;
      clearTimeout(wait);
    };
  }, [text]);
  const known = info?.for === text ? info : null;

  // Selected accounts hidden by a search still count.
  const ids = [...order.filter((id) => selected.has(id)), ...[...selected].filter((id) => !order.includes(id))];
  const picked = ids.flatMap((id) => s.accounts.find((a) => a.id === id) ?? []);
  const go = () => void run(api.launch(ids, target.game, target.job));
  const starting = launch?.kind === "starting" ? s.accounts.find((a) => a.id === launch.id) : undefined;

  const favorites = settings.games.filter((g) => g.favorite);
  const recent = settings.games.filter((g) => !g.favorite);
  const list = (games: Game[]) => (
    <ul className="games">
      {games.map((g) => (
        <li key={g.placeId}>
          <button type="button" className="pick" aria-pressed={text === String(g.placeId)} onClick={() => setTarget({ game: String(g.placeId), job: "" })}>
            <GameIcon game={g} size={36} />
            <span className="who">
              <span className="name">{g.name || g.placeId}</span>
              {g.lastPlayed > 0 && <span className="sub">{ago(g.lastPlayed)}</span>}
            </span>
          </button>
          <IconButton
            label="Menu"
            onClick={(e) =>
              s.menu({
                x: e.clientX,
                y: e.clientY,
                items: [
                  { label: g.favorite ? t("removeFavorite") : t("addFavorite"), icon: <Star size={16} />, run: () => void run(api.favoriteGame(g.placeId, !g.favorite)) },
                  { label: t("forget"), icon: <X size={16} />, run: () => void run(api.forgetGame(g.placeId)) },
                ],
              })
            }
          >
            <MoreHorizontal size={16} />
          </IconButton>
        </li>
      ))}
    </ul>
  );

  return (
    <aside className="launch">
      <h2>{t("play")}</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (picked.length && text && !launch) go();
        }}
      >
        <Field label={t("game")}>
          {(id) => <input id={id} value={target.game} placeholder={t("gamePlaceholder")} spellCheck={false} onChange={(e) => setTarget({ ...target, game: e.target.value })} />}
        </Field>
        {known?.game && (
          <div className="found">
            <GameIcon game={known.game} />
            <span className="name">{known.game.name}</span>
            <IconButton
              label={favorites.some((g) => g.placeId === known.game?.placeId) ? t("removeFavorite") : t("addFavorite")}
              className={favorites.some((g) => g.placeId === known.game?.placeId) ? "starred" : ""}
              onClick={() => known.game && void run(api.favoriteGame(known.game.placeId, !favorites.some((g) => g.placeId === known.game?.placeId)))}
            >
              <Star size={17} />
            </IconButton>
          </div>
        )}
        {known?.error && <p className="error">{known.error}</p>}
        {known && !known.game && !known.error && <p className="hint">{text.startsWith("@") || text.includes("/users/") ? t("followHint") : t("shareHint")}</p>}
        <Field label={t("job")}>
          {(id) => <input id={id} value={target.job} placeholder={t("jobPlaceholder")} spellCheck={false} onChange={(e) => setTarget({ ...target, job: e.target.value })} />}
        </Field>
        <div className="crew">
          {picked.length === 0 ? (
            <span className="hint">{t("pickAccounts")}</span>
          ) : (
            <>
              <span className="stack">
                {picked.slice(0, 5).map((a) => (
                  <Avatar key={a.id} id={a.id} name={settings.hideNames ? "•" : a.username} url={settings.hideNames ? null : a.avatar} size={28} />
                ))}
              </span>
              <span className="crew-name">{picked.length === 1 && picked[0] ? s.name(picked[0]) : t("selected", { n: picked.length })}</span>
            </>
          )}
        </div>
        {launch ? (
          <div className="progress" role="status">
            <span>
              {launch.kind === "waiting"
                ? t("waiting", { s: launch.seconds })
                : launch.kind === "starting" && t("starting", { name: starting ? s.name(starting) : "", i: launch.index + 1, n: launch.total })}
            </span>
            <Button onClick={() => void run(api.stopLaunch())}>
              <Square size={13} fill="currentColor" />
              {t("stop")}
            </Button>
          </div>
        ) : (
          <Button kind="primary" type="submit" className="full" disabled={!picked.length || !text}>
            <Play size={16} fill="currentColor" />
            {picked.length > 1 ? t("launchMany", { n: picked.length }) : t("launchOne")}
          </Button>
        )}
        {picked.length > 1 && (
          <p className="tip">
            <Info size={15} />
            {t("multiHint")}
          </p>
        )}
      </form>
      <div className="scroll">
        {favorites.length > 0 && (
          <>
            <h3>{t("favorites")}</h3>
            {list(favorites)}
          </>
        )}
        <h3>{t("recent")}</h3>
        {recent.length ? list(recent) : <p className="hint">{t("noRecent")}</p>}
      </div>
    </aside>
  );
}
