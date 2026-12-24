// The screen requests this host let go while it runs on (Ask with a hotkey
// turned off), told to `hided` so their questions leave their threads and the
// phone. Each is kept until `hided` took it: one told while no core was
// attached, or that did not arrive, is told again at the next attach. An
// answer that comes before that finds its request gone and says so.

/** The most kept to be told; past it the oldest go, whose questions an answer still ends. */
export const ENDED_ASKS_MAX = 16;

export class EndedAsks {
  private ids: readonly string[] = [];

  /** `post` hands the ids to `hided` and answers whether it took them; false with no core attached. */
  constructor(private readonly post: (ids: readonly string[]) => Promise<boolean>) {}

  end(ids: readonly string[]): Promise<void> {
    this.ids = [...this.ids, ...ids].slice(-ENDED_ASKS_MAX);
    return this.tell();
  }

  /** Tells what still waits: at once, and again whenever a core attaches. */
  async tell(): Promise<void> {
    const told = this.ids;
    if (told.length === 0 || !(await this.post(told))) return;
    this.ids = this.ids.filter((id) => !told.includes(id));
  }
}
