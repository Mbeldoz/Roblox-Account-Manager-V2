import { useId, useState } from "react";
import { api } from "../api";
import { errorText, t } from "../i18n";
import { useStore } from "../store";
import { Button, Field, Modal, Row, Select, Switch } from "../ui/kit";

const DELAYS = [0, 5, 10, 15, 20, 30, 45, 60, 90, 120];
const DAYS = [7, 14, 21, 30, 60];

export function SettingsPage() {
  const { settings: s, save, hasPassword } = useStore();
  const [dialog, setDialog] = useState<"set" | "remove" | null>(null);
  const numbers = (list: number[], key: "seconds" | "days", now: number) =>
    [...new Set([...list, now])].sort((a, b) => a - b).map((n): [string, string] => [String(n), t(key, { n })]);
  return (
    <div className="page">
      <header className="page-head">
        <h1>{t("settings")}</h1>
      </header>
      <h2>{t("sessions")}</h2>
      <p className="lead">{t("sessionsText")}</p>
      <div className="card">
        <Row label={t("checkOnStart")} hint={t("checkOnStartText")}>
          {(id) => <Switch id={id} on={s.checkOnStart} set={(checkOnStart) => save({ checkOnStart })} />}
        </Row>
        <Row label={t("autoRefresh")} hint={t("autoRefreshText")}>
          {(id) => <Switch id={id} on={s.autoRefresh} set={(autoRefresh) => save({ autoRefresh })} />}
        </Row>
        {s.autoRefresh && (
          <Row label={t("refreshAfter")}>
            {(id) => <Select id={id} value={String(s.refreshDays)} set={(v) => save({ refreshDays: Number(v) })} options={numbers(DAYS, "days", s.refreshDays)} />}
          </Row>
        )}
      </div>
      <h2>{t("launching")}</h2>
      <div className="card">
        <Row label={t("launchDelay")}>
          {(id) => <Select id={id} value={String(s.launchDelay)} set={(v) => save({ launchDelay: Number(v) })} options={numbers(DELAYS, "seconds", s.launchDelay)} />}
        </Row>
      </div>
      <h2>{t("look")}</h2>
      <div className="card">
        <Row label={t("theme")}>
          {(id) => (
            <Select
              id={id}
              value={s.theme}
              set={(theme) => save({ theme })}
              options={[
                ["system", t("themeSystem")],
                ["light", t("themeLight")],
                ["dark", t("themeDark")],
              ]}
            />
          )}
        </Row>
        <Row label={t("language")}>
          {(id) => (
            <Select
              id={id}
              value={s.language}
              set={(language) => save({ language })}
              options={[
                ["id", "Bahasa Indonesia"],
                ["en", "English"],
              ]}
            />
          )}
        </Row>
        <Row label={t("hideNames")} hint={t("hideNamesText")}>
          {(id) => <Switch id={id} on={s.hideNames} set={(hideNames) => save({ hideNames })} />}
        </Row>
      </div>
      <h2>{t("security")}</h2>
      <div className="card">
        <div className="row">
          <p className="hint">{hasPassword ? t("passwordOn") : t("passwordOff")}</p>
          <div className="actions">
            <Button onClick={() => setDialog("set")}>{hasPassword ? t("changePassword") : t("setPassword")}</Button>
            {hasPassword && <Button onClick={() => setDialog("remove")}>{t("removePassword")}</Button>}
          </div>
        </div>
      </div>
      {dialog && <Password remove={dialog === "remove"} close={() => setDialog(null)} />}
    </div>
  );
}

function Password({ remove, close }: { remove: boolean; close: () => void }) {
  const { hasPassword, reload, toast } = useStore();
  const [now, setNow] = useState("");
  const [next, setNext] = useState("");
  const [again, setAgain] = useState("");
  const [error, setError] = useState("");
  const form = useId();
  const title = remove ? t("removePassword") : hasPassword ? t("changePassword") : t("setPassword");
  const field = (label: string, value: string, set: (v: string) => void) => (
    <Field label={label}>{(id) => <input id={id} type="password" value={value} onChange={(e) => set(e.target.value)} />}</Field>
  );
  return (
    <Modal
      title={title}
      close={close}
      footer={
        <>
          <Button onClick={close}>{t("cancel")}</Button>
          <Button kind="primary" type="submit" form={form} disabled={(hasPassword && !now) || (!remove && !next)}>
            {remove ? t("removePassword") : t("save")}
          </Button>
        </>
      }
    >
      <form
        id={form}
        onSubmit={async (e) => {
          e.preventDefault();
          if (!remove && next !== again) return setError(t("mismatch"));
          try {
            await api.setPassword(hasPassword ? now : null, remove ? null : next);
            await reload();
            toast(remove ? t("passwordRemoved") : t("passwordSaved"));
            close();
          } catch (x) {
            setError(errorText(x));
          }
        }}
      >
        {!remove && <p>{t("passwordOn")}</p>}
        {hasPassword && field(t("currentPassword"), now, setNow)}
        {!remove && field(t("newPassword"), next, setNext)}
        {!remove && field(t("repeatPassword"), again, setAgain)}
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
      </form>
    </Modal>
  );
}
