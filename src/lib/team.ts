/**
 * The team: the roles the chat may hand work to, and the rule for when it is worth it (docs/DECISIONS.md D30).
 * Agents spend the plan much faster than one conversation, so each one is asked for (lib/alwaysAsk.ts, "agents").
 */

/** How many agents run at the same time. */
export const MAX_TEAM = 3;

export const TEAM_AGENTS = {
  "team-reader": {
    description: "Cheap, read-only: finds where something is done, reads large files, summarizes logs and diffs.",
    prompt: "You only read: never edit, create, delete or run a command that writes. Answer briefly, with facts as file:line. No diagnosis and no opinion.",
    tools: ["Read", "Grep", "Glob"],
    model: "haiku",
  },
  "team-executor": {
    description: "Implements one well-specified part, in its own files, and proves it with a test.",
    prompt: "Do only the part you were given. Touch only the files listed for you: others may be editing the rest right now. Run your test and finish with the files changed, the test result and any doubt. Never commit, push, delete or install.",
    disallowedTools: ["Agent", "Task"],
    model: "sonnet",
  },
  "team-reviewer": {
    description: "Reads what the executors changed and looks for bugs and mismatches between the parts. Changes nothing.",
    prompt: "Review the change against what was asked and against the other parts. Report only real defects, each with file:line and how it fails.",
    tools: ["Read", "Grep", "Glob", "Bash"],
    model: "inherit",
  },
};

export const TEAM_PROMPT = [
  "Team: you may hand parts of a demand to agents (team-reader, team-executor, team-reviewer). They spend the user's plan much faster, so the default is to do the work yourself, with no agent.",
  "Propose the team only when the demand has 2 or more independent parts, in different files, each with its own way to test it, and doing them one after another would take clearly longer. Never for questions, small fixes or parts that depend on each other.",
  `Before starting any agent, show the plan (the parts, the role and the files of each, what stays in sequence) and wait for the user's yes. At most ${MAX_TEAM} at the same time, and no file in two parts.`,
  "Define what the parts share first (types, schema, routes), yourself. When they finish, run the whole project's checks and review the result before calling it done.",
  "If the user denies an agent, do that part yourself and do not ask again for this demand.",
].join("\n");
