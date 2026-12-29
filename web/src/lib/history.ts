/** The day as phx computes it (phoenix-a/src/lib/history.ts), and the closed tickets of the project (lib/tickets.ts). */
export interface Request {
  at: string;
  ai: string;
  where: string;
  ms: number;
  tokens: number;
  ok: boolean;
}
export interface ClosedTicket {
  id: number;
  title: string;
  status: "done" | "cancelled";
  /** Already written short, as in the terminal. */
  closed: string;
  minutes?: number;
  scope: string;
  /** Solution when done, reason when cancelled. */
  result: string;
}
export interface DayHistory {
  /** yyyy-mm-dd, local time. */
  day: string;
  lines: Request[];
  summary: { ai: string; requests: number; tokens: number; first: string; last: string }[];
  project: string;
  /** Newest first. */
  tickets: ClosedTicket[];
  stats: { delivered: number; median?: number; average?: number };
}
