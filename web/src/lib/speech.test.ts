import { describe, expect, test } from "bun:test";
import { encodeWav, progress, sentences, speakable, spoken } from "./speech";

describe("voice", () => {
  test("code, links, citations and marks are not read", () => {
    const read = speakable("## Feito\n- **Veja** [o guia](http://x.y) library:ddia#p10.\n```ts\nconst a = 1;\n```\n| a | b |");
    expect(read).not.toMatch(/const|http|library|\*|#|\|/);
    expect(read).toContain("Veja o guia.");
    expect(read).toContain("O código está na tela.");
  });
  test("while streaming, the unfinished sentence waits", () => {
    expect(sentences("Primeira frase. Segunda ainda", false)).toEqual(["Primeira frase."]);
    expect(sentences("Primeira frase. Segunda", true)).toEqual(["Primeira frase.", "Segunda"]);
    expect(sentences("A versão 1.5 saiu. E", false)).toEqual(["A versão 1.5 saiu."]);
  });
  test("speech never becomes a command", () => {
    expect(spoken(" /clear")).toBe("clear");
    expect(spoken("! rm -rf x")).toBe("rm -rf x");
  });
  test("wav header and samples", () => {
    const wav = encodeWav([new Float32Array([0, 1, -2])], 16000);
    const view = new DataView(wav.buffer);
    expect(wav.length).toBe(50);
    expect(view.getUint32(24, true)).toBe(16000);
    expect([view.getInt16(46, true), view.getInt16(48, true)]).toEqual([32767, -32767]);
  });
});

test("progress tells the step being done", () => {
  const tool = (name: string, input: Record<string, unknown>) => ({ kind: "tool", name, input, status: "running" });
  expect(progress([{ kind: "user" }], [])).toBe("Estou pensando no seu pedido.");
  expect(progress([tool("Read", { file_path: "/a/use-voice.ts" })], [])).toBe("Agora estou lendo o arquivo use voice.");
  expect(progress([tool("Bash", { command: "bun test" })], [])).toBe("Agora estou rodando os testes.");
  expect(progress([tool("Bash", { command: "bun test" })], [{ content: "Testar a voz", status: "in_progress" }])).toBe("Falta só isso: Testar a voz.");
});
