import { describe, expect, it } from "bun:test";
import { CODE, DEPS, SECRETS, cvssBand, maskSecret } from "./security.js";

// Trimmed but real JSON from each tool, so the parsers are tested against the shapes they truly meet.
const GITLEAKS = JSON.stringify([
  {
    RuleID: "stripe-access-token",
    Description: "Found a Stripe Access Token. It risks payment processing services.",
    StartLine: 5,
    File: "app.js",
    Match: "REDACTED",
    Secret: "REDACTED",
    Fingerprint: "abc:app.js:stripe-access-token:5",
  },
]);

const OSV = JSON.stringify({
  results: [
    {
      packages: [
        {
          package: { name: "lodash", version: "4.17.4", ecosystem: "npm" },
          vulnerabilities: [
            { id: "GHSA-jf85-cpcp-j695", summary: "Prototype Pollution in lodash", aliases: ["CVE-2019-10744"], database_specific: { cwe_ids: ["CWE-1321"] } },
          ],
          groups: [{ ids: ["GHSA-jf85-cpcp-j695"], aliases: ["CVE-2019-10744"], max_severity: "9.1" }],
        },
      ],
    },
  ],
});

const SEMGREP = JSON.stringify({
  results: [
    {
      check_id: "generic.secrets.security.detected-stripe-api-key.detected-stripe-api-key",
      path: "/abs/project/app.js",
      start: { line: 5 },
      extra: { message: "Stripe API Key detected", severity: "ERROR", lines: "requires login", metadata: { cwe: ["CWE-798: Use of Hard-coded Credentials"], owasp: ["A07:2021 - Identification and Authentication Failures"] } },
    },
    {
      check_id: "javascript.express.security.audit.xss.direct-response-write",
      path: "/abs/project/app.js",
      start: { line: 9 },
      extra: { message: "Detected directly writing to a Response object from user-defined input.", severity: "WARNING", lines: "res.send(req.query.name)", metadata: { cwe: ["CWE-79: XSS"] } },
    },
  ],
});

describe("secrets (gitleaks)", () => {
  it("reads a committed secret, high and redacted", () => {
    const f = SECRETS.parse(GITLEAKS);
    expect(f).toHaveLength(1);
    expect(f[0]).toMatchObject({ scanner: "secrets", severity: "high", rule: "stripe-access-token", where: "app.js:5", line: 5 });
    expect(f[0]!.key).toBe("abc:app.js:stripe-access-token:5");
    expect(f[0]!.title).toBe("Found a Stripe Access Token."); // just the first sentence
  });
  it("gives nothing on empty or broken output, never throws", () => {
    expect(SECRETS.parse("")).toEqual([]);
    expect(SECRETS.parse("not json")).toEqual([]);
  });
});

describe("deps (osv-scanner)", () => {
  it("one finding per advisory, severity from the CVSS score", () => {
    const f = DEPS.parse(OSV);
    expect(f).toHaveLength(1);
    expect(f[0]).toMatchObject({ scanner: "deps", severity: "critical", where: "lodash@4.17.4", title: "Prototype Pollution in lodash" });
    expect(f[0]!.refs).toContain("CVE-2019-10744");
    expect(f[0]!.refs).toContain("CWE-1321");
    expect(f[0]!.key).toBe("lodash@4.17.4:GHSA-jf85-cpcp-j695");
  });
  it("survives a result with no packages", () => {
    expect(DEPS.parse(JSON.stringify({ results: [] }))).toEqual([]);
  });
});

describe("code (semgrep)", () => {
  it("maps severity and leaves evidence empty when the tool redacts it", () => {
    const f = CODE.parse(SEMGREP);
    expect(f).toHaveLength(2);
    expect(f[0]).toMatchObject({ scanner: "code", severity: "high", where: "/abs/project/app.js:5" });
    expect(f[0]!.evidence).toBe(""); // "requires login" is dropped; the CLI reads it from disk
    expect(f[1]).toMatchObject({ severity: "medium", evidence: "res.send(req.query.name)" });
    expect(f[0]!.refs[0]).toMatch(/CWE-798/);
  });
});

describe("cvssBand", () => {
  it("bands scores, and keeps the unknown at medium, never silently low", () => {
    expect(cvssBand("9.1")).toBe("critical");
    expect(cvssBand("7.0")).toBe("high");
    expect(cvssBand("4.0")).toBe("medium");
    expect(cvssBand("3.9")).toBe("low");
    expect(cvssBand("")).toBe("medium");
    expect(cvssBand(undefined)).toBe("medium");
  });
});

describe("maskSecret", () => {
  it("hides keys, tokens and private keys", () => {
    // Split so that secret scanners do not take this made-up key for a real one.
    expect(maskSecret('const k = "sk_live_' + '4eC39HqLyjWDarjtT1zdp7dc"')).not.toContain("4eC39HqLyjWDarjtT1zdp7dc");
    expect(maskSecret("AKIAIOSFODNN7EXAMPLE")).toContain("REDACTED");
    expect(maskSecret("token=ghp_abcdefghijklmnopqrstuvwxyz0123456789")).not.toContain("ghp_abcdefghijklmnopqrstuvwxyz");
  });
  it("leaves ordinary text alone", () => {
    expect(maskSecret("res.send(req.query.name)")).toBe("res.send(req.query.name)");
  });
});

describe("what leaves the computer", () => {
  it("compares the dependencies here and sends no metrics", () => {
    expect(DEPS.args("/p")).toContain("--offline");
    expect(CODE.args("/p")).toContain("--metrics=off");
  });
});
