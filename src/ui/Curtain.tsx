import { Box } from "ink";
import type { Row } from "../text/segments.js";
import type { Theme } from "../theme.js";
import { Rows } from "./RowLine.js";

/** What focus mode shows instead of the app: a fogged screen with the reason in the middle. */
export function Curtain({ reason, width, height, theme: t }: { reason: string; width: number; height: number; theme: Theme }) {
  const fog = (n: number) => ({ text: "░".repeat(Math.max(0, n)), fg: t.dim });
  const msg = ` modo foco: ${reason} `;
  const left = Math.floor((width - msg.length) / 2);
  const rows: Row[] = Array.from({ length: height }, (_, i) =>
    i === Math.floor(height / 2)
      ? { segs: [fog(left), { text: msg, fg: t.white, bold: true }, fog(width - left - msg.length)] }
      : { segs: [fog(width)] },
  );
  return (
    <Box flexDirection="column" width={width} height={height}>
      <Rows rows={rows} width={width} height={height} bg={t.bg} />
    </Box>
  );
}
