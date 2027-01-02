export type Leave = () => void;
type Ask = (leave: Leave) => void;

/**
 * Asks before the user leaves an editor with changes. Every way out has to go through `leave`: Back,
 * Escape and Cancel, but also what is outside of the editor, such as the gear.
 */
export class LeaveGuard {
  private ask?: Ask;

  /** Returns a function that takes the guard away again, unless there is a newer one. */
  public protect(ask: Ask): () => void {
    this.ask = ask;
    return () => {
      if (this.ask === ask) {
        this.ask = undefined;
      }
    };
  }

  /** The changes were saved, or the user gave them up. */
  public release() {
    this.ask = undefined;
  }

  /** Leaves right away, or as soon as the user has agreed to lose the changes. */
  public leave(leave: Leave) {
    if (this.ask) {
      this.ask(leave);
    } else {
      leave();
    }
  }
}

export const leaveGuard = new LeaveGuard();
