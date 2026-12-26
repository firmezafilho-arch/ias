import { useEffect, useMemo, useState } from "react";
import { api, isTauri, type CouncilRun, type VaultEntry } from "../lib/api";

type Mode = "pipeline" | "compare";

export default function Mesa() {
  const [ais, setAis] = useState<VaultEntry[]>([]);
  const [mode, setMode] = useState<Mode>("pipeline");
  const [task, setTask] = useState("");
  const [researchId, setResearchId] = useState("");
  const [critiqueId, setCritiqueId] = useState("");
  const [writeId, setWriteId] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const [run, setRun] = useState<CouncilRun | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void api.vaultList().then((list) => {
      setAis(list);
      if (list[0]) {
        setResearchId(list[0].id);
        setCritiqueId(list[1]?.id ?? list[0].id);
        setWriteId(list[2]?.id ?? list[0].id);
        setPicked(list.map((a) => a.id));
      }
    }).catch(() => undefined);
  }, []);

  useEffect(() => {
    if (!run || run.status !== "running") return;
    const t = setInterval(() => {
      void api.councilStatus(run.id).then(setRun).catch(() => undefined);
    }, 500);
    return () => clearInterval(t);
  }, [run]);

  const ready = useMemo(() => ais.length > 0, [ais]);

  const start = async () => {
    setError(null); setBusy(true);
    try {
      const next = mode === "pipeline"
        ? await api.councilStart(task, { researchId, critiqueId, writeId })
        : await api.councilCompare(task, picked);
      setRun(next);
    } catch (e) {
      setError((e as Error).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="page page--wide">
      <header className="page__header">
        <p className="eyebrow">Colaboração</p>
        <h1>Mesa das IAs</h1>
        <p className="muted">Uma tarefa, vários papéis. O padrão é pesquisar, criticar e escrever — cada etapa pode ser de uma IA diferente.</p>
      </header>

      {!isTauri && (
        <p className="alert">A Mesa só chama as APIs no app desktop. No navegador ela não inventa respostas.</p>
      )}

      <section className="card">
        <div className="segmented">
          <button className={mode === "pipeline" ? "is-active" : ""} onClick={() => setMode("pipeline")}>Pesquisar · criticar · escrever</button>
          <button className={mode === "compare" ? "is-active" : ""} onClick={() => setMode("compare")}>Lado a lado</button>
        </div>

        <label className="stack">
          <span>Tarefa</span>
          <textarea
            rows={5}
            placeholder="Ex.: Explique se vale a pena migrar um app desktop de Electron para Tauri."
            value={task}
            onChange={(e) => setTask(e.target.value)}
          />
        </label>

        {!ready ? (
          <p className="muted">Conecte pelo menos uma IA na tela Suas IAs.</p>
        ) : mode === "pipeline" ? (
          <div className="roles">
            <Role label="Pesquisa" value={researchId} onChange={setResearchId} ais={ais} />
            <Role label="Crítica" value={critiqueId} onChange={setCritiqueId} ais={ais} />
            <Role label="Redação" value={writeId} onChange={setWriteId} ais={ais} />
          </div>
        ) : (
          <div className="pick-list">
            {ais.map((a) => (
              <label key={a.id} className="pick">
                <input
                  type="checkbox"
                  checked={picked.includes(a.id)}
                  onChange={(e) => setPicked((cur) => e.target.checked ? [...cur, a.id] : cur.filter((id) => id !== a.id))}
                />
                <span>{a.label}</span>
                <span className="muted small">{a.providerName} · {a.model || "modelo pendente"}</span>
              </label>
            ))}
          </div>
        )}

        <button className="btn btn--primary" disabled={busy || !ready || task.trim().length < 4} onClick={() => void start()}>
          {busy ? "Começando…" : mode === "pipeline" ? "Começar colaboração" : "Comparar respostas"}
        </button>
        {error && <p className="alert">{error}</p>}
      </section>

      {run && (
        <section className="card">
          <div className="section__head">
            <div>
              <h2>{run.status === "running" ? "Em andamento" : run.status === "done" ? "Concluído" : "Parou com erro"}</h2>
              <p className="muted small">{run.task}</p>
            </div>
            <span className={`pill ${run.status === "done" ? "pill--ok" : run.status === "error" ? "pill--bad" : ""}`}>{run.status}</span>
          </div>

          {run.stages.length > 0 && (
            <div className="stage-grid">
              {run.stages.map((s) => (
                <article key={s.id} className={`stage stage--${s.status}`}>
                  <header>
                    <strong>{s.title}</strong>
                    <span className="muted small">{s.agentLabel} · {s.model || s.provider}</span>
                  </header>
                  {s.status === "waiting" && <p className="muted">Aguardando a etapa anterior.</p>}
                  {s.status === "running" && <div className="loading" />}
                  {s.text && <pre>{s.text}</pre>}
                  {s.error && <p className="alert">{s.error}</p>}
                </article>
              ))}
            </div>
          )}

          {run.compare.length > 0 && (
            <div className="stage-grid">
              {run.compare.map((c, i) => (
                <article key={`${c.provider}-${i}`} className="stage">
                  <header>
                    <strong>{c.providerName}</strong>
                    <span className="muted small">{c.model} · {c.latencyMs} ms</span>
                  </header>
                  {c.ok ? <pre>{c.reply}</pre> : <p className="alert">{c.error}</p>}
                </article>
              ))}
            </div>
          )}

          {run.finalText && (
            <div className="final">
              <h2>Resposta final</h2>
              <pre>{run.finalText}</pre>
            </div>
          )}
          {run.error && <p className="alert">{run.error}</p>}
        </section>
      )}
    </div>
  );
}

function Role({ label, value, onChange, ais }: { label: string; value: string; onChange: (v: string) => void; ais: VaultEntry[] }) {
  return (
    <label className="stack">
      <span>{label}</span>
      <select value={value} onChange={(e) => onChange(e.target.value)}>
        {ais.map((a) => (
          <option key={a.id} value={a.id}>{a.label} — {a.providerName}</option>
        ))}
      </select>
    </label>
  );
}
