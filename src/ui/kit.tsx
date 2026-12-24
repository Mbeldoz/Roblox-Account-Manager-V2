import { Check, ChevronDown, X } from "lucide-react";
import { type ButtonHTMLAttributes, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { t } from "../i18n";

export function Button({ kind = "plain", ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { kind?: "primary" | "plain" | "quiet" | "danger" }) {
  return <button type="button" {...p} className={`btn ${kind} ${p.className ?? ""}`} />;
}

export function IconButton({ label, ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return <button type="button" aria-label={label} title={label} {...p} className={`icon-btn ${p.className ?? ""}`} />;
}

export function Field({ label, hint, children }: { label: string; hint?: string; children: (id: string) => ReactNode }) {
  const id = useId();
  return (
    <div className="field">
      <label htmlFor={id}>{label}</label>
      {children(id)}
      {hint && <p className="hint">{hint}</p>}
    </div>
  );
}

/** A label and help on the left, one control on the right. */
export function Row({ label, hint, children }: { label: string; hint?: string; children: (id: string) => ReactNode }) {
  const id = useId();
  return (
    <div className="row">
      <div>
        <label htmlFor={id}>{label}</label>
        {hint && <p className="hint">{hint}</p>}
      </div>
      {children(id)}
    </div>
  );
}

export function Switch({ id, on, set, disabled }: { id?: string; on: boolean; set: (on: boolean) => void; disabled?: boolean }) {
  return (
    <button type="button" id={id} role="switch" aria-checked={on} disabled={disabled} className="switch" onClick={() => set(!on)}>
      <span />
    </button>
  );
}

export function Select<T extends string>({ id, value, set, options, disabled }: { id?: string; value: T; set: (v: T) => void; options: [T, string][]; disabled?: boolean }) {
  return (
    <span className="select">
      <select id={id} value={value} disabled={disabled} onChange={(e) => set(e.target.value as T)}>
        {options.map(([v, label]) => (
          <option key={v} value={v}>
            {label}
          </option>
        ))}
      </select>
      <ChevronDown size={15} />
    </span>
  );
}

export function Checkbox({ on, label, onClick }: { on: boolean; label: string; onClick: (e: React.MouseEvent) => void }) {
  return (
    <button type="button" role="checkbox" aria-checked={on} aria-label={label} className="checkbox" onClick={onClick}>
      {on && <Check size={12} strokeWidth={3.5} />}
    </button>
  );
}

export function Modal({ title, close, children, footer, wide }: { title: string; close: () => void; children: ReactNode; footer?: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    d?.showModal();
    d?.querySelector<HTMLElement>(".dialog-body input, .dialog-body textarea, footer button, .dialog-body button")?.focus();
    return () => d?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className={wide ? "wide" : ""}
      aria-label={title}
      onCancel={(e) => {
        e.preventDefault();
        close();
      }}
    >
      <header>
        <h2>{title}</h2>
        <IconButton label={t("close")} onClick={close}>
          <X size={18} />
        </IconButton>
      </header>
      <div className="dialog-body">{children}</div>
      {footer && <footer>{footer}</footer>}
    </dialog>
  );
}

export interface Confirm {
  title: string;
  text: string;
  action: string;
  danger?: boolean;
  run: () => void;
}
export function ConfirmModal({ ask, close }: { ask: Confirm; close: () => void }) {
  return (
    <Modal
      title={ask.title}
      close={close}
      footer={
        <>
          <Button onClick={close}>{t("cancel")}</Button>
          <Button
            kind={ask.danger ? "danger" : "primary"}
            onClick={() => {
              close();
              ask.run();
            }}
          >
            {ask.action}
          </Button>
        </>
      }
    >
      <p>{ask.text}</p>
    </Modal>
  );
}

export type MenuItem = { label: string; icon?: ReactNode; danger?: boolean; checked?: boolean; run: () => void } | "line" | { heading: string };
export interface MenuAt {
  x: number;
  y: number;
  items: MenuItem[];
}

export function Menu({ at, close }: { at: MenuAt; close: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ left: at.x, top: at.y });
  useLayoutEffect(() => {
    const r = ref.current?.getBoundingClientRect();
    if (!r) return;
    setPos({
      left: Math.max(8, Math.min(at.x, innerWidth - r.width - 8)),
      top: Math.max(8, Math.min(at.y, innerHeight - r.height - 8)),
    });
    ref.current?.querySelector("button")?.focus();
  }, [at]);
  useEffect(() => {
    const away = (e: Event) => !ref.current?.contains(e.target as Node) && close();
    addEventListener("pointerdown", away, true);
    addEventListener("blur", close);
    return () => {
      removeEventListener("pointerdown", away, true);
      removeEventListener("blur", close);
    };
  }, [close]);
  const keys = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") return close();
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const all = [...(ref.current?.querySelectorAll("button") ?? [])];
    const i = all.indexOf(document.activeElement as HTMLButtonElement);
    all[(i + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length]?.focus();
  };
  return createPortal(
    <div ref={ref} role="menu" className="menu" style={pos} onKeyDown={keys}>
      {at.items.map((it, i) =>
        it === "line" ? (
          <hr key={i} />
        ) : "heading" in it ? (
          <p key={i}>{it.heading}</p>
        ) : (
          <button
            key={i}
            type="button"
            role="menuitem"
            className={it.danger ? "danger" : ""}
            onClick={() => {
              close();
              it.run();
            }}
          >
            {it.icon}
            <span>{it.label}</span>
            {it.checked && <Check size={15} />}
          </button>
        ),
      )}
    </div>,
    document.body,
  );
}

const TINTS = ["#C96442", "#6A8A5B", "#5B7FA6", "#9A6BA0", "#B58A3C", "#4F8F8B"];

export function Avatar({ id, name, url, size = 36 }: { id: number; name: string; url: string | null; size?: number }) {
  const [broken, setBroken] = useState<string | null>(null);
  return (
    <span className="avatar" style={{ width: size, height: size, background: TINTS[id % TINTS.length], fontSize: size * 0.42 }}>
      {url && broken !== url ? <img src={url} alt="" onError={() => setBroken(url)} draggable={false} /> : name.slice(0, 1).toUpperCase()}
    </span>
  );
}
