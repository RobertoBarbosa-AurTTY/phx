# Phoenix A (phx): o que é e por quê

> Cada motivo traz a fonte entre colchetes: um commit, o README ou "usuário, data".
> **Falta** quer dizer que está decidido, mas o código ainda não cumpre: não conte com isso.
> **A confirmar** quer dizer que ninguém decidiu: uma IA deve perguntar, não supor.

## O que é

Um chat para trabalhar com o Claude Code e outros modelos no dia a dia de backend. Conversa, alterações de código, logs, erros
e tickets ficam em uma janela só. Existe no terminal (`phx`) e no navegador (`phx-web`), com o mesmo motor. [README]

## O problema

O phx nasceu por quatro motivos: trabalhar melhor, economizar o plano do Claude, proteger dados e estudar. [usuário, 2026-12-27]

- Corrigir o código que o Claude propõe exigia copiá-lo para outro lugar. No phx se edita dentro do balão, antes ou depois de aplicar. [README]
- O plano semanal do Claude acaba. O phx mostra o quanto resta e, a partir de 70%, passa o trabalho barato para o DeepSeek. [README, d600705]
- Dados pessoais e senhas podem ir junto no texto enviado a uma IA. O phx mascara antes de enviar. [README]
- O que foi pedido se perde nas conversas. Cada demanda vira um ticket, só com escopo e solução. [58e6dde]
- Estudar pede um lugar próprio, com tutor, livros e sem distração. [usuário, 2026-12-27]

## Para quem

- Uma pessoa, em mais de um computador: trabalho, casa e faculdade. [`src/lib/sync.ts`]
- Trabalha com backend e usa também para estudar, com o agente Tutor e os livros da biblioteca. [README, ea8035e, 9072f42]
- Também quem mantém o phx: IAs, no modo "vibecode". Por isso há verificação única e documentação. [usuário, 2026-12-27]

Hoje é de uma pessoa só. A intenção é abrir ao público no futuro. [usuário, 2026-12-27]

**Falta:** o repositório ainda não pode ser aberto. O histórico tem os PDFs dos livros e um IP interno (ticket 87).

## O que precisa fazer, e por quê

| Recurso | Por quê |
|---|---|
| Usar o login, as ferramentas e o histórico do Claude Code | não exige outra chave, e a conversa passa de um para o outro [README] |
| Um modelo por aba | uma aba no Claude e outra no Grok ao mesmo tempo [cab6dfb] |
| Economia a partir de 70% do plano | o resto da semana dura mais; abaixo disso, o Claude trabalha inteiro [`src/providers/orchestrator.ts`] |
| Filtro LGPD ligado por padrão | segredo e dado pessoal não saem da máquina [README] |
| `/work` | o executor do DeepSeek recebe código sem máscara; em projeto do trabalho ele fica proibido [a182eff] |
| Desfazer um turno | volta os arquivos mesmo sem git [README] |
| Tickets no Obsidian e no banco | registram a demanda no lugar de encher a memória, e medem o tempo de entrega [58e6dde, 69eb272] |
| Flows | a forma de trabalhar é definida uma vez e todo agente segue [3076ab7] |
| Logs com "investigar" | leva o erro ao Claude com a pilha e os arquivos, em busca da causa [README] |
| Biblioteca | conselhos com base nos livros, com a página citada [9072f42] |
| Radar | o Claude não sabe o que saiu ontem; o Grok procura no X e na web [59c3e59] |
| `/learning` | mede se o phx está melhorando, com as mesmas tarefas; no web, orienta o estudo [`docs/LEARNING.md`, 777eea9] |
| Arquitetura e studio | decidir o backend peça por peça e desenhar as telas antes do código, para a IA seguir em vez de supor [usuário, 2026-12-27] |
| Modo foco e vídeo sem recomendações | estudar sem distração [tickets 26 e 28] |

Não se pode perder: tickets e flows, estudo e livros, vários modelos com a economia, arquitetura e studio. [usuário, 2026-12-27]

O phx abre sempre no DeepClaude. O DeepSeek direto e o modelo grátis ficam como alternativas, escolhidas por aba. O `/work` também fica: é ele
que segura o código do trabalho. [usuário, 2026-12-27]

