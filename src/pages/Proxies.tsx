import { Pencil, Plus, Trash2 } from "lucide-react";
import { useId, useState } from "react";
import { api, type AppError, type Proxy } from "../api";
import { errorText, t } from "../i18n";
import { useStore } from "../store";
import { Button, Field, IconButton, Modal, Row, Select } from "../ui/kit";

type Test = "busy" | number | AppError;

export function ProxiesPage() {
  const { proxies, accounts, settings, save, run } = useStore();
  const [adding, setAdding] = useState(false);
  const [renaming, setRenaming] = useState<Proxy | null>(null);
  const [tests, setTests] = useState<Record<string, Test>>({});

  const test = async (id: string) => {
    const put = (r: Test) => setTests((x) => ({ ...x, [id]: r }));
    put("busy");
    put(await api.testProxy(id).catch((e: AppError) => e));
  };

  return (
    <div className="page">
      <header className="page-head">
        <h1>{t("proxies")}</h1>
        <Button kind={proxies.length ? "plain" : "primary"} onClick={() => setAdding(true)}>
          <Plus size={17} />
          {t("addProxy")}
        </Button>
      </header>
      <p className="lead">{t("proxiesText")}</p>
      <p className="notice">{t("proxyGameNote")}</p>
      {proxies.length === 0 ? (
        <div className="empty">
          <h2>{t("noProxies")}</h2>
          <p>{t("noProxiesText")}</p>
        </div>
      ) : (
        <>
          <div className="card">
            <Row label={t("defaultProxy")} hint={t("defaultProxyText")}>
              {(id) => (
                <Select
                  id={id}
                  value={settings.defaultProxy ?? ""}
                  set={(v) => save({ defaultProxy: v || null })}
                  options={[["", t("proxyDirect")], ...proxies.map((p): [string, string] => [p.id, p.name])]}
                />
              )}
            </Row>
          </div>
          <div className="card">
            {proxies.map((p) => {
              const r = tests[p.id];
              const used = accounts.filter((a) => a.proxy.kind === "proxy" && a.proxy.id === p.id).length;
              return (
                <div className="row" key={p.id}>
                  <div>
                    <strong>{p.name}</strong>
                    <p className="hint">
                      <span className="mono">
                        {p.scheme}://{p.user ? `${p.user}@` : ""}
                        {p.address}
                      </span>{" "}
                      · {t("usedBy", { n: used })}
                    </p>
                    {r !== undefined && (
                      <p className={typeof r === "object" ? "error" : "hint good"} role="status">
                        {r === "busy" ? t("testing") : typeof r === "number" ? t("works", { n: r }) : errorText(r)}
                      </p>
                    )}
                  </div>
                  <div className="actions">
                    <Button disabled={r === "busy"} onClick={() => void test(p.id)}>
                      {t("test")}
                    </Button>
                    <IconButton label={t("rename")} onClick={() => setRenaming(p)}>
                      <Pencil size={16} />
                    </IconButton>
                    <IconButton label={t("remove")} onClick={() => void run(api.removeProxy(p.id))}>
                      <Trash2 size={16} />
                    </IconButton>
                  </div>
                </div>
              );
            })}
          </div>
        </>
      )}
      {adding && <AddProxies close={() => setAdding(false)} />}
      {renaming && <Rename proxy={renaming} close={() => setRenaming(null)} />}
    </div>
  );
}

function AddProxies({ close }: { close: () => void }) {
  const { run } = useStore();
  const [text, setText] = useState("");
  const form = useId();
  return (
    <Modal
      title={t("addProxy")}
      close={close}
      footer={
        <>
          <Button onClick={close}>{t("cancel")}</Button>
          <Button kind="primary" type="submit" form={form} disabled={!text.trim()}>
            {t("add")}
          </Button>
        </>
      }
    >
      <form
        id={form}
        onSubmit={async (e) => {
          e.preventDefault();
          if (await run(api.addProxies(text))) close();
        }}
      >
        <Field label={t("proxies")} hint={t("addProxyText")}>
          {(id) => (
            <textarea
              id={id}
              className="mono"
              rows={6}
              autoFocus
              spellCheck={false}
              value={text}
              placeholder={"host:port\nhost:port:user:pass\nsocks5://host:port"}
              onChange={(e) => setText(e.target.value)}
            />
          )}
        </Field>
      </form>
    </Modal>
  );
}

function Rename({ proxy, close }: { proxy: Proxy; close: () => void }) {
  const { run } = useStore();
  const [name, setName] = useState(proxy.name);
  const form = useId();
  return (
    <Modal
      title={t("rename")}
      close={close}
      footer={
        <>
          <Button onClick={close}>{t("cancel")}</Button>
          <Button kind="primary" type="submit" form={form}>
            {t("save")}
          </Button>
        </>
      }
    >
      <form
        id={form}
        onSubmit={(e) => {
          e.preventDefault();
          void run(api.renameProxy(proxy.id, name));
          close();
        }}
      >
        <Field label={t("proxy")}>{(id) => <input id={id} autoFocus value={name} maxLength={50} placeholder={proxy.address} onChange={(e) => setName(e.target.value)} />}</Field>
      </form>
    </Modal>
  );
}
