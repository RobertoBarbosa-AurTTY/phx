//! The fixed tasks. Each one is graded by a rule, never by opinion, so two weeks can be compared. To change, add or remove a
//! task changes the ruler: raise `SET`, and the curve starts again.
use super::Kind;
use phx_base::shell;
use regex::Regex;
use serde_json::{Value, json};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

pub const SET: u32 = 1;

pub enum Check {
    /// These lines run after the code of the answer.
    Runs(&'static str),
    Rule(fn(&str) -> bool),
}

pub struct Task {
    pub id: &'static str,
    pub kind: Kind,
    pub prompt: &'static str,
    /// What to look for in the library: the passages found go with the prompt.
    pub search: Option<&'static str>,
    pub check: Check,
}

impl Task {
    pub async fn is_right(&self, answer: &str) -> bool {
        match self.check {
            Check::Runs(assertions) => passes(code_of(answer), assertions).await,
            Check::Rule(rule) => rule(answer),
        }
    }
}

macro_rules! re {
    ($re:literal) => {{
        #[allow(clippy::unwrap_used, reason = "a fixed expression, which the tests use")]
        static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
        &*RE
    }};
}

/// The first block of code, or the whole answer without one.
fn code_of(answer: &str) -> &str {
    let block = re!(r"(?s)```[\w-]*\n(.*?)```").captures(answer);
    block.and_then(|c| c.get(1)).map_or(answer, |m| m.as_str())
}

fn json_of(answer: &str) -> Option<Value> {
    let text = code_of(answer);
    serde_json::from_str(text.get(text.find(['[', '{'])?..=text.rfind(['}', ']'])?)?).ok()
}

/// 2 and 2.0 are the same number.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| same(a, b)))
        }
        _ => a == b,
    }
}

/// What runs the code of a model: bubblewrap, and Bun inside it.
pub fn can_run_code() -> bool {
    bun().is_some() && std::env::split_paths(shell::path()).any(|dir| dir.join("bwrap").exists())
}

fn bun() -> Option<std::path::PathBuf> {
    std::env::split_paths(shell::path()).map(|dir| dir.join("bun")).find(|p| p.exists())
}

/// Runs the code of a model, and then the assertions, in bubblewrap: no network, no home folder, a system that cannot be
/// written, and 10 s. It never runs outside of it.
async fn passes(code: &str, assertions: &str) -> bool {
    let Some(bun) = bun() else { return false };
    // Printed only at the end: code that ends the program early does not pass.
    let secret = uuid::Uuid::new_v4().to_string();
    let code = re!(r"(?m)^\s*export\s+(default\s+)?").replace_all(code, "");
    let program = format!(
        "{code}\n;{{\nconst eq = (a, b) => {{ if (!Bun.deepEquals(a, b)) {{ process.exit(1); }} }};\n{assertions}\nconsole.log(\"{secret}\");\n}}"
    );
    let mut command = shell::command("bwrap");
    command.args(["--ro-bind", "/usr", "/usr", "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64"]);
    command.args(["--symlink", "usr/bin", "/bin", "--ro-bind"]).arg(bun).arg("/run/bun");
    command.args(["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--unshare-all", "--die-with-parent"]);
    command.args(["--clearenv", "--setenv", "HOME", "/tmp", "--chdir", "/tmp", "/run/bun", "run", "-"]);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let run = async {
        let mut child = command.spawn().ok()?;
        let mut input = child.stdin.take()?;
        input.write_all(program.as_bytes()).await.ok()?;
        drop(input);
        child.wait_with_output().await.ok()
    };
    let out = tokio::time::timeout(Duration::from_secs(10), run).await.ok().flatten();
    out.is_some_and(|out| out.status.success() && String::from_utf8_lossy(&out.stdout).contains(&secret))
}

fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// What comes after the last "RESPOSTA:".
fn conclusion(text: &str) -> String {
    let last = re!(r"(?i)RESPOSTA:\s*\**\s*([^\n*]+)").captures_iter(text).last();
    last.map(|c| c[1].trim().trim_end_matches('.').to_lowercase()).unwrap_or_default()
}

/// It cites a right page, or the one beside it.
fn cites(text: &str, slug: &str, from: u32, to: u32) -> bool {
    re!(r"library:([\w.-]+)#p(\d+)")
        .captures_iter(text)
        .any(|c| &c[1] == slug && c[2].parse().is_ok_and(|page: u32| (from - 1..=to + 1).contains(&page)))
}

