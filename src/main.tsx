import "@fontsource-variable/hanken-grotesk";
import "@fontsource-variable/newsreader";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles.css";

// The browser alone has no backend: `npm run dev` shows sample data there.
if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) await import("./dev/mock");
const { App } = await import("./App");

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
