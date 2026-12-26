import { useEffect, useState, type FormEvent } from "react";
import { IconKey, IconPlay, IconRefresh, IconTrash } from "../components/Icons";
import { api, isTauri, PROVIDER_NAMES, type PrefixGuess, type VaultEntry } from "../lib/api";

export default function Ais() {
  const [entries, setEntries] = useState<VaultEntry[]>([]);
  const [key, setKey] = useState("");
  const [label, setLabel] = useState("");
  const [guess, setGuess] = useState<PrefixGuess | null>(null);
  const [busy, setBusy] = useState(false);
  const [testing, setTesting] = useState<string | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [cardMsg, setCardMsg] = useState<Record<string, { ok: boolean; text: string }>>({});

  const reload = () => void api.vaultList().then(setEntries).catch((e) => setMsg({ ok: false, text: (e as Error).message }));

  useEffect(() => { reload(); }, []);

  useEffect(() => {
    if (key.trim().length < 4) { setGuess(null); return; }
    const t = setTimeout(() => void api.vaultDetect(key).then(setGuess).catch(() => setGuess(null)), 120);
    return () => clearTimeout(t);
  }, [key]);

  const connect = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true); setMsg(null);
    try {
      const entry = await api.vaultConnect(key, label);
      setKey(""); setLabel("");
      reload();
      const modelo = entry.model ? ` · modelo ${entry.model}` : "";
      setMsg({ ok: true, text: `${entry.providerName} conectada${modelo}. Use Testar para confirmar com um pedido real.` });
    } catch (err) {
      setMsg({ ok: false, text: (err as Error).message });
    } finally {
      setBusy(false);
    }
  };

  const test = async (id: string) => {
    setTesting(id); setMsg(null);
    try {
      const result = await api.vaultTest(id);
      reload();
      if (result.ok) {
        setCardMsg((cur) => ({ ...cur, [id]: { ok: true, text: `${result.providerName} · ${result.model} respondeu em ${result.latencyMs} ms: “${result.reply || "ok"}”` } }));
      } else {
        setCardMsg((cur) => ({ ...cur, [id]: { ok: false, text: result.error || "O teste falhou." } }));
      }
    } catch (err) {
      setCardMsg((cur) => ({ ...cur, [id]: { ok: false, text: (err as Error).message } }));
    } finally {
      setTesting(null);
    }
  };

  const probe = async (id: string) => {
    setTesting(id); setMsg(null);
    try {
      const entry = await api.vaultProbe(id);
      reload();
      setMsg({ ok: Boolean(entry.model), text: entry.model ? `Detectado: ${entry.providerName} · ${entry.model}` : (entry.detectNote || "Não confirmei o provedor.") });
    } catch (err) {
      setMsg({ ok: false, text: (err as Error).message });
    } finally {
      setTesting(null);
    }
  };

  const remove = async (id: string) => {
    try {
      await api.vaultRemove(id);
      setEntries((list) => list.filter((x) => x.id !== id));
    } catch (err) {
      setMsg({ ok: false, text: (err as Error).message });
    }
  };

  return (
    <div className="page page--wide">
      <header className="page__header">
        <p className="eyebrow">Conexões</p>
        <h1>Suas IAs</h1>
        <p className="muted">Cole a API key. O app reconhece o provedor e o modelo. A chave fica só nesta máquina.</p>
      </header>

      {!isTauri && (
        <p className="alert">Você está no navegador. Dá para ver a interface, mas o Teste real e o probe só rodam no app desktop.</p>
      )}

      <section className="card">
        <h2>Adicionar IA</h2>
        <p className="muted small">OpenAI, Anthropic, Gemini, xAI, Mistral, Groq, DeepSeek, OpenRouter, Together, Cohere e outros.</p>
        <form className="vault-form" onSubmit={connect}>
          <div className="field">
            <input
              type="password"
              placeholder="Cole aqui a API key"
              value={key}
              onChange={(e) => setKey(e.target.value)}
              autoComplete="off"
              spellCheck={false}
            />
            {key && guess && (
              <span className={`detect ${guess.provider ? "detect--ok" : ""}`}>
                {guess.provider ? PROVIDER_NAMES[guess.provider] ?? guess.provider : "Provedor ainda incerto"}
                {guess.note ? ` — ${guess.note}` : ""}
              </span>
            )}
          </div>
          <input placeholder="Apelido (opcional)" value={label} onChange={(e) => setLabel(e.target.value)} />
          <button className="btn btn--primary" disabled={busy || key.trim().length < 12}>
            <IconKey width={16} height={16} /> {busy ? "Conectando…" : "Conectar"}
          </button>
        </form>
        {msg && <p className={msg.ok ? "note note--ok" : "alert"}>{msg.text}</p>}
      </section>

      {entries.length === 0 ? (
        <section className="card empty-card">
          <p className="muted">Nenhuma IA conectada ainda. Cole a primeira chave acima.</p>
        </section>
      ) : (
        <section className="ai-grid">
          {entries.map((e) => (
            <article key={e.id} className="card ai-card">
              <header>
                <span className={`dot dot--${e.provider}`} />
                <div className="grow">
                  <strong>{e.label}</strong>
                  <span className="muted small">{e.providerName} · <code>{e.hint}</code></span>
                </div>
                <Status entry={e} />
              </header>
              <dl className="ai-meta">
                <div><dt>Provedor</dt><dd>{e.providerName}</dd></div>
                <div><dt>Modelo</dt><dd>{e.model || "ainda não detectado"}</dd></div>
                <div><dt>Último teste</dt><dd>{formatTest(e)}</dd></div>
              </dl>
              {e.lastReply && <p className="reply">“{e.lastReply}”</p>}
              {cardMsg[e.id] && <p className={cardMsg[e.id].ok ? "note note--ok" : "alert"}>{cardMsg[e.id].text}</p>}
              {!cardMsg[e.id] && e.lastError && <p className="alert">{e.lastError}</p>}
              {e.detectNote && e.detectNote !== e.lastError && e.detectNote !== cardMsg[e.id]?.text && (
                <p className="muted small">{e.detectNote}</p>
              )}
              <div className="actions">
                <button className="btn btn--primary" disabled={testing === e.id} onClick={() => void test(e.id)}>
                  <IconPlay width={16} height={16} /> {testing === e.id ? "Testando…" : "Testar"}
                </button>
                <button className="btn" disabled={testing === e.id} onClick={() => void probe(e.id)}>
                  <IconRefresh width={16} height={16} /> Detectar
                </button>
                <button className="icon-btn" title="Remover" onClick={() => void remove(e.id)}>
                  <IconTrash width={16} height={16} />
                </button>
              </div>
            </article>
          ))}
        </section>
      )}
    </div>
  );
}

function Status({ entry }: { entry: VaultEntry }) {
  if (entry.lastOk === true) return <span className="pill pill--ok">ok</span>;
  if (entry.lastOk === false) return <span className="pill pill--bad">falhou</span>;
  return <span className="pill">sem teste</span>;
}

function formatTest(e: VaultEntry) {
  if (e.lastOk == null) return "ainda não testada";
  const when = e.lastTestedAt ? new Date(e.lastTestedAt * 1000).toLocaleString("pt-BR") : "";
  const ms = e.lastLatencyMs != null ? ` · ${e.lastLatencyMs} ms` : "";
  return `${e.lastOk ? "funcionou" : "falhou"}${ms}${when ? ` · ${when}` : ""}`;
}