pub static TASKS: [Task; 10] = [
    Task {
        id: "code-duration",
        kind: Kind::Code,
        prompt: "Escreva em TypeScript a função `parseDuration(text: string): number`, que converte durações como \"1h30m\", \"45s\", \"2d\" ou \"1h 5s\" em segundos. Unidades: d, h, m, s, sempre nessa ordem e cada uma no máximo uma vez. Espaços entre as partes são aceitos. Qualquer outro texto, inclusive vazio, lança um Error. Responda só com um bloco de código, sem exemplos de uso.",
        search: None,
        check: Check::Runs(
            r#"eq(parseDuration("1h30m"), 5400); eq(parseDuration("45s"), 45); eq(parseDuration("2d"), 172800); eq(parseDuration("1h 5s"), 3605);
for (const bad of ["", "  ", "abc", "10", "5m1h", "1h1h", "1x"]) { let threw = false; try { parseDuration(bad); } catch { threw = true; } eq(threw, true); }"#,
        ),
    },
    Task {
        id: "code-merge-ranges",
        kind: Kind::Code,
        prompt: "Escreva em TypeScript a função `mergeRanges(ranges: [number, number][]): [number, number][]`, que une intervalos fechados que se sobrepõem ou se tocam (ex.: [1,3] e [3,5] viram [1,5]) e devolve o resultado ordenado. A entrada pode vir fora de ordem e não pode ser modificada. Responda só com um bloco de código, sem exemplos de uso.",
        search: None,
        check: Check::Runs(
            "eq(mergeRanges([]), []); eq(mergeRanges([[1,3],[3,5]]), [[1,5]]); eq(mergeRanges([[8,9],[1,4],[2,3]]), [[1,4],[8,9]]); eq(mergeRanges([[1,2],[4,5]]), [[1,2],[4,5]]);
const input = [[5,6],[1,2],[2,5]]; const copy = structuredClone(input); eq(mergeRanges(input), [[1,6]]); eq(input, copy);",
        ),
    },
    Task {
        id: "summary-incident",
        kind: Kind::Summary,
        prompt: "Resuma o incidente em no máximo 40 palavras. O resumo precisa dizer a causa, a duração e a correção.\n\nÀs 14h10 os alertas de latência do serviço de pedidos dispararam. A equipe suspeitou primeiro da rede, depois de um deploy do serviço de frete feito de manhã, que foi revertido sem efeito. Às 14h40 alguém notou que o pool de conexões do Postgres estava esgotado: um relatório novo abria uma conexão por linha e não fechava nenhuma. O relatório foi desligado às 14h52 e a latência voltou ao normal às 14h55, 45 minutos depois do início. No dia seguinte o relatório voltou, usando uma única conexão.",
        search: None,
        check: Check::Rule(|a| {
            words(a) <= 40
                && re!("(?i)conex").is_match(a)
                && re!("(?i)relat[óo]rio").is_match(a)
                && re!(r"(?i)45\s*(min|m\b)|14h10.{0,20}14h55").is_match(a)
                && re!("(?i)deslig|desativ|única|uma só|paus|remov").is_match(a)
        }),
    },
    Task {
        id: "summary-decision",
        kind: Kind::Summary,
        prompt: "Resuma a decisão em uma única frase de no máximo 30 palavras. Diga o que foi escolhido, o que foi recusado e o motivo principal.\n\nNa reunião de terça discutimos a fila do novo serviço de notificações. O Kafka foi defendido por já existir na empresa, mas exigiria um time para operar. O RabbitMQ agradou pela simplicidade. No fim, como o volume é de só 200 mensagens por dia e já temos Postgres, vamos usar uma tabela no Postgres como fila, e revisar se passar de 50 mil por dia.",
        search: None,
        check: Check::Rule(|a| {
            words(a) <= 30
                && re!("(?i)postgres").is_match(a)
                && re!("(?i)kafka").is_match(a)
                && re!("(?i)rabbit").is_match(a)
                && re!("(?i)volume|200|poucas|baix").is_match(a)
        }),
    },
    Task {
        id: "extract-order",
        kind: Kind::Extraction,
        prompt: "Extraia os dados do e-mail e responda só com JSON, neste formato: {\"pedido\": string, \"itens\": [{\"produto\": string, \"quantidade\": number}], \"total\": number, \"entrega\": \"aaaa-mm-dd\"}. Use os nomes dos produtos em minúsculas e no singular.\n\nOlá! Confirmando o pedido PX-4471: pedi três martelos e depois mudei para 2 martelos, mais 10 trenas. O total com desconto ficou em R$ 1.249,90 (era R$ 1.380,00). A entrega, que seria dia 3, ficou para 7 de março de 2026.",
        search: None,
        check: Check::Rule(|a| {
            let items = json!([{"produto": "martelo", "quantidade": 2}, {"produto": "trena", "quantidade": 10}]);
            let right = json!({"pedido": "PX-4471", "itens": items, "total": 1249.9, "entrega": "2026-03-07"});
            json_of(a).is_some_and(|given| same(&given, &right))
        }),
    },
    Task {
        id: "extract-log",
        kind: Kind::Extraction,
        prompt: "Do log abaixo, liste só as falhas definitivas (que não tiveram sucesso depois). Responda só com JSON: [{\"id\": string, \"erro\": string}], na ordem em que aparecem, com o código do erro exatamente como está no log.\n\n10:01 job=a17 status=error code=ETIMEDOUT\n10:01 job=b02 status=ok\n10:02 job=a17 status=ok\n10:03 job=c33 status=error code=ECONNREFUSED\n10:04 job=d08 status=error code=EPIPE\n10:05 job=c33 status=error code=ETIMEDOUT\n10:06 job=d08 status=ok\n10:07 job=e51 status=error code=ENOSPC\n\nSe um job falhou mais de uma vez, use o último erro e a posição da primeira falha.",
        search: None,
        check: Check::Rule(|a| {
            json_of(a) == Some(json!([{"id": "c33", "erro": "ETIMEDOUT"}, {"id": "e51", "erro": "ENOSPC"}]))
        }),
    },
    Task {
        id: "reason-queue",
        kind: Kind::Reasoning,
        prompt: "Uma fila recebe 90 mensagens por minuto. Cada worker processa 25 por minuto. Às 9h a fila tem 600 mensagens paradas e há 4 workers. Às 9h20 entram mais 2 workers. Em que horário a fila zera? Pense passo a passo e termine com uma linha no formato `RESPOSTA: HHhMM`.",
        search: None,
        // 10 less a minute for 20 minutes leaves 400; then 60 less a minute: 6 min 40 s.
        check: Check::Rule(|a| re!(r"^0?9(h|:)2[67]\b").is_match(&conclusion(a))),
    },
    Task {
        id: "reason-schedule",
        kind: Kind::Reasoning,
        prompt: "Quatro deploys (A, B, C, D) acontecem um por dia, de segunda a quinta. C é logo no dia seguinte ao de A. B não é na segunda nem na quinta. D é antes de B. Em que dia é o deploy C? Pense passo a passo e termine com uma linha no formato `RESPOSTA: dia`.",
        search: None,
        // D B A C is the only order.
        check: Check::Rule(|a| conclusion(a).starts_with("quinta")),
    },
    Task {
        id: "books-lsm",
        kind: Kind::Books,
        prompt: "Usando só os trechos acima, explique em até 4 frases como uma LSM-tree grava e compacta dados. Cite o trecho usado exatamente como aparece, no formato library:<slug>#p<página>.",
        search: Some("como funciona uma LSM-tree com SSTables e compactação"),
        check: Check::Rule(|a| {
            cites(a, "designing-data-intensive-applications", 101, 106)
                && re!("(?i)mem[óo]ria|memtable").is_match(a)
                && re!("(?i)sstable").is_match(a)
                && re!("(?i)compact|merge|mescl").is_match(a)
        }),
    },
    Task {
        id: "books-closure",
        kind: Kind::Books,
        prompt: "Usando só os trechos acima, explique em até 4 frases por que uma função interna ainda enxerga as variáveis da função externa depois que ela retornou, e dê o nome desse mecanismo. Cite o trecho usado exatamente como aparece, no formato library:<slug>#p<página>.",
        search: Some(
            "por que uma função interna ainda enxerga as variáveis da função externa depois que ela retornou",
        ),
        check: Check::Rule(|a| {
            cites(a, "javascript-the-definitive-guide-7e", 377, 385)
                && re!("(?i)closure|fechamento").is_match(a)
                && re!("(?i)escopo|scope").is_match(a)
        }),
    },
];

