# Decisões do phx

Por que ele é feito assim. Antes de desfazer algo que parece estranho, procure aqui.

Para acrescentar: a decisão nova vai no fim, com a data. Uma que mudou não se apaga; ganha "Trocada por D…". A fonte fica entre
colchetes. **Rever quando** é sugestão de quem escreveu este registro, salvo quando houver fonte.

## D1 · O phx dirige o Claude Code, não a API

**Escolha:** abrir `claude -p` com stream-json, um processo por aba.
**Por quê:** usa o login, as ferramentas, os MCPs e o histórico que já existem, sem outra chave. [README]
**Custo:** depende de um formato que o Claude Code pode mudar; só `src/claude/streamJson.ts` o conhece.
**Rever quando:** o formato mudar com frequência.

## D2 · A tela do terminal é montada em linhas

**Escolha:** calcular cada linha em TypeScript e usar o Ink só para imprimir.
**Descartado:** o flexbox do Ink para telas complexas.
**Por quê:** dá para testar o desenho sem terminal, e o clique sabe onde cada coisa ficou. [`docs/ARCHITECTURE.md`]

## D3 · Um motor para o terminal e o web

**Escolha:** o web roda o `controller.ts` do terminal, sem tela.
**Por quê:** conversa, permissão, fila, flows e tickets são o mesmo código nos dois. [8811a48, `web/engine/server.ts`]
**Custo:** mexer num hook muda os dois, e o motor chama funções pelo nome, sem o compilador conferir. O teste do motor cobre isso.
**Rever quando:** um dos dois for abandonado.

## D4 · O motor do web é um processo à parte, num arquivo de socket

**Por quê:** reiniciar o site não corta uma resposta no meio, e nenhuma porta de rede fica aberta para o motor. [`web/src/lib/engine-client.ts`]
**Custo:** depois de atualizar o phx, é preciso `/restart` no chat.

## D5 · O DeepSeek só entra a partir de 70% do plano semanal

**Antes:** o DeepClaude sempre delegava. Antes disso, usava o Opus até em mensagem simples. [62aebeb, 651fd6d]
**Escolha:** abaixo de 70%, Claude puro (Sonnet por padrão); acima, o Claude decide e revisa, e o DeepSeek faz o trabalho barato. [d600705]
**Por quê:** o resto da semana dura mais, sem perder qualidade quando há plano sobrando. [`src/providers/orchestrator.ts`]
**Confirmado em 2026-12-27:** a delegação fica (D26).

## D6 · O DeepSeek trabalha numa cópia do projeto

**Antes:** ele editava a pasta do usuário, e o resultado do teste era só a palavra dele.
**Escolha:** uma cópia (git worktree), o teste rodado pelo phx e um patch que só entra com aprovação. [48ce495]

## D7 · `/work` proíbe delegar código

**Por quê:** a delegação manda o código sem máscara; em projeto do trabalho isso não pode. As ferramentas de texto continuam, porque
mascaram antes. [a182eff]
**Limite:** a marca é por computador, porque a pasta muda de lugar em cada um.

## D8 · Mascarar antes de enviar, ligado por padrão

**Escolha:** reconhecer segredos e dados pessoais pelo formato, e negar ao Claude a leitura do `.env`. [README]
**Limite:** senha solta numa frase pode passar, e a saída dos comandos que o Claude roda não é filtrada. Para senhas, `/secret`.

## D9 · O Grok saiu e voltou; o Copilot não

**Antes:** os dois entraram em 2026-12-12 e saíram em 2026-12-14. [6d0bb26, a02dc4d, afb6f61]
**Escolha:** só o Grok voltou, pelo protocolo ACP, como modelo de uma aba. [d98f6a9]
**A confirmar:** por que saíram e por que o Copilot não voltou; os commits não dizem.

## D10 · Só o modelo grátis troca conversa longa por um resumo

