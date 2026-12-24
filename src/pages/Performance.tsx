import { useEffect, useState } from "react";
import { api, type Install, type Perf } from "../api";
import { t } from "../i18n";
import { useStore } from "../store";
import { Row, Select, Switch } from "../ui/kit";

type Values = Omit<Perf, "enabled">;
const DEFAULTS: Values = { fps: null, quality: null, volume: null, priority: "normal", texture: null, msaa: null, renderer: "default", graySky: false, noGrass: false, lowDetail: false };
const PRESETS = [
  ["presetDefault", DEFAULTS],
  ["presetBalanced", { ...DEFAULTS, fps: 60, quality: 5, texture: 2 }],
  ["presetSaver", { ...DEFAULTS, fps: 30, quality: 1, priority: "belowNormal", texture: 0, msaa: 1, graySky: true, noGrass: true, lowDetail: true }],
] as const;
const FPS = [15, 30, 45, 60, 90, 120, 144, 165, 240, 360];

/** A slider that can also be "leave as is". It saves when let go, not at every step. */
function Slider({ id, value, min, max, start, unit = "", set }: { id: string; value: number | null; min: number; max: number; start: number; unit?: string; set: (v: number | null) => void }) {
  const [live, setLive] = useState(value);
  useEffect(() => setLive(value), [value]);
  return (
    <div className="slider">
      {live === null ? (
        <span className="hint">{t("unchanged")}</span>
      ) : (
        <>
          <input
            id={id}
            type="range"
            min={min}
            max={max}
            value={live}
            style={{ "--at": `${((live - min) / (max - min)) * 100}%` } as React.CSSProperties}
            onChange={(e) => setLive(Number(e.target.value))}
            onPointerUp={() => set(live)}
            onKeyUp={() => set(live)}
            onBlur={() => live !== value && set(live)}
          />
          <output>
            {live}
            {unit}
          </output>
        </>
      )}
      <Switch on={live !== null} set={(on) => set(on ? start : null)} />
    </div>
  );
}

export function PerformancePage() {
  const { settings, save } = useStore();
  const { perf } = settings;
  const [install, setInstall] = useState<Install | null>(null);
  useEffect(() => void api.install().then(setInstall), []);
  const set = (p: Partial<Perf>) => save({ perf: { ...perf, ...p } });
  const { enabled: _, ...values } = perf;
  const number = (v: number | null) => (v === null ? "" : String(v));
  const parse = (v: string) => (v === "" ? null : Number(v));

  return (
    <div className="page">
      <header className="page-head">
        <h1>{t("performance")}</h1>
      </header>
      <p className="lead">{t("perfText")}</p>
      {install && !install.installed && <p className="notice">{t("notInstalled")}</p>}
      <div className="card">
        <Row label={t("perfOn")} hint={t("perfOnText")}>
          {(id) => <Switch id={id} on={perf.enabled} set={(enabled) => set({ enabled })} />}
        </Row>
      </div>
      <fieldset disabled={!perf.enabled}>
        <div className="presets">
          {PRESETS.map(([name, preset]) => (
            <button key={name} type="button" aria-pressed={Object.entries(preset).every(([k, v]) => values[k as keyof Values] === v)} onClick={() => set(preset)}>
              <strong>{t(name)}</strong>
              <span>{t(`${name}Text`)}</span>
            </button>
          ))}
        </div>
        <h2>{t("basics")}</h2>
        <div className="card">
          <Row label={t("fps")} hint={t("fpsText")}>
            {(id) => (
              <Select id={id} value={number(perf.fps)} set={(v) => set({ fps: parse(v) })} options={[["", t("unchanged")], ...FPS.map((f): [string, string] => [String(f), `${f} FPS`])]} />
            )}
          </Row>
          <Row label={t("quality")} hint={t("qualityText")}>
            {(id) => <Slider id={id} value={perf.quality} min={1} max={10} start={5} set={(quality) => set({ quality })} />}
          </Row>
          <Row label={t("volume")}>{(id) => <Slider id={id} value={perf.volume} min={0} max={100} start={50} unit="%" set={(volume) => set({ volume })} />}</Row>
          <Row label={t("priority")} hint={t("priorityText")}>
            {(id) => (
              <Select
                id={id}
                value={perf.priority}
                set={(priority) => set({ priority })}
                options={[
                  ["normal", t("prioNormal")],
                  ["belowNormal", t("prioBelow")],
                  ["low", t("prioLow")],
                ]}
              />
            )}
          </Row>
        </div>
        <h2>{t("rendering")}</h2>
        <p className="lead">{t("renderingText")}</p>
        {install?.launcher && <p className="notice">{t("launcherNote", { name: install.launcher })}</p>}
        <div className="card">
          <Row label={t("texture")}>
            {(id) => (
              <Select
                id={id}
                value={number(perf.texture)}
                set={(v) => set({ texture: parse(v) })}
                options={[
                  ["", t("unchanged")],
                  ["0", t("tex0")],
                  ["1", t("tex1")],
                  ["2", t("tex2")],
                  ["3", t("tex3")],
                ]}
              />
            )}
          </Row>
          <Row label={t("msaa")}>
            {(id) => (
              <Select
                id={id}
                value={number(perf.msaa)}
                set={(v) => set({ msaa: parse(v) })}
                options={[
                  ["", t("unchanged")],
                  ["1", t("msaaOff")],
                  ["2", "2x"],
                  ["4", "4x"],
                ]}
              />
            )}
          </Row>
          <Row label={t("renderer")}>
            {(id) => (
              <Select
                id={id}
                value={perf.renderer}
                set={(renderer) => set({ renderer })}
                options={[
                  ["default", t("unchanged")],
                  ["d3d11", "Direct3D 11"],
                  ["vulkan", "Vulkan"],
                  ["opengl", "OpenGL"],
                ]}
              />
            )}
          </Row>
          <Row label={t("graySky")}>{(id) => <Switch id={id} on={perf.graySky} set={(graySky) => set({ graySky })} />}</Row>
          <Row label={t("noGrass")}>{(id) => <Switch id={id} on={perf.noGrass} set={(noGrass) => set({ noGrass })} />}</Row>
          <Row label={t("lowDetail")}>{(id) => <Switch id={id} on={perf.lowDetail} set={(lowDetail) => set({ lowDetail })} />}</Row>
        </div>
      </fieldset>
    </div>
  );
}
