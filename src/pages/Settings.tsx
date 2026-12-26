import { useEffect, useState, type ReactNode } from "react";
import { IconFolder, IconRefresh } from "../components/Icons";
import { api, type Accent, type AppSettings, type Diagnostics, type Theme } from "../lib/api";

interface Props {
  settings: AppSettings;
  onChange: (s: AppSettings) => Promise<AppSettings>;
}

export default function Settings({ settings, onChange }: Props) {
  const [error, setError] = useState<string | null>(null);

  const set = async <K extends keyof AppSettings>(key: K, value: AppSettings[K]) => {
    setError(null);
    try {
      await onChange({ ...settings, [key]: value });
    } catch (e) {
      setError((e as Error).message);
    }
  };

  return (
    <div className="page">
      <header className="page__header">
        <p className="eyebrow">Ajustes</p>
        <h1>Configurações</h1>
        {error && <p className="alert">{error}</p>}
      </header>

      <Section title="Aparência">
        <Row label="Tema">
          <Segmented<Theme>
            value={settings.theme}
            options={[["system", "Sistema"], ["dark", "Escuro"], ["light", "Claro"]]}
            onChange={(v) => set("theme", v)}
          />
        </Row>
        <Row label="Cor de destaque">
          <div className="swatches">
            {(["violet", "blue", "green", "orange"] as Accent[]).map((a) => (
              <button
                key={a}
                aria-label={a}
                className={`swatch swatch--${a} ${settings.accent === a ? "is-active" : ""}`}
                onClick={() => set("accent", a)}
              />
            ))}
          </div>
        </Row>
        <Row label="Animações" hint="Desligar deixa a interface ainda mais leve.">
          <Toggle checked={settings.animations} onChange={(v) => set("animations", v)} />
        </Row>
      </Section>

      <Section title="Comportamento">
        <Row label="Fechar vai para a bandeja" hint="O X esconde o app perto do relógio em vez de fechar.">
          <Toggle checked={settings.minimizeToTray} onChange={(v) => set("minimizeToTray", v)} />
        </Row>
        <Row label="Iniciar com o Windows">
          <Toggle checked={settings.startWithWindows} onChange={(v) => set("startWithWindows", v)} />
        </Row>
        <Row label="Começar escondido" hint="Ao iniciar com o Windows, abre direto na bandeja.">
          <Toggle
            checked={settings.startMinimized}
            disabled={!settings.startWithWindows}
            onChange={(v) => set("startMinimized", v)}
          />
        </Row>
      </Section>

      <Section title="Privacidade das chaves" subtitle="As API keys ficam no cofre desta máquina. A interface só vê uma dica mascarada.">
        <p className="muted small">
          No Windows o cofre usa o Gerenciador de Credenciais. Fora do Windows, se o chaveiro do sistema
          não estiver disponível, o app grava um arquivo local com permissão restrita. Nada disso entra no Git.
        </p>
      </Section>

      <DiagnosticsSection />
    </div>
  );
}

function DiagnosticsSection() {
  const [d, setD] = useState<Diagnostics | null>(null);
  const load = () => void api.diagnostics().then(setD).catch(() => undefined);

  useEffect(() => {
    load();
    const t = setInterval(load, 3000);
    return () => clearInterval(t);
  }, []);

  return (
    <Section
      title="Diagnóstico"
      subtitle="Tempo de abertura, memória e pastas locais."
      action={<button className="icon-btn" title="Atualizar" onClick={load}><IconRefresh width={16} height={16} /></button>}
    >
      {!d ? <div className="loading" /> : (
        <>
          <div className="stats">
            <Stat label="Abertura" value={d.startupMs != null ? `${d.startupMs} ms` : "—"} />
            <Stat label="Memória" value={d.memoryMb ? `${d.memoryMb.toFixed(0)} MB` : "—"} />
            <Stat label="Processos" value={String(d.processCount || "—")} />
            <Stat label="Aberto há" value={formatUptime(d.uptimeS)} />
          </div>
          <dl className="details">
            <dt>Versão</dt><dd>{d.version}</dd>
            <dt>Sistema</dt><dd>{d.os} · {d.cpuCores} núcleos</dd>
            <dt>Banco de dados</dt><dd>esquema v{d.dbSchema}</dd>
            <dt>Dados</dt><dd className="path">{d.dataDir}</dd>
            <dt>Logs</dt><dd className="path">{d.logDir}</dd>
          </dl>
          <div className="actions">
            <button className="btn" onClick={() => void api.openFolder("data")}><IconFolder width={16} height={16} /> Abrir pasta de dados</button>
            <button className="btn" onClick={() => void api.openFolder("logs")}><IconFolder width={16} height={16} /> Abrir logs</button>
          </div>
        </>
      )}
    </Section>
  );
}

function formatUptime(s: number) {
  if (s < 60) return `${s} s`;
  if (s < 3600) return `${Math.floor(s / 60)} min`;
  return `${Math.floor(s / 3600)} h ${Math.floor((s % 3600) / 60)} min`;
}

function Section({ title, subtitle, action, children }: { title: string; subtitle?: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="card section">
      <div className="section__head">
        <div>
          <h2>{title}</h2>
          {subtitle && <p className="muted small">{subtitle}</p>}
        </div>
        {action}
      </div>
      {children}
    </section>
  );
}

function Row({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="row">
      <div>
        <div>{label}</div>
        {hint && <div className="muted small">{hint}</div>}
      </div>
      {children}
    </div>
  );
}

function Toggle({ checked, onChange, disabled }: { checked: boolean; onChange: (v: boolean) => void; disabled?: boolean }) {
  return (
    <button
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      className={`toggle ${checked ? "is-on" : ""}`}
      onClick={() => onChange(!checked)}
    >
      <span />
    </button>
  );
}

function Segmented<T extends string>({ value, options, onChange }: { value: T; options: [T, string][]; onChange: (v: T) => void }) {
  return (
    <div className="segmented">
      {options.map(([v, l]) => (
        <button key={v} className={v === value ? "is-active" : ""} onClick={() => onChange(v)}>{l}</button>
      ))}
    </div>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="stat">
      <span className="muted small">{label}</span>
      <strong>{value}</strong>
    </div>
  );
}
