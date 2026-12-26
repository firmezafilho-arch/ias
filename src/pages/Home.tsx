import { useEffect, useState } from "react";
import type { PageId } from "../App";
import { api, type VaultEntry } from "../lib/api";

function greeting() {
  const h = new Date().getHours();
  return h < 12 ? "Bom dia" : h < 18 ? "Boa tarde" : "Boa noite";
}

export default function Home({ onNavigate }: { onNavigate: (p: PageId) => void }) {
  const [ais, setAis] = useState<VaultEntry[]>([]);

  useEffect(() => {
    void api.vaultList().then(setAis).catch(() => undefined);
  }, []);

  const ok = ais.filter((a) => a.lastOk === true).length;

  return (
    <div className="page">
      <header className="page__header">
        <p className="eyebrow">IAS Nexus</p>
        <h1>{greeting()}, Douglas</h1>
        <p className="muted">Conecte várias IAs com a própria chave e coloque-as para trabalhar juntas.</p>
      </header>

      <section className="hero card">
        <div>
          <h2>Uma mesa, várias mentes</h2>
          <p className="muted">
            Cole a API key. O app reconhece o provedor, escolhe um modelo e deixa um botão Testar
            para confirmar com um pedido real. Depois, na Mesa, uma IA pesquisa, outra critica e outra escreve.
          </p>
        </div>
        <div className="hero__stats">
          <div><strong>{ais.length}</strong><span>IAs conectadas</span></div>
          <div><strong>{ok}</strong><span>testes ok</span></div>
        </div>
      </section>

      <section className="grid-2">
        <button className="card card--action" onClick={() => onNavigate("ais")}>
          <strong>Conectar uma IA</strong>
          <span className="muted">Cole a chave. O provedor e o modelo aparecem sozinhos.</span>
        </button>
        <button className="card card--action" onClick={() => onNavigate("mesa")}>
          <strong>Abrir a Mesa</strong>
          <span className="muted">Pesquisa, crítica e redação com as IAs que você já testou.</span>
        </button>
      </section>

      <section className="card">
        <h2>Como o reconhecimento funciona</h2>
        <ol className="steps">
          <li><strong>Formato da chave.</strong> Prefixos como <code>sk-ant-</code>, <code>gsk_</code> e <code>AIza</code> apontam o provedor na hora.</li>
          <li><strong>Probe leve.</strong> Se o formato for ambíguo (<code>sk-</code> puro, chave sem prefixo), o app pergunta à API de cada candidato.</li>
          <li><strong>Modelo.</strong> A lista de modelos da conta escolhe um padrão rápido para o Teste e para a Mesa.</li>
        </ol>
      </section>
    </div>
  );
}
