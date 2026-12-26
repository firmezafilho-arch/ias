// Ponte tipada entre a interface e o backend em Rust.
// Toda chamada ao backend passa por aqui.
//
// No navegador (npm run dev sem Tauri) o cofre fica só em memória.
// O Teste NÃO finge sucesso: sem o app desktop ele falha de propósito.

import { invoke } from "@tauri-apps/api/core";

export type Theme = "system" | "dark" | "light";
export type Accent = "violet" | "blue" | "green" | "orange";

export interface AppSettings {
  theme: Theme;
  accent: Accent;
  minimizeToTray: boolean;
  startWithWindows: boolean;
  startMinimized: boolean;
  animations: boolean;
}

export interface PrefixGuess {
  provider: string | null;
  candidates: string[];
  exclusive: boolean;
  note: string;
}

export interface VaultEntry {
  id: string;
  provider: string;
  providerName: string;
  label: string;
  hint: string;
  model: string;
  createdAt: number;
  lastOk: boolean | null;
  lastError: string | null;
  lastTestedAt: number | null;
  lastLatencyMs: number | null;
  lastReply: string | null;
  detectNote: string;
}

export interface ChatResult {
  ok: boolean;
  provider: string;
  providerName: string;
  model: string;
  latencyMs: number;
  reply: string;
  error: string | null;
}

export interface StageState {
  id: string;
  title: string;
  status: string;
  agentLabel: string;
  provider: string;
  model: string;
  text: string;
  error: string | null;
  latencyMs: number | null;
}

export interface CouncilRun {
  id: string;
  task: string;
  status: string;
  stages: StageState[];
  compare: ChatResult[];
  finalText: string;
  error: string | null;
}

export interface RoleAssign {
  researchId: string;
  critiqueId: string;
  writeId: string;
}

export interface Diagnostics {
  version: string;
  startupMs: number | null;
  memoryMb: number;
  processCount: number;
  cpuCores: number;
  os: string;
  dataDir: string;
  logDir: string;
  dbSchema: number;
  uptimeS: number;
}

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri) return mock(cmd, args) as T;
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === "string" ? e : String(e));
  }
}

export const api = {
  appReady: () => call<number>("app_ready"),
  getSettings: () => call<AppSettings>("get_settings"),
  saveSettings: (settings: AppSettings) => call<AppSettings>("save_settings", { settings }),
  vaultList: () => call<VaultEntry[]>("vault_list"),
  vaultDetect: (key: string) => call<PrefixGuess>("vault_detect", { key }),
  vaultConnect: (key: string, label: string) => call<VaultEntry>("vault_connect", { key, label }),
  vaultRemove: (id: string) => call<void>("vault_remove", { id }),
  vaultProbe: (id: string) => call<VaultEntry>("vault_probe", { id }),
  vaultTest: (id: string) => call<ChatResult>("vault_test", { id }),
  councilStart: (task: string, roles: RoleAssign) => call<CouncilRun>("council_start", { task, roles }),
  councilCompare: (task: string, ids: string[]) => call<CouncilRun>("council_compare", { task, ids }),
  councilStatus: (id: string) => call<CouncilRun>("council_status", { id }),
  diagnostics: () => call<Diagnostics>("get_diagnostics"),
  log: (level: "info" | "warn" | "error", message: string) =>
    call<void>("log_from_ui", { level, message }).catch(() => undefined),
  openFolder: (which: "data" | "logs") => call<void>("open_folder", { which }),
};

export const PROVIDER_NAMES: Record<string, string> = {
  anthropic: "Anthropic (Claude)",
  openai: "OpenAI (ChatGPT)",
  google: "Google (Gemini)",
  xai: "xAI (Grok)",
  mistral: "Mistral",
  groq: "Groq",
  deepseek: "DeepSeek",
  openrouter: "OpenRouter",
  together: "Together AI",
  cohere: "Cohere",
  perplexity: "Perplexity",
  cerebras: "Cerebras",
  fireworks: "Fireworks AI",
  nvidia: "NVIDIA NIM",
  huggingface: "Hugging Face",
  moonshot: "Moonshot (Kimi)",
  siliconflow: "SiliconFlow",
  sambanova: "SambaNova",
  qwen: "Qwen (DashScope)",
  desconhecido: "Desconhecido",
};

