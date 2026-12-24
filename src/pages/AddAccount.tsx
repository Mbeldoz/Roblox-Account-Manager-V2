import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { type Added, type AppError, api, type ProxyChoice } from "../api";
import { errorText, t } from "../i18n";
import { useStore } from "../store";
import { Button, Field, Modal } from "../ui/kit";
import { ProxySelect } from "../ui/ProxySelect";
import { GroupInput } from "./EditAccount";

type Way = "byLogin" | "byCookie" | "byLegacy";

export function AddAccount({ groups, close }: { groups: string[]; close: () => void }) {
  const { run, toast } = useStore();
  const [way, setWay] = useState<Way>("byLogin");
  const [proxy, setProxy] = useState<ProxyChoice>({ kind: "default" });
  const [group, setGroup] = useState("");
  const [text, setText] = useState("");
  const [locked, setLocked] = useState<string | null>(null);
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);

  const work = async (p: Promise<Added>) => {
    setBusy(true);
    const r = await run(p);
    setBusy(false);
    if (!r) return;
    if (r.added) toast(t("addedToast", { n: r.added }));
    if (r.updated) toast(t("updatedToast", { n: r.updated }));
    if (r.failed[0]) toast(t("jobFailed", { n: r.failed.length, why: errorText(r.failed[0]) }), true);
    else close();
  };
  const choose = async () => {
    const path = await run(open({ multiple: false, filters: [{ name: "AccountData", extensions: ["json", "backup", "bak"] }] }));
    if (!path) return;
    setLocked(null);
    await work(
      api.importLegacy(path, null).catch((e: AppError) => {
        if (e.code !== "needsPassword") throw e;
        setLocked(path);
        throw { code: "cancelled", detail: null };
      }),
    );
  };

  return (
    <Modal title={t("addAccount")} close={close} wide>
      <div className="segments" role="tablist">
        {(["byLogin", "byCookie", "byLegacy"] as const).map((w) => (
          <button key={w} type="button" role="tab" aria-selected={way === w} disabled={busy} onClick={() => setWay(w)}>
            {t(w)}
          </button>
        ))}
      </div>
      <p className="lead">{t(`${way}Text`)}</p>
      {way === "byCookie" && (
        <Field label="Cookie">
          {(id) => <textarea id={id} className="mono" rows={5} spellCheck={false} value={text} placeholder={"username:password:_|WARNING:-DO-NOT-SHARE…\nusername:_|WARNING:-DO-NOT-SHARE…\n_|WARNING:-DO-NOT-SHARE…"} onChange={(e) => setText(e.target.value)} />}
        </Field>
      )}
      {way !== "byLegacy" && (
        <div className="two">
          <Field label={t("group")}>{(id) => <GroupInput id={id} groups={groups} value={group} set={setGroup} />}</Field>
          <Field label={t("proxy")}>{(id) => <ProxySelect id={id} value={proxy} set={setProxy} />}</Field>
        </div>
      )}
      {way === "byLogin" && (
        <Button kind="primary" className="full" disabled={busy} onClick={() => void work(api.addByLogin(t("loginWindow"), proxy, group))}>
          {busy ? t("waitingLogin") : t("openLogin")}
        </Button>
      )}
      {way === "byCookie" && (
        <Button kind="primary" className="full" disabled={busy || !text.trim()} onClick={() => void work(api.addByCookies(text, proxy, group))}>
          {t("cookiesFound")}
        </Button>
      )}
      {way === "byLegacy" &&
        (locked ? (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void work(api.importLegacy(locked, password));
            }}
          >
            <Field label="Password" hint={t("legacyPassword")}>
              {(id) => <input id={id} type="password" autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />}
            </Field>
            <Button kind="primary" className="full" type="submit" disabled={busy || !password}>
              {t("import")}
            </Button>
          </form>
        ) : (
          <Button kind="primary" className="full" disabled={busy} onClick={() => void choose()}>
            {t("chooseFile")}
          </Button>
        ))}
    </Modal>
  );
}