## Terminal e web

Os dois têm o mesmo peso: uma melhoria só está pronta quando aparece nos dois. [usuário, 2026-12-27]
Fica de fora o que só faz sentido em um deles, como `/nvim` no terminal e vídeo no web.

## O que uma IA não pode fazer sem perguntar

Sempre pergunta, sem exceção: [usuário, 2026-12-27]

- commit, push, deploy e qualquer mudança em produção;
- apagar arquivos, pastas, branches ou conversas;
- alterar ou apagar dados e tabelas de um banco;
- usar modelo pago por uso e instalar pacotes.

O phx garante isso em `src/lib/alwaysAsk.ts`: nesses casos o cartão não oferece "permitir sempre", e um "sempre" dado antes não vale.
Vale também para mandar código ao DeepSeek e aplicar o que ele escreveu. Um flow disparado por ticket sempre espera confirmação.

**Limite:** a regra lê o texto do comando. Um script que apaga ou publica por dentro passa como qualquer outro, e no Grok ela só vale para
o que ele pede ao phx.

Nos deploys que virão, mudança em produção não terá "permitir sempre". [ticket 74]

## O que nunca sai do computador

Senhas, dados pessoais, código do trabalho, dados de clientes e nomes internos (empresa, IPs, domínios, servidores). O código do
trabalho só vai para o modelo que a pessoa escolheu na aba. [usuário, 2026-12-27]

Como está hoje:

- O `.env` não é lido pelo Claude Code. [README]
- Nomes internos cadastrados e IPs de rede privada são escondidos no chat, no DeepSeek e no radar. [ticket 86]
- Segredos e dados pessoais nos formatos que o filtro conhece. Uma senha solta numa frase pode passar: para isso existe `/secret`. [README]
- O código de um projeto marcado com `/work` não vai para o DeepSeek. Para o modelo da aba, ele vai. [a182eff]

Saem hoje, e convém saber: o texto lido em voz alta vai para a Microsoft [`docs/WEB.md`]; tickets, notas de estudo e o histórico
de uso vão para o banco do usuário no Neon, quando o `/sync` está ligado.

**Limites:**

- nomes internos só são escondidos depois de cadastrados em `/filter terms`, em cada computador;
- o filtro cobre o que a pessoa envia. O que o modelo lê sozinho, em arquivos e na saída de comandos, não passa por ele;
- dado de cliente só é reconhecido pelo formato (CPF, CNPJ, e-mail, telefone). Nome e endereço passam: não cole registros reais;
- o `/work` precisa ser ligado em cada projeto do trabalho, em cada computador.

## O que o phx não é

- Não é um agente próprio: quem trabalha é o Claude Code ou o Grok, e o phx é a interface e as regras em volta. [README]
- Não aprende sozinho: o que melhora são os prompts, os livros e a escolha do modelo. [`docs/LEARNING.md`]
- Não é um serviço na internet: o web não tem login e só atende este computador. [`docs/WEB.md`]
- Não é um editor completo: corrige trechos no chat e deixa o resto para o VS Code ou o Neovim. [usuário, 2026-12-27]
- Não é um agente sem controle: não age em produção nem gasta sem confirmação. [usuário, 2026-12-27]
- Não é uma coleção de recursos: o que ninguém usa sai. [usuário, 2026-12-27]

## Para onde vai

Na lista, ainda sem data: um hub de tarefas em segundo plano (tickets 70 e 71) e, depois, ver e controlar os deploys do Render e do
Netlify (tickets 72 a 74). [usuário, 2026-12-27]

## Sucesso até junho de 2027

[usuário, 2026-12-27]

| Meta | Como saber |
|---|---|
| Uso diário estável | trabalhar nele todo dia sem travar nem perder conversa |
| Aberto ao público | outra pessoa instala e usa só com o README |
| Cuidar da produção | ver logs e controlar deploys do Render e do Netlify por ele |
| Ajudar a aprender | avançar nos estudos e nos projetos de portfólio usando o phx |

A coluna "como saber" é sugestão de quem escreveu, para tornar a meta verificável.