const mockState = {
  settings: {
    theme: "system",
    accent: "violet",
    minimizeToTray: true,
    startWithWindows: false,
    startMinimized: true,
    animations: true,
  } as AppSettings,
  vault: [] as VaultEntry[],
};

function mockGuess(key: string): PrefixGuess {
  const k = key.replace(/\s+/g, "");
  const rules: [string, string][] = [
    ["sk-ant-", "anthropic"], ["sk-or-", "openrouter"], ["sk-proj-", "openai"],
    ["xai-", "xai"], ["gsk_", "groq"], ["pplx-", "perplexity"], ["csk-", "cerebras"],
    ["fw_", "fireworks"], ["nvapi-", "nvidia"], ["hf_", "huggingface"],
    ["tgp_v1_", "together"], ["AIza", "google"], ["AQ.", "google"],
  ];
  const hit = rules.find(([p]) => k.startsWith(p));
  if (hit) {
    return { provider: hit[1], candidates: [hit[1]], exclusive: true, note: "Prefixo exclusivo." };
  }
  if (k.startsWith("sk-")) {
    return {
      provider: "openai",
      candidates: ["openai", "deepseek", "moonshot", "siliconflow", "qwen"],
      exclusive: false,
      note: "Vários provedores usam sk-. O probe no app desktop confirma.",
    };
  }
  return { provider: null, candidates: [], exclusive: false, note: "Formato não reconhecido." };
}

function mock(cmd: string, args: Record<string, unknown> = {}): unknown {
  switch (cmd) {
    case "app_ready": return Math.round(performance.now());
    case "get_settings": return { ...mockState.settings };
    case "save_settings": mockState.settings = args.settings as AppSettings; return { ...mockState.settings };
    case "vault_list": return [...mockState.vault];
    case "vault_detect": return mockGuess(String(args.key));
    case "vault_connect": {
      const key = String(args.key).trim();
      if (key.length < 12) throw new Error("Essa API key parece incompleta.");
      const guess = mockGuess(key);
      const provider = guess.provider ?? "desconhecido";
      const e: VaultEntry = {
        id: `${provider}-${Date.now()}`,
        provider,
        providerName: PROVIDER_NAMES[provider] ?? provider,
        label: String(args.label).trim() || (PROVIDER_NAMES[provider] ?? provider),
        hint: `${key.slice(0, 4)}…${key.slice(-4)}`,
        model: "",
        createdAt: Math.floor(Date.now() / 1000),
        lastOk: null, lastError: null, lastTestedAt: null, lastLatencyMs: null, lastReply: null,
        detectNote: "Pré-visualização no navegador. Abra o app desktop para o probe real.",
      };
      mockState.vault.push(e);
      return e;
    }
    case "vault_remove": mockState.vault = mockState.vault.filter((v) => v.id !== args.id); return;
    case "vault_probe":
    case "vault_test":
      throw new Error("O teste real só funciona no app desktop. No navegador a chamada à API não é feita.");
    case "council_start":
    case "council_compare":
      throw new Error("A mesa de colaboração só chama as IAs no app desktop.");
    case "council_status":
      throw new Error("Nenhuma execução no navegador.");
    case "get_diagnostics": return {
      version: "0.2.0 (navegador)", startupMs: Math.round(performance.now()), memoryMb: 0, processCount: 0,
      cpuCores: navigator.hardwareConcurrency, os: navigator.platform, dataDir: "—", logDir: "—", dbSchema: 2,
      uptimeS: Math.round(performance.now() / 1000),
    } satisfies Diagnostics;
    default: return undefined;
  }
}
