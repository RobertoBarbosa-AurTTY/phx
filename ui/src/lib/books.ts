/** A PDF sent and not added yet: the user checks its title first. */
export interface Staged {
  id: string;
  file: string;
  title: string;
  author: string;
  pages: number;
}
export interface Job {
  file: string;
  title: string;
  /** "pending": in the library's folder, not indexed and not waiting (added by hand). */
  state: "pending" | "waiting" | "indexing" | "done" | "error";
  done?: number;
  total?: number;
  message?: string;
}
