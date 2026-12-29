/** "PHOENIX A" in pixels, like the mascot above it. Each letter is seven rows; "#" is a lit pixel. */
const LETTERS: Record<string, string[]> = {
  P: ["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."],
  H: ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
  O: [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
  E: ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
  N: ["#...#", "##..#", "##..#", "#.#.#", "#..##", "#..##", "#...#"],
  I: ["###", ".#.", ".#.", ".#.", ".#.", ".#.", "###"],
  X: ["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"],
  A: [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
};
const SPACE = 3;

interface Pixel {
  x: number;
  y: number;
  /** 0 = graphite, 1 = the hottest ember. */
  heat: number;
}
const pixels: Pixel[] = [];
let end = 0;
for (const letter of "PHOENIX A") {
  if (letter === " ") {
    end += SPACE;
    continue;
  }
  const rows = LETTERS[letter]!;
  rows.forEach((row, y) =>
    [...row].forEach((p, i) => {
      if (p !== "#") return;
      const x = end + i;
      // Uneven like real embers, but always the same: the server and the browser must draw the same thing.
      const uneven = ((x * 37 + y * 101 + x * y * 17) % 29) / 29;
      pixels.push({ x, y, heat: y < 3 ? 0 : Math.min(1, Math.max(0, (y - 2.6 + uneven * 1.2) / 4.6)) });
    }),
  );
  end += rows[0]!.length + 1;
}
const W = end - 1;

const COLD = [[43, 42, 51], [58, 47, 53]] as const; // graphite, from the top row to where the fire starts
const EMBER = [224, 112, 63] as const;
const mix = (a: readonly number[], b: readonly number[], t: number) => a.map((v, i) => Math.round(v + (b[i]! - v) * t));
const color = ({ y, heat }: Pixel) => `rgb(${mix(mix(COLD[0], COLD[1], Math.min(1, y / 3)), EMBER, heat).join(" ")})`;
const draw = (list: Pixel[]) => list.map((p) => <rect key={`${p.x} ${p.y}`} x={p.x} y={p.y} width="1" height="1" fill={color(p)} />);
const dim = draw(pixels.map((p) => ({ ...p, heat: p.heat * 0.55 })));
const lit = draw(pixels.filter((p) => p.heat > 0));

/** Graphite on top, burning at the bottom. The fire breathes with the mascot's lure (`.wordmark-fire`). */
export function Wordmark() {
  return (
    <h1 aria-label="Phoenix A">
      {/* 5 screen pixels for each drawn one: a whole number keeps the edges sharp. */}
      <svg aria-hidden width={W * 5} height={7 * 5} viewBox={`0 0 ${W} 7`} shapeRendering="crispEdges" className="mx-auto max-w-full">
        {dim}
        <g className="wordmark-fire">{lit}</g>
      </svg>
    </h1>
  );
}