**Antes:** toda conversa grande recomeçava com um resumo curto.
**Por quê:** era a principal causa de contexto perdido. O grátis continua assim porque não tem cache e reenvia tudo a cada volta. [d600705]

## D11 · Demanda vira ticket, não memória

**Escolha:** uma nota por demanda (no Obsidian até a D34), só com escopo e solução, com cópia no banco. [58e6dde, afb6f61]
**Descartado:** salvar tudo como memória.

## D12 · O código é todo em inglês

**Escolha:** código, comandos, prompts e nomes de arquivo em inglês, sem manter os nomes antigos. [6e88f19]
**Custo:** existe uma migração de dados (`src/lib/migrate.ts`), e todos os computadores precisam da versão nova.
**Exceção:** `docs/PRD.md` e este arquivo, porque é o usuário quem confirma. O web hoje mistura as duas línguas.
**A confirmar:** o motivo da mudança, e em que língua o web deve ficar.

## D13 · Sincronizar por um banco do próprio usuário

**Escolha:** Neon Postgres, comparando com o último sync; em conflito, a versão perdedora de agentes e flows fica guardada. [9e74172]
**Chaves de API:** vão cifradas, com a senha tirada do endereço do banco: uma cópia do banco sozinha não as revela. [b92f8dd]
**Não vai:** conversas, abas e código.

## D14 · O `ctrl+r` termina o app e um supervisor abre outro

**Antes:** o app novo abria dentro do velho, que ficava na memória: cerca de 200 MB cada, e uma sessão tinha 11. [8215aa7]
**Também:** instala as dependências e volta à versão anterior se algo falhar, sem apagar trabalho sem commit. [9e81260]

## D15 · O radar pergunta antes e entrega pistas, não fatos

**Escolha:** o Claude continua no comando; o Grok só procura, sem memória, numa pasta vazia, com limite de 10 por dia. [59c3e59]

## D16 · A busca nos livros roda neste computador

**Escolha:** um pacote em Python, com busca por palavras e por sentido, e a página citada. [9072f42]
**Custo:** cerca de 3 GB de modelos em cada computador, e os livros ficam no repositório.
**Atenção:** os PDFs estão no git. O repositório não pode ficar público enquanto estiverem no histórico.

## D17 · Melhorar se mede com tarefas fixas

**Escolha:** as mesmas 10 tarefas, corrigidas por regra e nunca por opinião. [`src/bench/tasks.ts`]
**Limite:** o phx aconselha um modelo, mas não troca sozinho. [`docs/LEARNING.md`]

## D18 · Só Bun, e o projeto aberto não é confiável (2026-12-27)

**Antes:** os MCPs rodavam no Deno, que será descontinuado. [1230e44; usuário, 2026-12-27]
**Escolha:** tudo no Bun, sempre com configuração própria. O Bun executa o `bunfig.toml` da pasta: abrir um repositório desconhecido
rodava código dele. [91274f0, 48ad50f]
**A confirmar:** se o `.env` do projeto também deve ficar de fora; hoje o phx o lê.

## D19 · O studio é código de outro projeto, mantido aqui (2026-12-27)

**Escolha:** o editor Material 3 Expressive Screen UI (MIT) dentro de `web/studio`, no lugar do editor feito em casa. [f6fa9a8, tickets 35 e 79]
**Custo:** mais de 20 MB no repositório, e as melhorias do original não chegam sozinhas.

## D20 · Remover o que não se usa (2026-12-27)

**Saíram:** a triagem de logs, que nunca foi configurada; a aba sleuth; código e dependências sem uso.
[97848d9, 8f4608f, 148be9f]
**Por quê:** funcionalidade morta confunde quem mantém. [usuário, 2026-12-27]

## D21 · Uma verificação só, `bun run check` (2026-12-27)

**Escolha:** um comando para tudo, o mesmo que roda antes de cada push, e um teste que acusa documentação desatualizada. [a47a5de]
**Por quê:** quem mantém o phx são IAs, e elas precisam saber sozinhas se quebraram algo. [usuário, 2026-12-27]
**Regra:** os testes usam um `claude` falso; nunca gastam o plano.

