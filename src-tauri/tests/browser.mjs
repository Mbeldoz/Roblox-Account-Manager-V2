// Windows only, needs a debug build and WebView2's devtools turned on (see .github/workflows/windows.yml). Opens an account's browser in the real app and checks that it
// goes through a SOCKS5 proxy with a password. Roblox and the proxy are both faked here.
import assert from "node:assert";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import path from "node:path";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (what, f) => {
  let last;
  for (let i = 0; i < 60; i++) {
    const v = await Promise.resolve().then(f).catch((e) => void (last = e));
    if (v) return v;
    await sleep(500);
  }
  throw new Error(`timed out: ${what}`, { cause: last });
};

const api = http
  .createServer((q, r) => {
    const user = q.url.includes("/users/authenticated");
    r.writeHead(user ? 200 : 404, { "content-type": "application/json" });
    r.end(user ? JSON.stringify({ id: 777, name: "test", displayName: "Test" }) : "{}");
  })
  .listen(5599, "127.0.0.1");

const targets = [];
const socks = net
  .createServer((s) => {
    let step = 0;
    s.on("error", () => {});
    s.on("data", (d) => {
      if (step === 0) s.write(Buffer.from([5, 2]));
      else if (step === 1) {
        if (!d.equals(Buffer.from("\x01\x03bob\x04p@ss"))) return s.destroy();
        s.write(Buffer.from([1, 0]));
      } else {
        targets.push(`${d.subarray(5, 5 + d[4])}:${d.readUInt16BE(5 + d[4])}`);
        s.end(Buffer.from([5, 2, 0, 1, 0, 0, 0, 0, 0, 0]));
      }
      step++;
    });
  })
  .listen(5598, "127.0.0.1");

const data = path.join(process.env.LOCALAPPDATA, "com.mbeldoz.ram2");
const roaming = path.join(process.env.APPDATA, "com.mbeldoz.ram2");
const app = spawn(path.resolve("src-tauri/target/debug/ram2.exe"), {
  stdio: "inherit",
  env: { ...process.env, RAM2_FAKE_API: "http://127.0.0.1:5599" },
});

/** A devtools connection to the page of the profile whose folder starts with `prefix`. */
const page = (prefix) =>
  until(`devtools of ${prefix || "the app"}`, async () => {
    const webs = [data, roaming].map((d) => path.join(d, "web")).filter((d) => fs.existsSync(d));
    const dirs = prefix ? webs.flatMap((w) => fs.readdirSync(w).filter((n) => n.startsWith(prefix)).map((n) => path.join(w, n))) : [data, roaming];
    const file = dirs.map((d) => path.join(d, "EBWebView", "DevToolsActivePort")).find((f) => fs.existsSync(f));
    const port = fs.readFileSync(file, "utf8").split("\n")[0];
    const target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page");
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((ok, no) => Object.assign(ws, { onopen: ok, onerror: no }));
    let id = 0;
    const waiting = new Map();
    ws.onmessage = (e) => {
      const m = JSON.parse(e.data);
      waiting.get(m.id)?.(m);
    };
    const send = (method, params = {}) => new Promise((ok) => (waiting.set(++id, ok), ws.send(JSON.stringify({ id, method, params }))));
    const run = async (expression) => {
      const { result } = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
      assert(!result.exceptionDetails, JSON.stringify(result.exceptionDetails));
      return result.result.value;
    };
    return { send, run };
  });

let code = 1;
try {
  const main = await page("");
  await until("the app's page", () => main.run("!!window.__TAURI_INTERNALS__ && !!document.querySelector('h1')"));
  assert.equal(await main.run("document.documentElement.dataset.theme"), "dark");
  const call = (c, a) => main.run(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(c)}, ${JSON.stringify(a)}).catch((e) => { throw new Error(JSON.stringify(e)) })`);
  const cookie = `_|WARNING:-DO-NOT-SHARE-THIS.--x|_${"Q".repeat(40)}`;
  await call("add_by_cookies", { text: cookie, proxy: { kind: "direct" }, group: "" });
  const [id] = await call("add_proxies", { text: "socks5://bob:p%40ss@127.0.0.1:5598" });
  await call("update_accounts", { ids: [777], patch: { proxy: { kind: "proxy", id } } });
  await call("browse", { id: 777 });

  await until("the proxy to hear of Roblox", () => targets.includes("www.roblox.com:443"));
  const web = await page("777-");
  const cookies = (await web.send("Network.getAllCookies")).result.cookies;
  assert(cookies.some((c) => c.name === ".ROBLOSECURITY" && c.value === cookie && c.domain === ".roblox.com"), "not signed in");
  const candidates = await web.run(`new Promise((done) => {
    const pc = new RTCPeerConnection(), found = [];
    pc.onicecandidate = (e) => (e.candidate ? found.push(e.candidate.candidate) : done(found.join("\\n")));
    pc.createDataChannel("x");
    pc.createOffer().then((o) => pc.setLocalDescription(o));
    setTimeout(() => done(found.join("\\n")), 5000);
  })`);
  assert(!/ udp /i.test(candidates), `WebRTC goes around the proxy: ${candidates}`);
  console.log("OK. Through the proxy:", [...new Set(targets)].join(", "), "| WebRTC candidates:", JSON.stringify(candidates));
  code = 0;
} catch (e) {
  console.error(e, { targets, exit: app.exitCode });
  for (const d of [data, roaming]) if (fs.existsSync(d)) console.error(d, fs.readdirSync(d, { recursive: true }).filter((f) => f.split(path.sep).length < 4).join(" "));
  const ps = "Get-CimInstance Win32_Process -Filter \"name='msedgewebview2.exe' or name='ram2.exe'\" | ForEach-Object { $_.ProcessId.ToString() + ' ' + $_.CommandLine }; Get-NetTCPConnection -State Listen | ForEach-Object { $_.LocalPort.ToString() + ' ' + $_.OwningProcess }";
  console.error(execFileSync("powershell", ["-NoProfile", "-Command", ps], { encoding: "utf8" }));
} finally {
  app.kill();
  api.close();
  socks.close();
  process.exit(code);
}
