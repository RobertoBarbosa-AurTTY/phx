import { describe, expect, test } from "bun:test";
import { ORCHESTRATOR, ORCHESTRATOR_OPUS, claudeModel } from "./models.js";
import { tabModel } from "../state/reducer.js";
import type { Tab } from "../state/types.js";

const tab = (modelOverride?: string) => ({ modelOverride }) as Tab;

describe("orchestrator model", () => {
  test("DeepClaude runs on Sonnet, its Opus variant on Opus", () => {
    expect(claudeModel(ORCHESTRATOR)).toBe("sonnet");
    expect(claudeModel(ORCHESTRATOR_OPUS)).toBe("opus");
    expect(claudeModel("haiku")).toBe("haiku");
  });

  test("a tab keeps any picker choice and ignores retired backends", () => {
    expect(tabModel(tab(), {})).toBe(ORCHESTRATOR);
    expect(tabModel(tab(ORCHESTRATOR_OPUS), {})).toBe(ORCHESTRATOR_OPUS);
    expect(tabModel(tab("sonnet"), {})).toBe("sonnet");
    expect(tabModel(tab("deepclaude-pro"), {})).toBe("deepclaude-pro");
    expect(tabModel(tab("free"), {})).toBe("free");
    expect(tabModel(tab("grok"), {})).toBe("grok");
    expect(tabModel(tab("copilot"), {})).toBe(ORCHESTRATOR);
  });
});
