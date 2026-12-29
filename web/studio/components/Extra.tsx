import { isExtra, list } from "@/lib/extra";
import type { Item, Palette } from "@/lib/tokens";
import { Icon } from "./M3Node";

const cut = { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" } as const;

/** What the parts added in phx look like. */
export function ExtraBody({ item, p }: { item: Item; p: Palette }) {
  if (!isExtra(item.kind)) return null;
  const entries = list(item.supporting);
  const title = item.label.trim();
  const column = { color: "inherit", display: "flex", flexDirection: "column", height: "100%", boxSizing: "border-box", padding: 12, gap: 6, fontSize: 13 } as const;
  const center = { display: "flex", alignItems: "center", justifyContent: "center", height: "100%" } as const;
  const dot = (on: boolean, size = 24) => ({ width: size, height: size, borderRadius: size / 2, flex: "0 0 auto", background: on ? p.primary : p.surfaceContainerHighest, color: on ? p.onPrimary : p.onSurfaceVariant, display: "grid", placeItems: "center", fontSize: 12, fontWeight: 600 }) as const;
  switch (item.kind) {
    case "chart": {
      const bars = entries.map((e) => ({ name: e.split(":")[0]!.trim(), value: Math.max(0, Number(e.split(":")[1]) || 0) }));
      const top = Math.max(1, ...bars.map((b) => b.value));
      return (
        <div style={column}>
          {title && <b style={cut}>{title}</b>}
          <div style={{ display: "flex", flex: 1, gap: 8, alignItems: "stretch", minHeight: 0 }}>
            {bars.map((b, i) => (
              <div key={i} style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", justifyContent: "flex-end", alignItems: "center", gap: 4 }}>
                <div style={{ width: "70%", flex: `0 1 ${(b.value / top) * 100}%`, background: p.primary, borderRadius: 6 }} />
                <span style={{ fontSize: 11, color: p.onSurfaceVariant }}>{b.name}</span>
              </div>
            ))}
          </div>
        </div>
      );
    }
    case "table": {
      const head = list(item.label, ";");
      const line = (cells: string[], bold: boolean, key: number) => (
        <div key={key} style={{ display: "flex", gap: 8, height: 32, alignItems: "center", borderBottom: `1px solid ${p.outlineVariant}`, fontWeight: bold ? 700 : 400 }}>
          {head.map((_, i) => (
            <span key={i} style={{ flex: 1, minWidth: 0, ...cut }}>{cells[i] ?? ""}</span>
          ))}
        </div>
      );
      return <div style={{ ...column, gap: 0 }}>{[line(head, true, -1), ...entries.map((row, i) => line(list(row, ";"), false, i))]}</div>;
    }
    case "kpi":
      return (
        <div style={{ ...column, justifyContent: "center", padding: 16, gap: 2 }}>
          <span style={cut}>{title}</span>
          <b style={{ fontSize: 36, lineHeight: 1.1, ...cut }}>{entries[0]}</b>
          <span style={{ fontSize: 12, opacity: 0.8, ...cut }}>{entries[1]}</span>
        </div>
      );
    case "timeline":
      // A step with "·" (its time) has happened; one without is still to come.
      return (
        <div style={{ ...column, gap: 0, color: p.onSurface }}>
          {entries.map((e, i) => (
            <div key={i} style={{ display: "flex", gap: 10, height: 36, alignItems: "center", position: "relative" }}>
              {i < entries.length - 1 && <span style={{ position: "absolute", left: 6, top: 25, height: 22, width: 2, background: p.outlineVariant }} />}
              <span style={dot(e.includes("·"), 14)} />
              <span style={{ fontWeight: e.includes("·") ? 600 : 400, color: e.includes("·") ? p.onSurface : p.onSurfaceVariant, ...cut }}>{e}</span>
            </div>
          ))}
        </div>
      );
    case "scanner":
      return (
        <div style={{ ...column, alignItems: "center", justifyContent: "center", gap: 14 }}>
          <div style={{ width: "72%", height: "52%", border: `2px solid ${p.inversePrimary}`, borderRadius: 12, padding: 14, boxSizing: "border-box" }}>
            <div style={{ height: "100%", background: `repeating-linear-gradient(90deg, ${p.inverseOnSurface} 0 3px, transparent 3px 6px, ${p.inverseOnSurface} 6px 7px, transparent 7px 12px)` }} />
          </div>
          <span style={cut}>{title}</span>
        </div>
      );
    case "avatar":
      return <div style={{ ...center, fontWeight: 600, fontSize: 18 }}>{title.slice(0, 2)}</div>;
    case "badge":
      return <div style={{ ...center, fontWeight: 700, fontSize: 12, ...cut }}>{title}</div>;
    case "rating": {
      const stars = Math.min(5, Math.max(0, Math.round(Number(entries[0]) || 0)));
      return (
        <div style={{ ...center, gap: 2 }}>
          {[1, 2, 3, 4, 5].map((n) => (
            <Icon key={n} name="star" size={28} fill={n <= stars} color={n <= stars ? "#e8a317" : p.outline} />
          ))}
        </div>
      );
    }
    case "stepper": {
      // "*" marks the current step; the ones before it are done.
      const at = Math.max(0, entries.findIndex((e) => e.startsWith("*")));
      return (
        <div style={{ display: "flex", height: "100%", alignItems: "center", color: p.onSurface }}>
          {entries.map((e, i) => (
            <div key={i} style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", alignItems: "center", gap: 4, position: "relative" }}>
              {i > 0 && <span style={{ position: "absolute", top: 13, right: "calc(50% + 18px)", left: "calc(-50% + 18px)", height: 2, background: i <= at ? p.primary : p.outlineVariant }} />}
              <span style={dot(i <= at, 28)}>{i < at ? <Icon name="check" size={16} /> : i + 1}</span>
              <span style={{ fontSize: 11, maxWidth: "100%", ...cut }}>{e.replace(/^\*/, "")}</span>
            </div>
          ))}
        </div>
      );
    }
    case "accordion":
      return (
        <div style={{ ...column, padding: "0 16px", gap: 0 }}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", height: 56, flex: "0 0 auto", fontWeight: 600, fontSize: 14 }}>
            <span style={cut}>{title}</span>
            <Icon name={item.checked ? "expand_less" : "expand_more"} size={22} />
          </div>
          {item.checked && <span style={{ color: p.onSurfaceVariant }}>{item.supporting}</span>}
        </div>
      );
    case "drawer":
      // the first entry is the one selected
      return (
        <div style={{ ...column, gap: 4 }}>
          {title && <b style={{ padding: "8px 16px", ...cut }}>{title}</b>}
          {entries.map((e, i) => (
            <span key={i} style={{ padding: "0 16px", height: 48, flex: "0 0 auto", lineHeight: "48px", borderRadius: 24, fontWeight: i ? 400 : 700, background: i ? "transparent" : p.secondaryContainer, ...cut }}>
              {e}
            </span>
          ))}
        </div>
      );
  }
}