## D22 · Terminal e web têm o mesmo peso (2026-12-27)

**Antes:** o terminal era o principal e o web, experimental. [README, usuário, 2026-12-23]
**Escolha:** uma melhoria só está pronta quando aparece nos dois. [usuário, 2026-12-27]
**Custo:** mais trabalho em cada mudança de tela; a lógica já é uma só (D3).

## D23 · O phx deve poder ser aberto ao público (2026-12-27)

**Escolha:** hoje é pessoal e privado, mas a direção é abrir. [usuário, 2026-12-27]
**Consequência:** nada da empresa, de pessoas ou com direito autoral entra no repositório a partir de agora. Limpar o que já está no
histórico é o ticket 87.

## D24 · "Permitir sempre" não cobre ações perigosas (2026-12-27)

**Antes:** o "sempre" valia para a ferramenta inteira; aceitar um comando no terminal liberava todos, inclusive `git push`.
**Escolha:** uma regra só (`src/lib/alwaysAsk.ts`) para terminal, web e Grok. O Claude Code também a recebe, para que um projeto com o comando
liberado não pule a pergunta. [usuário, 2026-12-27]
**Custo:** pergunta demais às vezes, como em `cat docs/deploy.md`. Foi preferido a perguntar de menos.
**Rever quando:** a mesma pergunta inofensiva aparecer todo dia.

## D25 · Saíram `/good`, `/bad` e `/req` (2026-12-27)

**Por quê:** não havia nenhum dado salvo deles, e o que ninguém usa sai. [usuário, 2026-12-27]
**Junto:** os botões de avaliar do web e o quadro "suas notas" do `/learning`. A melhora se mede só pelas tarefas fixas.

## D26 · O phx abre sempre no DeepClaude (2026-12-27)

**Escolha:** toda abertura começa no DeepClaude, no terminal e no web, mesmo que a aba estivesse em outro modelo. DeepSeek direto e modelo
grátis ficam como alternativas, escolhidas por aba. [usuário, 2026-12-27]

## D27 · A aba produto virou um studio de arquitetura (2026-12-27)

**Antes:** um pedido gerava PRD, SPEC e um desenho pronto, em português. Era raso: não dava para decidir nada nas peças. [usuário, 2026-12-27]
**Escolha:** a IA pode fazer o primeiro desenho, mas quem decide é o usuário, peça por peça, em inglês. O que a IA escolheu aparece como sugestão,
e o que ninguém decidiu vira pergunta. [usuário, 2026-12-27]
**Por quê o JSON e o texto gerado:** a tela precisa de dados, e os agentes leem melhor um texto. Ele é refeito a cada mudança.
**Custo:** o desenho antigo (produto.json, em docs) não abre mais; os arquivos ficam onde estão, e as telas (`telas.json`) continuam abrindo no studio.
**Falta:** o passo a passo dos fluxos no desenho e a ligação de cada tela com a rota que ela chama.
## D28 · O phx como auditor de segurança, por camadas (2026-12-27)

