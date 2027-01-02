import { ref } from "vue";

const LATE_AFTER_MS = 1_000;

/** Turns on when a wait in view lasts long enough to be worth a word. */
export class Late {
  readonly isOn = ref(false);
  private readonly after: number;
  private timer?: ReturnType<typeof setTimeout>;

  constructor(after = LATE_AFTER_MS) {
    this.after = after;
  }

  wait() {
    this.timer ??= setTimeout(() => {
      this.isOn.value = true;
    }, this.after);
  }

  /** Ends the wait before its time. */
  skip() {
    this.hold();
    this.isOn.value = true;
  }

  /** The page is out of view. */
  hold() {
    clearTimeout(this.timer);
    this.timer = undefined;
  }

  end() {
    this.hold();
    this.isOn.value = false;
  }
}
