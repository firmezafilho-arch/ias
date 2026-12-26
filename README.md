# IAS Nexus

App desktop para Windows que conecta várias IAs pela API key de cada uma e coloca essas IAs para trabalhar juntas.

A base visual, o cofre e o empacotamento Tauri vieram do `IAS-Nexus-Etapa0.zip`. Esta versão acrescenta o núcleo de IA: reconhecimento do provedor, Teste real e a Mesa de colaboração.

## O que o app faz

1. Você cola a API key.
2. O app limpa a chave, reconhece o provedor pelo formato e, se o formato for ambíguo, faz um probe leve na API.
3. Com a chave aceita, lista os modelos da conta e escolhe um padrão rápido.
4. Cada IA conectada tem o botão **Testar**, que envia um pedido mínimo de verdade e mostra se funcionou, o provedor, o modelo, a latência e a resposta.
5. Na **Mesa**, as IAs colaboram numa tarefa: uma pesquisa, outra critica e outra escreve. Também dá para comparar respostas lado a lado.

Provedores cobertos: OpenAI, Anthropic, Google Gemini, xAI, Mistral, Groq, DeepSeek, OpenRouter, Together, Cohere, Perplexity, Cerebras, Fireworks, NVIDIA NIM, Hugging Face, Moonshot, SiliconFlow, SambaNova e Qwen.

## Como o reconhecimento e o Teste funcionam

**Formato.** Prefixos exclusivos apontam o provedor na hora, por exemplo `sk-ant-` (Anthropic), `sk-or-` (OpenRouter), `gsk_` (Groq), `xai-` (xAI), `AIza` / `AQ.` (Google), `csk-` (Cerebras), `nvapi-` (NVIDIA), `hf_` (Hugging Face), `tgp_v1_` (Together).

**Probe.** `sk-` puro é usado por OpenAI, DeepSeek, Moonshot, SiliconFlow e Qwen. Chaves sem prefixo (Mistral, Cohere, Together legado) também são ambíguas. Nesses casos o backend chama `GET /models` de cada candidato e fica com o primeiro que aceitar a chave. A chave só vai para o provedor candidato daquela tentativa.

**Modelo.** A lista devolvida pela API é filtrada (sem embeddings, TTS, imagem) e o app prefere nomes rápidos (`flash`, `mini`, `haiku`, `small`…).

**Testar.** O backend lê a chave no cofre e envia um chat mínimo (`Responda apenas com a palavra ok.`, 16 tokens). Sucesso ou falha vêm da API real. Não existe estado de sucesso falso. No navegador, o Teste recusa de propósito, porque a chamada só acontece no app desktop.

## Onde ficam as chaves

- Windows: Gerenciador de Credenciais, serviço `IAS Nexus`.
- Desenvolvimento fora do Windows: chaveiro do sistema; se ele não existir, arquivo local `vault.json` com permissão `0600` na pasta de dados do app.
- O SQLite guarda só apelido, provedor, modelo e uma dica mascarada (`sk-a…9xYz`).
- A interface nunca recebe a chave completa. Logs nunca gravam a chave inteira.

Não commite chaves. O `.gitignore` já bloqueia `.env` e arquivos de cofre.

## Como rodar

### Windows (recomendado)

1. Instale [Node.js 22 LTS](https://nodejs.org) e [Rust](https://rustup.rs) (aceite o Visual Studio C++ Build Tools).
2. No PowerShell, na pasta do projeto:

```powershell
npm install
npm run app:dev
```

Isso abre o app em modo desenvolvimento.

### Linux (esta máquina / desenvolvimento)

Dependências do Tauri 2: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`.

```bash
npm install
npm run app:dev
```

Para só desenhar a interface no navegador: `npm run dev` e abra `http://localhost:1420`. O Teste real não roda nesse modo.

Testes do backend:

```bash
cargo test --manifest-path src-tauri/Cargo.toml
```

## Como gerar o .exe

O `.exe` de Windows precisa ser compilado no Windows (ou no GitHub Actions com `windows-latest`). Cross-compile a partir deste Linux não é o caminho suportado.

### No seu PC Windows

```powershell
npm install
npm run app:build
```

Saída:

- Instalador: `src-tauri\target\release\bundle\nsis\IAS Nexus_0.2.0_x64-setup.exe`
- Executável: `src-tauri\target\release\ias-nexus.exe`

A primeira compilação demora porque baixa e compila as dependências do Tauri.

### Pelo GitHub, sem instalar nada

1. Envie o código (push ou pull request).
2. Abra **Actions → Build Windows**.
3. Baixe o artefato **IAS-Nexus-windows** (instalador NSIS + `ias-nexus.exe`).

O workflow também pode ser disparado em **Run workflow**.

## Pastas de dados

| O quê | Windows |
|---|---|
| Banco e configurações | `%APPDATA%\com.douglas.iasnexus\nexus.db` |
| Logs | `%LOCALAPPDATA%\com.douglas.iasnexus\logs\` |
| API keys | Gerenciador de Credenciais → entradas `IAS Nexus` |

## O que foi reaproveitado e o que foi observado em outros apps

Do zip da Etapa 0: Tauri 2 + React, cofre, SQLite, bandeja, instância única, diagnóstico, ícones e o workflow de build Windows.

Padrões públicos usados como referência, sem copiar código:

- **TypingMind / Msty**: trazer a própria chave e pagar o provedor direto.
- **ChatHub / big-AGI Beam**: a mesma pergunta lado a lado.
- **Parley / Trident**: papéis distintos (rascunho, crítica, documento compartilhado).
- **Vexi / keyprobe**: detectar o provedor pelo prefixo, limpar a chave colada e só confiar depois de um probe real.

A Mesa padrão (pesquisar → criticar → escrever) junta o pipeline de crítica desses workspaces com a síntese de um redator final.

## Limites

- Sem chave válida de algum provedor, o Teste e a Mesa falham com o erro da API. Isso é esperado.
- Detecção por probe envia a chave só aos candidatos daquele formato, nunca a todos os provedores de uma vez quando o prefixo já é exclusivo.
- Modelos mudam com o tempo; o app escolhe a partir da lista atual da conta, com um fallback se a lista vier vazia.
- Ollama e endpoints locais ainda não têm tela própria.
- Home Lab e Modo eFootball da Etapa 0 ficaram de fora: este recorte é o orquestrador de IAs.