**Por quê:** o usuário quer desenvolver com foco em segurança e precisa achar falhas **e prová-las** nos sistemas que mantém, inspirado na proposta do ARTEX (não no código, que é AGPL). [usuário, 2026-12-27]
**Camada 1 (feita):** só leitura do código. `src/lib/security.ts` define três ferramentas reais e lê a saída JSON de cada uma; `scripts/audit.ts` (`bun run audit <pasta>`) roda gitleaks (segredos), osv-scanner (dependências) e semgrep (código). Cada achado mostra **o comando exato, a saída crua e onde olhar**, para o usuário reproduzir; o CLI não chama modelo e não envia o código a lugar nenhum (semgrep com `p/default` e `--metrics=off`). Segredos saem mascarados.
**Laudo:** a lista crua "jogava as informações sem dizer nada". [usuário, 2026-12-27] `src/lib/securityReport.ts` junta os achados por assunto (oito falhas de um pacote são uma atualização) e ordena em corrigir primeiro, confirmar no código e ver por último, sempre dizendo por quê. Cada assunto traz o que é, o que fazer e a pergunta que separa falha real de alarme falso. O texto vem do aviso publicado, da regra da ferramenta ou de um glossário fixo, sem modelo; julgar o código fica para o chat, com a pergunta já escrita. Nenhum achado é escondido. Vale no terminal e no web.
**Agente:** `secaudit` (seed em `src/lib/agents.ts`) usa o mesmo CLI, separa o que a ferramenta relatou do que ele concluiu, abre um ticket por achado confirmado e nunca diz "está seguro".
**Repeater (motor feito):** `src/lib/repeater.ts` dispara uma requisição e devolve a resposta crua, com o escopo travado pela rede: loopback sempre; alvo externo só se listado **e** com `authorized=true` (autorização por escrito). Detecta reflexão de payload para o veredito de XSS. A tela da aba (Repeater, console, findings), no web e no terminal, ainda falta.
**Camada 2 (motor feito):** o ATACANTE. `src/lib/attack.ts` manda requisições HTTP de verdade a um alvo **rodando** e tenta invadir, com a prova sendo requisição + resposta cruas (um curl que o usuário repete). Usa HTTP cru (node:http), não `fetch`, para poder forjar `Host`, `Origin` e `Sec-Fetch-*` como um site malicioso ou DNS rebinding fariam. `bun run attack <url>` (texto/--json/--ndjson). Dois modos travados pela rede: **local** (loopback = cópia sua, todo ataque pode rodar, inclusive destrutivo/RCE) e **prod** (host externo só com a lista + `authorized`; write/rce exigem `destructive` por cima). Veredito honesto por sonda: `vulnerable` (passou), `blocked` (tentou e foi recusado — nunca "seguro"), `inconclusive`, `held`. Sondas prontas (só leitura): burlar o guarda local (cross-site/rebinding), confinamento de pasta (`cwd`), headers de proteção. Sondas declaradas e **em espera** (o cerne do "invadir a todo custo"): injeção de comando/RCE pelo chat, furar o `redact`, escrever fora da pasta. Rodado em 2026-12-27 contra o phx-web no ar: o `refuse()` segurou cross-site, Host forjado e origin null; **dois achados reais** — `/api/architecture?cwd=` aceita caminho absoluto fora da área de projetos (CWE-22), e `/` sai sem CSP/X-Frame-Options/X-Content-Type-Options e com `X-Powered-By`. A tela da aba (modo Attack) ainda falta.
**Pentester autônomo (alvo → laudo):** você informa uma URL e o atacante **se vira sozinho**: faz fingerprint do alvo, **rastreia o site** (`src/lib/crawl.ts` — segue links e formulários, mapeia endpoints e parâmetros GET/POST, same-origin, limitado e no escopo) e **ataca toda a superfície**. Um ponto de injeção unificado deixa cada probe atacar qualquer parâmetro (query ou corpo, GET ou POST). Probes por parâmetro: **XSS refletido, open redirect, SQLi por erro, SQLi cego por tempo, SSTI e command injection**; por alvo: arquivos internos expostos e cabeçalhos; específicos do phx (burlar o guarda, confinamento, pontos de comando) só rodam quando o alvo É phx. O evento `surface` reporta páginas e endpoints. **Controle de acesso (IDOR/BOLA):** você fornece sessões logadas (`Target.identities`: nome + headers de sessão, ex. Cookie/Authorization; CLI `--id 'alice|Cookie: s=…'`, ou o editor de sessões na aba). O atacante rastreia autenticado como a 1ª conta e, para cada parâmetro de objeto (id, user, order…), pede o objeto dela como as OUTRAS contas e como anônimo — se vier o mesmo dado, é falha de acesso, com a prova lado a lado. **Verificação por achado:** todo veredito `vulnerable` é re-rodado antes de reportar; se entrar de novo, vem marcado `verified` (CLI e aba), cortando falso-positivo. **Classes cobertas hoje:** arquivos expostos, cabeçalhos, recon de portas (TCP, só no host-alvo e só quando o run é permitido); por parâmetro: XSS refletido e armazenado, open redirect, SQLi (erro e cego), SSTI, SSRF, XXE, upload inseguro de arquivo, command injection, e controle de acesso (IDOR/BOLA). Falta para além do teto (~7): **XSS baseado em DOM** (precisa de navegador headless — limite honesto de um scanner sem JS) e **fluxo de login automático** (hoje a sessão é colada, que cobre o essencial). O 10 segue sendo tool + humano com Burp.
**Aba (modo Attack):** `web/src/components/security/attack.tsx` (carregada sob demanda) no mesmo `/security`, com um seletor Audit/Attack. Mostra alvo (URL), modo (local/prod), achados por veredito (GOT IN/blocked/held) e um painel com o que o ataque tenta, a leitura do motor (marcada como interpretação) e a **prova** (curl + resposta). Rota: `web/src/app/api/security/attack/route.ts` faz stream do `scripts/attack.ts`. Para prod, caixas de autorização e destrutivo. Paridade no terminal = o CLI `bun run attack` + agente, como na camada 1.
**Correções de 2026-12-27 (achadas pelo próprio atacante):** (1) as rotas de architecture aceitavam qualquer caminho absoluto no `cwd` (lia `/etc`, `/root`); agora `projectFolder` confina à árvore do usuário — home, `~/projetos` e `PHX_CWD` (sabidas por env, sem chamar o engine, para não ficar frágil sob carga), com as abas abertas como fallback; `resolveTabPath` normaliza `~`/`..`. (2) `next.config.ts` passou a mandar `X-Content-Type-Options`, `X-Frame-Options: SAMEORIGIN` e CSP `frame-ancestors 'self'`, e `poweredByHeader:false`. Depois dos reparos o atacante dá tudo `blocked` no phx.
**Camada 3 (a fazer):** falhas de lógica e acesso entre contas (IDOR), reteste por achado. Sistemas do trabalho e produção só com **autorização por escrito** da empresa; nada de dados reais de clientes.

