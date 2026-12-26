import { lazy, Suspense, useCallback, useState } from "react";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { IconCouncil, IconHome, IconLogo, IconSettings, IconSpark } from "./components/Icons";
import { api, type AppSettings } from "./lib/api";
import { applyAppearance } from "./lib/theme";
import Home from "./pages/Home";

const Ais = lazy(() => import("./pages/Ais"));
const Mesa = lazy(() => import("./pages/Mesa"));
const Settings = lazy(() => import("./pages/Settings"));

export type PageId = "home" | "ais" | "mesa" | "settings";

const NAV: { id: PageId; label: string; icon: JSX.Element }[] = [
  { id: "home", label: "Início", icon: <IconHome /> },
  { id: "ais", label: "Suas IAs", icon: <IconSpark /> },
  { id: "mesa", label: "Mesa", icon: <IconCouncil /> },
];

export default function App({ initialSettings }: { initialSettings: AppSettings | null }) {
  const [page, setPage] = useState<PageId>("home");
  const [settings, setSettings] = useState<AppSettings | null>(initialSettings);

  const updateSettings = useCallback(async (next: AppSettings) => {
    applyAppearance(next);
    const saved = await api.saveSettings(next);
    setSettings(saved);
    return saved;
  }, []);

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="brand">
          <IconLogo />
          <div>
            <strong>IAS Nexus</strong>
            <span className="muted small">várias IAs, uma mesa</span>
          </div>
        </div>

        <nav className="nav">
          {NAV.map((item) => (
            <button
              key={item.id}
              className={`nav__item ${page === item.id ? "is-active" : ""}`}
              onClick={() => setPage(item.id)}
            >
              {item.icon}
              <span>{item.label}</span>
            </button>
          ))}
        </nav>

        <button
          className={`nav__item nav__bottom ${page === "settings" ? "is-active" : ""}`}
          onClick={() => setPage("settings")}
        >
          <IconSettings />
          <span>Configurações</span>
        </button>
      </aside>

      <main className="content">
        <ErrorBoundary key={page} compact>
          <Suspense fallback={<div className="loading" />}>
            {page === "home" && <Home onNavigate={setPage} />}
            {page === "ais" && <Ais />}
            {page === "mesa" && <Mesa />}
            {page === "settings" && settings && <Settings settings={settings} onChange={updateSettings} />}
          </Suspense>
        </ErrorBoundary>
      </main>
    </div>
  );
}
