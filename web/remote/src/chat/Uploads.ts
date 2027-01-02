import { LIMITS, type Shelf } from "#app/chat/draft.ts";
import { forgetPhoto, leavePhotos, preview } from "#app/chat/photos.ts";
import { type Access, type Item, clean, problem, refusal, transfer } from "#app/chat/upload.ts";
import { ref } from "vue";

type Action = "check" | "upload" | "retry" | "cancel";

interface Task {
  message: string;
  id: string;
  action: Action;
  signal: AbortSignal;
}

function itemOf(file: File): Item {
  return {
    id: crypto.randomUUID(),
    name: clean(file.name),
    size: file.size,
    ready: false,
    video: file.type.startsWith("video/"),
  };
}

export class Uploads {
  readonly available = ref(false);
  private readonly handles = new Map<string, File>();
  private readonly pending = new Map<string, Action>();
  private readonly current = ref({ id: "", n: 0 });
  private active?: AbortController;
  private visit?: AbortController;
  private seat = "";
  private known = false;
  private online = false;
  private readonly shelf: Shelf;
  private readonly access: Access;

  constructor(shelf: Shelf, access: Access) {
    this.shelf = shelf;
    this.access = access;
  }

  private get draft() {
    return this.shelf.kept.value.drafts[this.seat];
  }
  private find(id: string) {
    return this.draft?.files?.find((item) => item.id === id);
  }
  private edit(id: string, changes: Partial<Item>) {
    this.shelf.change(() => {
      const item = this.find(id);
      if (item) {
        Object.assign(item, changes);
      }
    });
  }

  percent(item: Item) {
    const { id, n } = this.current.value;
    if (item.ready) {
      return 100;
    }
    return item.id === id ? Math.max(0, Math.min(99, n)) : 0;
  }
  label(item: Item) {
    if (item.removing) {
      return "Removing…";
    }
    if (this.current.value.id !== item.id) {
      return "Waiting";
    }
    const n = this.current.value.n;
    if (n === 100) {
      return "Finishing…";
    }
    return n < 0 ? "Checking…" : n + "%" + (item.video ? " · Keep this open" : "");
  }

  async resume(seat: string) {
    if (!this.access.authorize) {
      return;
    }
    this.online = true;
    if (this.seat === seat && this.visit) {
      void this.run();
      return;
    }
    this.seat = seat;
    await this.open();
  }

  private async open() {
    const visit = new AbortController();
    this.visit = visit;
    if (!this.known) {
      await this.probe(visit.signal);
    }
    if (visit.signal.aborted) {
      return;
    }
    if (!this.known && !this.available.value) {
      delete this.visit;
    }
    for (const item of this.draft?.files ?? []) {
      this.restore(item);
    }
  }

  private async probe(signal: AbortSignal) {
    const reply = await transfer(this.access, signal, {
      message: crypto.randomUUID(),
      item: crypto.randomUUID(),
      operation: "cancel",
    });
    if (signal.aborted) {
      return;
    }
    if (reply.status === 401 || reply.status === 410) {
      this.access.lock?.();
      return;
    }
    this.known = reply.status === 204 || reply.status === 404;
    this.available.value = reply.status !== 404 && reply.status !== 0;
  }

  private actionOnReturn(item: Item) {
    return this.pending.get(item.id) ?? (item.removing ? "cancel" : "check");
  }

  private restore(item: Item) {
    const file = this.handles.get(item.id);
    if (file) {
      preview(item.id, file);
    }
    if (!this.available.value) {
      this.edit(item.id, { issue: "Uploads unavailable", ready: false });
    } else if (
      !item.issue ||
      item.ready ||
      item.issue === "Uploads unavailable" ||
      item.issue === "Sign in again"
    ) {
      this.enqueue(item.id, this.actionOnReturn(item));
    }
  }

  pause(openSeat?: string) {
    this.online = false;
    if (openSeat === this.seat) {
      return;
    }
    this.visit?.abort();
    delete this.visit;
    this.sync();
    this.pending.clear();
    this.active?.abort();
    leavePhotos();
    this.seat = openSeat ?? "";
  }

  sync() {
    if (!this.find(this.current.value.id)) {
      this.active?.abort();
    }
    const { drafts, messages } = this.shelf.kept.value;
    for (const id of this.handles.keys()) {
      if (
        ![...Object.values(drafts), ...messages.filter((m) => m.state === "sending")].some((d) =>
          d.files?.some((i) => i.id === id),
        )
      ) {
        this.handles.delete(id);
      }
    }
    if (!Object.keys(drafts).length && !this.shelf.kept.value.messages.length) {
      leavePhotos();
    }
  }

  private accepts(seat: string) {
    return seat === this.seat && (!this.known || this.available.value);
  }

  pick(seat: string, files: FileList, replace?: Item) {
    this.sync();
    if (!this.accepts(seat)) {
      return "Uploads unavailable";
    }
    if (
      this.shelf.kept.value.messages.some(
        (m) => m.seat === seat && m.files?.length && m.state === "sending",
      )
    ) {
      return "Wait for the previous files to send";
    }
    if (replace && files[0]) {
      return this.repick(replace, files[0]);
    }
    let notice: string | undefined;
    for (const file of files) {
      const item = itemOf(file);
      notice = this.append(seat, item);
      if (notice) {
        break;
      }
      this.handles.set(item.id, file);
      preview(item.id, file);
      this.enqueue(item.id, "upload");
    }
    return notice;
  }