## D29 · O phx-web roda a partir do build de produção (2026-12-27)

**Por quê:** o usuário quer rodar o phx-web **compilado**, não em `next dev`. [usuário, 2026-12-27] O `next start` sobe em ~0,1 s (contra os segundos e a recompilação a cada rota do dev), sem o overhead do Turbopack em memória nem o bloco de "agent files" reescrito a cada boot.
**Como:** `scripts/phx-web` passou a servir o build (`bun run start`) em vez de `bun run dev`. Antes de subir, checa que o `.next` existe e, se não, manda rodar o build. Novo subcomando `phx-web build` = `cd web && bun run build`. Depois de mudar o código do web, é preciso rodar `phx-web build` (o rebuild é um passo separado, de propósito: abrir a janela não recompila). O e2e da janela não usa este launcher — sobe o próprio `next dev` numa cópia (`e2e/window.ts`), então o `bun run check` segue igual.

## D30 · Equipe de agentes, só com autorização (2026-12-28)

**Por quê:** ganhar agilidade em demandas grandes, sabendo que agentes gastam o plano muito mais rápido. [usuário, 2026-12-28]
**Escolha:** subagentes do próprio Claude Code, com três papéis (`src/lib/team.ts`), no máximo 3 ao mesmo tempo, e o padrão é não usar agente. Cada agente pede o cartão de permissão, sem "permitir sempre".
**Descartado:** motor próprio de swarm; "agent teams" do Claude Code (experimentais e não funcionam em `claude -p`).
**Andamento:** um bloco no chat, onde os agentes foram chamados, e uma faixa acima do campo de mensagem enquanto houver agente rodando (`src/state/team.ts`), no terminal e no web. Sem porcentagem: o agente não sabe quanto falta. 90 s sem ação nova vira aviso, nunca encerra nada. Com agente rodando, mudar uma configuração não reinicia a sessão, e trocar de modo ou de modelo espera. [usuário, 2026-12-28]
**Falta:** cópias isoladas para cada executor; medir tempo e gasto numa demanda real. No Grok a equipe e o cartão não se aplicam.

