/** The ready-made animations of the palette: a plain image part pointing at a file in public/animations.
 *  The files loop here so the canvas never ends on an empty frame; `once` says how the app should play it. */
import type { Lang } from "./i18n";
import { PHONE_W } from "./tokens";

const BASE = process.env.NEXT_PUBLIC_BASE_PATH ?? "";

export type Animation = { file: string; icon: string; label: Record<Lang, string>; once: boolean; size: number; size2: number };

/** full-screen fires are 1620×912 */
const WIDE = { size: PHONE_W, size2: Math.round((PHONE_W * 912) / 1620) };

export const ANIMATIONS: Animation[] = [
  { file: "splash-fire.webp", icon: "local_fire_department", once: true, ...WIDE, label: { en: "Splash fire", ja: "起動の炎", zh: "开场火焰", ko: "시작 불꽃" } },
  { file: "round-fire.webp", icon: "whatshot", once: true, ...WIDE, label: { en: "Fire sweep", ja: "横切る炎", zh: "横扫火焰", ko: "가로지르는 불꽃" } },
  { file: "tab-flame.webp", icon: "mode_heat", once: false, size: 100, size2: 240, label: { en: "Flame", ja: "ゆらめく炎", zh: "火苗", ko: "타오르는 불꽃" } },
];

/** what a dragged or activated tile sets over a plain image part */
export const animationPart = (a: Animation) => ({ src: `${BASE}/animations/${a.file}`, size: a.size, size2: a.size2 });

export const animationOf = (src: string | undefined) => ANIMATIONS.find((a) => src === `${BASE}/animations/${a.file}`);