#[cfg(test)]
mod tests {
    use super::super::KINDS;
    use super::*;

    /// A right and a wrong answer to each: a rule that takes the wrong one, or refuses the right one, measures nothing.
    const ANSWERS: [(&str, &str, &str); 10] = [
        (
            "code-duration",
            "```ts\nexport function parseDuration(text: string): number {\n  const m = /^\\s*(?:(\\d+)d)?\\s*(?:(\\d+)h)?\\s*(?:(\\d+)m)?\\s*(?:(\\d+)s)?\\s*$/.exec(text);\n  if (!m || !m.slice(1).some(Boolean)) throw new Error('bad');\n  const [d, h, mi, s] = m.slice(1).map((x) => Number(x ?? 0)) as [number, number, number, number];\n  return d * 86400 + h * 3600 + mi * 60 + s;\n}\n```",
            "```ts\nfunction parseDuration(text: string) { return parseInt(text) * 60; }\n```",
        ),
        (
            "code-merge-ranges",
            "```ts\nfunction mergeRanges(r: [number, number][]): [number, number][] {\n  const out: [number, number][] = [];\n  for (const [a, b] of [...r].sort((x, y) => x[0] - y[0])) {\n    const last = out.at(-1);\n    if (last && a <= last[1]) last[1] = Math.max(last[1], b);\n    else out.push([a, b]);\n  }\n  return out;\n}\n```",
            "```ts\nfunction mergeRanges(r) { return r.sort((a, b) => a[0] - b[0]); }\n```",
        ),
        (
            "summary-incident",
            "Um relatório novo esgotou as conexões do Postgres e deixou os pedidos lentos por 45 minutos. Desligá-lo resolveu; ele voltou usando uma única conexão.",
            "Um deploy do frete causou lentidão por 45 minutos e foi revertido.",
        ),
        (
            "summary-decision",
            "Usaremos uma tabela no Postgres como fila, em vez de Kafka ou RabbitMQ, porque o volume é de só 200 mensagens por dia.",
            "Escolhemos o Kafka porque já existe na empresa.",
        ),
        (
            "extract-order",
            "```json\n{\"pedido\":\"PX-4471\",\"itens\":[{\"produto\":\"martelo\",\"quantidade\":2.0},{\"produto\":\"trena\",\"quantidade\":10}],\"total\":1249.90,\"entrega\":\"2026-03-07\"}\n```",
            "{\"pedido\":\"PX-4471\",\"itens\":[{\"produto\":\"martelo\",\"quantidade\":3},{\"produto\":\"trena\",\"quantidade\":10}],\"total\":1380,\"entrega\":\"2026-03-03\"}",
        ),
        (
            "extract-log",
            "[{\"id\":\"c33\",\"erro\":\"ETIMEDOUT\"},{\"id\":\"e51\",\"erro\":\"ENOSPC\"}]",
            "[{\"id\":\"a17\",\"erro\":\"ETIMEDOUT\"},{\"id\":\"c33\",\"erro\":\"ECONNREFUSED\"}]",
        ),
        ("reason-queue", "Sobram 400 às 9h20.\n**RESPOSTA: 09h26**", "RESPOSTA: 10h00"),
        ("reason-schedule", "D, B, A, C.\nRESPOSTA: quinta-feira", "RESPOSTA: terça"),
        (
            "books-lsm",
            "As escritas vão para uma memtable em memória e depois para SSTables; a compactação as mescla. library:designing-data-intensive-applications#p103",
            "As escritas vão para a memtable em memória e SSTables com compactação. library:designing-data-intensive-applications#p300",
        ),
        (
            "books-closure",
            "É a closure: a função guarda o escopo onde foi definida. library:javascript-the-definitive-guide-7e#p378",
            "É o hoisting. library:javascript-the-definitive-guide-7e#p378",
        ),
    ];