## D31 · Parar segura a fila; a fila entra no meio do trabalho; editar volta a conversa (2026-12-28)

**Por quê:** parar pedia vários cliques, o que estava na fila só ia depois de tudo, e corrigir um pedido exigia mandar tudo de novo. [usuário, 2026-12-28]
**Escolha:** o botão de parar fica sempre visível enquanto responde, e parar segura a fila até o usuário mandar. A fila é entregue ao Claude durante o trabalho, como contexto extra. Editar volta a conversa para antes da mensagem, numa cópia da sessão; os arquivos alterados ficam. Parar com agentes rodando encerra o processo do Claude, e a conversa é retomada na próxima mensagem: a parada tem que ser imediata. [usuário, 2026-12-28]
**Descartado:** mandar a edição como mensagem nova de correção (a versão errada continuaria no contexto).

## D32 · Memória própria do phx (2026-12-28)

**Por quê:** uma conversa nova não sabia onde a anterior parou, e o que existia dependia do Obsidian. [usuário, 2026-12-28]
**Escolha:** uma pasta do phx por projeto (`src/lib/memory.ts`): o phx anota cada conversa sozinho, o agente mantém o "onde paramos" (`estado.md`), e uma conversa nova recebe os dois. Só entra o que acontece dentro do phx: nada é lido dos históricos ou memórias do Claude, do Grok ou do DeepSeek, e a memória automática do Claude Code fica desligada nas sessões do phx. [usuário, 2026-12-28]
**Muda a D11:** os tickets continuam registrando a demanda; a memória fica ao lado deles.
**Cuidados:** tudo é mascarado antes de ir ao disco. Em projeto `/work`, a resposta não é guardada e o DeepSeek e o modelo grátis não recebem a memória.
**Falta:** busca com índice SQLite; o Grok receber e atualizar a memória (hoje as conversas com ele só são anotadas); sincronizar entre computadores, se o usuário quiser; (tickets e estudo saíram do Obsidian na D34).

## D33 · Histórico próprio das conversas (2026-12-28)

**Por quê:** listar, reabrir e buscar dependiam dos arquivos do Claude e do Grok, que eles apagam quando querem. [usuário, 2026-12-28]
**Escolha:** o phx guarda o que foi dito dos dois lados (`src/lib/conversations.ts`), mascarado, e lista, busca e reabre a partir dessa cópia. Se a sessão do modelo sumiu, uma nova recebe o fim da conversa (até 40 mil caracteres) e segue dela.
**Custo:** as conversas anteriores a esta mudança não aparecem mais na lista (os arquivos continuam no disco, nada é importado). A cópia não guarda ferramentas, imagens nem o raciocínio.
**Em projeto `/work`:** a cópia guarda também as respostas, só neste computador; o DeepSeek e o modelo grátis não a recebem de volta.
**Falta:** sincronizar entre computadores, se o usuário quiser.

## D34 · O phx não depende de outro programa para os seus dados (2026-12-28)

**Por quê:** os dados do phx têm de ficar no phx, sem depender do Obsidian. [usuário, 2026-12-28]
**Escolha:** tickets, estudo e notas vão para `~/.local/share/phoenix-a/`, ao lado da memória. Quem tinha no cofre recebe uma cópia no primeiro uso (`ownDir`, em `src/lib/paths.ts`); o cofre não é alterado.
**Descartado:** mover os arquivos (apagaria o original); continuar usando o cofre quando ele existe.
**Fica de fora:** o banco do `/sync` (opcional, D13) e os provedores dos modelos.