  private append(seat: string, item: Item) {
    let notice: string | undefined;
    this.shelf.change(({ drafts }) => {
      notice = refusal(item, drafts[seat]?.files ?? []);
      if (notice) {
        return;
      }
      const draft = (drafts[seat] ??= { id: crypto.randomUUID(), text: "" });
      (draft.files ??= []).push(item);
      for (const key of Object.keys(drafts).slice(0, -LIMITS.drafts)) {
        delete drafts[key];
      }
    });
    return notice;
  }

  private repick(item: Item, file: File) {
    if (clean(file.name) !== item.name || file.size !== item.size) {
      return "Choose the same name and size";
    }
    this.handles.set(item.id, file);
    preview(item.id, file);
    this.retry(item);
  }

  retry(item: Item) {
    if (Date.now() < (item.until ?? 0) || !this.find(item.id)) {
      return;
    }
    this.enqueue(item.id, item.removing ? "cancel" : "retry");
  }

  remove(item: Item) {
    if (!this.find(item.id)) {
      return;
    }
    if (!this.available.value) {
      this.drop(item.id);
      return;
    }
    this.edit(item.id, { ready: false, removing: true, issue: undefined, pick: false });
    if (this.current.value.id === item.id) {
      this.active?.abort();
    }
    this.enqueue(item.id, "cancel");
  }

  private drop(id: string) {
    this.shelf.change(() => {
      const draft = this.draft;
      if (!draft?.files) {
        return;
      }
      draft.files = draft.files.filter((item) => item.id !== id);
      if (!draft.files.length) {
        delete draft.files;
        if (!draft.text) {
          delete this.shelf.kept.value.drafts[this.seat];
        }
      }
    });
    this.pending.delete(id);
    this.handles.delete(id);
    forgetPhoto(id);
  }

  private enqueue(id: string, action: Action) {
    this.pending.set(id, action);
    void this.run();
  }

  private next() {
    const tasks = Array.from(this.pending);
    return tasks.find(([, a]) => a === "cancel") ?? tasks[0];
  }

  private async run() {
    if (this.active || !this.seat || !this.online || !this.available.value) {
      return;
    }
    const task = this.next();
    if (!task) {
      return;
    }
    const [id, action] = task;
    this.pending.delete(id);
    this.current.value = { id, n: -1 };
    const control = new AbortController();
    this.active = control;
    try {
      await this.exclusive(id, action, control.signal);
    } catch {
      if (!control.signal.aborted) {
        this.edit(id, { issue: "Upload interrupted" });
      }
    } finally {
      this.active = undefined;
      this.current.value = { id: "", n: 0 };
      void this.run();
    }
  }

  private async exclusive(id: string, action: Action, signal: AbortSignal) {
    const work = () => this.perform(id, action, signal);
    if (!navigator.locks) {
      return work();
    }
    await navigator.locks.request("orch-upload", { ifAvailable: true }, (lock) =>
      lock ? work() : this.edit(id, { issue: "Another tab is uploading" }),
    );
  }

  private async perform(id: string, action: Action, signal: AbortSignal) {
    this.shelf.refresh();
    const message = this.draft?.id,
      item = this.find(id);
    if (!message || !item || signal.aborted) {
      return;
    }
    this.edit(id, { issue: undefined, pick: false, ready: false });
    const answer = await this.request({ message, id, action, signal });
    if (!signal.aborted) {
      this.answer(item, action === "cancel", answer);
    }
  }

  private async request(task: Task) {
    const { message, id, signal, action } = task;
    const file = this.handles.get(id);
    const cancel = action === "cancel";
    const reply =
      action === "upload" && file
        ? await this.start(task, file)
        : await transfer(this.access, signal, {
            message,
            item: id,
            operation: cancel ? "cancel" : "check",
          });
    if (signal.aborted) {
      return reply;
    }
    if (action === "retry" && reply.status === 404 && file) {
      return this.start(task, file);
    }
    return reply;
  }

  private start({ message, id, signal }: Task, file: File) {
    this.current.value.n = 0;
    return transfer(this.access, signal, {
      message,
      item: id,
      operation: "upload",
      file,
      progress: (n) => {
        if (!signal.aborted) {
          this.current.value.n = n;
        }
      },
    });
  }

  private answer(item: Item, cancel: boolean, reply: XMLHttpRequest) {
    const { id } = item;
    const { status, response } = reply;
    if (cancel && status === 204) {
      this.drop(id);
      return;
    }
    if (!cancel && status === 200 && response?.id === id && response.size === item.size) {
      this.edit(id, { ready: true, until: 0, issue: undefined, pick: false });
      return;
    }
    this.failed(id, reply, cancel);
  }
  private failed(id: string, reply: XMLHttpRequest, cancel: boolean) {
    const { status } = reply;
    const seconds = Math.min(60, Number(reply.getResponseHeader("Retry-After")) || 0);
    const pick = !cancel && !this.handles.has(id) && status === 404;
    this.edit(id, {
      issue: problem(status, !cancel && !pick),
      pick,
      until: Date.now() + seconds * 1000,
    });
    if (status === 401 || status === 410) {
      this.access.lock?.();
    }
  }
}