    #[tokio::test]
    async fn each_rule_takes_the_right_answer_and_refuses_the_wrong_and_the_empty() {
        assert!(KINDS.iter().all(|k| TASKS.iter().filter(|t| t.kind == *k).count() == 2));
        for (task, (id, right, wrong)) in TASKS.iter().zip(ANSWERS) {
            assert_eq!(task.id, id);
            if task.kind == Kind::Code && !can_run_code() {
                eprintln!("NOT CHECKED: {id} needs bubblewrap and Bun");
                continue;
            }
            assert!(task.is_right(right).await, "{id}");
            assert!(!task.is_right(wrong).await && !task.is_right("").await, "{id}");
        }
    }

    #[tokio::test]
    async fn the_code_of_a_model_sees_no_home_and_no_network_and_cannot_fake_a_pass() {
        if !can_run_code() {
            eprintln!("NOT CHECKED: needs bubblewrap and Bun");
            return;
        }
        let home = serde_json::to_string(&phx_base::paths::home()).unwrap();
        let hidden = format!("eq(require('node:fs').existsSync({home}), false);");
        let network = "let up = true; try { await fetch('http://1.1.1.1', { signal: AbortSignal.timeout(1500) }); } catch { up = false; } eq(up, false);";
        assert!(passes("", &hidden).await);
        assert!(passes("", network).await);
        assert!(!passes("process.exit(0);", "eq(1, 2);").await);
    }
}
