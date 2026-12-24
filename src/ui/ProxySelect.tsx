import type { ProxyChoice } from "../api";
import { t } from "../i18n";
import { useStore } from "../store";
import { Select } from "./kit";

const toKey = (p: ProxyChoice) => (p.kind === "proxy" ? `p:${p.id}` : p.kind);

export function ProxySelect({ id, value, set }: { id?: string; value: ProxyChoice; set: (p: ProxyChoice) => void }) {
  const { proxies, settings } = useStore();
  const standard = proxies.find((p) => p.id === settings.defaultProxy)?.name ?? t("proxyDirect");
  return (
    <Select
      id={id}
      value={toKey(value)}
      set={(k) => set(k.startsWith("p:") ? { kind: "proxy", id: k.slice(2) } : { kind: k as "default" | "direct" })}
      options={[["default", `${t("proxyDefault")}: ${standard}`], ["direct", t("proxyDirect")], ...proxies.map((p): [string, string] => [`p:${p.id}`, p.name])]}
    />
  );
}
