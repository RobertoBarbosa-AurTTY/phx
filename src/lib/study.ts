/**
 * The study folder of the Tutor agent: course map, progress, mistakes, session notes and
 * article drafts. It syncs through /sync like agents (subfolders included), so learning progress
 * follows the user to every machine. CTUI_STUDY, else phx's data folder.
 */
import { ownDir } from "./paths.js";

export function studyDir(): string {
  return process.env.CTUI_STUDY || ownDir("study", ["Estudos", "Phoenix A"]);
}
