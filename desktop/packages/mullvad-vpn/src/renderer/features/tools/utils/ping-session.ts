import { normalizeAddress } from '../../../../shared/private-networks/cidr';
import {
  DnsCheckAnswer,
  DnsCheckResult,
  PingProbe,
  ToolRoute,
  ToolRouteResult,
} from '../../../../shared/private-networks/types';
import { Observable } from '../../private-networks/utils/observable';
import { sameValue } from '../../private-networks/utils/same-value';
import { normalizeDomainName } from './domain-name';

const PROBE_COUNT = 4;

export const unknownRoute: ToolRoute = {
  kind: 'unknown',
  blockReason: 'unspecified',
  captureEpoch: 0,
  networkHandle: 0,
};

export type PingMessage = 'lookup-failed' | 'private-dns' | 'network-changed' | 'unsupported';

export interface PingState {
  text: string;
  running: boolean;
  invalid: boolean;
  destination?: string;
  route?: ToolRoute;
  probes: PingProbe[];
  message?: PingMessage;
}

export interface PingCalls {
  inspectPingRoute(address: string): Promise<ToolRouteResult>;
  runDnsCheck(domain: string): Promise<DnsCheckResult>;
  ping(address: string): Promise<PingProbe>;
}

type PingTarget = { type: 'address'; address: string } | { type: 'domain'; domain: string };

export function parsePingTarget(input: string): PingTarget | undefined {
  const address = normalizeAddress(input.trim());
  if (address !== undefined) {
    return { type: 'address', address };
  }
  const domain = normalizeDomainName(input);
  return domain === undefined ? undefined : { type: 'domain', domain };
}

/** The first address of a successful answer. */
export function pingAddress(answers: DnsCheckAnswer[]): string | undefined {
  return answers
    .filter(({ outcome, responseCode }) => outcome === 'response' && responseCode === 0)
    .flatMap(({ addresses }) => addresses)
    .map(normalizeAddress)
    .find((address) => address !== undefined);
}

export interface PingSummary {
  sent: number;
  received: number;
  /** In percent. Missing when nothing was sent. */
  loss?: number;
  averageMs?: number;
}

export function summarizeProbes(probes: PingProbe[]): PingSummary {
  const sent = probes.filter((probe) => probe.sent).length;
  const replies = probes.map((probe) => probe.latencyMs).filter((latency) => latency !== undefined);
  const received = replies.length;
  return {
    sent,
    received,
    loss: sent > 0 ? Math.round((100 * (sent - received)) / sent) : undefined,
    averageMs:
      received > 0 ? replies.reduce((sum, latency) => sum + latency, 0) / received : undefined,
  };
}

const initialState: PingState = { text: '', running: false, invalid: false, probes: [] };

/**
 * One ping page. The route is read before and after every packet, so that a result is only shown
 * under the route that it really took. Nothing is sent to a destination that is blocked.
 */
export class PingSession extends Observable<PingState> {
  private run = 0;

  public constructor(private calls: PingCalls) {
    super(initialState);
  }

  public edit = (text: string) => {
    const state = this.getState();
    if (!state.running && text !== state.text) {
      this.setState({ ...initialState, text });
    }
  };

  public start = async (): Promise<void> => {
    const { running, text } = this.getState();
    if (running) {
      return;
    }
    const target = parsePingTarget(text);
    if (target === undefined) {
      this.setState({ ...initialState, text, invalid: true });
      return;
    }
    const run = ++this.run;
    this.setState({ ...initialState, text, running: true });
    const message = await this.pingTarget(target, run);
    this.update(run, { running: false, ...(message && { message }) });
  };

  /** Keeps the replies that already came in. */
  public stop = () => {
    this.run += 1;
    this.setState({ ...this.getState(), running: false });
  };

  private async pingTarget(target: PingTarget, run: number): Promise<PingMessage | undefined> {
    const lookup = await this.resolve(target);
    if ('message' in lookup) {
      return lookup.message;
    }
    const { address } = lookup;
    const route = await this.readRoute(address);
    if (route === 'unsupported') {
      return 'unsupported';
    }
    this.update(run, { destination: address, route });
    if (route.kind === 'blocked') {
      return undefined;
    }
    for (let i = 0; i < PROBE_COUNT && run === this.run; i++) {
      if (!sameValue(await this.readRoute(address), route)) {
        return 'network-changed';
      }
      if (run !== this.run) {
        return undefined;
      }
      const probe = await this.calls
        .ping(address)
        .catch((): PingProbe => ({ outcome: 'unreachable', sent: false }));
      if (!sameValue(await this.readRoute(address), route)) {
        return 'network-changed';
      }
      this.update(run, { probes: [...this.getState().probes, probe] });
    }
    return undefined;
  }

  private async resolve(
    target: PingTarget,
  ): Promise<{ address: string } | { message: PingMessage }> {
    if (target.type === 'address') {
      return { address: target.address };
    }
    const result = await this.calls
      .runDnsCheck(target.domain)
      .catch((): DnsCheckResult => ({ type: 'error', error: 'failed' }));
    if (result.type === 'error') {
      return { message: result.error === 'unsupported' ? 'unsupported' : 'lookup-failed' };
    }
    const address = pingAddress(result.value);
    if (address !== undefined) {
      return { address };
    }
    const blocked = result.value.some(({ route }) => route.blockReason === 'private-dns');
    return { message: blocked ? 'private-dns' : 'lookup-failed' };
  }

  private async readRoute(address: string): Promise<ToolRoute | 'unsupported'> {
    const result = await this.calls
      .inspectPingRoute(address)
      .catch((): ToolRouteResult => ({ type: 'error', error: 'failed' }));
    if (result.type === 'success') {
      return result.value;
    }
    return result.error === 'unsupported' ? 'unsupported' : unknownRoute;
  }

  private update(run: number, change: Partial<PingState>) {
    if (run === this.run) {
      this.setState({ ...this.getState(), ...change });
    }
  }
}
