/**
 * The life of the graph: impulses that run along the links of meaning, like in neurons. A subject that
 * receives one flashes and may fire at its own neighbours. No drawing here, so the rules are in one place.
 */
export interface Impulse {
  link: number;
  from: number;
  to: number;
  /** Way done, 0 to 1. */
  t: number;
  /** Ways per second. */
  speed: number;
  /** How many jumps came before this one. */
  jump: number;
}

const MAX = 70;
const MAX_JUMPS = 4;
/** Seconds between two new impulses: at rest, and from the subject in focus. */
const REST = 0.16;
const FOCUS = 0.9;
/** Seconds a flash lasts. */
const FLASH = 0.9;

export class Synapses {
  impulses: Impulse[] = [];
  /** Subjects that just received an impulse: 1 when it arrives, down to 0. */
  flashes = new Map<number, number>();
  private wait = 0;
  private focus: number | undefined;
  private out = new Map<number, { link: number; to: number }[]>();

  constructor(private links: { index: number; a: number; b: number }[]) {
    for (const { index, a, b } of links) {
      this.out.set(a, [...(this.out.get(a) ?? []), { link: index, to: b }]);
      this.out.set(b, [...(this.out.get(b) ?? []), { link: index, to: a }]);
    }
  }

  private fire(from: number, way: { link: number; to: number }, jump: number, length: (link: number) => number) {
    if (this.impulses.length >= MAX) return;
    // About the same pace on short and long links, never too fast to follow.
    const speed = Math.min(1.6, Math.max(0.45, 150 / length(way.link))) * (0.85 + Math.random() * 0.3);
    this.impulses.push({ link: way.link, from, to: way.to, t: 0, speed, jump });
  }

  /** `length`: of a link, in graph units. `focus`: the subject under the mouse or open. */
  step(dt: number, length: (link: number) => number, focus: number | undefined) {
    if (focus !== this.focus) {
      this.focus = focus;
      this.wait = 0; // answers at once
    }
    this.wait -= dt;
    if (this.wait <= 0 && this.links.length) {
      if (focus === undefined) {
        const l = this.links[Math.floor(Math.random() * this.links.length)]!;
        const turned = Math.random() < 0.5;
        this.fire(turned ? l.b : l.a, { link: l.index, to: turned ? l.a : l.b }, 0, length);
        this.wait = REST * (0.5 + Math.random());
      } else {
        const ways = this.out.get(focus) ?? [];
        if (ways.length) this.flashes.set(focus, 1);
        for (const way of ways) this.fire(focus, way, MAX_JUMPS, length);
        this.wait = FOCUS;
      }
    }

    for (const [id, v] of this.flashes) {
      if (v - dt / FLASH <= 0) this.flashes.delete(id);
      else this.flashes.set(id, v - dt / FLASH);
    }
    const arrived: Impulse[] = [];
    this.impulses = this.impulses.filter((p) => {
      p.t += p.speed * dt;
      if (p.t < 1) return true;
      arrived.push(p);
      return false;
    });
    for (const p of arrived) {
      this.flashes.set(p.to, 1);
      if (focus !== undefined || p.jump >= MAX_JUMPS || Math.random() > 0.7) continue;
      const ways = this.out.get(p.to)!.filter((w) => w.to !== p.from);
      for (let n = Math.random() < 0.3 ? 2 : 1; n > 0 && ways.length; n--) this.fire(p.to, ways.splice(Math.floor(Math.random() * ways.length), 1)[0]!, p.jump + 1, length);
    }
  }

  clear() {
    this.impulses = [];
    this.flashes.clear();
  }
}
