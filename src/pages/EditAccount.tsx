import { type FormEvent, useId, useState } from "react";
import { type Account, api } from "../api";
import { ago, t } from "../i18n";
import { useStore } from "../store";
import { Avatar, Button, Field, Modal } from "../ui/kit";
import { ProxySelect } from "../ui/ProxySelect";

export function EditAccount({ account: a, groups, close }: { account: Account; groups: string[]; close: () => void }) {
  const s = useStore();
  const [form, setForm] = useState({ alias: a.alias, note: a.note, group: a.group, proxy: a.proxy });
  // `undefined` leaves the saved one alone, "" removes it.
  const [password, setPassword] = useState<string>();
  const kept = a.hasPassword && password === undefined;
  const formId = useId();
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if ((await s.run(api.update([a.id], { ...form, password }).then(() => true))) === true) close();
  };
  return (
    <Modal
      title={t("editAccount")}
      close={close}
      footer={
        <>
          <Button onClick={close}>{t("cancel")}</Button>
          <Button kind="primary" type="submit" form={formId}>
            {t("save")}
          </Button>
        </>
      }
    >
      <form id={formId} onSubmit={submit}>
        <div className="person">
          <Avatar id={a.id} name={a.username} url={s.settings.hideNames ? null : a.avatar} size={48} />
          <div>
            <strong>{s.settings.hideNames ? "••••••••" : a.displayName}</strong>
            <span>
              {s.handle(a)} · {a.lastUsed ? t("lastUsed", { when: ago(a.lastUsed) }) : t("neverUsed")}
            </span>
          </div>
        </div>
        <Field label={t("alias")} hint={t("aliasHint")}>
          {(id) => <input id={id} value={form.alias} maxLength={50} onChange={(e) => setForm({ ...form, alias: e.target.value })} />}
        </Field>
        <Field label={t("group")}>{(id) => <GroupInput id={id} groups={groups} value={form.group} set={(group) => setForm({ ...form, group })} />}</Field>
        <Field label={t("proxy")}>{(id) => <ProxySelect id={id} value={form.proxy} set={(proxy) => setForm({ ...form, proxy })} />}</Field>
        <Field label={t("accountPassword")} hint={t("accountPasswordHint")}>
          {(id) => (
            <div className="with-button">
              <input
                id={id}
                type="password"
                autoComplete="new-password"
                value={password ?? ""}
                maxLength={200}
                placeholder={kept ? t("passwordKept") : t("passwordNone")}
                onChange={(e) => setPassword(e.target.value || undefined)}
              />
              {kept && <Button onClick={() => setPassword("")}>{t("remove")}</Button>}
            </div>
          )}
        </Field>
        <Field label={t("note")}>{(id) => <textarea id={id} rows={3} value={form.note} maxLength={5000} onChange={(e) => setForm({ ...form, note: e.target.value })} />}</Field>
      </form>
    </Modal>
  );
}

export function GroupInput({ id, groups, value, set }: { id: string; groups: string[]; value: string; set: (g: string) => void }) {
  const list = useId();
  return (
    <>
      <input id={id} list={list} value={value} maxLength={50} placeholder={t("noGroup")} onChange={(e) => set(e.target.value)} />
      <datalist id={list}>
        {groups.map((g) => (
          <option key={g} value={g} />
        ))}
      </datalist>
    </>
  );
}

export function NewGroup({ ids, close }: { ids: number[]; close: () => void }) {
  const { run } = useStore();
  const [group, setGroup] = useState("");
  const formId = useId();
  return (
    <Modal
      title={t("moveToGroup")}
      close={close}
      footer={
        <>
          <Button onClick={close}>{t("cancel")}</Button>
          <Button kind="primary" type="submit" form={formId} disabled={!group.trim()}>
            {t("save")}
          </Button>
        </>
      }
    >
      <form
        id={formId}
        onSubmit={(e) => {
          e.preventDefault();
          void run(api.update(ids, { group }));
          close();
        }}
      >
        <Field label={t("groupName")}>{(id) => <input id={id} autoFocus value={group} maxLength={50} onChange={(e) => setGroup(e.target.value)} />}</Field>
      </form>
    </Modal>
  );
}
