import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { api } from "./lib/api";
import { applyAppearance } from "./lib/theme";
import "./styles.css";

window.addEventListener("error", (e) => api.log("error", `${e.message} @ ${e.filename}:${e.lineno}`));
window.addEventListener("unhandledrejection", (e) => api.log("error", `Promise: ${String(e.reason)}`));

async function boot() {
  const settings = await api.getSettings().catch(() => null);
  if (settings) applyAppearance(settings);

  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <ErrorBoundary>
        <App initialSettings={settings} />
      </ErrorBoundary>
    </React.StrictMode>,
  );

  // Mostra a janela mesmo se o WebView ainda estiver oculto (rAF pode não disparar).
  void api.appReady();
  requestAnimationFrame(() => void api.appReady());
}

void boot();
