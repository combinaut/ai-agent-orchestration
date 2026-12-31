const WINDOW_MS = 90;
const SHORTEST_MS = 8;
const KEPT = 12;

/** The last places of a finger along one axis. */
export class Track {
  private points: { at: number; time: number }[] = [];

  add(at: number, time: number) {
    this.points = [...this.points.slice(1 - KEPT), { at, time }];
  }

  /** In px per ms; 0 after the finger has held still. */
  speed() {
    const last = this.points.at(-1);
    const first = this.points.find(({ time }) => last && last.time - time < WINDOW_MS);

    return last && first ? (last.at - first.at) / Math.max(SHORTEST_MS, last.time - first.time) : 0;
  }
}
