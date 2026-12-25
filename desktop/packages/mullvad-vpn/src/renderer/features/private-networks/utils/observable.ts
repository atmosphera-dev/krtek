/**
 * State of one open screen that has to outlive a render, such as a running request. It is never
 * part of the redux store, so it is gone when the screen closes.
 */
export class Observable<S> {
  private listeners = new Set<() => void>();

  public constructor(private state: S) {}

  public getState = (): S => this.state;

  public subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  protected setState(state: S) {
    this.state = state;
    this.listeners.forEach((listener) => listener());
  }
}
